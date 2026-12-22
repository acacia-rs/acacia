//! Headless execution: the follower drives the real movement simulation on a synthetic course.

use acacia_physics::{BlockPos, Vec3};

use super::grid::{Grid, search};
use super::search::{ORIGIN, ladder_course, opts};
use crate::movement::Movement;
use crate::pathfind::maneuver;
use crate::pathfind::water_drop::{DropCtl, DropPhase};
use crate::pathfind::{FollowStatus, Follower, Goal, MoveKind, PathNode, SearchOpts, Sense, Step};
use crate::world::PhysicsWorld;

pub struct Run {
    pub ticks: u32,
    pub replans: u32,
    pub end: Vec3,
}

pub fn sense(g: &Grid, m: &Movement) -> Sense {
    let pos = m.position().expect("started");
    let feet = [pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32];
    Sense { pos, on_ground: m.on_ground(), in_water: g.terrain().cell(feet).is_water() }
}

/// Does a node's work in the grid the way the navigator does it on a server: breaks and doors at
/// once, placing after the same maneuvers.
pub fn perform(g: &Grid, world: &PhysicsWorld, m: &mut Movement, node: &PathNode) {
    let from = m.position().expect("started").map(|v| v.floor() as i32);
    for step in node.work.steps() {
        match step {
            Step::Break(pos) => {
                g.set_state(pos, "air", "");
            }
            Step::Door { pos, open } => g.set_open(pos, open),
            Step::WaterDrop { from, to } => water_drop(g, world, m, from, to),
            // The leg itself is `boat::tests`'s: here the bot gets off at the far bank.
            Step::Boat | Step::SailOn => m.start([node.pos[0] as f32 + 0.5, node.feet, node.pos[2] as f32 + 0.5], 0.0, 0.0),
            Step::Place { against, face } => {
                let target = face.adjacent(against);
                for _ in 0..30 {
                    let s = sense(g, m);
                    let ready = if node.kind == MoveKind::Pillar {
                        maneuver::rise(&s, target, &mut m.controls)
                    } else {
                        maneuver::to_bridge(&s, target, face, (from, node.pos), &mut m.controls)
                    };
                    if ready {
                        break;
                    }
                    m.tick(world);
                }
                g.set_state(target, "dirt", "");
                m.controls.stop();
                m.controls.sneak = false;
            }
        }
    }
}

/// The drop with its pour and scoop; asserts that it lands in the water.
fn water_drop(g: &Grid, world: &PhysicsWorld, m: &mut Movement, from: BlockPos, to: BlockPos) {
    let mut ctl = DropCtl::new(from, to);
    for _ in 0..120 {
        match ctl.step(&sense(g, m), &mut m.controls) {
            DropPhase::Going => {}
            DropPhase::Pour => _ = g.set_state(to, "water", "liquid_depth=0"),
            DropPhase::Landed => {
                let s = sense(g, m);
                assert!(s.in_water, "landed beside the water, at {:?}", s.pos);
                g.set_state(to, "air", "");
                return;
            }
        }
        m.tick(world);
    }
    panic!("no landing at {to:?}: {:?}", m.position());
}

fn run(g: &Grid, start: Vec3, goal: Goal, max_ticks: u32, parkour: bool) -> Run {
    run_with(g, start, goal, max_ticks, &opts(parkour))
}

pub fn run_with(g: &Grid, start: Vec3, goal: Goal, max_ticks: u32, search_opts: &SearchOpts) -> Run {
    let world = g.physics();
    let mut m = Movement::new();
    m.start(start, 0.0, 0.0);
    let plan = |pos: Vec3| {
        let path = search(&g.terrain(), pos, &goal, search_opts);
        assert!(!path.nodes.is_empty() || path.complete, "no path from {pos:?}");
        (!path.complete, Follower::new(path.nodes, pos, 0.25))
    };
    let (mut partial, mut follower) = plan(start);
    let mut replans = 0;
    for tick in 0..max_ticks {
        let sense = sense(g, &m);
        let pos = sense.pos;
        let live = m.fork();
        match follower.tick(&sense, live.as_ref(), &world, &mut m.controls) {
            FollowStatus::Moving => {}
            FollowStatus::Work => {
                let node = *follower.pending_work().expect("work due");
                perform(g, &world, &mut m, &node);
                follower.work_done();
            }
            FollowStatus::Arrived if !partial => {
                eprintln!("arrived at {pos:?} after {tick} ticks, {replans} re-plans");
                return Run { ticks: tick, replans, end: pos };
            }
            status => {
                if status != FollowStatus::Arrived {
                    replans += 1;
                    eprintln!("tick {tick}: {status:?} at {pos:?}, target {:?}", follower.ahead().first());
                }
                (partial, follower) = plan(pos);
            }
        }
        m.tick(&world);
    }
    panic!("not arrived after {max_ticks} ticks: at {:?}, next {:?}", m.position(), follower.ahead().first());
}

pub fn assert_at(r: &Run, goal: [f32; 3], tolerance: f32) {
    let d = (r.end[0] - goal[0]).hypot(r.end[2] - goal[2]);
    assert!(d < tolerance && (r.end[1] - goal[1]).abs() < 0.1, "ended at {:?}, wanted {goal:?}", r.end);
    assert_eq!(r.replans, 0, "re-planned");
}

#[test]
fn walks_and_stops_precisely() {
    let g = Grid::floor(-20, 20);
    let r = run(&g, ORIGIN, Goal::Block([15, 1, 0]), 200, true);
    assert_at(&r, [15.5, 1.0, 0.5], 0.3);
    assert!(r.ticks < 90, "sprints the straight: {} ticks", r.ticks);
    let r = run(&g, ORIGIN, Goal::Block([-6, 1, 9]), 200, true);
    assert_at(&r, [-5.5, 1.0, 9.5], 0.3);
}

#[test]
fn walks_around_a_wall() {
    let g = Grid::floor(-20, 20);
    g.fill([3, 1, -4], [3, 3, 4], "stone");
    let r = run(&g, ORIGIN, Goal::Block([6, 1, 0]), 300, true);
    assert_at(&r, [6.5, 1.0, 0.5], 0.3);
}

#[test]
fn climbs_stairs_and_drops() {
    let g = Grid::floor(-20, 20);
    for k in 1..=3 {
        g.fill([k, 1, -1], [k, k, 1], "stone");
    }
    g.fill([4, 1, -1], [5, 3, 1], "stone");
    let r = run(&g, ORIGIN, Goal::Block([5, 4, 0]), 300, true);
    assert_at(&r, [5.5, 4.0, 0.5], 0.3);
    let r = run(&g, r.end, Goal::Block([8, 1, 0]), 300, true);
    assert_at(&r, [8.5, 1.0, 0.5], 0.3);
}

#[test]
fn walks_up_slabs() {
    let g = Grid::floor(-20, 20);
    g.fill_state([2, 1, -1], [2, 1, 1], "smooth_stone_slab", "minecraft:vertical_half=bottom");
    g.fill([3, 1, -1], [5, 1, 1], "stone");
    let r = run(&g, ORIGIN, Goal::Block([5, 2, 0]), 200, true);
    assert_at(&r, [5.5, 2.0, 0.5], 0.3);
}

#[test]
fn jumps_gaps() {
    let g = Grid::new();
    g.fill([-5, 0, -1], [0, 0, 1], "stone").fill([2, 0, -1], [3, 0, 1], "stone").fill([6, 0, -1], [9, 0, 1], "stone");
    let r = run(&g, ORIGIN, Goal::Block([8, 1, 0]), 300, true);
    assert_at(&r, [8.5, 1.0, 0.5], 0.3);
}

#[test]
fn swims_across() {
    let g = Grid::floor(-20, 20);
    g.fill([2, -3, -10], [5, -3, 10], "stone").fill([2, 0, -10], [5, 0, 10], "air");
    g.fill_state([2, -2, -10], [5, 0, 10], "water", "liquid_depth=0");
    let r = run(&g, ORIGIN, Goal::Block([8, 1, 0]), 600, false);
    assert_at(&r, [8.5, 1.0, 0.5], 0.3);
}

#[test]
fn leaves_a_ladder_top_for_the_floor() {
    let g = Grid::floor(-20, 20);
    g.fill([10, 1, 3], [13, 4, 3], "cobblestone");
    for x in 10..=13 {
        g.set_state([x, 5, 3], "oak_slab", "minecraft:vertical_half=bottom");
    }
    for y in 1..=4 {
        g.set_state([11, y, 4], "ladder", "facing_direction=3");
    }
    // Swarm sim drops_after: a bot stood here on the ladder's top 5000 ticks, every walk "Stuck".
    for start in [[11.59, 5.0, 4.38], [11.5, 5.5, 3.5]] {
        let r = run_with(&g, start, Goal::Block([11, 1, 8]), 200, &opts(false));
        assert!((r.end[0] - 11.5).hypot(r.end[2] - 8.5) < 0.3 && r.end[1] == 1.0, "from {start:?} ended at {:?}", r.end);
    }
}

#[test]
fn keeps_off_placed_pane_tops_along_a_wall() {
    // Live house16, two bots: a walk north along the west wall's top slid off the window's panes into its cell.
    let g = Grid::floor(-20, 20);
    g.fill([0, 1, -6], [0, 2, 6], "cobblestone").fill([1, 1, 4], [1, 1, 4], "cobblestone");
    let panes: std::collections::HashSet<_> = (-1..=1).map(|z| [0, 2, z]).collect();
    for &p in &panes {
        g.set_state(p, "glass_pane", "");
    }
    let (start, goal) = ([0.5, 3.0, -5.5], Goal::Block([0, 3, 5]));
    let on_pane = |p: &crate::pathfind::Path| p.nodes.iter().any(|n| panes.contains(&[n.pos[0], n.pos[1] - 1, n.pos[2]]));
    assert!(on_pane(&search(&g.terrain(), start, &goal, &opts(false))), "the scene's shortest way runs over the panes");
    let o = SearchOpts { no_body: Some(std::sync::Arc::new(panes.clone())), ..opts(false) };
    let p = search(&g.terrain(), start, &goal, &o);
    assert!(p.complete && !on_pane(&p), "{:?}", p.nodes.iter().map(|n| n.pos).collect::<Vec<_>>());
    assert_at(&run_with(&g, start, goal, 600, &o), [0.5, 3.0, 5.5], 0.3);
}

#[test]
fn climbs_a_ladder() {
    let g = Grid::floor(-20, 20);
    ladder_course(&g);
    let r = run(&g, [-1.5, 1.0, 0.5], Goal::Block([3, 6, 0]), 400, false);
    assert_at(&r, [3.5, 6.0, 0.5], 0.3);
}
