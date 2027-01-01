//! Search node state beyond the block position: the player's motion at a node, quantized so nodes
//! reached at nearly the same speed share a cache entry.

use std::collections::HashMap;
use std::hash::BuildHasherDefault;

use acacia_physics::{BlockPos, Vec3};

use super::terrain::PosHasher;
use crate::movement::{Motion, Sim};

/// How the player moves at a node.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Mode {
    #[default]
    Ground,
}

/// The motion a node is entered with.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Entry {
    /// Standing (classic and work moves end here).
    #[default]
    Rest,
    /// Running along direction index 0..8 ([`DIRS`]) in a horizontal speed bin ([`speed_bin`]), and with the feet
    /// at the cell's front edge along it or not ([`EDGE_REACH`]), so a faster or farther later arrival is not pruned
    /// by an earlier one.
    Run(u8, u8, bool),
    /// In the air; the search start only.
    Air,
    /// In a boat at the edge of the loaded water ([`Step::SailOn`](super::work::Step::SailOn)): a partial path's end.
    Afloat,
}

/// The A* key: a block position with how the player is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NodeKey {
    pub pos: BlockPos,
    pub mode: Mode,
    pub entry: Entry,
    /// Which of the arrivals kept under one entry this is ([`Momentum::unlike`]): a cheaper arrival does not prune
    /// one moving unlike it, which may make a leap the cheaper one misses.
    pub alt: u8,
}

/// Arrivals kept per entry besides the first.
pub(crate) const MAX_ALT: u8 = 2;

impl NodeKey {
    pub fn rest(pos: BlockPos) -> Self {
        Self { pos, mode: Mode::Ground, entry: Entry::Rest, alt: 0 }
    }
}

/// Upper edges (blocks/tick) of the `Entry::Run` speed bins below the top one, between measured speeds:
/// starting off (< 0.12), walking 0.216 or a short run, ground sprint 0.281 and hop landings 0.27–0.29,
/// just after a jump's push (0.30–0.33).
const SPEED_BINS: [f32; 3] = [0.12, 0.25, 0.30];

/// The `Entry::Run` bin (0..=3) of a horizontal speed.
pub fn speed_bin(h_speed: f32) -> u8 {
    SPEED_BINS.iter().filter(|&&edge| h_speed >= edge).count() as u8
}

/// Horizontal directions, indexed by `Entry::Run`.
pub(crate) const DIRS: [(i32, i32); 8] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)];

/// Feet this far (blocks) or more past the cell's centre along the run are at its front edge: a jump from there
/// clears a gap one from the middle does not (a four-gap off a one-block stone, `tests::momentum_chains`).
pub(crate) const EDGE_REACH: f32 = 0.3;

/// The `Entry::Run` of moving at `vel` with the feet at `feet` in cell `at`: the nearest of [`DIRS`], the speed's bin
/// and whether the feet are at the front edge.
pub(crate) fn run_entry(vel: Vec3, feet: Vec3, at: BlockPos) -> Entry {
    let speed = vel[0].hypot(vel[2]);
    // sin 22.5°: inside the 45° sector around an axis, the other axis reads 0.
    let axis = |v: f32| if v > 0.383 * speed { 1 } else if v < -0.383 * speed { -1 } else { 0 };
    let d = (axis(vel[0]), axis(vel[2]));
    let dir = DIRS.iter().position(|&x| x == d).unwrap_or(0);
    let (ox, oz) = (feet[0] - at[0] as f32 - 0.5, feet[2] - at[2] as f32 - 0.5);
    let along = (ox * d.0 as f32 + oz * d.1 as f32) / (d.0 as f32).hypot(d.1 as f32).max(1.0);
    Entry::Run(dir as u8, speed_bin(speed), along >= EDGE_REACH)
}

pub(crate) type KeyMap<V> = HashMap<NodeKey, V, BuildHasherDefault<PosHasher>>;

/// Feet offset steps per block.
const OFF_Q: f32 = 1024.0;
/// Velocity steps per block per tick.
const VEL_Q: f32 = 4096.0;
const YAW_Q: f32 = 65536.0 / 360.0;

const ON_GROUND: u16 = 1;
const SPRINTING: u16 = 1 << 1;
const SNEAKING: u16 = 1 << 2;
const PRESSING_JUMP: u16 = 1 << 3;
/// `jump_delay` lives in bits 4..8.
const DELAY_SHIFT: u16 = 4;
/// A sprint start is blocked next tick (`PlayerState::sprint_movement_blocked`: the live bot stood still).
const STALLED: u16 = 1 << 8;

/// The motion a node is reached with: feet offset from the node's block corner, velocity, yaw and the
/// flags the next tick reads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Momentum {
    pub off: [i16; 3],
    pub vel: [i16; 3],
    pub yaw_q: u16,
    pub flags: u16,
}

fn q(v: f32, scale: f32) -> i16 {
    (v * scale).round().clamp(i16::MIN as f32, i16::MAX as f32) as i16
}

impl Momentum {
    /// The motion `m`, with feet measured from block `at`.
    pub fn snap(m: &Motion, at: BlockPos) -> Self {
        let off = [0, 1, 2].map(|i| q(m.pos[i] - at[i] as f32, OFF_Q));
        let bit = |on: bool, flag: u16| if on { flag } else { 0 };
        let flags = bit(m.on_ground, ON_GROUND)
            | bit(m.sprinting, SPRINTING)
            | bit(m.sneaking, SNEAKING)
            | bit(m.pressing_jump, PRESSING_JUMP)
            | bit(m.sprint_blocked, STALLED)
            | (u16::from(m.jump_delay.min(0xF)) << DELAY_SHIFT);
        Self { off, vel: m.vel.map(|v| q(v, VEL_Q)), yaw_q: (m.yaw.rem_euclid(360.0) * YAW_Q) as u16, flags }
    }

    /// Standing still at the centre of block `at` with feet at `feet`.
    pub fn rest(feet: f32, at: BlockPos) -> Self {
        let off = [OFF_Q as i16 / 2, q(feet - at[1] as f32, OFF_Q), OFF_Q as i16 / 2];
        Self { off, flags: ON_GROUND, ..Self::default() }
    }

    pub fn feet(&self, at: BlockPos) -> Vec3 {
        [0, 1, 2].map(|i| at[i] as f32 + self.off[i] as f32 / OFF_Q)
    }

    /// On the ground with the feet past the block and moving on away from it: landed on its overhang
    /// (`LeapCtl::overhang`), not on the near edge.
    pub fn overhangs(&self) -> bool {
        self.has(ON_GROUND) && [0, 2].iter().any(|&i| (self.off[i] >= OFF_Q as i16 && self.vel[i] > 0) || (self.off[i] < 0 && self.vel[i] < 0))
    }

    /// Moving unlike `other` for the next leap's reach: over a tenth of a block apart, or 0.01 blocks a tick.
    pub fn unlike(&self, other: &Self) -> bool {
        let far = |a: i16, b: i16, most: f32| (f32::from(a) - f32::from(b)).abs() > most;
        [0, 2].iter().any(|&i| far(self.off[i], other.off[i], 0.1 * OFF_Q) || far(self.vel[i], other.vel[i], 0.01 * VEL_Q))
    }

    /// Blocks per tick.
    pub fn velocity(&self) -> Vec3 {
        self.vel.map(|v| v as f32 / VEL_Q)
    }

    pub fn has(&self, flag: u16) -> bool {
        self.flags & flag != 0
    }

    /// Moving like this at block `at`: what [`Sim::synth`] starts a simulation from.
    pub fn motion(&self, at: BlockPos) -> Motion {
        Motion {
            pos: self.feet(at),
            vel: self.velocity(),
            yaw: self.yaw_q as f32 / YAW_Q,
            on_ground: self.has(ON_GROUND),
            sprinting: self.has(SPRINTING),
            sneaking: self.has(SNEAKING),
            pressing_jump: self.has(PRESSING_JUMP),
            sprint_blocked: self.has(STALLED),
            jump_delay: ((self.flags >> DELAY_SHIFT) & 0xF) as u8,
        }
    }

    /// A fresh simulation moving like this at block `at`, with `base`'s attributes ([`Sim::synth`]).
    pub fn synth<S: Sim>(&self, at: BlockPos, base: &S) -> S {
        base.synth(&self.motion(at))
    }
}
