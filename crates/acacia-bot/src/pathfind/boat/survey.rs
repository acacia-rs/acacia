//! One water body flooded from a cell: its cells, the bank that looks best for the goal, and the edge where it runs
//! on into unloaded chunks that looks best (the planned leg sails there and lands later, docs/pathfind-plan.md M3).

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};
use std::f32::consts::SQRT_2;

use acacia_physics::{BlockPos, Vec3};

use super::grid::{WaterGrid, water_level};
use crate::movement::Envelope;
use crate::pathfind::goal::Goal;
use crate::pathfind::terrain::{Blocks, Spot, SpotKind, Terrain};

/// Water cells flooded per body at most; a bigger one is planned over the part flooded.
const MAX_CELLS: usize = 16_384;

/// A bank cell to land on.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Bank {
    /// The goal's heuristic there.
    pub score: f32,
    pub pos: BlockPos,
    pub spot: Spot,
    /// The water cell (x, z) the boat lands from.
    pub water: (i32, i32),
}

/// A water cell whose body runs on into unloaded chunks.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Frontier {
    /// The goal's heuristic at the unloaded column two out.
    pub score: f32,
    pub water: (i32, i32),
    /// The direction (dx, dz) the unknown lies in.
    pub out: (i32, i32),
}

pub(crate) struct Survey {
    pub y: i32,
    pub cells: HashSet<(i32, i32)>,
    pub bank: Option<Bank>,
    pub frontier: Option<Frontier>,
}

impl Survey {
    /// Unknown water nearer the goal than any bank known: sail on.
    pub fn sails_on(&self) -> Option<Frontier> {
        self.frontier.filter(|f| self.bank.is_none_or(|b| f.score < b.score))
    }
}

/// Floods the body of water cell `start` (cells a boat can be centred in) and picks its bank and frontier for `goal`.
pub(crate) fn survey<B: Blocks>(t: &Terrain<B>, start: BlockPos, goal: &Goal, env: &'static Envelope) -> Option<Survey> {
    let y = start[1];
    let grid = WaterGrid::new(t, y);
    let centred = |x: i32, z: i32| grid.clear(x as f32 + 0.5, z as f32 + 0.5, 0.0);
    if !centred(start[0], start[2]) {
        return None;
    }
    let mut cells = HashSet::from([(start[0], start[2])]);
    let mut queue = VecDeque::from([(start[0], start[2])]);
    let (mut bank, mut frontier): (Option<Bank>, Option<Frontier>) = (None, None);
    while let Some((x, z)) = queue.pop_front() {
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let n = (x + dx, z + dz);
            if !cells.contains(&n) && cells.len() < MAX_CELLS && centred(n.0, n.1) {
                cells.insert(n);
                queue.push_back(n);
            }
            // A centred boat clears a block either side: its bank, or the unknown, is two out.
            let (bx, bz) = (x + 2 * dx, z + 2 * dz);
            if !grid.loaded(bx, bz) {
                let score = goal.heuristic([bx, y + 1, bz], env);
                if frontier.is_none_or(|f| score < f.score) {
                    frontier = Some(Frontier { score, water: (x, z), out: (dx, dz) });
                }
                continue;
            }
            if grid.floats(bx, bz) {
                continue;
            }
            let pos = [bx, y + 1, bz];
            let Some(spot) = t.spot(pos).filter(|s| s.kind == SpotKind::Stand && !s.wet && s.feet == pos[1] as f32) else { continue };
            let score = goal.heuristic(pos, env);
            if bank.is_none_or(|b| score < b.score) {
                bank = Some(Bank { score, pos, spot, water: (x, z) });
            }
        }
    }
    Some(Survey { y, cells, bank, frontier })
}

/// [`survey`] of the body a boat at `boat` floats on, from the nearest cell its box could be centred in.
pub(crate) fn survey_around<B: Blocks>(t: &Terrain<B>, boat: Vec3, goal: &Goal, env: &'static Envelope) -> Option<Survey> {
    let (x, z, y) = (boat[0].floor() as i32, boat[2].floor() as i32, water_level(boat[1]));
    let mut near: Vec<(i32, i32)> = (-1..=1).flat_map(|dx| (-1..=1).map(move |dz| (x + dx, z + dz))).collect();
    let off = |c: &(i32, i32)| (c.0 as f32 + 0.5 - boat[0]).hypot(c.1 as f32 + 0.5 - boat[2]);
    near.sort_by(|a, b| off(a).total_cmp(&off(b)));
    near.into_iter().find_map(|(cx, cz)| survey(t, [cx, y, cz], goal, env))
}

/// Dijkstra over `cells` from `from`, eight ways (a diagonal only past two water cells).
pub(crate) fn distances(cells: &HashSet<(i32, i32)>, from: (i32, i32)) -> HashMap<(i32, i32), f32> {
    let mut dist = HashMap::from([(from, 0.0)]);
    let mut heap = BinaryHeap::from([Near(0.0, from)]);
    while let Some(Near(d, (x, z))) = heap.pop() {
        if dist.get(&(x, z)).is_some_and(|&b| d > b) {
            continue;
        }
        for dx in -1..=1 {
            for dz in -1..=1 {
                let n = (x + dx, z + dz);
                let diagonal = dx != 0 && dz != 0;
                if (dx, dz) == (0, 0) || !cells.contains(&n) || (diagonal && !(cells.contains(&(x + dx, z)) && cells.contains(&(x, z + dz)))) {
                    continue;
                }
                let nd = d + if diagonal { SQRT_2 } else { 1.0 };
                if dist.get(&n).is_none_or(|&b| nd < b) {
                    dist.insert(n, nd);
                    heap.push(Near(nd, n));
                }
            }
        }
    }
    dist
}

/// A heap entry, nearest first.
struct Near(f32, (i32, i32));

impl PartialEq for Near {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Eq for Near {}

impl PartialOrd for Near {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Near {
    fn cmp(&self, other: &Self) -> Ordering {
        other.0.total_cmp(&self.0)
    }
}
