//! The tick-level leap search, for a leap no shape lands: a beam search over each tick's yaw, jump and coast
//! ([`Keys`]), every probe one tick of the real simulation on from its parent. Probes still on the ground are ranked
//! by the way left to the target round what stands between ([`Detour`]); probes in the air by the way left from
//! where they would come down with the keys let go. The first tick any probe lands on is the fastest leap found.

use std::collections::BTreeMap;

use acacia_physics::BlockPos;

use super::control::{Controller, Phase, centre, yaw_to};
use super::detour::Detour;
use super::keys::{Key, Keys, MAX_KEYS};
use super::leap::{JumpAt, LeapCtl};
use super::profile::Aim;
use super::rollout::Body;
use super::solve::{AIM_SEED, Solved, Solver};
use crate::movement::{Controls, Envelope, Sim, StepIn};

/// Probes kept per tick, on the ground and in the air.
const GROUND_BEAM: usize = 10;
const AIR_BEAM: usize = 16;
/// Turns tried each tick, in key steps off the heading along the way round.
const GROUND_FAN: [i32; 5] = [0, 1, -1, 3, -3];
const AIR_FAN: [i32; 9] = [0, 2, -2, 5, -5, 10, -10, 16, -16];
/// Lattice points along the way (half blocks) the heading looks ahead.
const CARROT: usize = 4;
/// Ticks of its velocity a ground probe is ranked ahead of where it stands: speed along the way counts.
const LEAD: f32 = 4.0;
/// Horizontal speed kept per tick in the air, for ranking only.
const AIR_KEEP: f32 = 0.91;
/// Speed (blocks per tick) a tick of sprinting adds in the air, and the share of what that could move a landing by
/// that the ranking counts on; for ranking only.
const AIR_PUSH: f32 = 0.026;
const STEER_TRUST: f32 = 0.7;
/// Blocks of way a probe flying at a wall is ranked behind one as near that is not.
const BUMPED: f32 = 1.0;
/// Landings of the first tick that has any put to the profile's perturbations.
const JUDGED: usize = 4;
/// Probes this alike are one (blocks, blocks per tick).
const SAME_POS: f32 = 0.125;
const SAME_VEL: f32 = 0.025;
const SAME_SPOT: f32 = 0.25;
/// Clearance (blocks) a probe keeps from what it goes round.
const GRAZE: f32 = 0.03;

struct Probe<S> {
    sim: S,
    ctl: LeapCtl,
    held: Controls,
    body: Body,
    /// Blocks of way left; less is better.
    rank: f32,
}

/// The way left from where `b` comes down to `feet` with the keys let go, or from where that flight meets a wall
/// (and then [`BUMPED`] more): a probe flying at a wall is no nearer for the target lying behind it.
fn left_coming_down(b: &Body, feet: f32, target: BlockPos, e: &Envelope, field: &Detour) -> Option<f32> {
    let ([mut x, mut y, mut z], [mut vx, mut vy, mut vz]) = (b.pos, b.vel);
    let rel = |x: f32, z: f32| [x - target[0] as f32, z - target[2] as f32];
    // Blocks the keys can still move the landing by: each tick's push, carried over the ticks after it.
    let (mut carry, mut steer) = (0.0, 0.0);
    for _ in 0..MAX_KEYS {
        if vy <= 0.0 && y <= feet {
            break;
        }
        if field.hits(rel(x + vx, z + vz), GRAZE) {
            return field.left(rel(x, z)).map(|d| d + BUMPED);
        }
        (x, y, z) = (x + vx, y + vy, z + vz);
        (vx, vy, vz) = (vx * AIR_KEEP, (vy - e.gravity.abs()) * e.air_drag, vz * AIR_KEEP);
        carry = carry * AIR_KEEP + AIR_PUSH;
        steer += carry;
    }
    // A landing still within the keys' say ranks by a tenth of its way: early jumps are not crowded out by late ones.
    field.left(rel(x, z)).map(|d| (d - STEER_TRUST * steer).max(0.0) + 0.1 * d)
}

impl<W: ?Sized> Solver<'_, W> {
    /// The fastest leap from `start` into `target` (dry, feet at `feet`) the search finds, judged like any leap;
    /// `field` holds the ways to the target's cell.
    pub(super) fn keyed<S: StepIn<W>>(&mut self, start: &S, target: BlockPos, feet: f32, field: &Detour) -> Option<Solved> {
        let rel = |p: [f32; 2]| [p[0] - target[0] as f32, p[1] - target[2] as f32];
        let mut first = LeapCtl::new(target, feet, JumpAt::Never, None, Aim::new(self.profile, AIM_SEED));
        // Down with the box over the target's block counts, as a neo's edge landing: right behind a wall is no room to turn in.
        (first.keys, first.overhang) = (Some(Keys::NONE), true);
        let mut beams = [vec![Probe { sim: start.clone(), ctl: first, held: self.held, body: start.body(), rank: 0.0 }], Vec::new()];
        self.rollouts += 1;
        for _ in 0..MAX_KEYS {
            // Ordered maps: the beam must not depend on a hash seed.
            let (mut next, mut landed): ([BTreeMap<[i32; 5], Probe<S>>; 2], Vec<(f32, Keys)>) = Default::default();
            for (probes, fan) in beams.iter().zip([&GROUND_FAN[..], &AIR_FAN[..]]) {
                for p in probes {
                    let at = [p.body.pos[0], p.body.pos[2]];
                    let Some(carrot) = field.toward(rel(at), CARROT) else { continue };
                    let heading = yaw_to(&p.body, [carrot[0] + target[0] as f32, carrot[1] + target[2] as f32]) - yaw_to(&p.body, centre(target));
                    let base = Key::turn_of((heading + 180.0).rem_euclid(360.0) - 180.0);
                    let grounded = p.body.on_ground;
                    let turns = fan.iter().flat_map(|&d| [Some(Key::new(base + d, false, false)), grounded.then(|| Key::new(base + d, true, false))]);
                    for key in turns.flatten().chain((!grounded).then(|| Key::new(base, false, true))) {
                        if !self.affords(1) {
                            return None;
                        }
                        let (mut ctl, mut held) = (p.ctl, p.held);
                        ctl.keys = ctl.keys.and_then(|k| k.with(key));
                        if ctl.keys.is_none() || ctl.step(&p.body, &mut |_| p.body, &mut held) != Phase::Going {
                            continue;
                        }
                        let mut sim = p.sim.clone();
                        sim.step(&held, self.w);
                        self.ticks += 1;
                        let body = sim.body();
                        let down = rel([body.pos[0], body.pos[2]]);
                        // Nothing grazed: a start a hair off the planned one would bump what this one slips past.
                        if !self.clean(std::slice::from_ref(&body), false) || field.hits(down, GRAZE) {
                            continue;
                        }
                        // What the controller makes of the new body: its verdict comes a tick after the key.
                        let (mut seen, mut unused) = (ctl, held);
                        match seen.step(&body, &mut |_| body, &mut unused) {
                            Phase::Done => landed.push((self.margin(&body, target), ctl.keys.unwrap_or(Keys::NONE))),
                            Phase::Failed => {}
                            Phase::Going => {
                                let ahead = if body.on_ground { field.left([down[0] + LEAD * body.vel[0], down[1] + LEAD * body.vel[2]]) } else { left_coming_down(&body, feet, target, S::envelope(), field) };
                                let Some(rank) = ahead.or_else(|| field.left(down).map(|d| d + BUMPED)) else { continue };
                                // On the ground one probe a place: the beam is to spread over takeoff spots.
                                let like = if body.on_ground { [body.pos[0] / SAME_SPOT, body.pos[2] / SAME_SPOT, 0.0, 0.0, 0.0] } else { [body.pos[0] / SAME_POS, body.pos[1] / SAME_POS, body.pos[2] / SAME_POS, body.vel[0] / SAME_VEL, body.vel[2] / SAME_VEL] };
                                let like = like.map(|v| v.round() as i32);
                                let slot = &mut next[usize::from(!body.on_ground)];
                                if slot.get(&like).is_none_or(|q| rank < q.rank) {
                                    slot.insert(like, Probe { sim, ctl, held, body, rank });
                                }
                            }
                        }
                    }
                }
            }
            landed.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (_, keys) in landed.into_iter().take(JUDGED) {
                let mut ctl = first;
                ctl.keys = Some(keys);
                let a = self.attempt(start, ctl);
                if let Some(s) = a.clean.then(|| self.judge(start, a)).flatten() {
                    return Some(s);
                }
            }
            for (beam, (found, width)) in beams.iter_mut().zip(next.into_iter().zip([GROUND_BEAM, AIR_BEAM])) {
                *beam = found.into_values().collect();
                beam.sort_by(|a, b| a.rank.total_cmp(&b.rank));
                beam.truncate(width);
            }
            if beams.iter().all(Vec::is_empty) {
                break;
            }
        }
        None
    }
}
