//! Finding a bent leap's two arcs ([`Bend::plan`]): coarse fans of yaws, ranked by where the leap comes down, then
//! refined together.

use acacia_physics::BlockPos;

use super::bend::{Arc, Bend, GRAZE, Leg, Push, State};
use super::rollout::Body;

/// The hop comes down on the floor's last this many blocks: from farther back nothing in reach needs a bend.
const STRIP: f32 = 0.2;
/// Fans (degrees apart, count each side) of the jump's yaw and the two air yaws, off the lane for the hop and off the
/// straight line at the landing for the leap.
const HOP: [(f32, i32); 3] = [(12.0, 2), (20.0, 3), (30.0, 3)];
const LEAP: [(f32, i32); 3] = [(15.0, 4), (25.0, 3), (30.0, 3)];
const ROUGH: [(f32, i32); 3] = [(20.0, 1), (30.0, 1), (60.0, 1)];
const HOP_TURNS: &[u8] = &[4, 6, 8];
const LEAP_TURNS: &[u8] = &[3, 5, 7];
/// Rounds of halved steps round the best leap.
const REFINES: i32 = 3;
/// Hops a rough look at the leap off them ranks best, looked at finely.
const KEPT: usize = 8;
/// Steps (degrees) the two arcs are polished in, and passes per step.
const POLISH: [f32; 6] = [12.0, 6.0, 3.0, 1.5, 0.75, 0.4];
const POLISHES: usize = 6;
/// What a rough look may miss of a leap's overlap (blocks).
const ROUGHLY: f32 = 0.4;

fn fan(mid: f32, (step, n): (f32, i32)) -> impl Iterator<Item = f32> {
    (-n..=n).map(move |i| mid + step * i as f32)
}

/// Every arc of `fans` round the yaws `mid`; in the air (`flown`) the jump's yaw is spent.
fn arcs(mid: [f32; 3], fans: [(f32, i32); 3], turns: &[u8], flown: Option<Arc>) -> impl Iterator<Item = Arc> + '_ {
    let jumps: Vec<f32> = flown.map_or_else(|| fan(mid[0], fans[0]).collect(), |a| vec![a.jump]);
    jumps.into_iter().flat_map(move |jump| fan(mid[1], fans[1]).flat_map(move |first| fan(mid[2], fans[2]).flat_map(move |then| turns.iter().map(move |&turn| Arc { jump, first, then, turn }))))
}

impl Bend {
    fn best_of(&self, s: State, from: u8, arcs: impl Iterator<Item = Arc>, p: Push) -> Option<(f32, Arc)> {
        arcs.filter_map(|a| self.lands(s, from, a, p).map(|m| (m, a))).max_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// The fans' middles for a leap from `at`: straight at the landing.
    fn straight(at: [f32; 2]) -> [f32; 3] {
        [(at[0] - 0.5).atan2(0.5 - at[1]).to_degrees(); 3]
    }

    fn rough(&self, s: State, p: Push) -> f32 {
        self.best_of(s, 0, arcs(Self::straight(s.at), ROUGH, &LEAP_TURNS[1..2], None), p).map_or(-1.0, |b| b.0)
    }

    fn leap_from(&self, s: State, from: u8, p: Push) -> Option<(f32, Arc)> {
        let flown = (from > 0).then_some(self.leap);
        let planned = flown.and_then(|a| Some((self.lands(s, from, a, p)?, a)));
        let wide = self.best_of(s, from, arcs(Self::straight(s.at), LEAP, LEAP_TURNS, flown), p);
        let mut best = planned.into_iter().chain(wide).max_by(|a, b| a.0.total_cmp(&b.0))?;
        for round in 1..=REFINES {
            let (k, a) = (0.5f32.powi(round), best.1);
            let turns = [a.turn.saturating_sub(1), a.turn, a.turn + 1];
            let near = self.best_of(s, from, arcs([a.jump, a.first, a.then], LEAP.map(|(step, _)| (step * k, 1)), &turns, flown), p);
            best = near.filter(|n| n.0 > best.0).unwrap_or(best);
        }
        Some(best)
    }

    /// This bend with the arcs that bring `b` farthest onto the target's block, and how far that is: `air` ticks into
    /// the leg under way (0: on the ground, about to hop).
    pub(super) fn plan(&self, b: &Body, target: BlockPos, air: u8, p: Push) -> Option<(f32, Self)> {
        let s = Self::state(b, target);
        if self.leg == Leg::Leap {
            return self.leap_from(s, air, p).map(|(m, leap)| (m, Self { leap, ..*self }));
        }
        let (yaw, flown) = (self.lane_yaw(), (air > 0).then_some(self.hop));
        let mut hops: Vec<(f32, State, Arc)> = flown.into_iter().chain(arcs([yaw; 3], HOP, HOP_TURNS, flown)).filter_map(|hop| {
            let end = self.comes_down(s, air, hop, p).filter(|e| self.along(e.at) >= self.edge - STRIP)?;
            Some((self.rough(end, p), end, hop))
        }).collect();
        hops.sort_by(|a, b| b.0.total_cmp(&a.0));
        let fine = hops.into_iter().take(KEPT).filter_map(|(_, end, hop)| self.leap_from(end, 0, p).map(|(m, leap)| self.polished(s, air, (m, hop, leap), p)));
        fine.max_by(|a, b| a.0.total_cmp(&b.0)).map(|(m, hop, leap)| (m, Self { hop, leap, ..*self }))
    }

    /// Where the hop `arc` comes down, if that is on the lane's floor.
    fn comes_down(&self, s: State, air: u8, arc: Arc, p: Push) -> Option<State> {
        let on = |s: &State| (self.sides.0..=self.sides.1).contains(&self.across(s.at)) && self.along(s.at) < self.edge - GRAZE;
        self.fly(s, (air, self.ticks.0), arc, p).filter(|(before, end)| on(before) && on(end)).map(|(_, end)| end)
    }

    /// The two arcs turned together, a yaw at a time in ever smaller steps, while the leap comes down farther on: where
    /// the hop comes down is to be met to a few hundredths of a block.
    fn polished(&self, s: State, air: u8, mut best: (f32, Arc, Arc), p: Push) -> (f32, Arc, Arc) {
        for step in POLISH {
            for _ in 0..POLISHES {
                let was = best.0;
                for i in 0..6 {
                    for turn in [step, -step] {
                        let (mut hop, mut leap) = (best.1, best.2);
                        let arc = if i < 3 { &mut hop } else { &mut leap };
                        *[&mut arc.jump, &mut arc.first, &mut arc.then][i % 3] += turn;
                        let m = self.comes_down(s, air, hop, p).and_then(|end| self.lands(end, 0, leap, p));
                        if let Some(m) = m.filter(|&m| m > best.0) {
                            best = (m, hop, leap);
                        }
                    }
                }
                if best.0 <= was {
                    break;
                }
            }
        }
        best
    }

    /// Whether some takeoff off the floor's edge at `speed`, turned up to 40° towards the target, may land.
    pub(super) fn reaches(&self, speed: f32, p: Push) -> bool {
        let toward = self.toward();
        let lines = (0..=8).map(|i| self.sides.0 + (self.sides.1 - self.sides.0) * i as f32 / 8.0);
        lines.flat_map(|s| [0.0f32, 20.0, 40.0].map(|h| (s, h.to_radians()))).any(|(s, h)| {
            let s = State { at: self.world(self.edge - GRAZE, s), vel: self.world(speed * h.cos(), toward * speed * h.sin()) };
            self.rough(s, p) > -ROUGHLY && self.leap_from(s, 0, p).is_some_and(|l| l.0 > 0.0)
        })
    }
}
