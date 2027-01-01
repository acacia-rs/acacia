//! Where a bent leap ([`Bend`]) is offered: from a node with a run-up of floor to an edge, to the landings beside the
//! lane that a pillar walls off from that edge but a jump at hop speed reaches round it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use acacia_physics::BlockPos;

use super::arc::JumpArc;
use super::bend::{Bend, MAX_WALLS, Push};
use super::detour::Detour;
use super::leap_moves::{MAX_TURN, TURN_COST, landings, walled};
use super::moves::offset;
use super::node::{DIRS, Entry};
use super::terrain::{Blocks, EPS, Spot, SpotKind, Terrain};

/// Run-ups (cells before the edge's) offered from: a hop and the steps before it.
const RUN_UPS: std::ops::RangeInclusive<i32> = 3..=6;
/// Farthest landing from the edge's cell, along the lane and across it.
const REACH: i32 = 5;
/// Landings offered per edge, and those looked at for them, nearest by way first.
const OFFERED: usize = 2;
const LOOKED_AT: usize = 8;
/// A way turning less than this (degrees) passes the walls straight.
const STRAIGHT: f32 = 5.0;

/// A bent leap's lane and the cells to its edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Lane {
    pub dir: (i8, i8),
    pub cells: u8,
}

type Landings = Rc<[(BlockPos, Spot)]>;

/// The landings per edge cell and lane direction, found once a search.
#[derive(Default)]
pub(crate) struct Edges(RefCell<HashMap<(BlockPos, (i32, i32)), Landings>>);

/// The bent leaps from `p`: landing, its spot and the lane.
pub(super) fn offers<B: Blocks>(t: &Terrain<B>, p: BlockPos, from: Spot, entry: Entry, (arc, push): (&JumpArc, Push), edges: &Edges) -> Vec<(BlockPos, Spot, Lane)> {
    let mut out = Vec::new();
    for (i, &d) in DIRS.iter().enumerate().take(4) {
        if matches!(entry, Entry::Run(r, ..) if usize::from(r) != i) {
            continue;
        }
        let at = |k: i32| offset(p, d.0 * k, 0, d.1 * k);
        let cells = (1..=*RUN_UPS.end() + 1).take_while(|&k| level(t, at(k), from.feet)).count() as i32;
        let over = at(cells + 1);
        if !RUN_UPS.contains(&cells) || t.spot(over).is_some() || t.spot(offset(over, 0, 1, 0)).is_some() {
            continue;
        }
        let edge = at(cells);
        let found = edges.0.borrow().get(&(edge, d)).cloned();
        let found = found.unwrap_or_else(|| {
            let l: Rc<[(BlockPos, Spot)]> = around(t, edge, from.feet, d, (arc, push)).into();
            edges.0.borrow_mut().insert((edge, d), l.clone());
            l
        });
        out.extend(found.iter().map(|&(q, to)| (q, to, Lane { dir: (d.0 as i8, d.1 as i8), cells: cells as u8 })));
    }
    out
}

fn level<B: Blocks>(t: &Terrain<B>, q: BlockPos, feet: f32) -> bool {
    t.spot(q).is_some_and(|s| s.kind == SpotKind::Stand && !s.wet && (s.feet - feet).abs() < EPS)
}

/// The landings a jump off `edge` along `d` reaches round a wall, and only so.
fn around<B: Blocks>(t: &Terrain<B>, edge: BlockPos, feet: f32, d: (i32, i32), (arc, push): (&JumpArc, Push)) -> Vec<(BlockPos, Spot)> {
    let cell = |a: i32, s: i32| (a * d.0 - s * d.1, a * d.1 + s * d.0);
    let wall = |c| walled(t, edge, c, feet, arc.apex());
    let cells = || (1..=REACH).flat_map(|a| (-REACH..=REACH).map(move |s| (a, s)));
    if !cells().any(|(a, s)| a < REACH && s.abs() < REACH && wall(cell(a, s))) {
        return Vec::new();
    }
    let ways = Detour::new(wall);
    let mut near: Vec<(f32, BlockPos, Spot)> = Vec::new();
    for (a, s) in cells().filter(|c| c.1 != 0) {
        let c = cell(a, s);
        let Some(way) = ways.to(c).filter(|w| (STRAIGHT..=MAX_TURN).contains(&w.turn)) else { continue };
        let dry = landings(t, offset(edge, c.0, 0, c.1)).into_iter().filter(|(q, to)| to.kind == SpotKind::Stand && !to.wet && (-2..=1).contains(&(q[1] - edge[1])));
        near.extend(dry.filter(|(_, to)| arc.covers(way.len + TURN_COST * way.turn / 90.0, to.feet - feet)).map(|(q, to)| (way.len, q, to)));
    }
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let lane = Lane { dir: (d.0 as i8, d.1 as i8), cells: 0 };
    let lands = |q: BlockPos, to: &Spot| bend(t, edge, feet, (q, to.feet), lane, arc).is_some_and(|b| b.reaches(arc.speed, push));
    near.into_iter().take(LOOKED_AT).filter(|(_, q, to)| lands(*q, to)).take(OFFERED).map(|(_, q, to)| (q, to)).collect()
}

/// The bend of the leap from `p` along `lane` to the floor `down` of `q`, its arcs still to be found; `None` among too
/// many walls.
pub(super) fn bend<B: Blocks>(t: &Terrain<B>, p: BlockPos, feet: f32, (q, down): (BlockPos, f32), lane: Lane, arc: &JumpArc) -> Option<Bend> {
    let (d, n) = ((i32::from(lane.dir.0), i32::from(lane.dir.1)), i32::from(lane.cells));
    let edge = offset(p, d.0 * n, 0, d.1 * n);
    let e = (edge[0] - q[0], edge[2] - q[2]);
    let (mut walls, mut n) = ([None; MAX_WALLS], 0);
    for x in e.0.min(0) - 1..=e.0.max(0) + 1 {
        for z in e.1.min(0) - 1..=e.1.max(0) + 1 {
            if walled(t, [q[0], p[1], q[2]], (x, z), feet, arc.apex()) {
                *walls.get_mut(n)? = Some((x as i8, z as i8));
                n += 1;
            }
        }
    }
    let ticks = (arc.landing(0.0)?.0 as u8, arc.landing(down - feet)?.0 as u8);
    let wide = [-1, 1].map(|s| level(t, offset(edge, -s * d.1, 0, s * d.0), feet));
    Some(Bend::new(lane.dir, walls, ticks).ending(e, (wide[0], wide[1])))
}
