//! Which leaps a solve tries ([`Shape`]): straight, wide for diagonals, a finer fan round a corner, or a neo round
//! a wall's end.

use super::leap::Neo;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Shape {
    /// Takeoff yaws (degrees off the target line).
    pub yaws: &'static [f32],
    pub air_aim: bool,
    /// A neo round a wall ([`Neo`]: lane, side, reach, wall; its steering is searched over [`NEO_VIAS`]).
    pub neo: Option<Neo>,
    /// Also try running off the edge without a jump.
    pub drop: bool,
    /// Catch a ladder or vine in the target cell ([`LeapCtl::climb`](super::leap::LeapCtl::climb)).
    pub climb: bool,
    /// Also find the leap landing farthest along ([`Solved::far`](super::solve::Solved::far)): onto a narrow
    /// landing, a next leap off its front edge clears more.
    pub far: bool,
}

pub(crate) const STRAIGHT: Shape = Shape { yaws: &[0.0], air_aim: false, neo: None, drop: false, climb: false, far: false };
/// Off-line takeoff yaws and steering in the air, for leaps that miss straight (diagonals).
pub(crate) const WIDE: Shape = Shape { yaws: &[0.0, 11.25, -11.25, 22.5, -22.5], air_aim: true, neo: None, drop: false, climb: false, far: false };
/// A diagonal clipping a corner: the local key search, over takeoff yaws in 1/64 turns (their landing windows are
/// a degree or two wide, `tests::keyed`) with the takeoff timing and coast searched as for any leap.
pub(crate) const CORNER: Shape = Shape {
    yaws: &[0.0, 5.625, -5.625, 11.25, -11.25, 16.875, -16.875, 22.5, -22.5, 28.125, -28.125, 33.75, -33.75, 39.375, -39.375, 45.0, -45.0],
    ..WIDE
};
/// A neo's steering tried, (ahead, lean, out, past) of [`Neo`]: the ones that landed 1- and 2-block neos from rest
/// in the sweep of `tests::neos::neo_reach_by_rollout`.
pub(super) const NEO_VIAS: [(f32, f32, f32, f32); 6] =
    [(0.3, 0.7, 0.0, -0.3), (0.3, 0.8, 0.03, -0.3), (0.6, 0.8, 0.03, -0.3), (1.0, 0.7, 0.0, -0.3), (1.0, 0.8, 0.0, -0.3), (1.0, 0.8, 0.03, 0.0)];
/// Takeoffs a neo tries before its wall edge.
pub(super) const NEO_EARLY: u16 = 2;

/// The shape of a neo `reach` cells along `lane` and `across` to its `side`, round the wall at cells `wall`
/// (first, last) passed on that side.
pub(crate) fn neo(lane: (i32, i32), side: (i32, i32), (reach, across): (i32, i8), wall: (i32, i32)) -> Shape {
    let (lane, side, wall) = ((lane.0 as i8, lane.1 as i8), (side.0 as i8, side.1 as i8), (wall.0 as u8, wall.1 as u8));
    let neo = Neo { lane, side, reach: reach as u8, across, wall, ahead: 0.0, lean: 0.0, out: 0.0, past: 0.0 };
    Shape { neo: Some(neo), ..STRAIGHT }
}
