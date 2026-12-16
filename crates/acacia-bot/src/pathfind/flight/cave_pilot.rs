//! The pilot's cavern flight (the Nether): follow a [`Cells::route`] redone as chunks arrive, the pitch solved along
//! it ([`tube_score`]), down to its end on the floor under the target, where the rollouts score the touchdown. A
//! straight landing line was tried first: it came down on ledges between the corridor and a lower floor.

use acacia_physics::Vec3;

use super::cavern::Cells;
use super::glider::Glider;
use super::pilot::{APPROACH_SPEED, CRUISE_SPEED, FlightPilot, LANDING_DIST, Order, ROCKET_TICKS, TAKEOFF_HEIGHT};
use super::solve::{LANDING_PITCH, MAX_SINK, best_pitch};
use super::spot::find_spot;
use super::surface::{Surface, Under};
use super::tube::{Route, lerp};
use crate::movement::Controls;

/// Ticks between route searches.
const REPLAN: u64 = 20;
/// Cells a route search may expand: a search runs on the tick, and must not hold it up.
const BUDGET: usize = 6000;
/// Blocks along the route the bot aims at.
const AHEAD: f32 = 12.0;
/// Speed (blocks/tick) under which a glide short of the landing has stalled and needs a rocket.
const STALL_SPEED: f32 = 0.6;
/// Over the target, blocks the floor is looked for under.
const FLOOR_SCAN: i32 = 8;

#[derive(Default)]
pub(super) struct Cave {
    cells: Cells,
    route: Option<Route>,
    planned: u64,
    pub aim: Option<Vec3>,
    /// The touchdown is scored: the route's end is near.
    landing: bool,
}

impl FlightPilot {
    /// The order in a cavern flight; `None` when it is no cavern flight.
    pub(super) fn cave_glide<W: ?Sized, G: Glider<W>>(&mut self, r: &G, w: &W, s: &mut dyn Surface, rockets: u32, yaw: f32, c: &mut Controls) -> Option<Order> {
        let rows = self.opts.cavern.filter(|_| G::TUBES)?;
        let (st, tick, reserve) = (&r.glide(), self.tick, self.opts.rocket_reserve);
        let pos = st.pos;
        // A floor to land on near the target once known (live: the target's own column was over the lava sea, and
        // flights aimed at it burned); the route ends on it.
        let spot = find_spot(&mut Under { inner: &mut *s, below: self.target[1] + FLOOR_SCAN, floor: rows.0 }, self.target, self.opts.land_radius);
        let to = spot.unwrap_or([self.target[0] as f32 + 0.5, self.target[1] as f32, self.target[2] as f32 + 0.5]);
        let cave = self.cave.as_mut()?;
        if cave.route.is_none() || tick >= cave.planned + REPLAN {
            cave.planned = tick;
            match cave.cells.route(s, pos, to, rows, BUDGET) {
                Some(route) => cave.route = Some(route),
                None if cave.route.is_none() => return Some(Order::Fail("no way through the caverns".into())),
                None => {}
            }
        }
        let route = cave.route.clone()?;
        let (along, _) = route.nearest(pos);
        let left = route.length() - along;
        let landing_dist = LANDING_DIST * (st.vel[0].hypot(st.vel[2]) / APPROACH_SPEED).max(1.0);
        // The touchdown is scored straight at the spot, the route left: only once nothing is in the way (fly_sim: a
        // landing started high over a ledge came down on it), or at the route's end.
        if route.reached && left < landing_dist && !cave.landing && (left < AHEAD || straight_in(s, pos, to)) {
            // The target column is known by now: the route reached it.
            if spot.is_none() {
                return Some(Order::Fail(format!("no floor to land on within {} of the target", self.opts.land_radius)));
            }
            cave.landing = true;
            tracing::debug!(tick, ?pos, ?to, "cavern landing");
        }
        let landing = cave.landing;
        let aim = route.at(along + AHEAD);
        cave.aim = Some(aim);
        if landing {
            self.spot = spot;
        }
        let speed = st.vel.iter().map(|v| v * v).sum::<f32>().sqrt();
        // No boost the landing would still carry.
        // ... unless the glide is stalling short of it (fly_sim: one mushed down onto a rock top 40 blocks out).
        let near_end = route.reached && left < 2.0 * landing_dist && (landing || speed >= STALL_SPEED);
        let want = !st.boosted && !near_end && (speed < CRUISE_SPEED || pos[1] < aim[1] - 4.0);
        let takeoff = (1..=TAKEOFF_HEIGHT as i32).any(|dy| s.open([pos[0].floor() as i32, pos[1].floor() as i32 - dy, pos[2].floor() as i32]) == Some(false));
        let order = if want && rockets > reserve { self.rocket_when_ready(takeoff) } else { Order::Fly };
        if !(want && rockets > reserve) {
            self.rocket_at = None;
        }
        if order == Order::Rocket {
            self.rocketed_at = Some(tick);
        }
        let boosted;
        let from = if order == Order::Rocket || self.rocket_at.is_some() {
            let mut b = r.clone();
            b.set_boost(ROCKET_TICKS);
            boosted = b;
            &boosted
        } else {
            r
        };
        let up = if landing { -LANDING_PITCH } else { -90.0 };
        self.pitch = best_pitch(self.pitch, up, |p| from.tube_score(yaw, p, &route, w, landing));
        tracing::trace!(tick, ?pos, along, length = route.length(), ?aim, pitch = self.pitch, rockets, ?order, landing, "cave glide");
        // The landing rollouts' sink limit, flown for real (`solve::MAX_SINK`).
        let aim = if landing && st.vel[1] < -MAX_SINK { self.pitch.min(0.0) } else { self.pitch };
        let pitch = self.pitch_aim.turn(st.pitch, aim).clamp(-90.0, 90.0);
        *c = Controls { forward: 1.0, glide: true, yaw, pitch, ..Controls::default() };
        Some(order)
    }
}

/// The line from `from` to the touchdown at `to` is open for the body. A steepness limit too held the landing back over
/// a drop until the route's end, and it came in too fast (tests: a 3.3 fall).
fn straight_in(s: &mut dyn Surface, from: Vec3, to: Vec3) -> bool {
    let h = (to[0] - from[0]).hypot(to[2] - from[2]);
    let n = h.max((to[1] - from[1]).abs()).ceil() as usize;
    (0..=n).all(|i| {
        let p = lerp(from, to, i as f32 / n.max(1) as f32);
        let [x, y, z] = p.map(|v| v.floor() as i32);
        (0..2).all(|dy| s.open([x, y + dy, z]) == Some(true))
    })
}
