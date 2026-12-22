//! Solving a bent leap ([`Bend`]): both its arcs by arithmetic from each tick of a sprinted run-up, the earliest that
//! lands safely checked by one rollout of the whole.

use acacia_physics::BlockPos;

use super::bend::{Bend, Leg, Push};
use super::control::{Controller, Phase};
use super::leap::{JumpAt, LeapCtl, MAX_HOPPED_TICKS};
use super::profile::Aim;
use super::rollout;
use super::solve::{AIM_SEED, Attempt, Solved, Solver};
use super::takeoff::HOP_PHASES;
use crate::movement::StepIn;

/// Overlap (blocks) of the box on the landing block that is safe enough to stop looking, and the least worth a rollout.
const SAFE: f32 = 0.08;
const LEAST: f32 = 0.02;
/// How far (blocks) off the lane's middle, away from the target, the run-up is tried.
const LEANS: [f32; 3] = [0.0, 0.4, 0.75];

fn bending(mut ctl: LeapCtl, hops: Option<u8>, bend: Bend) -> LeapCtl {
    (ctl.hops, ctl.bend) = (hops, Some(bend));
    ctl
}

impl<W: ?Sized> Solver<'_, W> {
    /// The leap along `bend`'s lane and round its walls.
    pub(super) fn bent<S: StepIn<W>>(&mut self, start: &S, target: BlockPos, feet: f32, bend: Bend) -> Option<Solved> {
        let mut ctl = LeapCtl::new(target, feet, JumpAt::Never, None, Aim::new(self.profile, AIM_SEED));
        ctl.overhang = true;
        let mut best: Option<(f32, Attempt<S>)> = None;
        for lean in LEANS {
            ctl.bend = Some(bend.leaning(lean));
            if let Some(found) = self.earliest(start, ctl, 0..=HOP_PHASES).filter(|f| best.as_ref().is_none_or(|b| f.0 > b.0)) {
                let safe = found.0 >= SAFE;
                best = Some(found);
                if safe {
                    break;
                }
            }
        }
        self.judge(start, best?.1)
    }

    /// `ctl` hopping on the first of the ticks `hops` that lands safely, else the one landing best.
    fn earliest<S: StepIn<W>>(&mut self, start: &S, ctl: LeapCtl, hops: std::ops::RangeInclusive<u8>) -> Option<(f32, Attempt<S>)> {
        let (bend, mut best) = (ctl.bend?, None::<(f32, Attempt<S>)>);
        let (mut sim, mut running, mut held) = (start.clone(), bending(ctl, None, bend), self.held);
        self.rollouts += 1;
        for k in 0..=*hops.end() {
            let b = sim.body();
            if !b.on_ground {
                break;
            }
            let planned = if hops.contains(&k) { bend.plan(&b, ctl.target, 0, Push::of(&sim)) } else { None };
            if let Some((overlap, bend)) = planned.filter(|p| p.0 >= LEAST && best.as_ref().is_none_or(|b| p.0 > b.0)) {
                if !self.affords(u64::from(MAX_HOPPED_TICKS)) {
                    break;
                }
                let a = self.attempt(start, bending(ctl, Some(k), bend));
                if a.clean {
                    best = Some((overlap, a));
                    if overlap >= SAFE {
                        break;
                    }
                }
            }
            if running.step(&b, &mut |c| rollout::peek(&sim, c, self.w), &mut held) != Phase::Going {
                break;
            }
            sim.step(&held, self.w);
            self.ticks += 1;
        }
        best
    }

    /// A bent leap again from the live state: in the air the arcs left, on the ground another tick to hop on.
    pub(super) fn bent_again<S: StepIn<W>>(&mut self, ctl: &LeapCtl, live: &S) -> Option<Attempt<S>> {
        let (bend, b) = (ctl.bend?, live.body());
        if bend.leg != Leg::Run && !b.on_ground {
            // The controller counts the tick it is about to steer.
            let (_, bend) = bend.plan(&b, ctl.target, (ctl.air_ticks() + 1) as u8, Push::of(live))?;
            let a = self.attempt(live, bending(*ctl, ctl.hops, bend));
            return a.clean.then_some(a);
        }
        if bend.leg == Leg::Leap {
            return None;
        }
        if bend.leg == Leg::Hop {
            // Down between the two: the controller moves on to the leap this tick.
            let (_, bend) = Bend { leg: Leg::Leap, ..bend }.plan(&b, ctl.target, 0, Push::of(live))?;
            let a = self.attempt(live, bending(*ctl, ctl.hops, Bend { leg: Leg::Hop, ..bend }));
            return a.clean.then_some(a);
        }
        let left = (u16::from(ctl.hops?).saturating_sub(ctl.tick())) as u8;
        let mut fresh = LeapCtl::new(ctl.target, ctl.feet, JumpAt::Never, None, ctl.aim);
        (fresh.overhang, fresh.bend) = (true, Some(Bend { leg: Leg::Run, ..bend }));
        self.earliest(live, fresh, left.saturating_sub(1)..=left + 1).map(|(_, a)| a)
    }
}
