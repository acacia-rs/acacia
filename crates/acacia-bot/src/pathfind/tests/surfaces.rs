//! Leaps off and onto ice, slime, honey and soul sand: solved by rollout over the real floor, so each surface's
//! friction, bounce or drag is in the plan.

use super::drive::PROFILES;
use super::grid::Grid;
use super::leaps::leap_and_follow;
use crate::pathfind::MoveKind;

const START: [f32; 3] = [-3.5, 1.0, 0.5];

/// A pad up to x 0 and one from x `gap + 1` on, one wide at z 0, void between; the start pad (`on_start`) or the
/// landing pad's first three cells made of `surface`.
fn surface_course(gap: i32, surface: &str, on_start: bool) -> Grid {
    let g = Grid::new();
    let far = gap + 1;
    g.fill([-8, 0, 0], [0, 0, 0], "stone").fill([far, 0, 0], [far + 5, 0, 0], "stone");
    let (lo, hi) = if on_start { (-8, 0) } else { (far, far + 2) };
    g.fill([lo, 0, 0], [hi, 0, 0], surface);
    g
}

/// The widest gap each surface leaps, off it and onto it, per profile.
fn reach(surface: &str, on_start: bool) -> [i32; 2] {
    PROFILES.map(|profile| {
        (1..=4)
            .filter(|&gap| {
                let g = surface_course(gap, surface, on_start);
                let feet = g.terrain().spot([START[0].floor() as i32, 1, 0]).expect("a start spot").feet;
                let start = [START[0], feet, START[2]];
                let leaps = leap_and_follow(&g, start, [gap + 5, 1, 0], profile);
                eprintln!("{surface} {} gap {gap} {profile:?}: {leaps:?}", if on_start { "off" } else { "onto" });
                leaps.is_some_and(|l| l.iter().any(|&(k, p)| k == MoveKind::Parkour && p[0] > gap && p[0] <= gap + 3))
            })
            .max()
            .unwrap_or(0)
    })
}

/// Widest gap leapt [Optimal, Human], off each surface and onto it. Slime and honey cut the takeoff a gap short
/// (bounce damping, honey's halved jump); landing on any of them costs nothing.
const REACH: [(&str, [i32; 2], [i32; 2]); 6] = [
    ("ice", [4, 3], [4, 3]),
    ("packed_ice", [4, 3], [4, 3]),
    ("blue_ice", [4, 3], [4, 3]),
    ("slime", [3, 2], [4, 3]),
    ("honey_block", [3, 2], [4, 3]),
    ("soul_sand", [4, 3], [4, 3]),
];

#[test]
#[ignore = "slow in debug; run in release"]
fn leaps_off_and_onto_surfaces() {
    let table: Vec<_> = REACH.iter().map(|&(s, ..)| (s, reach(s, true), reach(s, false))).collect();
    eprintln!("widest gap [Optimal, Human], off and onto: {table:?}");
    assert_eq!(table, REACH);
}
