//! Spiralling off height a landing line cannot lose: a descent held up by a crest until close (a ridge, a ledge)
//! dived at the line and arrived too fast to stop on the spot (flight tests: 3-6 blocks long at 2.75 a tick). The
//! glide instead flies a helix round the spot, along it as along a cavern route ([`tube_score`]), down to the line.

use std::f32::consts::TAU;

use acacia_physics::Vec3;

use super::glider::Glider;
use super::pilot::{FlightPilot, LANDING_DIST, Order};
use super::solve::{Line, best_pitch};
use super::surface::Surface;
use super::tube::Route;
use crate::movement::Controls;

/// Blocks over the line a glide must be, with no crest ahead, to spiral down instead.
const EXCESS: f32 = 10.0;
/// Out past the landing, so the spiral ends before the touchdown is scored.
const RADIUS: f32 = LANDING_DIST + 16.0;
/// Height lost per block along the spiral: shallower than the line's, so the glide slows on it.
const SLOPE: f32 = 0.12;
/// Blocks of arc between the spiral's points.
const STEP: f32 = 8.0;
/// Points round the circle whose terrain the spiral keeps clear of.
const SAMPLES: usize = 24;
/// Blocks along the spiral the bot aims at.
const AHEAD: f32 = 12.0;

pub(super) struct Orbit {
    route: Route,
    exit_y: f32,
    pub aim: Vec3,
}

impl FlightPilot {
    /// The order while spiralling down onto `line`; `None` when not spiralling (once per landing).
    pub(super) fn orbit_glide<W: ?Sized, G: Glider<W>>(&mut self, r: &G, w: &W, s: &mut dyn Surface, line: &Line, yaw: f32, c: &mut Controls) -> Option<Order> {
        if !G::TUBES {
            return None;
        }
        let st = &r.glide();
        let d = line.dist(st.pos);
        if self.orbit.is_none() && !self.orbited && !line.landing && line.hold.is_empty() && st.pos[1] > line.height_at(d) + EXCESS {
            let floor = circle_floor(s, line.target, self.opts.cruise_margin as f32 / 2.0);
            let exit_y = line.height_at(RADIUS).max(floor);
            self.orbited = true;
            if let Some(route) = helix(st.pos, [st.vel[0], st.vel[2]], line.target, exit_y) {
                tracing::debug!(tick = self.tick, pos = ?st.pos, exit_y, length = route.length(), "spiral down");
                self.orbit = Some(Orbit { route, exit_y, aim: st.pos });
            }
        }
        let orbit = self.orbit.as_mut()?;
        let (along, _) = orbit.route.nearest(st.pos);
        if st.pos[1] <= orbit.exit_y + 1.0 || along + AHEAD >= orbit.route.length() {
            self.orbit = None;
            return None;
        }
        orbit.aim = orbit.route.at(along + AHEAD);
        let route = &orbit.route;
        self.pitch = best_pitch(self.pitch, -90.0, |p| r.tube_score(yaw, p, route, w, false));
        self.rocket_at = None;
        let pitch = self.pitch_aim.turn(st.pitch, self.pitch).clamp(-90.0, 90.0);
        *c = Controls { forward: 1.0, glide: true, yaw, pitch, ..Controls::default() };
        Some(Order::Fly)
    }
}

/// Feet height `clear` over the highest known column round the spiral's circle.
fn circle_floor(s: &mut dyn Surface, center: Vec3, clear: f32) -> f32 {
    let top = (0..SAMPLES)
        .filter_map(|i| {
            let a = i as f32 * TAU / SAMPLES as f32;
            s.top((center[0] + RADIUS * a.cos()).floor() as i32, (center[2] + RADIUS * a.sin()).floor() as i32)
        })
        .filter(|&t| t != i32::MIN)
        .max();
    top.map_or(f32::MIN, |t| (t + 1) as f32 + clear)
}

/// From `pos` (moving `vel`) straight to a tangent of the circle round `center`, the one needing the lesser turn,
/// then round it down to `exit_y`; `None` when the leg in alone gets there.
fn helix(pos: Vec3, vel: [f32; 2], center: Vec3, exit_y: f32) -> Option<Route> {
    let (rx, rz) = (pos[0] - center[0], pos[2] - center[2]);
    let d = rx.hypot(rz);
    let phi = rz.atan2(rx);
    let alpha = if d > RADIUS { (RADIUS / d).acos() } else { 0.0 };
    let entry = |sign: f32| {
        let a = phi + sign * alpha;
        let t = [center[0] + RADIUS * a.cos(), center[2] + RADIUS * a.sin()];
        let leg = (t[0] - pos[0]).hypot(t[1] - pos[2]);
        // Inside the circle there is no leg in: the direction is the circle's own there.
        let dir = if leg > 1.0 { [(t[0] - pos[0]) / leg, (t[1] - pos[2]) / leg] } else { [-sign * a.sin(), sign * a.cos()] };
        (a, t, leg, dir[0] * vel[0] + dir[1] * vel[1])
    };
    let (plus, minus) = (entry(1.0), entry(-1.0));
    let (sign, (a0, t, leg, _)) = if plus.3 >= minus.3 { (1.0, plus) } else { (-1.0, minus) };
    let y0 = pos[1] - leg * SLOPE;
    if y0 <= exit_y {
        return None;
    }
    let mut points = vec![pos, [t[0], y0, t[1]]];
    let steps = ((y0 - exit_y) / (SLOPE * STEP)).ceil() as usize;
    for i in 1..=steps {
        let a = a0 + sign * i as f32 * STEP / RADIUS;
        let y = (y0 - i as f32 * STEP * SLOPE).max(exit_y);
        points.push([center[0] + RADIUS * a.cos(), y, center[2] + RADIUS * a.sin()]);
    }
    Some(Route::new(points, true))
}
