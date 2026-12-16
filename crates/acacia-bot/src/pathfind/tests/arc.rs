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

/// Diagnostic: each hop phase of a run-up at the scene's first landing, from the scene's start.
#[test]
#[ignore = "diagnostic"]
fn hop_phases_report() {
    use super::drive::standing;
    use super::parkour_scenes::SCENES;
    use crate::pathfind::{Aim, JumpAt, LeapCtl, MovementProfile, run};
    for (name, target, feet) in [("long drop", [6, -1, 0], -1.0), ("up chain 3", [4, 2, 0], 2.0), ("gap 4", [5, 1, 0], 1.0)] {
        let s = SCENES.iter().find(|s| s.name == name).expect("scene");
        let (g, m) = ((s.grid)(), standing(s.from));
        for k in 0..=12 {
            let mut leap = LeapCtl::new(target, feet, JumpAt::Never, None, Aim::new(MovementProfile::Optimal, 0));
            leap.hops = Some(k);
            let t = run(&mut m.fork().expect("started"), &mut leap, m.controls, 80, &g.terrain());
            let takeoffs: Vec<_> = t.bodies.windows(2).filter(|w| w[0].on_ground && !w[1].on_ground).map(|w| (w[0].pos[0], w[1].vel[0])).collect();
            let (end, fall) = (t.bodies[t.bodies.len() - 1], t.bodies.iter().map(|b| b.fall).fold(0.0, f32::max));
            eprintln!("HOPS {name} k {k:>2}: landed {} takeoffs {takeoffs:.2?} end {:.2?} fall {fall:.2}", t.landed, end.pos);
        }
    }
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
