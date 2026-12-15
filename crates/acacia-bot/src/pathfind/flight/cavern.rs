//! A Nether flight's corridor: a coarse 3D route through open air under the roof, over cubes of [`CELL`] blocks, that
//! the pilot follows while the rollout solver picks the pitch. Cells not yet known count as open at a premium, so the
//! route is redone as chunks arrive.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use rustc_hash::FxHashMap as HashMap;

use acacia_physics::Vec3;

use super::surface::Surface;
use super::tube::{Route, dist};

/// Cell edge, blocks: a glide's body and the room it turns in.
pub const CELL: i32 = 4;
/// Cost factor on a step into a cell not yet known, and into one with a closed face neighbour.
const UNKNOWN_W: f32 = 1.6;
const TIGHT_W: f32 = 1.5;type Cell = [i32; 3];

fn cell_of(p: Vec3) -> Cell {
    p.map(|v| (v.floor() as i32).div_euclid(CELL))
}

fn centre(c: Cell) -> Vec3 {
    c.map(|v| (v * CELL) as f32 + CELL as f32 / 2.0)
}

/// Cell openness, kept for a flight; a cell with unknown blocks is asked again.
#[derive(Default)]
pub struct Cells {
    known: HashMap<Cell, bool>,
    /// Cells found unknown in this search: chunks arrive between searches, not during one, and rescanning them made
    /// a search seconds long.
    unknown: HashMap<Cell, ()>,
    /// Step factors found in this search ([`Cells::factor`]: seven cells each, asked for by every neighbour).
    factors: HashMap<Cell, Option<f32>>,
}

impl Cells {
    /// `None` while some block is unknown and none closed.
    fn open(&mut self, air: &mut dyn Surface, c: Cell) -> Option<bool> {
        if let Some(&o) = self.known.get(&c) {
            return Some(o);
        }
        if self.unknown.contains_key(&c) {
            return None;
        }
        let mut unknown = false;
        for dx in 0..CELL {
            for dy in 0..CELL {
                for dz in 0..CELL {
                    match air.open([c[0] * CELL + dx, c[1] * CELL + dy, c[2] * CELL + dz]) {
                        Some(false) => {
                            self.known.insert(c, false);
                            return Some(false);
                        }
                        None => unknown = true,
                        Some(true) => {}
                    }
                }
            }
        }
        if unknown {
            self.unknown.insert(c, ());
            return None;
        }
        self.known.insert(c, true);
        Some(true)
    }

    /// The step cost factor into `c`, `None` when it is closed.
    fn factor(&mut self, air: &mut dyn Surface, c: Cell) -> Option<f32> {
        if let Some(&f) = self.factors.get(&c) {
            return f;
        }
        let f = self.find_factor(air, c);
        self.factors.insert(c, f);
        f
    }

    fn find_factor(&mut self, air: &mut dyn Surface, c: Cell) -> Option<f32> {
        let mut w = match self.open(air, c) {
            Some(false) => return None,
            Some(true) => 1.0,
            None => UNKNOWN_W,
        };
        let faces = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];
        if faces.iter().any(|f| self.open(air, [c[0] + f[0], c[1] + f[1], c[2] + f[2]]) == Some(false)) {
            w *= TIGHT_W;
        }
        Some(w)
    }

    /// A diagonal step from `c` by `d` cuts past no closed cell: the line between centres clips the cells it passes
    /// (fly_sim: a route across a lavafall's cell corner; the pilot steers along the route, and no pitch misses a column).
    fn corners_open(&mut self, air: &mut dyn Surface, c: Cell, d: Cell) -> bool {
        (1..7u8).all(|mask| {
            let part = [0, 1, 2].map(|i| if mask & (1 << i) != 0 { d[i] } else { 0 });
            part == d || part == [0; 3] || self.open(air, [c[0] + part[0], c[1] + part[1], c[2] + part[2]]) != Some(false)
        })
    }

    /// Cell centres from `from` towards `to`, within cell rows `min_y..max_y` (block heights), expanding at most
    /// `budget` cells; the best partial route (nearest `to`) when it runs out. The first point is `from`, the last
    /// `to` when reached. `None` when no step leaves the start.
    pub fn route(&mut self, air: &mut dyn Surface, from: Vec3, to: Vec3, (min_y, max_y): (i32, i32), budget: usize) -> Option<Route> {
        self.unknown.clear();
        self.factors.clear();
        let (start, goal) = (cell_of(from), cell_of(to));
        let rows = min_y.div_euclid(CELL)..max_y.div_euclid(CELL);
        let h = |c: Cell| dist(centre(c), centre(goal));
        let mut open = BinaryHeap::new();
        let mut came: HashMap<Cell, (Cell, f32)> = HashMap::default();
        came.insert(start, (start, 0.0));
        open.push((Reverse(Ord32(h(start))), start));
        let (mut best, mut best_h) = (start, h(start));
        let mut expanded = 0;
        while let Some((_, c)) = open.pop() {
            // The goal cell holds the floor the target stands on: a neighbour of it is close enough, but not one below
            // (live and fly_sim: by a brink the route came in under the floor, and the landing stalled climbing to it).
            if (c[0] - goal[0]).abs() <= 1 && (c[2] - goal[2]).abs() <= 1 && (0..=1).contains(&(c[1] - goal[1])) {
                (best, best_h) = (c, 0.0);
                break;
            }
            expanded += 1;
            if expanded > budget {
                break;
            }
            let g = came[&c].1;
            for d in neighbours() {
                let n = [c[0] + d[0], c[1] + d[1], c[2] + d[2]];
                if !rows.contains(&n[1]) {
                    continue;
                }
                let Some(w) = self.factor(air, n) else { continue };
                // Not out of the start: it holds the floor under a bot on the ground, and the rows beside it too.
                if c != start && !self.corners_open(air, c, d) {
                    continue;
                }
                let ng = g + w * dist(centre(c), centre(n));
                if came.get(&n).is_some_and(|&(_, old)| old <= ng) {
                    continue;
                }
                came.insert(n, (c, ng));
                let hn = h(n);
                if hn < best_h {
                    (best, best_h) = (n, hn);
                }
                open.push((Reverse(Ord32(ng + hn)), n));
            }
        }
        if best == start {
            return None;
        }
        let (mut cells, mut c) = (vec![best], best);
        while c != start {
            c = came[&c].0;
            cells.push(c);
        }
        cells.reverse();
        let mut points: Vec<Vec3> = std::iter::once(from).chain(cells[1..].iter().map(|&c| centre(c))).collect();
        let reached = best_h == 0.0;
        if reached {
            points.push(to);
        }
        Some(Route::new(points, reached))
    }
}

/// Steps to the cells round one, none straight up or down: a glide can't (fly_sim: a route dropping 12 blocks in one
/// column held the bot hovering over it for a minute).
fn neighbours() -> impl Iterator<Item = Cell> {
    (-1..=1).flat_map(|x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| [x, y, z]))).filter(|d| d[0] != 0 || d[2] != 0)
}

/// An f32 the heap can order (costs are never NaN).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Ord32(f32);

impl Eq for Ord32 {}

impl PartialOrd for Ord32 {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Ord32 {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

