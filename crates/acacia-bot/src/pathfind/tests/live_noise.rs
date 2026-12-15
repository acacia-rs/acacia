//! Plans followed with the rotation noise a live bot sends (`movement/rotation_noise.rs`): the follower's
//! predictions must carry it, or Optimal leaves its 1e-4 tolerance on every hop.

use super::drive::standing;
use super::grid::Grid;
use super::pilot_sim::{Flight, Sky, fly};
use crate::movement::{Movement, RotationNoise};
use crate::pathfind::{Goal, GotoOpts, MovementProfile, SearchOpts};

fn noisy(feet: [f32; 3], seed: u64) -> Movement {
    let mut m = standing(feet);
    m.rotation_noise = Some(RotationNoise::new(seed));
    m
}

fn report(what: &str, f: &Flight) {
    eprintln!("{what}: {:?} {} ticks, {} joins, {} searches, {} diverged", f.result, f.ticks, f.joins.len(), f.searches, f.divergences);
}

/// The live `goto 500 0` (examples/goto.rs) on open ground: default options, Optimal seed 0, an XZ goal.
#[test]
#[ignore = "slow in debug; run in release"]
fn open_ground_goto_as_live() {
    let g = Grid::sized(505 / 16 + 2);
    g.fill([-24, 0, -24], [520, 0, 24], "stone");
    let opts = GotoOpts { seed: Some(0), ..GotoOpts::default() };
    let sky = Sky { horizon: Some(5), delay: 0, max_ticks: 4000 };
    let f = fly(&g, &mut noisy([0.5, 1.0, 0.5], 7), Goal::XZ(500, 0), opts, sky);
    report("OPEN", &f);
    assert!(f.result.is_ok() && f.divergences <= 1, "{} diverged", f.divergences);
}

/// The course's gap3 and gap4 legs (examples/course/legs.rs, x less 50): an 11-wide lane, from gap3's goal over
/// the 4-gap.
#[test]
#[ignore = "slow in debug; run in release"]
fn course_gap4_under_noise() {
    let g = Grid::new();
    g.fill([-6, 0, -5], [20, 0, 5], "stone").fill([0, 0, -5], [2, 0, 3], "air").fill([8, 0, -5], [11, 0, 3], "air");
    let mut bad = Vec::new();
    for seed in 0..12 {
        let search = SearchOpts { profile: MovementProfile::Optimal, ..SearchOpts::default() };
        let opts = GotoOpts { search, seed: Some(seed), ..GotoOpts::default() };
        let sky = Sky { horizon: None, delay: 0, max_ticks: 400 };
        let f = fly(&g, &mut noisy([5.5, 1.0, 0.5], seed), Goal::Block([14, 1, 0]), opts, sky);
        report(&format!("GAP4 seed {seed}"), &f);
        if f.result.is_err() || f.divergences > 0 {
            bad.push(seed);
        }
    }
    assert!(bad.is_empty(), "seeds {bad:?}");
}
