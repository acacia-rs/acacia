//! The way round blocked cells ([`Detour`]): straight in the open, round a wall's end past it.

use crate::pathfind::detour::{Detour, RADIUS};

#[test]
fn open_ground_is_crossed_straight() {
    let d = Detour::new(|_| false);
    for dx in -RADIUS..=RADIUS {
        for dz in -RADIUS..=RADIUS {
            let (way, straight) = (d.to((dx, dz)).expect("open"), (dx as f32).hypot(dz as f32));
            assert!((way.len - straight).abs() < 1e-3 && way.turn < 1e-3, "({dx}, {dz}): {way:?} against {straight}");
        }
    }
}

/// A wall at x 1 from z 0 down: the way to the cell behind it runs round its end at z 1.
#[test]
fn a_wall_is_gone_round_at_its_end() {
    let d = Detour::new(|(x, z)| x == 1 && z <= 0);
    // Out to the wall's corner, along its end and back in: √0.5 + 1 + √0.5, an eighth turn at each corner.
    let behind = d.to((2, 0)).expect("round the end");
    assert!((behind.len - 2.414).abs() < 1e-2 && (behind.turn - 90.0).abs() < 1e-2, "{behind:?}");
    let deep = d.to((3, -4)).expect("round the end");
    assert!(deep.len > 6.0 && deep.turn > 110.0, "{deep:?}");
    assert_eq!(Detour::new(|(x, _)| x == 1).to((2, 0)), None);
}
