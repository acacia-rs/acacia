//! Controls for the motions placing a block needs, shared by the navigator and headless tests.

use acacia_physics::BlockPos;

use super::follow::Sense;
use crate::interact::Face;
use crate::movement::Controls;

/// How far past the block centre (towards the edge) the bot sneaks before bridging: the body then
/// overhangs the edge, so the side face of the block underneath is in view.
const EDGE_OVERHANG: f32 = 0.7;
/// The same past the centre both ways at a corner: enough for the eye to be past both faces.
const CORNER_OVERHANG: f32 = 0.6;
/// Walked up to this far past the block centre, sneaked from there: two walked ticks short of the body's fall at 0.8.
const SNEAK_FROM: f32 = 0.2;
/// Feet clearance over the filled cell's top before a pillar block is placed.
const PILLAR_CLEARANCE: f32 = 0.05;

/// Bridging from `from` (the feet cell) towards `(dx, dz)`: walks, then sneaks forward until overhanging the
/// edge. True once in place.
pub(crate) fn to_edge(s: &Sense, from: BlockPos, (dx, dz): (i32, i32), c: &mut Controls) -> bool {
    let along = (s.pos[0] - from[0] as f32 - 0.5) * dx as f32 + (s.pos[2] - from[2] as f32 - 0.5) * dz as f32;
    c.stop();
    c.sneak = along >= SNEAK_FROM;
    c.yaw = (-(dx as f32)).atan2(dz as f32).to_degrees();
    if along >= EDGE_OVERHANG {
        return true;
    }
    c.forward = 1.0;
    false
}

/// Bridging diagonally from `from` towards `(dx, dz)`: to the block's corner, over both its edges, so the side faces
/// of the block underneath and of the one placed beside it are both in view. True once in place.
pub(crate) fn to_corner(s: &Sense, from: BlockPos, (dx, dz): (i32, i32), c: &mut Controls) -> bool {
    let (dx, dz) = (dx as f32, dz as f32);
    let (x, z) = ((s.pos[0] - from[0] as f32 - 0.5) * dx, (s.pos[2] - from[2] as f32 - 0.5) * dz);
    c.stop();
    c.sneak = x.max(z) >= SNEAK_FROM;
    if x.min(z) >= CORNER_OVERHANG {
        return true;
    }
    c.yaw = (-(EDGE_OVERHANG - x) * dx).atan2((EDGE_OVERHANG - z) * dz).to_degrees();
    c.forward = 1.0;
    false
}

/// Puts the bot where it can place `face` of a block towards `target` for a move from the cell `from` to `to`.
pub(crate) fn to_bridge(s: &Sense, target: BlockPos, face: Face, (from, to): (BlockPos, BlockPos), c: &mut Controls) -> bool {
    let (dx, dz) = ((to[0] - from[0]).signum(), (to[2] - from[2]).signum());
    if dx != 0 && dz != 0 {
        return to_corner(s, from, (dx, dz), c);
    }
    let [dx, _, dz] = face.offset();
    to_edge(s, [target[0] - dx, target[1] + 1, target[2] - dz], (dx, dz), c)
}

/// Pillaring into `cell`: jumps in place. True once the feet are above the cell.
pub(crate) fn rise(s: &Sense, cell: BlockPos, c: &mut Controls) -> bool {
    c.stop();
    c.sneak = false;
    if s.pos[1] >= (cell[1] + 1) as f32 + PILLAR_CLEARANCE {
        return true;
    }
    c.jump = s.on_ground;
    false
}
