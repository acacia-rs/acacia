//! Re-solving a leap live, for the follower: from the state the bot is really in, not the planned one, within
//! the follower's per-tick rollout budget ([`Spend`]).

use acacia_physics::Vec3;

use super::backup::BACKS;
use super::leap::{JumpAt, LeapCtl, MAX_HOPPED_TICKS, MAX_LEAP_TICKS};
use super::takeoff::{HOP_PHASES, MAX_WALKS};
use super::rollout::Spend;
use super::shape::{CORNER, NEO_EARLY, STRAIGHT, WIDE};
use super::solve::{Attempt, MAX_COAST, MAX_TAKEOFF, Solver};
use crate::movement::StepIn;

/// Rollouts a takeoff bisection or a coast search may run (1 + log2 of the range, rounded up, plus slack).
const SEARCH_ROLLOUTS: u64 = 6;
/// Arriving this near the planned velocity (1/100 blocks/tick) ends the search.
const CLOSE_ENOUGH: u32 = 3;
/// Degrees round an off-line leap's planned takeoff yaw tried first: a corner's landing window is a degree or two
/// wide, finer than the fans (`tests::keyed`).
/// Key steps a keyed leap that drifted is turned by, tried in order.
const KEY_TURNS: [i32; 4] = [1, -1, 2, -2];
const NEAR: [f32; 12] = [0.5, -0.5, 1.0, -1.0, 1.5, -1.5, 2.0, -2.0, 3.0, -3.0, 4.0, -4.0];

/// The (takeoff yaw, air aim) pairs a live re-solve of `l` tries, in groups tried in order until one lands: as
/// planned and round an off-line plan's yaw, straight, then the wide and corner fans. A neo or an airborne leap keeps
/// its own.
pub(crate) fn retry_yaws(l: &LeapCtl) -> Vec<Vec<(f32, bool)>> {
    let mut planned = vec![(l.yaw_off, l.air_aim)];
    if l.neo.is_some() || l.hops.is_some() || l.keys.is_some() || l.back > 0 || l.walks > 0 || l.bend.is_some() || l.airborne() {
        return vec![planned];
    }
    if l.yaw_off != 0.0 || l.air_aim {
        planned.extend(NEAR.map(|d| (l.yaw_off + d, l.air_aim)));
    }
    let mut groups = vec![planned];
    for (shape, air_aim) in [(STRAIGHT, false), (WIDE, true), (CORNER, true)] {
        let group: Vec<_> = shape.yaws.iter().map(|&y| (y, air_aim)).filter(|y| !groups.iter().flatten().any(|g| g == y)).collect();
        if !group.is_empty() {
            groups.push(group);
        }
    }
    groups
}

impl<W: ?Sized> Solver<'_, W> {
    /// A leap that drifted, solved again from the live state: an airborne one by its coast, else per (takeoff yaw,
    /// air aim) of `yaws` in order by takeoff (earliest reaching one first, by bisection) and coast. The landing
    /// arriving nearest the planned horizontal velocity `want` (if any) wins, then the fastest, so the moves after
    /// it still start as planned. Within the budget only: the best landing found before it ran out.
    pub(super) fn retry<S: StepIn<W>>(&mut self, ctl: &LeapCtl, live: &S, yaws: &[(f32, bool)], want: Option<Vec3>) -> Option<Attempt<S>> {
        if ctl.bend.is_some() {
            return self.bent_again(ctl, live);
        }
        let off = |v: Vec3| want.map_or(0, |w| ((v[0] - w[0]).hypot(v[2] - w[2]) * 100.0).round() as u32);
        let mut best: Option<((u32, u32), Attempt<S>)> = None;
        let mut keep = |a: Attempt<S>| {
            let key = (off(a.last().vel), a.ticks());
            let close = key.0 <= CLOSE_ENOUGH;
            if best.as_ref().is_none_or(|b| key < b.0) {
                best = Some((key, a));
            }
            close
        };
        let search = u64::from(MAX_LEAP_TICKS) * SEARCH_ROLLOUTS;
        let coasts = || [None].into_iter().chain((0..=MAX_COAST).map(Some));
        if let Some(keys) = ctl.keys {
            // Found for one start by a search too dear to run live: the same keys turned a step or two from here on.
            for steps in KEY_TURNS {
                if !self.affords(u64::from(MAX_LEAP_TICKS)) {
                    break;
                }
                let mut c = *ctl;
                c.keys = Some(keys.turned(usize::from(ctl.tick()), steps));
                let a = self.attempt(live, c);
                if a.clean && keep(a) {
                    break;
                }
            }
            return best.map(|(_, a)| a);
        }
        if ctl.hops.is_some() {
            // From elsewhere a hopped run-up comes down elsewhere: another tick to start hopping on puts its last
            // landing back at the edge.
            for (walks, k) in (0..=MAX_WALKS).flat_map(|w| (0..=HOP_PHASES).map(move |k| (w, k))) {
                if !self.affords(u64::from(MAX_HOPPED_TICKS)) {
                    break;
                }
                let mut c = LeapCtl::new(ctl.target, ctl.feet, JumpAt::Never, None, ctl.aim);
                (c.wet, c.climb, c.hops, c.walks) = (ctl.wet, ctl.climb, Some(k), walks);
                let a = self.attempt(live, c);
                if a.clean && keep(a) {
                    break;
                }
            }
            return best.map(|(_, a)| a);
        }
        if ctl.walks > 0 && !ctl.airborne() {
            // As with hops: another stride puts the takeoff back at the edge.
            for walks in 0..=MAX_WALKS {
                if !self.affords(u64::from(MAX_LEAP_TICKS)) {
                    break;
                }
                let mut c = LeapCtl::new(ctl.target, ctl.feet, JumpAt::Edge, None, ctl.aim);
                (c.wet, c.climb, c.overhang, c.walks) = (ctl.wet, ctl.climb, ctl.overhang, walks);
                let a = self.attempt(live, c);
                if a.clean && keep(a) {
                    break;
                }
            }
            return best.map(|(_, a)| a);
        }
        if ctl.back > 0 && !ctl.airborne() {
            // An edge takeoff lands from wherever the backing-up ends: on as it runs, else off another run-up.
            let fresh = BACKS.map(|back| {
                let mut c = LeapCtl::new(ctl.target, ctl.feet, JumpAt::Edge, None, ctl.aim);
                (c.wet, c.back) = (ctl.wet, back);
                c
            });
            for c in [*ctl].into_iter().chain(fresh) {
                if !self.affords(u64::from(MAX_HOPPED_TICKS)) {
                    break;
                }
                let a = self.attempt(live, c);
                if a.clean && keep(a) {
                    break;
                }
            }
            return best.map(|(_, a)| a);
        }
        if ctl.airborne() {
            for coast in coasts() {
                if !self.affords(u64::from(MAX_LEAP_TICKS)) {
                    break;
                }
                let mut c = *ctl;
                c.coast = coast;
                let a = self.attempt(live, c);
                if a.clean && keep(a) {
                    break;
                }
            }
            return best.map(|(_, a)| a);
        }
        let fresh = |(yaw, air_aim): (f32, bool), jump: JumpAt| {
            let mut c = LeapCtl::new(ctl.target, ctl.feet, jump, None, ctl.aim);
            (c.wet, c.climb, c.yaw_off, c.air_aim, c.slack, c.neo, c.overhang) = (ctl.wet, ctl.climb, yaw, air_aim, ctl.slack, ctl.neo, ctl.overhang);
            c
        };
        'yaws: for &yaw in yaws {
            if !self.affords(search) {
                break;
            }
            // Even the edge jump short (a narrow stone with momentum): an early takeoff may still land. A neo
            // takes off at its wall.
            let mut jumps: Vec<JumpAt> = if ctl.neo.is_some() {
                let edge = self.attempt(live, fresh(yaw, JumpAt::Edge)).takeoff;
                let early = edge.map(|e| (e.saturating_sub(NEO_EARLY)..e).rev().map(|k| JumpAt::Tick(k as u8)).collect()).unwrap_or_default();
                [vec![JumpAt::Edge], early].concat()
            } else {
                let first = self.first_reaching(live, fresh(yaw, JumpAt::Never)).map_or(0, |(k, _)| k);
                (first..=MAX_TAKEOFF).map(JumpAt::Tick).collect()
            };
            if ctl.jump == JumpAt::Never {
                jumps.push(JumpAt::Never);
            }
            let (mut last, mut past_edge) = (None, false);
            for jump in jumps {
                let tick = jump != JumpAt::Never;
                if tick && past_edge {
                    continue;
                }
                if !self.affords(u64::from(MAX_LEAP_TICKS) + search) {
                    break 'yaws;
                }
                let a = self.attempt(live, fresh(yaw, jump));
                // A jump due after the edge never comes: the later ones neither.
                past_edge |= tick && a.takeoff.is_none();
                if tick && (past_edge || last.replace(a.takeoff) == Some(a.takeoff)) {
                    continue;
                }
                let Ok(a) = self.land(live, a) else { continue };
                let (landed, found) = (a.ctl, keep(a));
                if found {
                    break 'yaws;
                }
                // Landed, but off the planned velocity: the other coasts arrive at other speeds.
                for coast in coasts().filter(|&k| k != landed.coast) {
                    if !self.affords(u64::from(MAX_LEAP_TICKS)) {
                        break 'yaws;
                    }
                    let mut c = landed;
                    c.coast = coast;
                    let a = self.attempt(live, c);
                    if a.clean && keep(a) {
                        break 'yaws;
                    }
                }
            }
        }
        best.map(|(_, a)| a)
    }
}

impl Spend {
    /// Books what `s` simulated.
    pub(crate) fn charge<W: ?Sized>(&mut self, s: &Solver<'_, W>) {
        self.ticks += s.ticks;
        self.short |= s.starved;
    }
}
