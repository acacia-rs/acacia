//! Which leaps a node offers: landing cells around it (up to 7 blocks along an axis, any cell off it the open-air
//! jump arc spans), each over at least one gap cell, through a corridor that is clear at jump height, onto a dry
//! floor one up to three down or into water deeper below.

use std::sync::LazyLock;

use acacia_physics::BlockPos;

use super::arc::JumpArc;
use super::cache::{Counts, Store, feet_key};
use super::cell::Rect;
use super::moves::offset;
use super::node::Momentum;
use super::rollout::PlanSim;
use super::shape::{CORNER, STRAIGHT, Shape, WIDE, neo};
use super::solve::{Miss, Solved, Solver};
use super::terrain::{Blocks, Spot, SpotKind, Terrain};
use crate::movement::{Sim, SimWorld};

/// Farthest cardinal leap (blocks to the landing cell): the widest gap with a run-up long enough to hop along
/// ([`LeapCtl::hops`](super::leap::LeapCtl::hops): a hop is about four blocks).
const MAX_CARDINAL: i32 = 11;
/// Farthest landing off the axes, along its longer side.
const MAX_OFF_AXIS: i32 = 7;
/// Widest gap (blocks between the two cells) of an off-axis landing offered: what a jump onto the lowest dry floor
/// spans. Which of them a node's jump reaches is the arc's to say ([`JumpArc::spans`]).
const MAX_DIAGONAL_GAP: f32 = 6.0;
/// Offsets (longer side first) the corner fan is tried for: it costs about 17 leaps' rollouts, and offered for every
/// offset it starved a neo's search of its budget (`tests::neos`).
const CORNERS: [(i32, i32); 5] = [(2, 1), (2, 2), (3, 1), (3, 2), (4, 1)];
/// Dry landings from one up to three down.
const DRY_DY: [i32; 5] = [1, 0, -1, -2, -3];
/// Farthest neo (cells to the landing): round a wall three thick with a two-cell run-up. Flat, only walls one and
/// two thick are in reach; three needs a lower landing (`tests::neos::neo_reach_by_rollout`).
const MAX_NEO: i32 = 6;
/// Height a leap's corridor is checked at besides the feet: under the 0.2 a ceiling two up leaves.
const HEAD_HITTER_RISE: f32 = 0.15;
/// Deepest drop scanned for a water landing.
const MAX_WATER_DROP: i32 = 16;
/// Horizontal speed (blocks per tick) from which a node counts as running (`node::speed_bin` 1 and up).
pub(super) const RUNNING: f32 = 0.12;

/// A landing column relative to the node and the cells the straight line to it crosses.
struct Offset {
    to: (i32, i32),
    /// `to` divided by its components' greatest common divisor: offsets on one line share it.
    unit: (i32, i32),
    crossed: Vec<(i32, i32)>,
    diagonal: bool,
}

fn gcd(a: i32, b: i32) -> i32 {
    if b == 0 { a.abs() } else { gcd(b, a % b) }
}

/// Every offset, nearest first, so a blocked cell is found before the targets it shadows.
static OFFSETS: LazyLock<Vec<Offset>> = LazyLock::new(|| {
    let diagonals = (2..=MAX_OFF_AXIS).flat_map(|a| (1..=a).map(move |b| (a, b))).filter(|&(a, b)| ((a - 1) as f32).hypot((b - 1) as f32) <= MAX_DIAGONAL_GAP);
    let mut tos: Vec<(i32, i32)> = (2..=MAX_CARDINAL).map(|k| (k, 0)).chain(diagonals).collect();
    tos = tos.iter().flat_map(|&(a, b)| [(a, b), (b, a)]).flat_map(|(a, b)| [(a, b), (-a, b), (a, -b), (-a, -b)]).collect();
    tos.sort_by_key(|&(a, b)| (a * a + b * b, a, b));
    tos.dedup();
    tos.into_iter()
        .map(|to| {
            let g = gcd(to.0, to.1);
            Offset { to, unit: (to.0 / g, to.1 / g), crossed: crossed(to), diagonal: to.0 != 0 && to.1 != 0 }
        })
        .collect()
});

/// Cells (besides both ends) the segment between the two cell centres passes through.
fn crossed((a, b): (i32, i32)) -> Vec<(i32, i32)> {
    let steps = 16 * (a.abs() + b.abs());
    let mut out: Vec<(i32, i32)> = Vec::new();
    for i in 1..steps {
        let f = i as f32 / steps as f32;
        let c = ((0.5 + a as f32 * f).floor() as i32, (0.5 + b as f32 * f).floor() as i32);
        if c != (0, 0) && c != (a, b) && !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

/// Where a leap into column `c` can land: dry floors near the start's height, else the first water below.
fn landings<B: Blocks>(t: &Terrain<B>, c: BlockPos) -> Vec<(BlockPos, Spot)> {
    let dry = DRY_DY.iter().map(|&dy| offset(c, 0, dy, 0)).filter_map(|q| Some((q, t.spot(q).filter(|s| s.kind == SpotKind::Stand && !s.wet)?)));
    let mut out: Vec<_> = dry.collect();
    // A ladder or vine over open air: caught in the air. One with a floor under it is walked to and climbed.
    let caught = |q: BlockPos| t.spot(q).filter(|s| s.kind == SpotKind::Climb && !s.wet && t.spot(offset(q, 0, -1, 0)).is_none_or(|b| b.kind == SpotKind::Climb));
    out.extend(DRY_DY.iter().map(|&dy| offset(c, 0, dy, 0)).filter_map(|q| Some((q, caught(q)?))));
    for dy in 1..=MAX_WATER_DROP {
        let q = offset(c, 0, -dy, 0);
        if let Some(s) = t.spot(q) {
            if s.wet && dy > 1 {
                out.push((q, s));
            }
            break;
        }
        if !t.passable(q) {
            break;
        }
    }
    out
}

/// A line of leaps from a node: unit step and landing dy.
pub(crate) type Line = ((i32, i32), i32);

/// A leap target from a node, not yet solved: the landing cell, its spot and the offset it lies at.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LeapCand {
    pub q: BlockPos,
    pub to: Spot,
    off: u16,
    /// A neo's open side (a cell step across the lane); (0, 0) for a straight leap.
    side: (i8, i8),
    /// A neo's first and last wall cells along the lane.
    wall: (u8, u8),
    /// A neo's landing cells to the open side of the lane: 1 lands beside it, round a corner.
    across: i8,
    /// A diagonal whose straight line clips a corner: solved over the [`CORNER`] fan only.
    corner: bool,
}

impl LeapCand {
    /// The line (unit step, landing dy) it lies on: a nearer leap on it that fell short means this one does too.
    pub fn line(&self, p: BlockPos) -> Line {
        let (dx, dz) = OFFSETS[usize::from(self.off)].unit;
        // Neos get lines of their own: a straight leap falling short says nothing about one around a wall.
        let (sx, sz) = (i32::from(self.side.0), i32::from(self.side.1));
        let a = 1 + i32::from(self.across);
        let corner = 64 * i32::from(self.corner);
        ((dx + 16 * a * sx + corner, dz + 16 * a * sz), self.q[1] - p[1])
    }

    /// Unit steps along its line: a leap that fell short makes only farther ones on the line fall short.
    pub fn steps(&self) -> i32 {
        let off = &OFFSETS[usize::from(self.off)];
        if off.unit.0 != 0 { off.to.0 / off.unit.0 } else { off.to.1 / off.unit.1 }
    }
}

/// The leap targets from `p` (standing at `from`, starting as `start`) that pass the geometric prefilters.
pub(crate) fn candidates<B: Blocks, S: Sim>(t: &Terrain<B>, p: BlockPos, from: Spot, start: &S, arc: &JumpArc) -> Vec<LeapCand> {
    let mut found = Vec::new();
    // Per crossed cell: no floor at the start's level; per cell and lane shape: body clear at takeoff and jump height.
    const W: i32 = 2 * MAX_CARDINAL + 1;
    let at = |(dx, dz): (i32, i32)| ((dx + MAX_CARDINAL) * W + dz + MAX_CARDINAL) as usize;
    let (mut gaps, mut clears) = ([None; (W * W) as usize], [[None; 2]; (W * W) as usize]);
    let mut gap = |c: (i32, i32)| {
        let q = offset(p, c.0, 0, c.1);
        *gaps[at(c)].get_or_insert_with(|| t.spot(q).is_none() && t.spot(offset(q, 0, 1, 0)).is_none())
    };
    let mut clear = |(dx, dz): (i32, i32), diagonal: bool| {
        let q = offset(p, dx, 0, dz);
        // Cardinal lanes are crossed at the body's width, diagonal ones anywhere in the cell.
        let rect = if diagonal { Rect::lane(1, 1) } else { Rect::lane(dx.signum(), dz.signum()) };
        // Risen a little, not a full jump: a head-hitter under a ceiling two up still clears a gap (`tests::headhitters`).
        *clears[at((dx, dz))][usize::from(diagonal)].get_or_insert_with(|| t.body_clear(q, rect, from.feet) && t.body_clear(q, rect, from.feet + HEAD_HITTER_RISE))
    };
    // The arc is flown off default ground: a slicker floor (ice) carries more speed than it assumes.
    let bounded = t.friction([p[0], p[1] - 1, p[2]]) <= S::envelope().friction;
    let [vx, _, vz] = start.body().vel;
    let running = vx.hypot(vz) >= RUNNING;
    for (i, off) in OFFSETS.iter().enumerate() {
        // A runner leaps ahead or aside; a leap back starts from a stop, which the node standing here offers.
        if running && vx * off.to.0 as f32 + vz * off.to.1 as f32 <= 0.0 {
            continue;
        }
        // The jump may leave from the last floor cell of a run-up along the line; a way round a wall is no shorter.
        let edge = off.crossed.iter().take_while(|&&c| !gap(c)).last().copied().unwrap_or((0, 0));
        let fits = |to: &Spot| !bounded || arc.spans((off.to.0 - edge.0, off.to.1 - edge.1), to.feet - from.feet);
        let k = off.to.0.abs().max(off.to.1.abs());
        // Crossed cells of a cardinal lane are its steps 1..k in order.
        let blocked: Vec<i32> = if off.diagonal { Vec::new() } else { (1..k).filter(|&i| !clear(off.crossed[i as usize - 1], false)).collect() };
        if let (Some(&w0), Some(&w1)) = (blocked.first(), blocked.last()) {
            if k <= MAX_NEO {
                for side in [(-off.unit.1, off.unit.0), (off.unit.1, -off.unit.0)] {
                    let beside = |i: i32| (i * off.unit.0 + side.0, i * off.unit.1 + side.1);
                    // Round the wall's end over open air: with a floor beside it all the way, walking round does.
                    if (w0..=w1).all(|i| clear(beside(i), true)) && (w0..=w1).any(|i| gap(beside(i))) {
                        let (s, wall) = ((side.0 as i8, side.1 as i8), (w0 as u8, w1 as u8));
                        for across in 0..=1 {
                            let column = offset(p, off.to.0 + across * side.0, 0, off.to.1 + across * side.1);
                            let dry = landings(t, column).into_iter().filter(|(q, to)| to.kind == SpotKind::Stand && !to.wet && (-2..=1).contains(&(q[1] - p[1])) && fits(to));
                            found.extend(dry.map(|(q, to)| LeapCand { q, to, off: i as u16, side: s, wall, across: across as i8, corner: false }));
                        }
                    }
                }
            }
            continue;
        }
        // Gaps first: open ground has none, and they are the cheaper probe.
        if !off.crossed.iter().any(|&c| gap(c)) {
            continue;
        }
        let open = off.crossed.iter().filter(|&&c| clear(c, off.diagonal)).count();
        if open < off.crossed.len() {
            // A diagonal clipping a corner, not walled all along: the corner fan may curve round it.
            let (a, b) = (off.to.0.abs(), off.to.1.abs());
            if open > 0 && CORNERS.contains(&(a.max(b), a.min(b))) {
                let dry = landings(t, offset(p, off.to.0, 0, off.to.1)).into_iter().filter(|(q, to)| to.kind == SpotKind::Stand && !to.wet && (-2..=1).contains(&(q[1] - p[1])) && fits(to));
                found.extend(dry.map(|(q, to)| LeapCand { q, to, off: i as u16, side: (0, 0), wall: (0, 0), across: 0, corner: true }));
            }
            continue;
        }
        for (q, to) in landings(t, offset(p, off.to.0, 0, off.to.1)) {
            if fits(&to) {
                found.push(LeapCand { q, to, off: i as u16, side: (0, 0), wall: (0, 0), across: 0, corner: false });
            }
        }
    }
    found
}

/// The leap to `c` from `p`, solved from `start` (or the cache); `real_yaw`: from the momentum's facing, not turned to
/// the leap.
pub(crate) fn solve<B: Blocks, S: PlanSim<B>>(t: &Terrain<B>, p: BlockPos, (mom, real_yaw): (&Momentum, bool), start: &S, c: LeapCand, solver: &mut Solver<Terrain<B>>, (cache, n): (&Store, &mut Counts)) -> Result<Solved, Miss> {
    let (off, q, to) = (&OFFSETS[usize::from(c.off)], c.q, c.to);
    let key = (*mom, ((off.to.0, off.to.1, q[1] - p[1]), feet_key(to.feet, p), to.wet, real_yaw, c.side, c.across + 2 * i8::from(c.corner)));
    cache.leaps.get_or(t, p, key, n, || {
        let start = if real_yaw { start.clone() } else { facing(start, off.to.0 as f32, off.to.1 as f32) };
        if c.side != (0, 0) {
            let (side, wall) = ((i32::from(c.side.0), i32::from(c.side.1)), (i32::from(c.wall.0), i32::from(c.wall.1)));
            return solver.solve(&start, q, to.feet, false, neo(off.unit, side, (c.steps(), c.across), wall));
        }
        // A dry landing with no floor beyond it along the leap: where on it the leap comes down sets the next one.
        let beyond = t.spot(offset(q, off.unit.0, 0, off.unit.1));
        let far = !to.wet && to.kind == SpotKind::Stand && beyond.is_none_or(|b| b.kind != SpotKind::Stand || b.feet != to.feet);
        let straight = Shape { drop: to.wet || q[1] < p[1], climb: to.kind == SpotKind::Climb, far, ..STRAIGHT };
        let wide = Shape { drop: straight.drop, climb: straight.climb, far, ..WIDE };
        if c.corner {
            return solver.solve(&start, q, to.feet, to.wet, Shape { yaws: CORNER.yaws, ..wide });
        }
        let solved = solver.solve(&start, q, to.feet, to.wet, straight);
        // Turning off the line adds no reach: a leap that fell short straight falls short wide too.
        if off.diagonal && matches!(solved, Err(Miss::Other)) { solver.solve(&start, q, to.feet, to.wet, wide) } else { solved }
    })
}

/// `start` turned towards `(dx, dz)` if it stands still: a standing player faces where it goes next (a `Human`
/// aim eases from the facing, so it shapes the leap).
fn facing<S: Sim>(start: &S, dx: f32, dz: f32) -> S {
    let mut r = start.clone();
    let b = r.body();
    if b.vel[0] == 0.0 && b.vel[2] == 0.0 {
        r.set_motion(b.pos, b.vel, (-dx).atan2(dz).to_degrees());
    }
    r
}
