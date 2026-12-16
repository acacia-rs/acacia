//! The landing spot of a flight.

use acacia_physics::{BlockPos, Vec3};

use super::surface::Surface;

/// Spot cost of a column on an edge: any inland column in the radius beats it (fly_sim: a brink spot next to a target
/// over the Nether's lava sea, and a touchdown a block long slid off it).
const EDGE_COST: i32 = 1000;
/// Blocks past the landing radius an inland column is still taken over an edge.
const INLAND_REACH: i32 = 2;

/// The landable column nearest `target` within `radius`, feet on its top block; `None` until the target's own column
/// is known (before, only the near edge of the radius may be).
pub(super) fn find_spot(s: &mut dyn Surface, target: BlockPos, radius: i32) -> Option<Vec3> {
    s.top(target[0], target[2])?;
    let mut best: Option<(i32, Vec3)> = None;
    let reach = radius + INLAND_REACH;
    for dx in -reach..=reach {
        for dz in -reach..=reach {
            let (x, z) = (target[0] + dx, target[2] + dz);
            let d2 = dx * dx + dz * dz;
            if d2 > reach * reach || best.is_some_and(|(b, _)| b <= d2) || !s.landable(x, z) {
                continue;
            }
            let Some(top) = s.top(x, z) else { continue };
            let cost = match inland(s, x, z, top) {
                true => d2,
                false if d2 <= radius * radius => d2 + EDGE_COST,
                false => continue,
            };
            if best.is_none_or(|(b, _)| cost < b) {
                best = Some((cost, [x as f32 + 0.5, (top + 1) as f32, z as f32 + 0.5]));
            }
        }
    }
    best.map(|(_, p)| p)
}

/// The columns round `x, z` are floor within a block of `top`.
fn inland(s: &mut dyn Surface, x: i32, z: i32, top: i32) -> bool {
    (-1..=1).all(|dx| (-1..=1).all(|dz| s.landable(x + dx, z + dz) && s.top(x + dx, z + dz).is_some_and(|t| (t - top).abs() <= 1)))
}
