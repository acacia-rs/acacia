//! The leap controller: sprint at a target cell, jump and land standing in it (or fall into its water).

use acacia_physics::BlockPos;

use super::bend::{Bend, Leg};
use super::control::{Controller, LAND_EPS, Phase, centre, standing_on, yaw_to};
use super::keys::{Key, Keys};
use super::profile::Aim;
use super::rollout::Body;
use crate::movement::Controls;

/// Ticks a leap may take, run-up included.
pub(crate) const MAX_LEAP_TICKS: u16 = 40;
/// Ticks a leap off a hopped run-up ([`LeapCtl::hops`]) may take.
pub(super) const MAX_HOPPED_TICKS: u16 = 64;
/// Below the target's floor by this much, a leap has failed.
const FELL: f32 = 1.5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum JumpAt {
    /// On the last tick walking on would still be on the ground.
    Edge,
    /// On the move's k-th tick (0 = first), or the first one on the ground after it.
    Tick(u8),
    /// Once this far (blocks) along the move from where it started.
    Along(f32),
    /// Once the feet are this near (blocks, horizontally) the target's centre: a planned takeoff kept as a place, which
    /// a start running faster or slower than planned still reaches ([`LeapCtl::anchored`]).
    Within(f32),
    /// Never: run off the edge and drop.
    Never,
}

/// What a landing planned from a rounded momentum may be off by (blocks): without it a bot down a hair short of the
/// planned takeoff runs on for a tick.
const ROUNDED: f32 = 0.004;

/// A neo's steering, kept relative to the target cell (so a shifted leap keeps it), in lane coordinates from the
/// start cell's centre. It chases a carrot `ahead` along the lane: on the ground on the run line `lean` across, near
/// the floor's side edge; in the air on a line `out` clear of the wall's side; and once the feet are `past` clear of
/// the wall's far face, the target itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Neo {
    /// Unit cell steps: along the lane, and across it to the open side.
    pub lane: (i8, i8),
    pub side: (i8, i8),
    /// Cells from the start to the target along the lane, and across it to the open side.
    pub reach: u8,
    pub across: i8,
    /// The first and last wall cells along the lane (cells from the start).
    pub wall: (u8, u8),
    pub ahead: f32,
    pub lean: f32,
    pub out: f32,
    pub past: f32,
}

/// Half the player's width: the feet this far from a face put the box against it.
const HALF_WIDTH: f32 = 0.3;

impl Neo {
    /// Where to look from `b`, in world xz.
    fn aim(&self, b: &Body, target: BlockPos) -> [f32; 2] {
        let [tx, tz] = centre(target);
        let (l, s) = ([f32::from(self.lane.0), f32::from(self.lane.1)], [f32::from(self.side.0), f32::from(self.side.1)]);
        let (reach, across) = (f32::from(self.reach), f32::from(self.across));
        let start = [tx - l[0] * reach - s[0] * across, tz - l[1] * reach - s[1] * across];
        let along = (b.pos[0] - start[0]) * l[0] + (b.pos[2] - start[1]) * l[1];
        if along >= f32::from(self.wall.1) + 0.5 + HALF_WIDTH + self.past {
            return [tx, tz];
        }
        let across = if b.on_ground { self.lean } else { 0.5 + HALF_WIDTH + self.out };
        let a = along + self.ahead;
        [start[0] + l[0] * a + s[0] * across, start[1] + l[1] * a + s[1] * across]
    }

    /// Down on the target's floor with the box over its block's edge (the feet beyond the cell): walk in.
    fn on_edge(b: &Body, target: BlockPos, feet: f32) -> bool {
        let [tx, tz] = centre(target);
        b.on_ground && (b.pos[1] - feet).abs() < LAND_EPS && (b.pos[0] - tx).abs() < 0.8 && (b.pos[2] - tz).abs() < 0.8
    }

}

/// Sprints at `target`, jumps and lands standing in its cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LeapCtl {
    pub target: BlockPos,
    /// Feet height standing on the target.
    pub feet: f32,
    /// The target is water: done once the feet are in its cell.
    pub wet: bool,
    /// The target is a ladder or vine: done once the feet are in its cell, caught on it.
    pub climb: bool,
    pub jump: JumpAt,
    /// Let go of forward after this many ticks in the air.
    pub coast: Option<u8>,
    /// Degrees added to the line at the target while on the ground: the takeoff yaw.
    pub yaw_off: f32,
    /// Keep turning at the target in the air (until coasting).
    pub air_aim: bool,
    /// Round a wall's end instead of straight at the target.
    pub neo: Option<Neo>,
    /// A hop on flat ground: coming down beside the target at its level is as good.
    pub slack: bool,
    /// Down at the target's floor height with the box over its cell counts, the feet past it: a full-speed landing on
    /// the front edge of a one-block stone ([`Shape::far`](super::shape::Shape::far)).
    pub overhang: bool,
    /// Sprint-jump along the run-up from this tick on, each landing short of the target going straight into the next
    /// jump: the one that crosses takes off at hop speed (`Solver::hopped` searches the tick that puts it at the edge).
    pub hops: Option<u8>,
    /// The yaw, jump and coast of every tick, for a leap no shape lands (`Solver::keyed`).
    pub keys: Option<Keys>,
    /// Walk backwards for this many ticks first (or to the floor's back edge): the run-up of a leap from where the
    /// bot stopped (`Solver::backed`). They count in no tick of the leap.
    pub back: u8,
    /// Walk instead of sprinting for this many ticks first: it shifts where every later step falls, and so how near
    /// the edge the last one is (`Solver::strided`).
    pub walks: u8,
    /// Off the one hop of the run-up, bend round a pillar beside the lane (`Solver::bent`).
    pub bend: Option<Bend>,
    pub aim: Aim,
    backed: u8,
    t: u16,
    air: u16,
    grounded: bool,
    jumped: bool,
    origin: Option<[f32; 2]>,
    takeoff: Option<u16>,
}

impl LeapCtl {
    pub fn new(target: BlockPos, feet: f32, jump: JumpAt, coast: Option<u8>, aim: Aim) -> Self {
        let (t, air, grounded, jumped, origin, takeoff) = (0, 0, false, false, None, None);
        Self { target, feet, wet: false, climb: false, jump, coast, yaw_off: 0.0, air_aim: false, neo: None, slack: false, overhang: false, hops: None, keys: None, back: 0, walks: 0, bend: None, aim, backed: 0, t, air, grounded, jumped, origin, takeoff }
    }

    /// The tick the jump was pressed on, once it was.
    pub fn takeoff(&self) -> Option<u16> {
        self.takeoff
    }

    /// Ticks it has run.
    pub fn tick(&self) -> u16 {
        self.t
    }

    /// Left the ground since the move started.
    pub fn airborne(&self) -> bool {
        self.air > 0
    }

    /// Ticks off the ground so far.
    pub fn air_ticks(&self) -> u16 {
        self.air
    }

    fn landed(&self, b: &Body) -> bool {
        if self.wet {
            return b.cell() == [self.target[0], self.target[2]] && b.pos[1] < (self.target[1] + 1) as f32;
        }
        if self.climb {
            return b.cell() == [self.target[0], self.target[2]] && b.pos[1].floor() as i32 == self.target[1];
        }
        if self.slack {
            let [x, z] = b.cell();
            return b.on_ground && (b.pos[1] - self.feet).abs() < LAND_EPS && (x - self.target[0]).abs() <= 1 && (z - self.target[2]).abs() <= 1;
        }
        if self.overhang && b.on_ground && (b.pos[1] - self.feet).abs() < LAND_EPS {
            let over = |v: f32, lo: i32| v + HALF_WIDTH > lo as f32 && v - HALF_WIDTH < (lo + 1) as f32;
            return over(b.pos[0], self.target[0]) && over(b.pos[2], self.target[2]);
        }
        standing_on(b, self.target, self.feet)
    }

    fn to_target(&self, b: &Body) -> f32 {
        let [tx, tz] = centre(self.target);
        (b.pos[0] - tx).hypot(b.pos[2] - tz)
    }

    /// A tick takeoff (on `takeoff` of the run `bodies`) as the place it happened ([`JumpAt::Within`]), when the run
    /// was on no ground as near before it, so the same run results.
    pub fn anchored(mut self, bodies: &[Body], takeoff: Option<u16>) -> Self {
        let (JumpAt::Tick(_), Some(t)) = (self.jump, takeoff) else { return self };
        let d = self.to_target(&bodies[usize::from(t)]) + ROUNDED;
        if bodies[..usize::from(t)].iter().all(|b| !b.on_ground || self.to_target(b) > d) {
            self.jump = JumpAt::Within(d);
        }
        self
    }

    fn along(&self, origin: [f32; 2], b: &Body) -> f32 {
        let [tx, tz] = centre(self.target);
        let (sx, sz) = (tx - origin[0], tz - origin[1]);
        ((b.pos[0] - origin[0]) * sx + (b.pos[2] - origin[1]) * sz) / sx.hypot(sz).max(1e-3)
    }
}

impl Controller for LeapCtl {
    fn step(&mut self, b: &Body, peek: &mut dyn FnMut(&Controls) -> Body, c: &mut Controls) -> Phase {
        if self.backed < self.back {
            self.backed += 1;
            (c.strafe, c.sneak, c.jump, c.pitch, c.forward, c.sprint) = (0.0, false, false, 0.0, -1.0, false);
            c.yaw = self.aim.turn(b.yaw, yaw_to(b, centre(self.target)));
            if !peek(c).on_ground {
                (c.forward, self.backed) = (0.0, self.back);
            }
            return Phase::Going;
        }
        let origin = *self.origin.get_or_insert([b.pos[0], b.pos[2]]);
        if self.air > 0 && self.landed(b) {
            return Phase::Done;
        }
        if self.neo.is_some() && self.air > 0 && Neo::on_edge(b, self.target, self.feet) && self.t < MAX_LEAP_TICKS {
            self.t += 1;
            (c.strafe, c.sneak, c.jump, c.pitch, c.forward, c.sprint) = (0.0, false, false, 0.0, 1.0, false);
            c.yaw = self.aim.turn(b.yaw, yaw_to(b, centre(self.target)));
            return Phase::Going;
        }
        // Landed elsewhere, or a jump pressed on the ground did not lift off.
        if b.on_ground && (self.air > 0 || self.jumped) {
            if self.hops.is_none() || self.bend.is_some_and(|b| b.leg == Leg::Leap) {
                return Phase::Failed;
            }
            (self.air, self.jumped) = (0, false);
        }
        let cap = if self.hops.is_some() { MAX_HOPPED_TICKS } else { MAX_LEAP_TICKS };
        if self.t >= cap || b.pos[1] < self.feet - FELL {
            return Phase::Failed;
        }
        // Falling below a dry target's floor in the air, it can no longer be reached (a hop of a run-up comes down
        // below a higher one).
        if !self.wet && self.hops.is_none() && self.air > 0 && b.vel[1] < 0.0 && b.pos[1] < self.feet - LAND_EPS {
            return Phase::Failed;
        }
        let tick = self.t;
        self.t += 1;
        // Air before the first ground contact (a start still settling) is no leap.
        self.grounded |= b.on_ground;
        if !b.on_ground && self.grounded {
            self.air += 1;
        }
        (c.strafe, c.sneak, c.jump, c.pitch) = (0.0, false, false, 0.0);
        let key = self.keys.map(|k| k.get(tick));
        let coasting = self.coast.is_some_and(|k| self.air >= u16::from(k)) || key.is_some_and(Key::coast);
        if let Some(neo) = self.neo {
            if b.on_ground || !coasting {
                c.yaw = self.aim.turn(b.yaw, yaw_to(b, neo.aim(b, self.target)));
            }
        } else if let Some(bend) = &mut self.bend {
            let due = self.hops.is_some_and(|k| tick >= u16::from(k));
            let yaw = if b.on_ground { bend.ground(b, self.target, due) } else { bend.air(self.air) };
            c.yaw = self.aim.turn(b.yaw, yaw);
        } else if let Some(k) = key {
            c.yaw = self.aim.turn(b.yaw, yaw_to(b, centre(self.target)) + k.yaw_off());
        } else if b.on_ground {
            c.yaw = self.aim.turn(b.yaw, yaw_to(b, centre(self.target)) + self.yaw_off);
        } else if self.air_aim && !coasting {
            c.yaw = self.aim.turn(b.yaw, yaw_to(b, centre(self.target)));
        }
        (c.forward, c.sprint) = if coasting { (0.0, false) } else { (1.0, !b.on_ground || tick >= u16::from(self.walks)) };
        if b.on_ground {
            c.jump = match self.jump {
                // A neo's edge is also the wall it runs along to: jump before the box meets its near face.
                JumpAt::Edge => {
                    let next = peek(c);
                    !next.on_ground || (self.neo.is_some() && next.h_collision)
                }
                JumpAt::Tick(k) => tick >= u16::from(k),
                JumpAt::Along(x) => self.along(origin, b) >= x,
                JumpAt::Within(d) => self.to_target(b) <= d,
                JumpAt::Never => false,
            } || self.hops.is_some_and(|k| tick >= u16::from(k))
                || key.is_some_and(Key::jump);
            if c.jump {
                (self.jumped, self.takeoff) = (true, Some(tick));
            }
        }
        Phase::Going
    }
}
