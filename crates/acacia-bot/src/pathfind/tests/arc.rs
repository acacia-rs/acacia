//! The open-air jump arc against the leaps the planner lands.

use crate::movement::{Rollout, Sim};
use crate::pathfind::arc::JumpArc;

fn arc() -> JumpArc {
    JumpArc::new(&Rollout::standing([0.5, 0.0, 0.5]))
}

/// Widest cardinal gap (cells) the arc spans onto a floor `dy` away.
fn widest(a: &JumpArc, dy: i32) -> i32 {
    (1..20).take_while(|&gap| a.spans((gap + 1, 0), dy as f32)).last().unwrap_or(0)
}

/// Flat, a four-gap is the widest (`tests::leaps`); the arc is an upper bound, so it spans that and little more.
#[test]
fn spans_the_widest_leaps_and_little_more() {
    let a = arc();
    for dy in (-6..=1).rev() {
        eprintln!("ARC dy {dy:>2}: lands {:?}, widest gap {}", a.landing(dy as f32), widest(&a, dy));
    }
    eprintln!("ARC apex {:.3}", a.apex());
    assert!((4..=5).contains(&widest(&a, 0)), "flat: {}", widest(&a, 0));
    assert!(widest(&a, 1) < widest(&a, 0) && widest(&a, -3) > widest(&a, 0));
    assert!(a.landing(2.0).is_none());
}
