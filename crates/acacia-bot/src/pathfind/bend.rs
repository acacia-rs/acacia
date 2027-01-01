//! A leap bent round a pillar: one hop that swings out and comes down at the floor's edge already turned towards the
//! landing, and the jump off it at hop speed, turning once more in the air ([`LeapCtl::bend`](super::leap::LeapCtl::bend)).
//! Both arcs are found by arithmetic on the horizontal motion (`bend_search`), which costs no rollout, so they are
//! found again live from wherever the bot really is.

use acacia_physics::BlockPos;

use super::rollout::Body;
use crate::movement::Sim;

/// Half the player's width.
const HALF_WIDTH: f32 = 0.3;
/// Clearance (blocks) kept from the walls, and from a floor's sides at takeoff.
pub(super) const GRAZE: f32 = 0.02;
/// The run-up steers at the point this far ahead on its line.
const AHEAD: f32 = 1.2;
pub(super) const MAX_WALLS: usize = 8;
/// Yaws (degrees) of the jump, of the air before its `turn`-th tick, and from it on.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Arc {
    pub(super) jump: f32,
    pub(super) first: f32,
    pub(super) then: f32,
    pub(super) turn: u8,
}

/// Speed (blocks/tick) one tick's keys add, and the share kept per tick on the ground.
#[derive(Debug, Clone, Copy)]
pub(super) struct Push {
    takeoff: f32,
    air: f32,
    ground_keep: f32,
}

const AIR_KEEP: f32 = 0.91;

impl Push {
    pub fn of<S: Sim>(s: &S) -> Self {
        const SPRINT: f32 = 1.3 * 0.98;
        Self { takeoff: s.traits().speed * SPRINT + 0.2, air: 0.02 * SPRINT, ground_keep: S::envelope().ground_drag }
    }
}

/// Which part of the move is under way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leg {
    Run,
    Hop,
    Leap,
}

/// Feet (blocks from the target cell's corner) and velocity.
#[derive(Clone, Copy)]
pub(super) struct State {
    pub at: [f32; 2],
    pub vel: [f32; 2],
}

/// Positions are blocks from the target cell's corner, so a leap moved to another node keeps them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bend {
    /// The run-up's direction, a cell step along an axis.
    pub lane: (i8, i8),
    /// Along the lane: the farthest the feet stand on its floor; across it: the least and most.
    pub edge: f32,
    pub sides: (f32, f32),
    /// Across the lane: the line run along up to the hop.
    pub line: f32,
    /// Columns no body passes, relative to the target.
    pub walls: [Option<(i8, i8)>; MAX_WALLS],
    /// Ticks from a jump to its landing: the hop's and the leap's.
    pub ticks: (u8, u8),
    pub hop: Arc,
    pub leap: Arc,
    pub leg: Leg,
}

fn dir(yaw: f32) -> [f32; 2] {
    let (s, c) = yaw.to_radians().sin_cos();
    [-s, c]
}

/// How far a box with its feet at `at` is over the target's block (less than 0: beside it).
fn over(at: [f32; 2]) -> f32 {
    at.iter().map(|v| (v + HALF_WIDTH).min(1.0 + HALF_WIDTH - v)).fold(f32::INFINITY, f32::min)
}

impl Bend {
    pub fn new(lane: (i8, i8), walls: [Option<(i8, i8)>; MAX_WALLS], ticks: (u8, u8)) -> Self {
        Self { lane, edge: 0.0, sides: (0.0, 0.0), line: 0.0, walls, ticks, hop: Arc::default(), leap: Arc::default(), leg: Leg::Run }
    }

    /// With the lane's floor ending at the cell `e` (from the target's); `wide`: floor goes on to its sides.
    pub fn ending(mut self, e: (i32, i32), wide: (bool, bool)) -> Self {
        let mid = [e.0 as f32 + 0.5, e.1 as f32 + 0.5];
        let half = 0.5 + HALF_WIDTH - GRAZE;
        self.edge = self.along(mid) + 0.5 + HALF_WIDTH;
        self.line = self.across(mid);
        self.sides = (self.across(mid) - half - f32::from(u8::from(wide.0)), self.across(mid) + half + f32::from(u8::from(wide.1)));
        self
    }

    pub(super) fn along(&self, [x, z]: [f32; 2]) -> f32 {
        x * f32::from(self.lane.0) + z * f32::from(self.lane.1)
    }

    pub(super) fn across(&self, [x, z]: [f32; 2]) -> f32 {
        z * f32::from(self.lane.0) - x * f32::from(self.lane.1)
    }

    /// World xz of `a` along the lane and `s` across it.
    pub(super) fn world(&self, a: f32, s: f32) -> [f32; 2] {
        let (lx, lz) = (f32::from(self.lane.0), f32::from(self.lane.1));
        [a * lx - s * lz, a * lz + s * lx]
    }

    pub(super) fn lane_yaw(&self) -> f32 {
        f32::from(-self.lane.0).atan2(f32::from(self.lane.1)).to_degrees()
    }

    /// Run along a line `lean` to the side the target does not lie on, so the hop has only to turn back.
    pub(super) fn leaning(mut self, lean: f32) -> Self {
        self.line -= self.toward() * lean;
        self
    }

    /// Which way across the lane the target lies.
    pub(super) fn toward(&self) -> f32 {
        (self.across([0.5, 0.5]) - self.line).signum()
    }

    fn run_yaw(&self, b: &Body, target: BlockPos) -> f32 {
        let [x, z] = self.world(AHEAD, self.line - self.across(Self::state(b, target).at));
        (-x).atan2(z).to_degrees()
    }

    pub(super) fn state(b: &Body, target: BlockPos) -> State {
        State { at: [b.pos[0] - target[0] as f32, b.pos[2] - target[2] as f32], vel: [b.vel[0], b.vel[2]] }
    }

    /// The yaw on the ground, going on to the next leg; `due`: the run-up is over.
    pub fn ground(&mut self, b: &Body, target: BlockPos, due: bool) -> f32 {
        self.leg = match self.leg {
            Leg::Run if !due => return self.run_yaw(b, target),
            Leg::Run => Leg::Hop,
            Leg::Hop | Leg::Leap => Leg::Leap,
        };
        if self.leg == Leg::Hop { self.hop.jump } else { self.leap.jump }
    }

    /// The yaw on the `air`-th tick off the ground.
    pub fn air(&self, air: u16) -> f32 {
        let arc = match self.leg {
            Leg::Run => return self.lane_yaw(),
            Leg::Hop => self.hop,
            Leg::Leap => self.leap,
        };
        if air < u16::from(arc.turn) { arc.first } else { arc.then }
    }

    fn hits(&self, [x, z]: [f32; 2]) -> bool {
        let r = HALF_WIDTH + GRAZE;
        let over = |v: f32, lo: i8| v + r > f32::from(lo) && v - r < f32::from(lo) + 1.0;
        self.walls.iter().flatten().any(|&(wx, wz)| over(x, wx) && over(z, wz))
    }

    /// Flies `arc` from `s`, `from` ticks after its jump (0: on the ground, about to), to tick `to`: the last tick's
    /// start and end; `None` if it meets a wall.
    pub(super) fn fly(&self, mut s: State, (from, to): (u8, u8), arc: Arc, p: Push) -> Option<(State, State)> {
        let dirs = [arc.jump, arc.first, arc.then].map(dir);
        let mut before = s;
        for t in from..to {
            let (d, push, keep) = match t {
                0 => (dirs[0], p.takeoff, p.ground_keep),
                t if t < arc.turn => (dirs[1], p.air, AIR_KEEP),
                _ => (dirs[2], p.air, AIR_KEEP),
            };
            let v = [s.vel[0] + push * d[0], s.vel[1] + push * d[1]];
            let at = [s.at[0] + v[0], s.at[1] + v[1]];
            // The box is swept along x, then z, as Bedrock does: checking both orders costs these leaps 0.17 blocks.
            if self.hits([at[0], s.at[1]]) || self.hits(at) {
                return None;
            }
            (before, s) = (s, State { at, vel: [v[0] * keep, v[1] * keep] });
        }
        Some((before, s))
    }

    /// The overlap on the target's block of the leap `arc` from `s`. The landing tick moves down before it moves across,
    /// so the box is to be over the block a tick sooner.
    pub(super) fn lands(&self, s: State, from: u8, arc: Arc, p: Push) -> Option<f32> {
        self.fly(s, (from, self.ticks.1), arc, p).map(|(before, end)| over(before.at).min(over(end.at)))
    }
}
