//! Boat legs as one search edge, bank to bank (design step 6): each water body met is surveyed once, given the
//! landing bank that looks best for the goal, and the boat distance from every water cell to that landing. A body
//! running on into unloaded chunks nearer the goal than any bank ends its leg afloat there instead.

use std::cell::RefCell;
use std::collections::HashMap;

use acacia_physics::BlockPos;

use super::grid::{WaterGrid, water_level};
use super::survey::{distances, survey};
use crate::pathfind::goal::Goal;
use crate::pathfind::moves::{Edge, MoveKind};
use crate::pathfind::node::{Entry, Momentum};
use crate::pathfind::profile::MovementProfile;
use crate::pathfind::terrain::{Blocks, Spot, SpotKind, Terrain};
use crate::pathfind::work::{Step, Work};
use crate::movement::Envelope;

/// The fastest a boat goes (cruise 0.378 blocks a tick) over the most the heuristic's octile distance overstates a
/// straight line (8.24% at 22.5°): the heuristic stays admissible over water at this many ticks a block.
pub(crate) const HEURISTIC_FLOOR: f32 = 2.64 / 1.0824;
/// Boat legs shorter than this (blocks of water) are left to walking and swimming.
const MIN_LEG: f32 = 8.0;
/// Ticks to board (hotbar, place, mount, settle) and to leave (dismount, break, pick up) beside the paddling,
/// [Optimal, Human]: about what the live drills spent besides paddling (2026-10-28).
const OVERHEAD: [f32; 2] = [80.0, 120.0];
/// Planned ticks per block of the water distance, [Optimal, Human]: the sim legs' pace with their turns and stops.
const TICKS_PER_BLOCK: [f32; 2] = [2.7, 3.2];
pub(crate) fn boat_ticks_per_block(profile: MovementProfile) -> f32 {
    TICKS_PER_BLOCK[usize::from(profile == MovementProfile::Human)]
}

/// Water a carried boat is placed on from a bank cell: the nearest cells whose boat clears the player.
const LAUNCH: [(i32, i32); 4] = [(2, 0), (-2, 0), (0, 2), (0, -2)];
/// A seen boat this near a bank cell's centre (blocks) is boarded from it.
const BOARD_REACH: f32 = 2.5;

/// What a boat leg can board; [`goto`](crate::Bot::goto) fills it from the inventory and the entities in sight.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BoatSource {
    /// A boat item in the inventory.
    pub carried: bool,
    /// Empty boats in sight (positions).
    pub seen: Vec<[f32; 3]>,
}

impl BoatSource {
    pub fn any(&self) -> bool {
        self.carried || !self.seen.is_empty()
    }
}

/// Where a body's legs end: a landing bank, or afloat at its frontier ([`Entry::Afloat`]).
#[derive(Clone, Copy)]
struct End {
    pos: BlockPos,
    spot: Spot,
    afloat: bool,
}

struct Body {
    end: Option<End>,
    /// Boat distance (blocks) from each water cell (x, z) to the end's water.
    dist: HashMap<(i32, i32), f32>,
}

/// The boat legs one search may plan.
pub(crate) struct BoatLegs {
    goal: Goal,
    /// The walker's, for the goal heuristic.
    env: &'static Envelope,
    human: bool,
    source: BoatSource,
    bodies: RefCell<Vec<Body>>,
    /// Water cell to its body.
    of: RefCell<HashMap<BlockPos, usize>>,
}

impl BoatLegs {
    /// `None` with nothing to board.
    pub fn new(goal: &Goal, env: &'static Envelope, profile: MovementProfile, source: &BoatSource) -> Option<Self> {
        source.any().then(|| Self {
            goal: goal.clone(),
            env,
            human: profile == MovementProfile::Human,
            source: source.clone(),
            bodies: RefCell::default(),
            of: RefCell::default(),
        })
    }

    /// The boat leg from bank cell `p`, if any: on dry ground beside water a boat floats on. A run into `p` counts
    /// too: the follower stops there for the leg's work.
    pub fn edges<B: Blocks>(&self, t: &Terrain<B>, p: BlockPos, from: Spot, entry: Entry, out: &mut Vec<Edge>) {
        if matches!(entry, Entry::Air | Entry::Afloat) || from.kind != SpotKind::Stand || from.wet || from.made != 0 {
            return;
        }
        let y = p[1] - 1;
        let grid = WaterGrid::new(t, y);
        let i = usize::from(self.human);
        let mut best: Option<(f32, End)> = None;
        for w in self.launches(&grid, p) {
            let Some((dist, end)) = self.leg(t, w, y) else { continue };
            let cost = OVERHEAD[i] + dist * TICKS_PER_BLOCK[i];
            if dist >= MIN_LEG && best.is_none_or(|(c, _)| cost < c) {
                best = Some((cost, end));
            }
        }
        if let Some((cost, End { pos, spot, afloat })) = best {
            let mut work = Work::default();
            work.push(if afloat { Step::SailOn } else { Step::Boat });
            let entry = if afloat { Entry::Afloat } else { Entry::Rest };
            out.push(Edge { pos, spot, kind: MoveKind::Boat, cost, work, entry, mom: Momentum::rest(spot.feet, pos), mac: None });
        }
    }

    /// Water cells (x, z) a boat is boarded on from `p`: placed from the hotbar, else a seen boat's.
    fn launches<B: Blocks>(&self, grid: &WaterGrid<'_, Terrain<'_, B>>, p: BlockPos) -> Vec<[i32; 2]> {
        if self.source.carried {
            let clear = |w: &[i32; 2]| grid.clear(w[0] as f32 + 0.5, w[1] as f32 + 0.5, 0.0);
            return LAUNCH.iter().map(|(dx, dz)| [p[0] + dx, p[2] + dz]).filter(clear).collect();
        }
        let centre = [p[0] as f32 + 0.5, p[2] as f32 + 0.5];
        self.source.seen.iter().filter(|b| water_level(b[1]) == grid.y && (b[0] - centre[0]).hypot(b[2] - centre[1]) <= BOARD_REACH)
            .map(|b| [b[0].floor() as i32, b[2].floor() as i32]).collect()
    }

    /// (water distance, end) from water cell `w` at level `y`.
    fn leg<B: Blocks>(&self, t: &Terrain<B>, w: [i32; 2], y: i32) -> Option<(f32, End)> {
        let key = [w[0], y, w[1]];
        let known = self.of.borrow().get(&key).copied();
        let i = match known {
            Some(i) => i,
            None => self.add_body(t, key)?,
        };
        let bodies = self.bodies.borrow();
        let end = bodies[i].end?;
        Some((*bodies[i].dist.get(&(w[0], w[1]))?, end))
    }

    /// Surveys the body of water cell `start`, picks where its legs end and measures it.
    fn add_body<B: Blocks>(&self, t: &Terrain<B>, start: BlockPos) -> Option<usize> {
        let s = survey(t, start, &self.goal, self.env)?;
        let afloat = s.sails_on().and_then(|f| {
            let pos = [f.water.0, s.y, f.water.1];
            t.spot(pos).filter(|sp| sp.kind == SpotKind::Swim).map(|spot| (End { pos, spot, afloat: true }, f.water))
        });
        let end = afloat.or_else(|| s.bank.map(|b| (End { pos: b.pos, spot: b.spot, afloat: false }, b.water)));
        let dist = end.map(|(_, from)| distances(&s.cells, from)).unwrap_or_default();
        let mut bodies = self.bodies.borrow_mut();
        let i = bodies.len();
        bodies.push(Body { end: end.map(|(e, _)| e), dist });
        self.of.borrow_mut().extend(s.cells.into_iter().map(|(x, z)| ([x, s.y, z], i)));
        Some(i)
    }
}
