//! Leaps under a speed effect: rollouts and the jump arc start from the live state's attribute, so a faster bot is
//! offered the wider gaps it clears, and runs them.

use acacia_physics::Vec3;

use super::drive::{PROFILES, Style, assert_arrived, assert_exact, drive, macro_opts, plan, seeds};
use super::grid::Grid;
use crate::movement::{BEDROCK, Movement};
use crate::pathfind::MovementProfile::Optimal;
use crate::pathfind::{Goal, MoveKind, Path};

/// Each level of Speed raises the base attribute 0.1 by 20%.
const SPEED: [f32; 3] = [0.1, 0.12, 0.14];

fn moving(from: Vec3, level: usize) -> Movement {
    let mut m = Movement::new();
    m.start_at_speed(from, -90.0, SPEED[level]);
    m
}

/// A lane, a gap `gap` cells wide and a landing.
fn gapped(gap: i32) -> Grid {
    let g = Grid::new();
    g.fill([-8, 0, -1], [0, 0, 1], "stone").fill([gap + 1, 0, -1], [gap + 6, 0, 1], "stone");
    g
}

fn planned(gap: i32, level: usize) -> Path {
    plan(&gapped(gap), &moving([-5.5, 1.0, 0.5], level), &Goal::Block([gap + 3, 1, 0]), &macro_opts(Optimal))
}

#[test]
fn speed_widens_the_gaps_leapt() {
    assert!(!planned(5, 0).complete, "a five gap without speed");
    let p = planned(5, 2);
    assert!(p.complete && p.nodes.iter().any(|n| n.kind == MoveKind::Parkour), "{:?}", p.nodes);
    assert!(!planned(6, 2).complete, "a six gap at speed II");
}

/// Sped up, planned leaps are run as predicted and land.
#[test]
fn runs_leaps_at_speed() {
    for level in [1, 2] {
        for profile in PROFILES {
            // `Human` keeps a margin: no four-gaps without speed either.
            let widest = if profile == Optimal { 3 + level as i32 } else { 3 };
            for gap in 2..=widest {
                let (g, from, goal, opts) = (gapped(gap), [-5.5, 1.0, 0.5], [gap + 3, 1, 0], macro_opts(profile));
                let p = plan(&g, &moving(from, level), &Goal::Block(goal), &opts);
                assert!(p.complete, "{profile:?} speed {level} gap {gap}");
                for &seed in seeds(profile) {
                    let o = drive(&g, &mut moving(from, level), p.nodes.clone(), &Goal::Block(goal), &opts, Style { seed, shortcuts: true }, |_, _| {});
                    assert_arrived(&o, goal);
                    assert_eq!(o.diverged, 0, "{profile:?} speed {level} gap {gap} seed {seed}");
                    if profile == Optimal {
                        assert_exact(&o);
                    }
                }
            }
        }
    }
}

/// The estimate to the goal never exceeds what a sped-up bot takes over open ground.
#[test]
fn the_heuristic_stays_admissible_at_speed() {
    let g = Grid::new();
    g.fill([-30, 0, -2], [44, 0, 2], "stone");
    let (from, goal, opts) = ([-28.5, 1.0, 0.5], [40, 1, 0], macro_opts(Optimal));
    for level in 0..SPEED.len() {
        let m = moving(from, level);
        let p = plan(&g, &m, &Goal::Block(goal), &opts);
        let o = drive(&g, &mut moving(from, level), p.nodes.clone(), &Goal::Block(goal), &opts, Style { seed: 0, shortcuts: true }, |_, _| {});
        let live = m.fork().expect("started");
        let estimate = |s| Goal::Block(goal).estimate([-29, 1, 0], s, true);
        let h = estimate(opts.speed_of(&live));
        eprintln!("speed {level}: estimate {h:.1} (at no speed {:.1}), planned {:.1}, ran {:?} ticks", estimate(opts.speed(&BEDROCK)), p.cost, o.near);
        assert!(p.complete && o.near.is_some_and(|t| h <= t as f32) && h <= p.cost, "speed {level}: estimate {h}, cost {}, ran {:?}", p.cost, o.near);
    }
}
