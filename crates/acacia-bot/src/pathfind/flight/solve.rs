//! The pitch a glide holds next: each candidate is held for a short rollout and scored on progress, height and
//! clearance (Baritone's pitch solve by simulation, docs/research/pathfinder-survey.md). Re-solved every tick, the
//! held pitches add up to a pitch schedule.

use acacia_physics::Vec3;

use super::glider::Glider;
use super::surface::Surface;
use crate::movement::Controls;

/// Ticks a cruise candidate is held: about 45 blocks at cruise speed, past what a rocket changes.
pub(super) const CRUISE_TICKS: u32 = 30;
/// Ticks a landing candidate may take to touch down.
pub(super) const LANDING_TICKS: u32 = 110;
/// Ticks simulated after touchdown for the slide to stop.
const SLIDE_TICKS: u32 = 30;

const COARSE: [f32; 11] = [-60.0, -40.0, -25.0, -12.0, -5.0, 0.0, 5.0, 12.0, 25.0, 40.0, 60.0];
const FINE: [f32; 4] = [-4.0, -2.0, 2.0, 4.0];

/// Cost weights, in blocks of progress: a block of height off the wanted line costs as much as 1.5 blocks not flown.
const HEIGHT_W: f32 = 1.5;
const CLEAR_W: f32 = 20.0;
const WALL: f32 = 2000.0;
const GROUND: f32 = 1000.0;
/// Per tick left when the rollout reaches terrain not yet known.
const UNKNOWN: f32 = 20.0;
pub(super) const REST_W: f32 = 6.0;
/// Clearance kept over terrain that rises above the wanted line.
const MIN_CLEAR: f32 = 2.0;
/// Fall distance a touchdown may carry: damage starts past 3, and the live glide may sink a little faster.
pub(super) const SAFE_FALL: f32 = 2.0;
/// Landing rollouts pull level for a tick that would sink faster than this: a glide's fall distance stays 1 only
/// above -0.5 down, so a held dive becomes a fast descent a player would fly, not a crash.
pub(super) const MAX_SINK: f32 = 0.45;
/// Steepest nose-up a landing holds: past it the glide zooms and stalls over the spot. Dives are left to `MAX_SINK`.
pub(super) const LANDING_PITCH: f32 = 40.0;
/// Below this horizontal speed (blocks/tick) a landing glide has stalled and mushes down; a player never does.
const STALL_SPEED: f32 = 0.6;
const STALL_W: f32 = 8.0;

/// The line a glide is flown along: cruise height, then down a slope onto the landing spot, never under a crest
/// still ahead.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Line {
    /// Feet of the landing spot (or of the target, before one is found).
    pub target: Vec3,
    pub cruise_y: f32,
    /// Height lost per horizontal block coming in.
    pub slope: f32,
    /// Clearance kept over the terrain while cruising.
    pub margin: f32,
    /// Score touchdowns: the rollouts run to where the slide stops.
    pub landing: bool,
    /// (blocks from the spot, feet height): farther out than each, the line stays at least that high. Ascending
    /// distance, running-max heights ([`holds`]).
    pub hold: Vec<(f32, f32)>,
    /// Blocks the touchdown skids: the descent meets the ground this far short of the spot ([`skid`]).
    pub skid: f32,
}

/// Feet height above the landing spot where the slope starts flattening into the touchdown.
const FLARE: f32 = 1.0;
/// Ticks of horizontal speed a touchdown skids before it stops: ~4 blocks at 1.8 a tick, ~6 at 2.4 (flight tests).
const SKID_TICKS: f32 = 2.4;

/// The skid of a touchdown at horizontal speed `hz`.
pub(super) fn skid(hz: f32) -> f32 {
    SKID_TICKS * hz
}
/// Clearance a crest above the descent keeps the line over it.
const CREST_CLEAR: f32 = 4.0;
/// Terrain this close to the spot is the landing, not a crest.
const SPOT_RADIUS: f32 = 8.0;

impl Line {
    fn descent(&self, d: f32) -> f32 {
        self.target[1] + FLARE + (d - self.skid).max(0.0) * self.slope
    }

    pub fn height_at(&self, d: f32) -> f32 {
        let hold = match self.hold.partition_point(|&(at, _)| at < d) {
            0 => f32::MIN,
            i => self.hold[i - 1].1,
        };
        self.cruise_y.min(self.descent(d)).max(hold)
    }

    /// The hold profile from corridor samples (blocks from the spot, column top): crests the descent would pass
    /// under, so the descent waits until they are behind.
    pub fn holds(&self, samples: impl IntoIterator<Item = (f32, i32)>) -> Vec<(f32, f32)> {
        let mut out: Vec<(f32, f32)> = samples
            .into_iter()
            .map(|(at, top)| (at, (top + 1) as f32 + CREST_CLEAR))
            .filter(|&(at, need)| at > SPOT_RADIUS && need > self.descent(at))
            .collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut top = f32::MIN;
        for h in &mut out {
            top = top.max(h.1);
            h.1 = top;
        }
        out
    }

    pub fn dist(&self, p: Vec3) -> f32 {
        (p[0] - self.target[0]).hypot(p[2] - self.target[2])
    }
}

/// The best pitch to hold from `r` facing `yaw`, near `prev` for an equal score.
pub(super) fn solve<W: ?Sized>(r: &impl Glider<W>, yaw: f32, prev: f32, line: &Line, w: &W, s: &mut dyn Surface) -> f32 {
    let up = if line.landing { -LANDING_PITCH } else { -90.0 };
    best_pitch(prev, up, |pitch| score(r, yaw, pitch, line, w, s))
}

/// The pitch, no higher than `up`, of least `score`: coarse candidates, then fine ones round the best; near `prev`
/// for an equal score.
pub(super) fn best_pitch(prev: f32, up: f32, mut score: impl FnMut(f32) -> f32) -> f32 {
    let mut cost = |pitch: f32| score(pitch) + (pitch - prev).abs() * 0.01;
    let (mut best, mut best_cost) = (prev, f32::INFINITY);
    for p in COARSE.into_iter().chain([prev]).filter(|&p| p >= up) {
        let c = cost(p);
        if c < best_cost {
            (best, best_cost) = (p, c);
        }
    }
    let coarse = best;
    for p in FINE.map(|d| (coarse + d).clamp(up, 90.0)) {
        let c = cost(p);
        if c < best_cost {
            (best, best_cost) = (p, c);
        }
    }
    best
}

/// Cost of holding `pitch` (degrees) facing `yaw` from `r`.
pub(super) fn score<W: ?Sized>(r: &impl Glider<W>, yaw: f32, pitch: f32, line: &Line, w: &W, s: &mut dyn Surface) -> f32 {
    let c = Controls { forward: 1.0, glide: true, yaw, pitch, ..Controls::default() };
    let level = Controls { pitch: pitch.min(0.0), ..c };
    let mut f = r.clone();
    let d0 = line.dist(f.glide().pos);
    let ticks = if line.landing { LANDING_TICKS } else { CRUISE_TICKS };
    let mut cost = 0.0;
    for t in 0..ticks {
        let fall = f.glide().fall;
        f.step(if line.landing && f.glide().vel[1] < -MAX_SINK { &level } else { &c }, w);
        let g = f.glide();
        if line.landing && !g.on_ground && g.vel[0].hypot(g.vel[2]) < STALL_SPEED {
            cost += STALL_W;
        }
        let p = g.pos;
        // A hit charged by how soon it comes: from low down every candidate hits, and the latest is the way out.
        let soon = (ticks - t) as f32 / ticks as f32;
        if g.h_collision {
            return cost + WALL * soon;
        }
        if g.on_ground {
            if !line.landing {
                // Down on the ground for the rest of the rollout, short of the clearance a climb is charged for.
                return cost + GROUND * soon + line.margin * CLEAR_W * (ticks - t) as f32;
            }
            let damage = (fall - SAFE_FALL).max(0.0);
            return cost + REST_W * line.dist(slide(f, w)) + damage * 100.0;
        }
        let Some(top) = s.top(p[0].floor() as i32, p[2].floor() as i32) else {
            return cost + UNKNOWN * (ticks - t) as f32 + HEIGHT_W * (p[1] - line.height_at(line.dist(p))).abs();
        };
        // The clearance the wanted line itself has there (descending), and none at the spot, where the floor is the landing.
        let floor = (top + 1) as f32;
        let d = line.dist(p);
        let need = if line.landing && d < 8.0 { 0.0 } else { line.margin.min((line.height_at(d) - floor).max(MIN_CLEAR)) };
        let clear = p[1] - floor;
        if clear < need {
            cost += (need - clear) * CLEAR_W;
        }
    }
    let end = f.glide().pos;
    let d1 = line.dist(end);
    cost - (d0 - d1) + HEIGHT_W * (end[1] - line.height_at(d1)).abs() + if line.landing { REST_W * d1 } else { 0.0 }
}

/// Where the body stops after touching down with nothing held.
fn slide<W: ?Sized>(mut f: impl Glider<W>, w: &W) -> Vec3 {
    let idle = Controls { yaw: f.glide().yaw, ..Controls::default() };
    for _ in 0..SLIDE_TICKS {
        f.step(&idle, w);
    }
    f.glide().pos
}

/// Furthest horizontal distance an unpowered glide from `r` covers before its feet drop to `floor_y`.
pub(super) fn glide_reach<W: ?Sized>(r: &impl Glider<W>, yaw: f32, floor_y: f32, w: &W) -> f32 {
    const MAX_TICKS: u32 = 20 * 120;
    [0.0f32, 5.0, 10.0, 15.0, 20.0, 30.0]
        .into_iter()
        .map(|pitch| {
            let c = Controls { forward: 1.0, glide: true, yaw, pitch, ..Controls::default() };
            let mut f = r.clone();
            f.set_boost(0);
            let start = f.glide().pos;
            for _ in 0..MAX_TICKS {
                f.step(&c, w);
                let g = f.glide();
                if g.on_ground || g.pos[1] <= floor_y || !g.gliding {
                    break;
                }
            }
            let end = f.glide().pos;
            (end[0] - start[0]).hypot(end[2] - start[2])
        })
        .fold(0.0, f32::max)
}
