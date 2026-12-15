//! Flies the pilot headless over terrain a live run saved to a chunk cache (`BEDROCK_CHUNK_CACHE=<root>` on
//! `examples/fly.rs`): the loop for flight changes without a server. Saved chunks become known within `FLY_SIM_VIEW`
//! chunks (default 5, about what BDS sends round a flight) of the bot, as live.
//! `cargo run --release -p acacia-bot --example fly_sim -- <root>/<server>/<dimension> <sx> <sy> <sz> <tx> <ty> <tz> [optimal|human] [seed]`
//! The dimension (last path part) 1 flies the Nether's cavern corridor. `FLIGHT_TRACE=land` prints the approach,
//! `RUST_LOG=acacia_bot::pathfind::flight=trace` the pilot's choices.
use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;

use acacia_bot::pathfind::flight::sim::{Scene, simulate};
use acacia_bot::pathfind::flight::{ChunkSurface, FlyOpts, NETHER_CAVERN, Surface, TopCache};
use acacia_bot::pathfind::{MovementProfile, Terrain};
use acacia_bot::world::ChunkCache;
use acacia_physics::{Aabb, BlockPhysics, BlockPos, WorldView};
use acacia_world::{BlockIds, BlockRegistry, ChunkView, World};

/// Blocks round the start and target whose saved chunks are loaded.
const MARGIN: i32 = 192;
/// The Nether's bedrock roof.
const ROOF: i32 = 127;

struct Recorded<'a> {
    terrain: Terrain<'a, &'a ChunkView>,
    view: &'a ChunkView,
    registry: &'a BlockRegistry,
    tops: RefCell<TopCache>,
    /// Chunks the bot has been near; the rest are unknown to the pilot.
    seen: RefCell<HashSet<(i32, i32)>>,
    view_chunks: i32,
}

/// Chunks the live run was never sent are rock: live they arrive as the bot nears them, here never, and a route into
/// them held the bot at their edge (physics freezes a player in unloaded chunks).
fn unrecorded(view: &ChunkView, [x, _, z]: BlockPos) -> bool {
    view.chunk(x >> 4, z >> 4).is_none()
}

impl WorldView for Recorded<'_> {
    fn block_collisions(&self, pos: BlockPos, out: &mut Vec<Aabb>) {
        if unrecorded(self.view, pos) {
            out.push(Aabb::new(0.0, 0.0, 0.0, 1.0, 1.0, 1.0));
        } else {
            self.terrain.block_collisions(pos, out);
        }
    }

    fn block(&self, pos: BlockPos) -> BlockPhysics {
        if unrecorded(self.view, pos) { BlockPhysics::solid(0.6) } else { self.terrain.block(pos) }
    }
}

struct Walled<'a> {
    inner: ChunkSurface<'a>,
    seen: &'a HashSet<(i32, i32)>,
}

impl Walled<'_> {
    fn hidden(&self, [x, _, z]: BlockPos) -> bool {
        !self.seen.contains(&(x >> 4, z >> 4))
    }
}

impl Surface for Walled<'_> {
    fn top(&mut self, x: i32, z: i32) -> Option<i32> {
        match () {
            _ if unrecorded(self.inner.view, [x, 0, z]) => Some(ROOF),
            _ if self.hidden([x, 0, z]) => None,
            _ => self.inner.top(x, z),
        }
    }

    fn floor_ok(&mut self, p: BlockPos) -> bool {
        !unrecorded(self.inner.view, p) && !self.hidden(p) && self.inner.floor_ok(p)
    }

    fn open(&mut self, p: BlockPos) -> Option<bool> {
        match () {
            _ if unrecorded(self.inner.view, p) => Some(false),
            _ if self.hidden(p) => None,
            _ => self.inner.open(p),
        }
    }
}

impl Scene for Recorded<'_> {
    fn with_surface(&self, f: &mut dyn FnMut(&mut dyn Surface)) {
        let mut tops = self.tops.borrow_mut();
        let seen = self.seen.borrow();
        f(&mut Walled { inner: ChunkSurface { view: self.view, registry: self.registry, cache: &mut tops }, seen: &seen });
    }

    fn look_from(&self, [x, z]: [f32; 2]) {
        let (cx, cz, r) = ((x.floor() as i32) >> 4, (z.floor() as i32) >> 4, self.view_chunks);
        let mut seen = self.seen.borrow_mut();
        for dx in -r..=r {
            for dz in -r..=r {
                if dx * dx + dz * dz <= r * r {
                    seen.insert((cx + dx, cz + dz));
                }
            }
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let _ = tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::from_default_env()).without_time().try_init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = PathBuf::from(args.first().ok_or("usage: fly_sim <cache dir> <sx> <sy> <sz> <tx> <ty> <tz> [profile] [seed]")?);
    let dimension: i32 = dir.file_name().and_then(|n| n.to_str()).and_then(|n| n.parse().ok()).ok_or("the cache dir must end in the dimension")?;
    let num = |i: usize| -> Result<i32, Box<dyn std::error::Error>> { Ok(args.get(i).ok_or("missing coordinate")?.parse()?) };
    let (start, target) = ([num(1)?, num(2)?, num(3)?], [num(4)?, num(5)?, num(6)?]);
    let profile = if args.get(7).map(String::as_str) == Some("human") { MovementProfile::Human } else { MovementProfile::Optimal };
    let seed = args.get(8).and_then(|s| s.parse().ok()).unwrap_or(7);
    let view_chunks = std::env::var("FLY_SIM_VIEW").ok().and_then(|v| v.parse().ok()).unwrap_or(5);
    let registry = BlockRegistry::vanilla_arc();
    let cache = ChunkCache::open(dir, registry.clone(), dimension);
    let mut view = ChunkView::new(World::new(registry.clone(), dimension, BlockIds::Runtime));
    let (lo, hi) = ((start[0].min(target[0]) - MARGIN, start[2].min(target[2]) - MARGIN), (start[0].max(target[0]) + MARGIN, start[2].max(target[2]) + MARGIN));
    for cx in lo.0 >> 4..=hi.0 >> 4 {
        for cz in lo.1 >> 4..=hi.1 >> 4 {
            if let Some(chunk) = cache.get(cx, cz) {
                view.insert_chunk(cx, cz, chunk);
            }
        }
    }
    println!("{} saved chunks loaded", view.len());
    let scene = Recorded { terrain: Terrain::new(&view, &registry), view: &view, registry: &registry, tops: RefCell::default(), seen: RefCell::default(), view_chunks };
    if let Ok(slice) = std::env::var("FLY_SIM_SLICE") {
        print_slice(&scene, &slice)?;
        return Ok(());
    }
    let cavern = (dimension == 1).then_some(NETHER_CAVERN);
    let opts = FlyOpts { profile, cavern, ..FlyOpts::default() };
    let feet = [start[0] as f32 + 0.5, start[1] as f32, start[2] as f32 + 0.5];
    let flown = simulate(&scene, feet, target, opts, 64, seed);
    println!("{profile:?} seed {seed}: {:.2} from {target:?}: {flown:?}", flown.off(target));
    Ok(())
}

/// `FLY_SIM_SLICE=z,x0,x1,y0,y1`: the saved terrain across x at z, top row highest: `#` solid, `~` liquid, `?` not
/// saved.
fn print_slice(scene: &Recorded, spec: &str) -> Result<(), Box<dyn std::error::Error>> {
    let v: Vec<i32> = spec.split(',').map(str::parse).collect::<Result<_, _>>()?;
    let [z, x0, x1, y0, y1] = v[..] else { return Err("FLY_SIM_SLICE=z,x0,x1,y0,y1".into()) };
    let mut tops = scene.tops.borrow_mut();
    let mut s = ChunkSurface { view: scene.view, registry: scene.registry, cache: &mut tops };
    for y in (y0..=y1).rev() {
        let row: String = (x0..=x1)
            .map(|x| match (s.open([x, y, z]), scene.block([x, y, z]).liquid.is_some()) {
                (None, _) => '?',
                (_, true) => '~',
                (Some(true), _) => '.',
                (Some(false), _) => '#',
            })
            .collect();
        println!("{y:4} {row}");
    }
    Ok(())
}
