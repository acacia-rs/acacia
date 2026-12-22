//! Successor moves of a node (azalea `moves/basic.rs` + `parkour.rs`, plus climbing and swimming);
//! moves that dig, build or open doors are in [`super::alter`].

use std::f32::consts::SQRT_2;

use acacia_physics::BlockPos;

use super::alter;
use super::boat::BoatLegs;
use super::cell::{CLIMB as CLIMBABLE, Rect};
use super::mac::Macro;
use super::costs::{self, DANGER_NEAR, ENTER_WATER, JUMP_PENALTY, LONG_JUMP_PENALTY};
use super::kit::Kit;
use super::macros::{self, Macros};
use super::node::{DIRS, Entry, Momentum};
use super::rollout::PlanSim;
use super::terrain::{Blocks, EPS, Spot, SpotKind, Terrain};
use super::work::Work;
use super::water_drop;
use crate::movement::{Envelope, Sim};

/// How a path node is reached from the previous one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveKind {
    Walk,
    /// Needs a jump (rise above the step height).
    Ascend,
    /// Walk off an edge and fall.
    Descend,
    /// Sprint-jump over a gap (a leap when macro moves are on).
    Parkour,
    /// Sprint a few cells to arrive running (macro).
    Run,
    /// Sprint-jump along flat ground from a run (macro).
    Hop,
    ClimbUp,
    ClimbDown,
    Swim,
    /// Jump straight up and place a block underneath.
    Pillar,
    /// Break the block underneath and drop onto the one below it.
    Down,
    /// Cross still water by boat, bank to bank (its work is [`Step::Boat`](super::work::Step::Boat)).
    Boat,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Edge {
    pub pos: BlockPos,
    pub spot: Spot,
    pub kind: MoveKind,
    pub cost: f32,
    pub work: Work,
    pub entry: Entry,
    /// The motion the move arrives with (macro moves; `Rest` edges get the standing one).
    pub mom: Momentum,
    pub mac: Option<Macro>,
}

/// What the search may do besides walking, per expanded node.
pub(crate) struct Ctx<'k, S> {
    pub parkour: bool,
    pub dig: bool,
    pub bridge: bool,
    pub doors: bool,
    pub kit: &'k Kit,
    /// Scaffold blocks not yet used by the path to this node.
    pub blocks_left: u32,
    /// Macro moves, found by rollout; `None` plans classic moves only.
    pub macros: Option<Macros<'k, S>>,
    /// [`SearchOpts::keep`](super::SearchOpts::keep).
    pub keep: Option<&'k std::collections::HashSet<acacia_physics::BlockPos>>,
    /// [`SearchOpts::no_body`](super::SearchOpts::no_body).
    pub no_body: Option<&'k std::collections::HashSet<acacia_physics::BlockPos>>,
    /// Boat legs; `None` plans none.
    pub boats: Option<&'k BoatLegs>,
}

impl<S> Ctx<'_, S> {
    /// Path work may place into or break the cell.
    pub fn may_alter(&self, p: acacia_physics::BlockPos) -> bool {
        self.keep.is_none_or(|k| !k.contains(&p))
    }
}

/// Falls up to 3 blocks do no damage.
const MAX_SAFE_FALL: f32 = 3.0;
/// Deepest fall scanned for a water landing.
const MAX_SCAN: i32 = 24;

pub(crate) fn offset(p: BlockPos, dx: i32, dy: i32, dz: i32) -> BlockPos {
    [p[0] + dx, p[1] + dy, p[2] + dz]
}

pub(crate) fn successors<B: Blocks, S: PlanSim<B>>(t: &Terrain<B>, p: BlockPos, from: Spot, at: (Entry, &Momentum), ctx: &Ctx<S>, out: &mut Vec<Edge>) {
    if at.0 == Entry::Afloat {
        return;
    }
    let first = out.len();
    expand(t, p, from, at, ctx, out);
    if let Some(k) = ctx.no_body {
        let body_or_floor = |e: &Edge| [-1, 0, 1].iter().any(|&dy| k.contains(&offset(e.pos, 0, dy, 0)));
        let kept: Vec<Edge> = out.drain(first..).filter(|e| !body_or_floor(e) && !over_kept_out(t, p, e.pos, k)).collect();
        out.extend(kept);
    }
}

/// A kept-out cell under the edge's line that a miss would fall into: open from the feet down to it, at most 3 deep
/// (two-bot sim `swarm_wedge`: without it a bot ended in an open ladder cell, wedged for 5000 ticks).
fn over_kept_out<B: Blocks>(t: &Terrain<B>, from: BlockPos, to: BlockPos, k: &std::collections::HashSet<BlockPos>) -> bool {
    let (dx, dz) = ((to[0] - from[0]) as f32, (to[2] - from[2]) as f32);
    let n = (dx.abs().max(dz.abs()) * 4.0).ceil().max(1.0) as i32;
    let top = from[1].max(to[1]);
    (0..=n).any(|i| {
        let f = i as f32 / n as f32;
        let (x, z) = ((from[0] as f32 + 0.5 + dx * f).floor() as i32, (from[2] as f32 + 0.5 + dz * f).floor() as i32);
        let column = |d: i32| [x, top - d, z];
        [x, z] != [from[0], from[2]] && (0..=3).find(|d| k.contains(&column(*d))).is_some_and(|d| (0..=d).all(|e| t.passable(column(e))))
    })
}

fn expand<B: Blocks, S: PlanSim<B>>(t: &Terrain<B>, p: BlockPos, from: Spot, at: (Entry, &Momentum), ctx: &Ctx<S>, out: &mut Vec<Edge>) {
    let e = S::envelope();
    if let Some(m) = &ctx.macros {
        macros::successors(t, p, from, at, m, out);
    }
    if let Some(b) = ctx.boats {
        b.edges(t, p, from, at.0, out);
    }
    // Plain moves assume a body that can stop in the block; one landed on its overhang slides off unless a simulated
    // move takes it on (live chained corner: a sideways walk after a far landing fell).
    if at.1.overhangs() {
        return;
    }
    for (dx, dz) in DIRS {
        let start = out.len();
        let side = offset(p, dx, 0, dz);
        let level = t.spot(side);
        if let Some(to) = level {
            horizontal(t, e, p, from, side, to, (dx, dz), out);
            carry_run(&mut out[start..], at, (dx, dz));
        }
        let up = offset(side, 0, 1, 0);
        if let Some(to) = t.spot(up) {
            horizontal(t, e, p, from, up, to, (dx, dz), out);
        } else if level.is_none() && (dx == 0 || dz == 0) {
            descend(t, p, from, side, (dx, dz), ctx, out);
            if ctx.parkour && ctx.macros.is_none() && from.kind == SpotKind::Stand && !from.wet {
                gap_jump(t, e, p, from, (dx, dz), out);
            }
        }
        if dx == 0 || dz == 0 {
            alter::forward(t, p, from, (dx, dz), ctx, start, out);
        } else if level.is_none() {
            alter::corner(t, p, from, (dx, dz), ctx, out);
        }
    }
    vertical(t, e, p, from, out);
    alter::vertical(t, p, from, ctx, out);
}

/// Walking on along the direction of a run keeps the run's momentum (one block on): a running player
/// cannot stop dead, and leaps from the next cell start from that speed.
fn carry_run(edges: &mut [Edge], (entry, mom): (Entry, &Momentum), dir: (i32, i32)) {
    let Entry::Run(d, ..) = entry else { return };
    if DIRS[usize::from(d)] != dir {
        return;
    }
    for e in edges.iter_mut().filter(|e| e.kind == MoveKind::Walk && e.work.is_empty()) {
        (e.entry, e.mom) = (entry, *mom);
    }
}

#[allow(clippy::too_many_arguments)]
fn horizontal<B: Blocks>(t: &Terrain<B>, e: &Envelope, p: BlockPos, from: Spot, to_pos: BlockPos, to: Spot, (dx, dz): (i32, i32), out: &mut Vec<Edge>) {
    let diag = dx != 0 && dz != 0;
    let rise = to.feet - from.feet;
    let jump = rise > e.step_height + EPS;
    if rise > e.jump_clear || (jump && diag) {
        return;
    }
    let hi = from.feet.max(to.feet);
    if jump && !t.body_clear_from(p, from, Rect::FOOT, to.feet) {
        return;
    }
    if !t.body_clear_from(p, from, Rect::toward(dx, dz), hi) || !t.body_clear(to_pos, Rect::toward(-dx, -dz), hi) {
        return;
    }
    if diag
        && !(t.body_clear(offset(p, dx, 0, 0), Rect::corner(-dx, dz), hi)
            && t.body_clear(offset(p, 0, 0, dz), Rect::corner(dx, -dz), hi))
    {
        return;
    }
    let wet = from.wet || to.wet;
    let mut cost = if diag { SQRT_2 } else { 1.0 } * if wet { costs::swim(e) } else { costs::sprint(e) };
    if !from.wet && to.wet {
        cost += ENTER_WATER;
    }
    let kind = if jump {
        cost = cost.max(costs::ascend(e));
        MoveKind::Ascend
    } else if wet {
        MoveKind::Swim
    } else {
        MoveKind::Walk
    };
    push(t, out, to_pos, to, kind, cost, Work::default());
}

fn descend<B: Blocks, S: Sim>(t: &Terrain<B>, p: BlockPos, from: Spot, side: BlockPos, (dx, dz): (i32, i32), ctx: &Ctx<S>, out: &mut Vec<Edge>) {
    let e = S::envelope();
    if !t.body_clear_from(p, from, Rect::toward(dx, dz), from.feet) || !t.body_clear(side, Rect::toward(-dx, -dz), from.feet) {
        return;
    }
    for k in 1..=MAX_SCAN {
        let q = offset(side, 0, -k, 0);
        if let Some(to) = t.spot(q) {
            let fall = from.feet - to.feet;
            if fall > MAX_SAFE_FALL + EPS && !to.wet {
                return water_drop::edge(t, (p, from), (q, to), ctx, out);
            }
            let mut cost = costs::walk_off(e) + costs::fall_ticks(e, fall).max(costs::center_after_fall(e));
            if to.wet && !from.wet {
                cost += ENTER_WATER;
            }
            return push(t, out, q, to, MoveKind::Descend, cost, Work::default());
        }
        if !t.passable(q) {
            return;
        }
    }
}

/// Parkour over one or two gap cells onto a floor at about the same height.
fn gap_jump<B: Blocks>(t: &Terrain<B>, e: &Envelope, p: BlockPos, from: Spot, (dx, dz): (i32, i32), out: &mut Vec<Edge>) {
    let lift = from.feet + 1.0;
    if !t.body_clear_from(p, from, Rect::toward(dx, dz), lift) {
        return;
    }
    for gap in 1..=2 {
        let g = offset(p, dx * gap, 0, dz * gap);
        let lane = Rect::lane(dx, dz);
        if gap > 1 && (t.spot(g).is_some() || t.spot(offset(g, 0, 1, 0)).is_some()) {
            return;
        }
        if !t.body_clear(g, lane, from.feet) || !t.body_clear(g, lane, lift) {
            return;
        }
        let land = offset(g, dx, 0, dz);
        if let Some(to) = t.spot(land).filter(|s| s.kind == SpotKind::Stand && !s.wet)
            && (to.feet - from.feet).abs() <= 0.5 + EPS
            && t.body_clear(land, Rect::toward(-dx, -dz), from.feet.max(to.feet))
        {
            let cost = costs::sprint(e) * (gap + 1) as f32 + JUMP_PENALTY + LONG_JUMP_PENALTY * (gap - 1) as f32;
            return push(t, out, land, to, MoveKind::Parkour, cost, Work::default());
        }
    }
}

fn vertical<B: Blocks>(t: &Terrain<B>, e: &Envelope, p: BlockPos, from: Spot, out: &mut Vec<Edge>) {
    let (up, down) = (offset(p, 0, 1, 0), offset(p, 0, -1, 0));
    let (none, climb, swim) = (Work::default(), costs::climb(e), costs::swim(e));
    if t.cell(p).has(CLIMBABLE)
        && let Some(to) = t.spot(up)
    {
        push(t, out, up, to, MoveKind::ClimbUp, climb, none);
    }
    if t.cell(down).has(CLIMBABLE)
        && let Some(to) = t.spot(down)
    {
        push(t, out, down, to, MoveKind::ClimbDown, climb, none);
    }
    if from.wet {
        if let Some(to) = t.spot(up).filter(|s| s.kind == SpotKind::Swim) {
            push(t, out, up, to, MoveKind::Swim, swim, none);
        }
        if let Some(to) = t.spot(down).filter(|s| s.wet) {
            push(t, out, down, to, MoveKind::Swim, swim, none);
        }
    }
}

pub(crate) fn push<B: Blocks>(t: &Terrain<B>, out: &mut Vec<Edge>, pos: BlockPos, spot: Spot, kind: MoveKind, mut cost: f32, work: Work) {
    if t.danger_near(pos) {
        cost += DANGER_NEAR;
    }
    out.push(Edge { pos, spot, kind, cost, work, entry: Entry::Rest, mom: Momentum::rest(spot.feet, pos), mac: None });
}
