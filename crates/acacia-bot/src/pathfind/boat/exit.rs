//! Where getting off a boat puts the rider, per edition: BDS searches around the boat's block
//! (`riding::Mount::exit_feet`); Java's server steps out the side the rider faces (`AbstractBoat.getDismountLocationForPassenger`).

use std::f32::consts::SQRT_2;

use acacia_physics::{Aabb, LiquidKind, Vec3, WorldView};

use crate::movement::{BEDROCK, Envelope};
use crate::riding::Mount;

/// The edition's exit rule, with what it needs of the rider.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Rider {
    /// BDS, with the rider's `RiderSeatPosition`.
    Bedrock { seat: Vec3 },
    Java,
}

/// Java's boat box and player box.
const JAVA_BOAT: [f32; 2] = [1.375, 0.5625];
const JAVA_PLAYER_WIDTH: f32 = 0.6;
/// Standing, then crouching (`Player.getDismountPoses` before swimming, which no bank needs).
const JAVA_POSES: [f32; 2] = [1.8, 1.5];

impl Rider {
    pub(crate) fn envelope(&self) -> &'static Envelope {
        match self {
            Rider::Bedrock { .. } => &BEDROCK,
            #[cfg(feature = "java")]
            Rider::Java => &crate::movement::JAVA,
            #[cfg(not(feature = "java"))]
            Rider::Java => &BEDROCK,
        }
    }

    /// A resting boat's reported height over its water block: BDS's wire height (y 70.95–70.99 on water in the
    /// capture), Java's box bottom (`a_java_boat_floats_at_its_resting_height`).
    pub(crate) fn float(&self) -> f32 {
        match self {
            Rider::Bedrock { .. } => 0.96,
            Rider::Java => JAVA_FLOAT,
        }
    }

    /// The rider's feet after getting off a boat at `pos` (the edition's reported position) heading `heading`, the
    /// rider facing `face` (both player yaws); `None` when the edition's rule finds no spot on land.
    pub(crate) fn exit(&self, world: &(impl WorldView + ?Sized), pos: Vec3, heading: f32, face: f32, motion: [f32; 2]) -> Option<Vec3> {
        match *self {
            // A Bedrock boat's yaw is 90° right of its bow.
            Rider::Bedrock { seat } => Mount { vehicle: pos, yaw: heading + 90.0, motion, seat_offset: seat }.exit_feet(world),
            Rider::Java => java_exit(world, pos, face),
        }
    }
}

/// See `a_java_boat_floats_at_its_resting_height`.
pub(crate) const JAVA_FLOAT: f32 = 0.523;

/// `getDismountLocationForPassenger` short of its fallback onto the boat's top, which is no exit to land.
fn java_exit(world: &(impl WorldView + ?Sized), pos: Vec3, face: f32) -> Option<Vec3> {
    let reach = (JAVA_BOAT[0] * SQRT_2 + JAVA_PLAYER_WIDTH + 1e-5) / 2.0;
    let (dx, dz) = (-face.to_radians().sin(), face.to_radians().cos());
    let scale = dx.abs().max(dz.abs());
    let (x, z) = (pos[0] + dx * reach / scale, pos[2] + dz * reach / scale);
    let cell = [x.floor() as i32, (pos[1] + JAVA_BOAT[1]).floor() as i32, z.floor() as i32];
    let below = [cell[0], cell[1] - 1, cell[2]];
    if world.block(below).liquid.is_some_and(|l| l.kind == LiquidKind::Water) {
        return None;
    }
    let floors = [cell, below].map(|c| floor_height(world, c).map(|f| c[1] as f32 + f));
    let half = JAVA_PLAYER_WIDTH / 2.0;
    JAVA_POSES.iter().find_map(|&height| {
        floors.iter().flatten().find(|&&y| {
            let body = Aabb::new(x - half, y, z - half, x + half, y + height, z + half);
            let mut boxes = Vec::new();
            world.collisions(&body, &mut boxes);
            boxes.is_empty()
        })
    }).map(|&y| [x, y, z])
}

/// `getBlockFloorHeight` when `isBlockFloorValid`: the top of the cell's shape, else of the one below less a block.
fn floor_height(world: &(impl WorldView + ?Sized), cell: [i32; 3]) -> Option<f32> {
    let top = |c: [i32; 3]| {
        let mut boxes = Vec::new();
        world.block_collisions(c, &mut boxes);
        boxes.iter().map(|b| b.max[1]).reduce(f32::max)
    };
    let floor = match top(cell) {
        Some(t) => t,
        None => top([cell[0], cell[1] - 1, cell[2]]).filter(|&t| t >= 1.0)? - 1.0,
    };
    (floor < 1.0).then_some(floor)
}
