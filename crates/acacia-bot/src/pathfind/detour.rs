//! The shortest way round blocked cells from a cell to the cells about it: what a leap whose straight line is walled
//! has to fly, so one no jump is long enough for (or turns too far for) is dropped before a rollout is spent on it.

use std::collections::BinaryHeap;

/// Cells each way from the centre cell the ways are found in; one leaving the window is longer than any leap.
pub(crate) const RADIUS: i32 = 7;
/// Lattice points per side: every half cell, so a way may run along a block's face and round its corner.
const SIDE: i32 = 4 * RADIUS + 3;
const CELLS: i32 = 2 * RADIUS + 1;
/// A half-cell step and its diagonal, in tenths of a block.
const STEPS: [(i32, i32, u16); 8] = [(1, 0, 5), (-1, 0, 5), (0, 1, 5), (0, -1, 5), (1, 1, 7), (1, -1, 7), (-1, 1, 7), (-1, -1, 7)];
/// Spacing (blocks) of the points a sight line is checked at, and how far inside a blocked cell one counts as in it
/// (a line along a block's face or through its corner is clear).
const SIGHT_STEP: f32 = 0.125;
const INSIDE: f32 = 0.01;
const NONE: u16 = u16::MAX;
/// Half the player's width.
const HALF_WIDTH: f32 = 0.3;

type Point = (i32, i32);

pub(crate) struct Detour {
    walls: Vec<bool>,
    /// Per lattice point: the point before it on the shortest lattice way from the centre, `NONE` where none leads.
    prev: Vec<u16>,
    /// Tenths of a block along that lattice way.
    dist: Vec<u16>,
}

/// A way with its lattice corners cut where the cells allow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Way {
    /// Blocks, from cell centre to cell centre.
    pub len: f32,
    /// Degrees turned at its bends, all told.
    pub turn: f32,
}

fn at((i, j): Point) -> usize {
    (i * SIDE + j) as usize
}

/// A lattice point in blocks from the centre cell's corner.
fn blocks((i, j): Point) -> [f32; 2] {
    [i as f32 / 2.0 - RADIUS as f32, j as f32 / 2.0 - RADIUS as f32]
}

impl Detour {
    /// The ways from the centre of cell (0, 0), with `blocked` the cells (relative to it) no body passes at any
    /// height of a jump.
    pub fn new(blocked: impl FnMut((i32, i32)) -> bool) -> Self {
        Self::build(blocked, false)
    }

    /// As [`Detour::new`], the ways keeping half a block off every blocked cell: where a body's centre can go, for
    /// steering along (a way along a block's face leads a body into it).
    pub fn clear_of(blocked: impl FnMut((i32, i32)) -> bool) -> Self {
        Self::build(blocked, true)
    }

    fn build(mut blocked: impl FnMut((i32, i32)) -> bool, clear: bool) -> Self {
        let walls = (0..CELLS * CELLS).map(|i| blocked((i / CELLS - RADIUS, i % CELLS - RADIUS))).collect();
        let mut d = Self { walls, prev: vec![NONE; (SIDE * SIDE) as usize], dist: vec![NONE; (SIDE * SIDE) as usize] };
        let start = (2 * RADIUS + 1, 2 * RADIUS + 1);
        (d.dist[at(start)], d.prev[at(start)]) = (0, at(start) as u16);
        let mut heap = BinaryHeap::from([(std::cmp::Reverse(0u16), start)]);
        while let Some((std::cmp::Reverse(g), p)) = heap.pop() {
            if g > d.dist[at(p)] {
                continue;
            }
            for (di, dj, cost) in STEPS {
                let q = (p.0 + di, p.1 + dj);
                if (0..SIDE).contains(&q.0) && (0..SIDE).contains(&q.1) && g + cost < d.dist[at(q)] && d.open(p, (di, dj)) && !(clear && d.touches(q)) {
                    (d.dist[at(q)], d.prev[at(q)]) = (g + cost, at(p) as u16);
                    heap.push((std::cmp::Reverse(g + cost), q));
                }
            }
        }
        d
    }

    /// The cell with lattice-cell coordinates `(cx, cz)` (from the window's corner) is in the window and not blocked.
    fn free(&self, cx: i32, cz: i32) -> bool {
        (0..CELLS).contains(&cx) && (0..CELLS).contains(&cz) && !self.walls[(cx * CELLS + cz) as usize]
    }

    /// Lattice point `(i, j)` is on a blocked cell's face or corner.
    fn touches(&self, (i, j): Point) -> bool {
        let cells = |v: i32| (if v % 2 == 0 { v / 2 - 1 } else { v / 2 })..=v / 2;
        cells(i).any(|cx| cells(j).any(|cz| !self.free(cx, cz)))
    }

    /// The half-cell step from lattice point `(i, j)` crosses no blocked cell: one through a cell's inside needs that
    /// cell free, one along a boundary either cell beside it.
    fn open(&self, (i, j): Point, (di, dj): Point) -> bool {
        let (cx, cz) = ((2 * i + di).div_euclid(4), (2 * j + dj).div_euclid(4));
        match (di, dj) {
            (_, 0) => self.free(cx, j.div_euclid(2)) || (j % 2 == 0 && self.free(cx, j / 2 - 1)),
            (0, _) => self.free(i.div_euclid(2), cz) || (i % 2 == 0 && self.free(i / 2 - 1, cz)),
            _ => self.free(cx, cz),
        }
    }

    /// The straight line between two points (blocks from the centre cell's corner) crosses no blocked cell's inside.
    fn sees(&self, a: [f32; 2], b: [f32; 2]) -> bool {
        let inside = |x: f32, z: f32| {
            let cell = |v: f32| (v + RADIUS as f32).floor() as i32;
            [(-INSIDE, -INSIDE), (-INSIDE, INSIDE), (INSIDE, -INSIDE), (INSIDE, INSIDE)].iter().all(|&(ex, ez)| !self.free(cell(x + ex), cell(z + ez)))
        };
        let n = ((b[0] - a[0]).hypot(b[1] - a[1]) / SIGHT_STEP).ceil().max(1.0) as i32;
        (0..=n).all(|k| {
            let f = k as f32 / n as f32;
            !inside(a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f)
        })
    }

    /// The lattice point nearest by way to the centre among those about `p` (blocks from the centre cell's corner),
    /// and the blocks of way left from `p` through it.
    fn nearest(&self, p: [f32; 2]) -> Option<(usize, f32)> {
        let (u, v) = ((p[0] + RADIUS as f32) * 2.0, (p[1] + RADIUS as f32) * 2.0);
        let (i, j) = (u.floor() as i32, v.floor() as i32);
        let about = [(i, j), (i + 1, j), (i, j + 1), (i + 1, j + 1)].into_iter().filter(|q| (0..SIDE).contains(&q.0) && (0..SIDE).contains(&q.1));
        let left = |q: Point| (self.dist[at(q)] != NONE).then(|| (at(q), f32::from(self.dist[at(q)]) / 10.0 + (u - q.0 as f32).hypot(v - q.1 as f32) / 2.0));
        about.filter_map(left).min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// A body centred at `p` (blocks from the centre cell's corner) is within `pad` of a blocked cell.
    pub fn hits(&self, p: [f32; 2], pad: f32) -> bool {
        let (cell, r) = (|v: f32| (v + RADIUS as f32).floor() as i32, HALF_WIDTH + pad);
        [(-r, -r), (-r, r), (r, -r), (r, r)].iter().any(|&(ex, ez)| !self.free(cell(p[0] + ex), cell(p[1] + ez)))
    }

    /// Blocks of way left from `p` (blocks from the centre cell's corner) to the centre cell's centre.
    pub fn left(&self, p: [f32; 2]) -> Option<f32> {
        self.nearest(p).map(|(_, d)| d)
    }

    /// Where the way from `p` to the centre is `steps` lattice points on (blocks from the centre cell's corner).
    pub fn toward(&self, p: [f32; 2], steps: usize) -> Option<[f32; 2]> {
        let mut i = self.nearest(p)?.0;
        (0..steps).for_each(|_| i = usize::from(self.prev[i]));
        Some(blocks((i as i32 / SIDE, i as i32 % SIDE)))
    }

    /// The way from the centre cell's centre to the centre of the cell `(dx, dz)` away; `None` if none leads there
    /// within the window.
    pub fn to(&self, (dx, dz): (i32, i32)) -> Option<Way> {
        if dx.abs() > RADIUS || dz.abs() > RADIUS {
            return None;
        }
        let mut i = at((2 * (dx + RADIUS) + 1, 2 * (dz + RADIUS) + 1));
        let mut lattice = Vec::new();
        while self.prev[i] != NONE {
            lattice.push(blocks((i as i32 / SIDE, i as i32 % SIDE)));
            if usize::from(self.prev[i]) == i {
                break;
            }
            i = usize::from(self.prev[i]);
        }
        // Each bend kept is the last lattice point the one before it sees.
        let mut bends = vec![*lattice.first()?];
        for k in 1..lattice.len() {
            if k + 1 == lattice.len() || !self.sees(bends[bends.len() - 1], lattice[k + 1]) {
                bends.push(lattice[k]);
            }
        }
        let leg = |w: &[[f32; 2]]| [w[1][0] - w[0][0], w[1][1] - w[0][1]];
        let len = bends.windows(2).map(|w| leg(w)[0].hypot(leg(w)[1])).sum();
        let turned = |w: &[[f32; 2]]| {
            let (a, b) = (leg(&w[..2]), leg(&w[1..]));
            (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1]).to_degrees().abs()
        };
        Some(Way { len, turn: bends.windows(3).map(turned).sum() })
    }
}
