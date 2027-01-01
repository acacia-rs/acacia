//! Drops onto water poured from a bucket on the way down.

use super::grid::{Grid, search};
use super::search::opts;
use super::sim::{assert_at, run_with};
use crate::pathfind::{Goal, Kit, SearchOpts, Step};

/// A pillar-topped floor at `height` ending in a cliff at x = 0, the ground at y = 0 beyond.
fn cliff(height: i32) -> Grid {
    let g = Grid::floor(-8, 12);
    g.fill([-8, 1, -8], [0, height, 8], "stone");
    g
}

fn with_bucket(water: bool, macros: bool) -> SearchOpts {
    SearchOpts { kit: Kit { water, ..Kit::default() }, macros, ..opts(true) }
}

#[test]
fn drops_down_a_cliff_onto_poured_water() {
    for height in [5, 9, 16, 22] {
        for (z, macros) in [(0.5, true), (0.5, false), (0.85, false)] {
            let (g, start, goal) = (cliff(height), [-3.5, height as f32 + 1.0, z], Goal::Block([5, 1, 0]));
            assert!(!search(&g.terrain(), start, &goal, &with_bucket(false, macros)).complete, "{height} down without a bucket");
            let p = search(&g.terrain(), start, &goal, &with_bucket(true, macros));
            assert!(p.complete && p.nodes.iter().any(|n| n.work.steps().any(|s| matches!(s, Step::WaterDrop { .. }))), "{height}: {:?}", p.nodes);
            assert_at(&run_with(&g, start, goal, 400, &with_bucket(true, macros)), [5.5, 1.0, 0.5], 0.3);
        }
    }
}

/// Three down is walked off, and stairs beside a deeper drop are taken where they are quicker than the bucket.
#[test]
fn keeps_the_bucket_for_drops_that_hurt() {
    let g = cliff(3);
    let p = search(&g.terrain(), [-3.5, 4.0, 0.5], &Goal::Block([5, 1, 0]), &with_bucket(true, false));
    assert!(p.complete && p.nodes.iter().all(|n| n.work.is_empty()), "{:?}", p.nodes);
    let g = cliff(4);
    g.fill([1, 1, -8], [1, 2, 8], "stone");
    let p = search(&g.terrain(), [-3.5, 5.0, 0.5], &Goal::Block([5, 1, 0]), &with_bucket(true, false));
    assert!(p.complete && p.nodes.iter().all(|n| n.work.is_empty()), "{:?}", p.nodes);
}
