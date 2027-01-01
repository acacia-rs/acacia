//! Solving a leap by rollout: the jump timing, coast and takeoff yaw that land it in fewest ticks without
//! a hazard, ceiling or hard fall, and for `Human` under every perturbation of the profile. The planner
//! solves from a node's momentum, the follower again from the live state when a leap drifts.

use acacia_physics::BlockPos;

use super::control::{Controller, centre};
use super::leap::{JumpAt, LeapCtl, Neo};
use super::profile::{Aim, MovementProfile};
use super::rollout::{self, Body};
use super::shape::{NEO_EARLY, NEO_VIAS};
pub(crate) use super::shape::{STRAIGHT, Shape};
use crate::movement::{Controls, Motion, Sim, StepIn};

/// Backstop for a rollout; every controller gives up long before.
const ROLLOUT_CAP: u32 = 200;
/// Last tick a jump is tried on; later ones have run off any edge.
pub(super) const MAX_TAKEOFF: u8 = 12;
/// Latest coast tried on an overshoot (air ticks before letting go of forward).
pub(super) const MAX_COAST: u8 = 8;
/// Falls up to 3 blocks do no damage.
const MAX_SAFE_FALL: f32 = 3.0;
/// Most a fall of under 5 blocks drops in one tick: the landing tick's drop is not counted as fallen.
const LAST_TICK_FALL: f32 = 0.8;
/// Least gain (blocks along the leap) for which the farthest landing is offered besides the fastest.
const FAR_GAIN: f32 = 0.15;
/// Seed of the planned aim's jitter stream.
pub(crate) const AIM_SEED: u64 = 0x5eed;

/// Why a solve found no leap: every jump fell short (so farther targets on the line will too), or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Miss {
    Short,
    Other,
}

#[derive(Clone)]
pub(crate) struct Solved {
    /// Not yet started.
    pub ctl: LeapCtl,
    /// Worst ticks over the perturbations.
    pub ticks: u32,
    /// Least distance from the landing feet to an unsafe side of the target cell (0.5 if none is).
    pub margin: f32,
    /// Where the nominal run ends.
    pub end: Motion,
    /// A slower leap landing farther along ([`Shape::far`]).
    pub far: Option<Box<Solved>>,
}

pub(crate) struct Solver<'a, W: ?Sized> {
    pub w: &'a W,
    /// Cells the body must not touch.
    pub avoid: &'a dyn Fn(BlockPos) -> bool,
    /// Clearance kept from avoided cells.
    pub pad: f32,
    /// Landing in this cell instead would do as well (a floor at the same level).
    pub safe: &'a dyn Fn(BlockPos) -> bool,
    pub profile: MovementProfile,
    /// Check the profile's perturbations (planning); off when re-solving live.
    pub perturb: bool,
    /// Controls held before the first tick (a leap leaves the yaw alone in the air).
    pub held: Controls,
    pub rollouts: u32,
    /// Ticks simulated.
    pub ticks: u64,
    /// Ticks it may simulate: callers check [`Solver::spent`] between moves.
    pub budget: u64,
    /// A rollout was skipped for want of budget ([`Solver::affords`]).
    pub starved: bool,
    /// The run-up of a leap that fell short is backed up for instead of hopped (`Solver::backed`).
    pub backs: bool,
    /// Index of the perturbation that last failed a judgement.
    pub(super) fails_first: usize,
}

pub(super) struct Attempt<S> {
    /// The controller as it started.
    pub ctl: LeapCtl,
    pub takeoff: Option<u16>,
    pub bodies: Vec<Body>,
    /// The simulation as the run left it: the next move's start.
    pub end: S,
    pub clean: bool,
}

impl<S> Attempt<S> {
    pub fn last(&self) -> Body {
        self.bodies[self.bodies.len() - 1]
    }

    pub fn ticks(&self) -> u32 {
        self.bodies.len() as u32 - 1
    }
}

impl<'a, W: ?Sized> Solver<'a, W> {
    pub fn new(w: &'a W, avoid: &'a dyn Fn(BlockPos) -> bool, safe: &'a dyn Fn(BlockPos) -> bool, profile: MovementProfile, perturb: bool, held: Controls) -> Self {
        Self { w, avoid, pad: profile.hazard_pad(), safe, profile, perturb, held, rollouts: 0, ticks: 0, budget: u64::MAX, starved: false, backs: false, fails_first: 0 }
    }

    pub fn spent(&self) -> bool {
        self.ticks >= self.budget
    }

    /// A rollout of up to `n` more ticks stays within the budget (a hard cap, unlike [`Solver::spent`]).
    pub fn affords(&mut self, n: u64) -> bool {
        let fits = self.ticks + n <= self.budget;
        self.starved |= !fits;
        fits
    }
}

impl<W: ?Sized> Solver<'_, W> {
    /// Runs `ctl` from `start` (until it ends itself): its bodies, end state, and whether it finished cleanly.
    pub fn run<S: StepIn<W>>(&mut self, start: &S, ctl: &mut impl Controller, wet: bool) -> (Vec<Body>, S, bool) {
        let mut r = start.clone();
        let trace = rollout::run(&mut r, ctl, self.held, ROLLOUT_CAP, self.w);
        (self.rollouts, self.ticks) = (self.rollouts + 1, self.ticks + u64::from(trace.ticks));
        let clean = trace.landed && self.clean(&trace.bodies, wet);
        (trace.bodies, r, clean)
    }

    pub(super) fn attempt<S: StepIn<W>>(&mut self, start: &S, ctl: LeapCtl) -> Attempt<S> {
        let mut running = ctl;
        // A caught ladder or vine ends the fall like water.
        let (bodies, end, clean) = self.run(start, &mut running, ctl.wet || ctl.climb);
        Attempt { ctl, takeoff: running.takeoff(), bodies, end, clean }
    }

    /// No wall bump on the ground or rising, no hard fall into a dry landing, nothing avoided touched. A ceiling
    /// bump is fine: a head-hitter lands sooner, as predicted.
    pub(super) fn clean(&self, bodies: &[Body], wet: bool) -> bool {
        bodies.iter().all(|b| !(b.h_collision && (b.on_ground || b.vel[1] >= 0.0)) && (wet || b.fall <= MAX_SAFE_FALL) && !self.touches(b))
    }

    /// Distance from the landing feet `b` to the nearest side of `target`'s cell with no safe cell beyond it.
    pub(super) fn margin(&self, b: &Body, target: BlockPos) -> f32 {
        let (x, z) = (b.pos[0] - target[0] as f32, b.pos[2] - target[2] as f32);
        let sides = [(x, -1, 0), (1.0 - x, 1, 0), (z, 0, -1), (1.0 - z, 0, 1)];
        let unsafe_sides = sides.into_iter().filter(|&(_, dx, dz)| !(self.safe)([target[0] + dx, target[1], target[2] + dz]));
        unsafe_sides.map(|(d, ..)| d).fold(0.5, f32::min)
    }

    fn touches(&self, b: &Body) -> bool {
        let r = 0.3 + self.pad;
        // No pad below the feet: a leap over lava level with the floor passes above it.
        let lo = [b.pos[0] - r, b.pos[1], b.pos[2] - r].map(|v| v.floor() as i32);
        let hi = [b.pos[0] + r, b.pos[1] + 1.8 + self.pad, b.pos[2] + r].map(|v| v.floor() as i32);
        (lo[0]..=hi[0]).any(|x| (lo[1]..=hi[1]).any(|y| (lo[2]..=hi[2]).any(|z| (self.avoid)([x, y, z]))))
    }

    /// The fastest clean leap from `start` to the cell `target` (feet `feet`, water if `wet`).
    pub fn solve<S: StepIn<W>>(&mut self, start: &S, target: BlockPos, feet: f32, wet: bool, shape: Shape) -> Result<Solved, Miss> {
        let (mut best, mut short): (Option<Solved>, bool) = (None, true);
        let mut settle = |this: &mut Self, a: Attempt<S>| match this.land(start, a) {
            Ok(mut a) => {
                short = false;
                a.ctl = a.ctl.anchored(&a.bodies, a.takeoff);
                this.judge(start, a)
            }
            Err(s) => {
                short &= s;
                None
            }
        };
        let jumps = wet || shape.climb || !falls_too_far(start, feet);
        let ([tx, tz], [sx, _, sz]) = (centre(target), start.body().pos);
        let len = (tx - sx).hypot(tz - sz).max(1e-3);
        let along = |s: &Solved| ((s.end.pos[0] - sx) * (tx - sx) + (s.end.pos[2] - sz) * (tz - sz)) / len;
        let mut far: Option<(f32, Solved)> = None;
        let variants: Vec<(f32, Option<Neo>)> = match shape.neo {
            Some(n) => NEO_VIAS.iter().map(|&(ahead, lean, out, past)| (0.0, Some(Neo { ahead, lean, out, past, ..n }))).collect(),
            None => shape.yaws.iter().map(|&y| (y, None)).collect(),
        };
        for (yaw, neo) in variants {
            let mut ctl = LeapCtl::new(target, feet, JumpAt::Never, None, Aim::new(self.profile, AIM_SEED));
            (ctl.wet, ctl.climb, ctl.yaw_off, ctl.air_aim, ctl.neo, ctl.overhang) = (wet, shape.climb, yaw, shape.air_aim, neo, shape.far);
            if neo.is_some() {
                // Only takeoffs at the wall clear its corner (`tests::neos`); earlier ones leave a Human's late jump room.
                ctl.jump = JumpAt::Edge;
                let a = self.attempt(start, ctl);
                let Some(edge) = a.takeoff else { continue };
                keep_faster(&mut best, settle(self, a));
                for k in (edge.saturating_sub(NEO_EARLY)..edge).rev() {
                    let mut c = ctl;
                    c.jump = JumpAt::Tick(k as u8);
                    let a = self.attempt(start, c);
                    keep_faster(&mut best, settle(self, a));
                }
                continue;
            }
            // The air time barely depends on the takeoff, so the earliest takeoff that lands is the fastest. The
            // later ones that land go on to the farthest ([`Shape::far`]).
            let (mut jumped, mut last) = (None, None);
            let reaching = if jumps { self.first_reaching(start, ctl) } else { None };
            let (first, mut known) = reaching.unwrap_or((MAX_TAKEOFF + 1, None));
            for k in first..=MAX_TAKEOFF {
                let mut c = ctl;
                c.jump = JumpAt::Tick(k);
                let a = known.take().unwrap_or_else(|| self.attempt(start, c));
                // A jump due after the edge never comes: the later ones neither.
                let Some(takeoff) = a.takeoff else { break };
                if last.replace(takeoff) == Some(takeoff) {
                    continue;
                }
                let Some(s) = settle(self, a) else { continue };
                if jumped.is_none() {
                    jumped = Some(s);
                    if !shape.far {
                        break;
                    }
                } else if far.as_ref().is_none_or(|(d, _)| along(&s) > *d) {
                    far = Some((along(&s), s));
                }
            }
            let dropped = if shape.drop {
                let a = self.attempt(start, ctl);
                settle(self, a)
            } else {
                None
            };
            keep_faster(&mut best, jumped);
            keep_faster(&mut best, dropped);
        }
        // No plain jump lands: one from nearer the edge may, and where all fell short, one off a hopped run-up takes off
        // faster. Planning only: the hops' phase search costs most of a follower tick's budget.
        // TODO: for Human too, once a hop-speed landing is followed safely (it ran off a two-cell pad, `tests::corner_runs`).
        if self.perturb && !self.backs && self.profile == MovementProfile::Optimal && best.is_none() && jumps && shape.neo.is_none() && shape.yaws.len() == 1 {
            let mut ctl = LeapCtl::new(target, feet, JumpAt::Never, None, Aim::new(self.profile, AIM_SEED));
            (ctl.wet, ctl.climb) = (wet, shape.climb);
            let mut strided = ctl;
            strided.overhang = shape.far;
            if short {
                keep_faster(&mut best, self.hopped(start, ctl));
            }
            keep_faster(&mut best, self.strided(start, strided));
        }
        if let (Some(b), Some((d, f))) = (&mut best, far) {
            if d >= along(b) + FAR_GAIN {
                b.far = Some(Box::new(f));
            }
        }
        best.ok_or(if short { Miss::Short } else { Miss::Other })
    }

    /// A sprint-jump from `start` at once toward `aim_at`: where it comes down (no cell is required), and when.
    pub fn hop_landing<S: StepIn<W>>(&mut self, start: &S, aim_at: BlockPos, feet: f32) -> (Body, u32) {
        let ctl = LeapCtl::new(aim_at, feet, JumpAt::Tick(0), None, Aim::new(self.profile, AIM_SEED));
        let a = self.attempt(start, ctl);
        (a.last(), a.ticks())
    }

    /// A sprint-jump from `start` at once into `target`'s cell (or beside it, on the level), judged like any leap.
    pub fn hop<S: StepIn<W>>(&mut self, start: &S, target: BlockPos, feet: f32) -> Option<Solved> {
        let mut ctl = LeapCtl::new(target, feet, JumpAt::Tick(0), None, Aim::new(self.profile, AIM_SEED));
        ctl.slack = true;
        let a = self.attempt(start, ctl);
        if a.clean { self.judge(start, a) } else { None }
    }
}

/// Replaces `best` with `s` if it lands sooner, or as soon with more margin.
fn keep_faster(best: &mut Option<Solved>, s: Option<Solved>) {
    if let Some(s) = s {
        if best.as_ref().is_none_or(|b| (s.ticks, -s.margin) < (b.ticks, -b.margin)) {
            *best = Some(s);
        }
    }
}

/// Any jump from `start` down to a dry floor at `feet` counts over [`MAX_SAFE_FALL`] fallen from its apex before
/// it lands (a jumped down-3: 4.25 less the landing tick's ≤ 0.8), so only running off the edge can land there.
/// Not under effects that change the fall.
fn falls_too_far<S: Sim>(start: &S, feet: f32) -> bool {
    !start.traits().altered_fall && start.body().pos[1] - feet + S::envelope().jump_rise - LAST_TICK_FALL > MAX_SAFE_FALL
}

