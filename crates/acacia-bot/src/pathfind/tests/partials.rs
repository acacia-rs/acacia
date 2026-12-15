//! Leaps onto, off and between partial blocks (slabs, stairs, trapdoors, fences), and onto ladders and vines.

use super::drive::PROFILES;
use super::grid::Grid;
use super::leaps::leap_and_follow;
use crate::pathfind::{MoveKind, MovementProfile};

const START: [f32; 3] = [-2.5, 1.0, 0.5];

struct Top {
    name: &'static str,
    props: &'static str,
    /// Its standing height above its cell's floor.
    height: f32,
}

const TOPS: [Top; 4] = [
    Top { name: "smooth_stone_slab", props: "minecraft:vertical_half=bottom", height: 0.5 },
    Top { name: "trapdoor", props: "direction=0,open_bit=0,upside_down_bit=0", height: 0.1875 },
    Top { name: "stone_stairs", props: "weirdo_direction=0,upside_down_bit=0", height: 1.0 },
    Top { name: "oak_fence", props: "", height: 1.5 },
];

/// A pad up to x 0 and one from x `gap + 1` on, one wide at z 0, void between; `top` lays a row of the block over
/// the landing pad's first three cells (`on_start`: over the whole start pad instead).
fn partial_course(gap: i32, top: &Top, on_start: bool) -> Grid {
    let g = Grid::new();
    let far = gap + 1;
    g.fill([-6, 0, 0], [0, 0, 0], "stone").fill([far, 0, 0], [far + 5, 0, 0], "stone");
    let (lo, hi) = if on_start { (-6, 0) } else { (far, far + 2) };
    g.fill_state([lo, 1, 0], [hi, 1, 0], top.name, top.props);
    g
}

#[test]
fn leaps_onto_and_off_partial_blocks() {
    let mut missing = vec![];
    for top in &TOPS {
        // Nothing jumps the 1.5 up onto a fence.
        for on_start in [false, true].into_iter().filter(|&s| s || top.height < 1.5) {
            let way = if on_start { "off" } else { "onto" };
            for gap in 1..=3 {
                let g = partial_course(gap, top, on_start);
                for profile in PROFILES {
                    let start = [START[0], 1.0 + if on_start { top.height } else { 0.0 }, START[2]];
                    let leaps = leap_and_follow(&g, start, [gap + 5, 1, 0], profile);
                    let over = leaps.as_ref().is_some_and(|l| l.iter().any(|&(k, p)| k == MoveKind::Parkour && p[0] > gap && p[0] <= gap + 3));
                    eprintln!("{} {way} gap {gap} {profile:?}: {leaps:?}", top.name);
                    // Gap 3 is Human's limit flat, and anyone's a block up (as onto a full block).
                    let reach = !(gap == 3 && (profile == MovementProfile::Human || (!on_start && top.height >= 1.0)));
                    if reach && !over {
                        missing.push(format!("{} {way} gap {gap} {profile:?}", top.name));
                    }
                }
            }
        }
    }
    assert!(missing.is_empty(), "{missing:#?}");
}

/// A stone wall at x `gap + 1` up to y 5 with a floor on top (x `gap + 1..=gap + 5`), the climbable hung on its near face y -3..=5;
/// the start pad up to x 0, void between.
fn climb_course(gap: i32, climbable: &str) -> Grid {
    let g = Grid::new();
    let wall = gap + 1;
    g.fill([-6, 0, 0], [0, 0, 0], "stone").fill([wall, -4, 0], [wall, 5, 0], "stone").fill([wall, 5, -1], [wall + 4, 5, 1], "stone");
    // Hung on the wall's -x face: vine bit 8 is east; a ladder's box hugs x 1.
    if climbable == "vine" {
        g.fill_state([gap, -3, 0], [gap, 5, 0], "vine", "vine_direction_bits=8");
        return g;
    }
    g.fill_state([gap, -3, 0], [gap, 5, 0], "ladder", "facing_direction=4");
    g
}

/// The live scene: a two-deep pit two wide before a wall, a ladder on the wall's near face from the pit's top
/// cell up to the wall's top.
#[test]
fn climbs_out_over_a_pit_by_ladder() {
    let g = Grid::new();
    g.fill([-8, -2, -8], [8, 0, 8], "stone").fill([1, -1, -6], [2, 0, 6], "air").fill([3, -1, -6], [3, 5, 6], "stone");
    g.fill_state([2, 0, 0], [2, 5, 0], "ladder", "facing_direction=4");
    for profile in PROFILES {
        let leaps = leap_and_follow(&g, [0.5, 1.0, 0.5], [3, 6, 0], profile);
        eprintln!("pit ladder {profile:?}: {leaps:?}");
        assert!(leaps.is_some_and(|l| l.iter().any(|&(k, p)| k == MoveKind::Parkour && p[0] == 2)), "{profile:?}");
    }
}

#[test]
fn leaps_onto_a_ladder_or_vine() {
    let mut missing = vec![];
    for climbable in ["ladder", "vine"] {
        for gap in 1..=3 {
            let g = climb_course(gap, climbable);
            for profile in PROFILES {
                let leaps = leap_and_follow(&g, START, [gap + 3, 6, 0], profile);
                eprintln!("{climbable} gap {gap} {profile:?}: {leaps:?}");
                // A one-gap is a step off the edge onto it; wider ones are caught in a leap.
                let caught = |l: &Vec<(MoveKind, [i32; 3])>| gap == 1 || l.iter().any(|&(k, p)| k == MoveKind::Parkour && p[0] == gap);
                if !leaps.as_ref().is_some_and(caught) {
                    missing.push(format!("{climbable} gap {gap} {profile:?}"));
                }
            }
        }
    }
    assert!(missing.is_empty(), "{missing:#?}");
}
