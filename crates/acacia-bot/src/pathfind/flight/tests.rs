//! Whole flights in synthetic worlds ([`super::sim`]).

use std::cell::Cell;

use acacia_physics::{Aabb, BlockPhysics, BlockPos, Vec3, WorldView};

use super::cavern::Cells;
use super::sim::{Flown, Scene, simulate};
use super::{FlyOpts, NETHER_CAVERN, Surface};
use crate::pathfind::profile::MovementProfile;

/// Stone up to `ground`, with an optional ridge across x; terrain is known within `seen` blocks of the bot.
struct Land {
    ground: i32,
    ridge: Option<(i32, i32, i32)>,
    seen: f32,
    at: Cell<[f32; 2]>,
}

impl Land {
    fn flat(ground: i32) -> Self {
        Self { ground, ridge: None, seen: 1e9, at: Cell::new([0.0; 2]) }
    }

    fn height(&self, x: i32) -> i32 {
        match self.ridge {
            Some((x0, x1, top)) if (x0..=x1).contains(&x) => top,
            _ => self.ground,
        }
    }
}

impl WorldView for Land {
    fn block_collisions(&self, [x, y, _]: BlockPos, out: &mut Vec<Aabb>) {
        if y <= self.height(x) {
            out.push(Aabb::new(0.0, 0.0, 0.0, 1.0, 1.0, 1.0));
        }
    }

    fn block(&self, [x, y, _]: BlockPos) -> BlockPhysics {
        if y <= self.height(x) { BlockPhysics::solid(0.6) } else { BlockPhysics::AIR }
    }
}

impl Surface for &Land {
    fn top(&mut self, x: i32, z: i32) -> Option<i32> {
        let [ax, az] = self.at.get();
        ((x as f32 - ax).hypot(z as f32 - az) <= self.seen).then(|| self.height(x))
    }

    fn floor_ok(&mut self, _: BlockPos) -> bool {
        true
    }
}

impl Scene for Land {
    fn with_surface(&self, f: &mut dyn FnMut(&mut dyn Surface)) {
        f(&mut &*self);
    }

    fn look_from(&self, at: [f32; 2]) {
        self.at.set(at);
    }
}

fn fly(scene: &impl Scene, start: Vec3, target: BlockPos, profile: MovementProfile, rockets: u32) -> Flown {
    simulate(scene, start, target, FlyOpts { profile, ..FlyOpts::default() }, rockets, 7)
}

fn assert_landed(f: &Flown, target: BlockPos, within: f32) {
    assert_eq!(f.failed, None, "{f:?}");
    assert_eq!(f.walls, 0, "{f:?}");
    assert!(f.fall <= 3.0, "touchdown fall {} would hurt: {f:?}", f.fall);
    assert!(f.off(target) <= within, "landed {:.2} from the target: {f:?}", f.off(target));
}

#[test]
fn flies_1000_blocks_and_lands_within_3() {
    for profile in [MovementProfile::Optimal, MovementProfile::Human] {
        let land = Land::flat(63);
        let target = [1000, 64, 40];
        let f = fly(&land, [0.5, 64.0, 0.5], target, profile, 64);
        println!("{profile:?}: {f:?}, {:.2} off", f.off(target));
        assert_landed(&f, target, 3.0);
        assert!(f.rockets <= 40 && f.ticks < 20 * 60, "{f:?}");
    }
}

#[test]
fn climbs_over_a_ridge_seen_late() {
    let mut land = Land::flat(63);
    (land.ridge, land.seen) = (Some((400, 430, 170)), 128.0);
    let target = [700, 64, 0];
    // Every seed: one seed's rocket lengths hid a long-landing bias (3-6 blocks on most others).
    for seed in 0..8 {
        let f = simulate(&land, [0.5, 64.0, 0.5], target, FlyOpts::default(), 64, seed);
        println!("seed {seed}: {f:?}, {:.2} off", f.off(target));
        assert_landed(&f, target, 3.0);
    }
}

#[test]
fn glides_down_without_rockets_from_high_enough() {
    let land = Land::flat(63);
    let target = [300, 64, 0];
    let f = fly(&land, [0.5, 200.0, 0.5], target, MovementProfile::Optimal, 0);
    println!("{f:?}, {:.2} off", f.off(target));
    assert_landed(&f, target, 3.0);
}

#[test]
fn refuses_a_glide_that_cannot_reach() {
    let land = Land::flat(63);
    let f = fly(&land, [0.5, 100.0, 0.5], [3000, 64, 0], MovementProfile::Optimal, 0);
    assert!(f.failed.as_deref().is_some_and(|w| w.contains("does not reach")), "{f:?}");
}

#[test]
fn refuses_to_take_off_without_rockets() {
    let land = Land::flat(63);
    let f = fly(&land, [0.5, 64.0, 0.5], [300, 64, 0], MovementProfile::Optimal, 0);
    assert!(f.failed.as_deref().is_some_and(|w| w.contains("no rockets")), "{f:?}");
}

/// Nether-like: closed at and under y 40 and at and over 100, with a wall across x 400..=410 open only for a tunnel
/// (y 60..=72, z -6..=6), and a shelf up to y 70 across x 740..=780 just short of the target floor (live: flights
/// came down on such a ledge).
struct Caves;

impl Caves {
    const WALL: std::ops::RangeInclusive<i32> = 400..=410;
    const SHELF: std::ops::RangeInclusive<i32> = 740..=780;

    fn closed([x, y, z]: BlockPos) -> bool {
        let tunnel = (60..=72).contains(&y) && (-6..=6).contains(&z);
        y <= 40 || y >= 100 || (Self::WALL.contains(&x) && !tunnel) || (Self::SHELF.contains(&x) && y <= 70)
    }
}

impl WorldView for Caves {
    fn block_collisions(&self, p: BlockPos, out: &mut Vec<Aabb>) {
        if Self::closed(p) {
            out.push(Aabb::new(0.0, 0.0, 0.0, 1.0, 1.0, 1.0));
        }
    }

    fn block(&self, p: BlockPos) -> BlockPhysics {
        if Self::closed(p) { BlockPhysics::solid(0.6) } else { BlockPhysics::AIR }
    }
}

impl Surface for &Caves {
    /// The roof, as the column tops of a real Nether chunk.
    fn top(&mut self, _: i32, _: i32) -> Option<i32> {
        Some(127)
    }

    fn floor_ok(&mut self, _: BlockPos) -> bool {
        true
    }

    fn open(&mut self, p: BlockPos) -> Option<bool> {
        Some(!Caves::closed(p))
    }
}

impl Scene for Caves {
    fn with_surface(&self, f: &mut dyn FnMut(&mut dyn Surface)) {
        f(&mut &*self);
    }
}

#[test]
fn a_cavern_route_takes_the_tunnel() {
    let route = Cells::default().route(&mut &Caves, [0.5, 41.0, 0.5], [700.5, 41.0, 0.5], NETHER_CAVERN, 50_000).expect("a route");
    assert!(route.reached, "{route:?}");
    let through: Vec<_> = route.points.iter().filter(|p| (400.0..411.0).contains(&p[0])).collect();
    assert!(!through.is_empty() && through.iter().all(|p| (60.0..73.0).contains(&p[1]) && p[2].abs() < 7.0), "{through:?}");
}

#[test]
fn flies_a_nether_cavern_through_a_tunnel() {
    let target = [800, 41, 0];
    for profile in [MovementProfile::Optimal, MovementProfile::Human] {
        let opts = FlyOpts { profile, cavern: Some(NETHER_CAVERN), ..FlyOpts::default() };
        let f = simulate(&Caves, [0.5, 41.0, 0.5], target, opts, 64, 7);
        println!("{profile:?}: {f:?}, {:.2} off", f.off(target));
        assert_landed(&f, target, 3.0);
    }
}
