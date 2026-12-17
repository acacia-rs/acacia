//! The hard-parkour corpus `parkour_bench` measures: scenes over a void that only chained or shaped leaps cross.
//! Floors are stone tops at y 0 (feet 1) unless a scene says otherwise; every scene starts on a lane along +x.

use acacia_physics::{BlockPos, Vec3};

use super::grid::Grid;

pub struct Scene {
    pub name: &'static str,
    pub grid: fn() -> Grid,
    pub from: Vec3,
    pub goal: BlockPos,
}

const START: Vec3 = [-6.5, 1.0, 0.5];

/// A one-wide lane at z 0 from x -10 to 0.
fn lane() -> Grid {
    let g = Grid::new();
    g.fill([-10, 0, 0], [0, 0, 0], "stone");
    g
}

fn stones(g: &Grid, at: &[BlockPos]) {
    for &p in at {
        g.fill(p, p, "stone");
    }
}

fn chain_2343() -> Grid {
    let g = lane();
    stones(&g, &[[3, 0, 0], [7, 0, 0], [12, 0, 0]]);
    g.fill([16, 0, 0], [20, 0, 0], "stone");
    g
}

fn chain_243() -> Grid {
    let g = lane();
    stones(&g, &[[3, 0, 0], [8, 0, 0]]);
    g.fill([12, 0, 0], [16, 0, 0], "stone");
    g
}

/// Three-gaps off single stones with a quarter turn at each: +x, +z, +x.
fn turn_chain() -> Grid {
    let g = lane();
    stones(&g, &[[3, 0, 0], [3, 0, 4], [7, 0, 4]]);
    g.fill([10, 0, 4], [13, 0, 4], "stone");
    g
}

/// Diagonal (3, 2) leaps off single stones.
fn diag_chain() -> Grid {
    let g = lane();
    stones(&g, &[[3, 0, 2], [6, 0, 4]]);
    g.fill([9, 0, 6], [12, 0, 6], "stone");
    g
}

/// Single stones alternating sides of the lane: (3, 1), (3, -2), (3, 2).
fn zigzag() -> Grid {
    let g = lane();
    stones(&g, &[[3, 0, 1], [6, 0, -1], [9, 0, 1]]);
    g.fill([12, 0, -1], [15, 0, -1], "stone");
    g
}

/// A landing two down at (4, 2): farther off the lane than any flat leap reaches.
fn far_diag_drop() -> Grid {
    let g = lane();
    g.fill([4, -2, 2], [7, -2, 2], "stone");
    g
}

/// A five-gap onto a floor two down (three down, a jump's fall hurts).
fn long_drop() -> Grid {
    let g = lane();
    g.fill([6, -2, 0], [10, -2, 0], "stone");
    g
}

/// Two one-thick walls two cells apart, each passed round its end at z 1.
fn double_neo() -> Grid {
    let g = Grid::new();
    g.fill([-12, 0, -6], [10, 0, 0], "stone");
    g.fill([0, 1, -6], [0, 3, 0], "stone").fill([3, 1, -6], [3, 3, 0], "stone");
    g
}

/// A wall passed round its end at z 1, then one passed at z -1 from a two-cell ledge.
fn s_neo() -> Grid {
    let g = Grid::new();
    g.fill([-12, 0, -6], [0, 0, 0], "stone").fill([1, 0, 0], [2, 0, 0], "stone").fill([3, 0, 0], [10, 0, 6], "stone");
    g.fill([0, 1, -6], [0, 3, 0], "stone").fill([3, 1, 0], [3, 3, 6], "stone");
    g
}

/// Two-gaps between single stones under a ceiling three up.
fn headhit_chain() -> Grid {
    let g = lane();
    stones(&g, &[[3, 0, 0], [6, 0, 0], [9, 0, 0]]);
    g.fill([12, 0, 0], [16, 0, 0], "stone").fill([-12, 4, -6], [18, 4, 6], "stone");
    g
}

/// Single stones each one up from the last, `gap` cells apart.
fn up_chain(gap: i32) -> Grid {
    let g = lane();
    let step = gap + 1;
    stones(&g, &[[step, 1, 0], [2 * step, 2, 0], [3 * step, 3, 0]]);
    g.fill([4 * step, 4, 0], [4 * step + 3, 4, 0], "stone");
    g
}

fn up_chain_2() -> Grid {
    up_chain(2)
}

fn up_chain_3() -> Grid {
    up_chain(3)
}

/// Fence posts two cells apart: landings a quarter block wide, half a block up.
fn posts() -> Grid {
    let g = lane();
    for x in [3, 6] {
        g.fill([x, 0, 0], [x, 0, 0], "oak_fence");
    }
    g.fill([9, 0, 0], [12, 0, 0], "stone");
    g
}

pub const SCENES: [Scene; 17] = [
    Scene { name: "chain 2/3/4/3", grid: chain_2343, from: START, goal: [18, 1, 0] },
    Scene { name: "chain 2/4/3", grid: chain_243, from: START, goal: [14, 1, 0] },
    Scene { name: "turn chain", grid: turn_chain, from: START, goal: [12, 1, 4] },
    Scene { name: "diagonal chain", grid: diag_chain, from: START, goal: [11, 1, 6] },
    Scene { name: "zigzag", grid: zigzag, from: START, goal: [14, 1, -1] },
    Scene { name: "far diagonal drop", grid: far_diag_drop, from: START, goal: [6, -1, 2] },
    Scene { name: "long drop", grid: long_drop, from: START, goal: [9, -1, 0] },
    Scene { name: "double neo", grid: double_neo, from: [-3.5, 1.0, 0.5], goal: [7, 1, -2] },
    Scene { name: "s neo", grid: s_neo, from: [-3.5, 1.0, 0.5], goal: [7, 1, 2] },
    Scene { name: "head-hitter chain", grid: headhit_chain, from: START, goal: [14, 1, 0] },
    Scene { name: "up chain 2", grid: up_chain_2, from: START, goal: [14, 5, 0] },
    Scene { name: "up chain 3", grid: up_chain_3, from: START, goal: [18, 5, 0] },
    Scene { name: "fence posts", grid: posts, from: START, goal: [11, 1, 0] },
    Scene { name: "gap 4", grid: gap4, from: START, goal: [7, 1, 0] },
    Scene { name: "far pillar", grid: far_pillar, from: START, goal: [5, 1, 3] },
    Scene { name: "diagonal pillar", grid: diagonal_pillar, from: [-3.5, 1.0, -3.5], goal: [5, 1, 5] },
    Scene { name: "pillar row", grid: pillar_row, from: START, goal: [9, 1, 0] },
];

/// A pad two across from the lane with a pillar on the line to it: no straight leap, and too far for the corner fan.
fn far_pillar() -> Grid {
    let g = lane();
    g.fill([4, 0, 2], [6, 0, 4], "stone").fill([2, 0, 1], [2, 3, 1], "stone");
    g
}

/// A pad on the diagonal from a floor's corner, a pillar on the line between.
fn diagonal_pillar() -> Grid {
    let g = Grid::new();
    g.fill([-6, 0, -6], [0, 0, 0], "stone").fill([3, 0, 3], [6, 0, 6], "stone").fill([2, 0, 2], [2, 3, 2], "stone");
    g
}

/// Two pillars in the lane, each on a one-block stone with the next stone behind it: a neo from a neo's landing.
fn pillar_row() -> Grid {
    let g = lane();
    stones(&g, &[[1, 0, 0], [2, 0, 0], [4, 0, 0], [5, 0, 0]]);
    g.fill([1, 1, 0], [1, 3, 0], "stone").fill([4, 1, 0], [4, 3, 0], "stone").fill([7, 0, 0], [10, 0, 0], "stone");
    g
}

fn gap4() -> Grid {
    let g = lane();
    g.fill([5, 0, 0], [9, 0, 0], "stone");
    g
}
