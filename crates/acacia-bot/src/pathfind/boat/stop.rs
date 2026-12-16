//! Where a leg stops: a boat centre from which the edition's exit rule ([`Rider::exit`]) puts the rider on land near
//! the target, whatever the boat's heading and a little drift.

use acacia_physics::{BlockPos, Vec3, WorldView};

use super::exit::Rider;
use super::grid::WaterGrid;
use super::hull::Hull;
use super::solve::wrap;
use crate::riding::STILL_SQ;

/// Blocks around the target searched for a stop, and the grid step.
const REACH: f32 = 4.0;
const STEP: f32 = 0.1;
/// How far a resting boat may sit from the stop and still give the same exit: a boat beside a bank has 0.3 of its
/// block to rest in for the exit to find that bank.
pub(crate) const DRIFT: f32 = 0.1;
/// Blocks of distance an exit into water counts for.
const WET: f32 = 4.0;
/// Headings a Bedrock exit must agree over; Java's turns with the rider's face, which the bot picks.
const HEADINGS: [f32; 4] = [0.0, 90.0, 180.0, 270.0];
/// Faces a Java rider may step out towards.
const FACES: [f32; 8] = [0.0, 45.0, 90.0, 135.0, 180.0, 225.0, 270.0, 315.0];
/// Degrees either side of a Java boat's heading its rider can face (`AbstractBoat.clampRotation`).
const JAVA_LOOK: f32 = 105.0;

/// A boat centre to rest at, the exit it gives and the face the rider takes to get it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Stop {
    pub at: [f32; 2],
    pub feet: Vec3,
    pub face: f32,
}

/// Stops nearest first by where the rider lands.
pub(crate) fn stops<W: WorldView>(grid: &WaterGrid<'_, W>, world: &W, target: BlockPos, rider: Rider) -> Vec<Stop> {
    let centre = [target[0] as f32 + 0.5, target[2] as f32 + 0.5];
    let n = (REACH / STEP) as i32;
    let faces: &[f32] = if rider == Rider::Java { &FACES } else { &[0.0] };
    let mut out = Vec::new();
    for i in -n..=n {
        for k in -n..=n {
            let at = [centre[0] + i as f32 * STEP, centre[1] + k as f32 * STEP];
            if !grid.clear(at[0], at[1], DRIFT) {
                continue;
            }
            for &face in faces {
                if let Some(feet) = steady_exit(grid.y, at, face, rider, world) {
                    // An exit standing in shallow water is taken only when no bank is near.
                    let wet = world.block(feet.map(|c| c.floor() as i32)).liquid.map_or(0.0, |_| WET);
                    let d = off_target(feet, target) + (feet[1] - target[1] as f32).abs() + wet;
                    out.push((d, Stop { at, feet, face }));
                }
            }
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|(_, s)| s).collect()
}

/// Blocks past the planned exit's distance from the target an exit may land and still end the leg.
const EXIT_SLACK: f32 = 1.0;

/// Where getting off ends the leg: dry ground at the target's level, about as near it as the planned exit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Arrival {
    target: BlockPos,
    reach: f32,
    rider: Rider,
    face: f32,
}

impl Arrival {
    /// Ends a leg planned to exit at `feet` facing `face`.
    pub(crate) fn new(feet: Vec3, face: f32, target: BlockPos, rider: Rider) -> Self {
        Self { target, reach: off_target(feet, target) + EXIT_SLACK, rider, face }
    }

    /// The rider's yaw for getting off a boat heading `heading`: the planned face, as far as a Java rider turns.
    pub(crate) fn face(&self, heading: f32) -> f32 {
        heading + wrap(self.face - heading).clamp(-JAVA_LOOK, JAVA_LOOK)
    }

    /// The boat `st` is at rest where getting off lands within reach.
    pub(crate) fn rests_for<W: WorldView + ?Sized>(&self, st: &impl Hull<W>, world: &W) -> bool {
        let vel = st.vel();
        let motion = [vel[0], vel[2]];
        motion[0] * motion[0] + motion[1] * motion[1] <= STILL_SQ && self.lands(st, world, motion)
    }

    /// Getting off with the boat `st` stopped where it is lands within reach.
    pub(crate) fn lands_from<W: WorldView + ?Sized>(&self, st: &impl Hull<W>, world: &W) -> bool {
        self.lands(st, world, [0.0; 2])
    }

    fn lands<W: WorldView + ?Sized>(&self, st: &impl Hull<W>, world: &W, motion: [f32; 2]) -> bool {
        self.rider.exit(world, st.pos(), st.heading(), self.face(st.heading()), motion).is_some_and(|f| {
            let dry = world.block(f.map(|c| c.floor() as i32)).liquid.is_none();
            dry && f[1].floor() as i32 == self.target[1] && off_target(f, self.target) <= self.reach
        })
    }
}

fn off_target(feet: Vec3, target: BlockPos) -> f32 {
    (feet[0] - (target[0] as f32 + 0.5)).hypot(feet[2] - (target[2] as f32 + 0.5))
}

/// The exit with the boat at rest at `p` and the rider facing `face`, when any heading and a little drift give the
/// same spot (a Bedrock seat aside): `None` otherwise.
fn steady_exit<W: WorldView>(water_y: i32, p: [f32; 2], face: f32, rider: Rider, world: &W) -> Option<Vec3> {
    let seat = match rider {
        Rider::Bedrock { seat } => seat[0].hypot(seat[2]),
        Rider::Java => 0.0,
    };
    let spread = 2.0 * (seat + DRIFT) + 0.01;
    let headings: &[f32] = if rider == Rider::Java { &[face] } else { &HEADINGS };
    let mut found: Option<Vec3> = None;
    for (dx, dz) in [(0.0, 0.0), (DRIFT, 0.0), (-DRIFT, 0.0), (0.0, DRIFT), (0.0, -DRIFT)] {
        for &heading in headings {
            let pos = [p[0] + dx, water_y as f32 + rider.float(), p[1] + dz];
            let feet = rider.exit(world, pos, heading, face, [0.0; 2])?;
            match found {
                Some(f) if f[1] != feet[1] || (f[0] - feet[0]).hypot(f[2] - feet[2]) > spread => return None,
                Some(_) => {}
                None => found = Some(feet),
            }
        }
    }
    found
}
