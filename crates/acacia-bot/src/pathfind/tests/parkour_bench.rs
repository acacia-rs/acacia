//! The parkour yardstick: per scene of [`SCENES`] and profile, whether a route is planned, its ticks against a
//! lower bound, and whether the follower lands it. Release only:
//! `cargo test --release -p acacia-bot --lib parkour_bench -- --ignored --nocapture` (`BENCH_SCENE=<substring>`).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Instant;

use super::drive::{PROFILES, Style, drive, macro_opts, plan, seeds, standing};
use super::grid::Grid;
use super::parkour_scenes::{SCENES, Scene};
use crate::movement::{Rollout, Sim};
use crate::pathfind::costs::macro_ticks_per_block;
use crate::pathfind::MovementProfile::{self, Human, Optimal};
use crate::pathfind::Goal;

/// Scenes with no route yet, (name, profile): targets, not regressions. A scene leaving this list must stay out.
/// The double neo is crossed, after one re-plan: its first neo follows a classic walk, whose guessed momentum the
/// neo's one-tick takeoff does not survive. The far and diagonal pillars are the tick-level search's targets: no leap
/// round them is found yet (nor known to exist). `Human` refuses a neo's one-tick takeoff (`tests::neos`), gets no
/// keyed leaps (pillar row), and neither hopped run-ups (long drop, gap 4) nor adjusted strides (up chain 3) nor unlike
/// arrivals kept (chain 2/4/3, turn chain): hops and arrivals crossed those four, and ran off a pad elsewhere
/// (`Solver::solve`, `Frontier::alts`).
const OPEN: [(&str, MovementProfile); 10] = [
    ("far pillar", Optimal),
    ("far pillar", Human),
    ("diagonal pillar", Human),
    ("pillar row", Human),
    ("zigzag", Human),
    ("long drop", Human),
    ("double neo", Human),
    ("s neo", Human),
    ("up chain 3", Human),
    ("gap 4", Human),
];

/// Ticks a bot placed on its floor takes to stand on it: from the air it first makes a classic step, whose guessed end
/// a neo does not survive. Live bots stand.
const SETTLE: usize = 5;

struct Row {
    name: &'static str,
    profile: MovementProfile,
    planned: bool,
    cost: f32,
    ms: f32,
    rollout_ticks: u64,
    /// Seeds that arrived with no divergence, of those run.
    clean: (usize, usize),
    /// Worst ticks to arrive over the clean seeds.
    ticks: Option<u32>,
    bound: f32,
}

/// Fewest ticks any route takes: the straight line at the fastest steady pace. TODO: the reach table's bound.
fn bound(s: &Scene, profile: MovementProfile) -> f32 {
    let (dx, dz) = (s.goal[0] as f32 + 0.5 - s.from[0], s.goal[2] as f32 + 0.5 - s.from[2]);
    dx.hypot(dz) * macro_ticks_per_block(<Rollout as Sim>::envelope(), profile)
}

fn measure(s: &Scene, g: &Grid, profile: MovementProfile) -> Row {
    let (opts, goal) = (macro_opts(profile), Goal::Block(s.goal));
    let settled = || {
        let mut m = standing(s.from);
        for _ in 0..SETTLE {
            m.tick(&g.physics());
        }
        m
    };
    let t0 = Instant::now();
    let path = plan(g, &settled(), &goal, &opts);
    let ms = t0.elapsed().as_secs_f32() * 1000.0;
    let mut row = Row { name: s.name, profile, planned: path.complete, cost: path.cost, ms, rollout_ticks: path.macro_stats.ticks, clean: (0, 0), ticks: None, bound: bound(s, profile) };
    if !path.complete {
        return row;
    }
    for &seed in seeds(profile) {
        let run = catch_unwind(AssertUnwindSafe(|| drive(g, &mut settled(), path.nodes.clone(), &goal, &opts, Style { seed, shortcuts: true }, |_, _| {})));
        row.clean.1 += 1;
        if let Ok(o) = run.as_ref().map_err(|_| ()).and_then(|o| if o.diverged == 0 { Ok(o) } else { Err(()) }) {
            row.clean.0 += 1;
            row.ticks = Some(row.ticks.map_or(o.ticks, |t| t.max(o.ticks)));
        }
    }
    row
}

#[test]
#[ignore = "slow in debug; run in release"]
fn parkour_bench() {
    let only = std::env::var("BENCH_SCENE").unwrap_or_default();
    std::panic::set_hook(Box::new(|_| {}));
    let rows: Vec<Row> = SCENES.iter().filter(|s| s.name.contains(&only)).flat_map(|s| PROFILES.map(|p| measure(s, &(s.grid)(), p))).collect();
    let _ = std::panic::take_hook();
    eprintln!("BENCH {:<20} {:<8} {:<7} {:>6} {:>6} {:>6} {:>6} {:>6} {:>9} {:>8}", "scene", "profile", "planned", "clean", "ticks", "bound", "ratio", "cost", "sim ticks", "ms");
    for r in &rows {
        let ticks = r.ticks.map_or("-".to_string(), |t| t.to_string());
        let ratio = r.ticks.map_or("-".to_string(), |t| format!("{:.2}", t as f32 / r.bound));
        eprintln!("BENCH {:<20} {:<8} {:<7} {:>6} {ticks:>6} {:>6.1} {ratio:>6} {:>6.1} {:>9} {:>8.1}", r.name, format!("{:?}", r.profile), r.planned, format!("{}/{}", r.clean.0, r.clean.1), r.bound, r.cost, r.rollout_ticks, r.ms);
    }
    let open = |r: &Row| OPEN.contains(&(r.name, r.profile));
    let lost: Vec<_> = rows.iter().filter(|r| !open(r) && (!r.planned || r.clean.0 < r.clean.1)).map(|r| (r.name, r.profile)).collect();
    let won: Vec<_> = rows.iter().filter(|r| open(r) && r.planned && r.clean.0 == r.clean.1).map(|r| (r.name, r.profile)).collect();
    assert!(lost.is_empty(), "no clean route: {lost:?}");
    assert!(won.is_empty(), "now crossed, take out of OPEN: {won:?}");
}
