//! Following a cavern route ([`super::cavern`]): the route as a polyline, and the cost of holding a pitch along it.

use acacia_physics::{Vec3, WorldView};

use super::solve::{LANDING_TICKS, MAX_SINK, REST_W, SAFE_FALL};
use crate::movement::{Controls, Rollout};

/// Ticks a candidate pitch is held: about 30 blocks at cruise speed, inside the next turn of a cave.
const TUBE_TICKS: u32 = 20;
/// Distance from the route a glide may stray before it costs, and the cost per block past it.
const TUBE_RADIUS: f32 = 1.5;
const OFF_W: f32 = 0.4;
/// Charged for a hit, scaled by how soon it comes.
const HIT: f32 = 2000.0;
/// Blocks of room round the body a glide keeps, and the cost per tick without it (fly_sim: Human contacts with rock
/// came where the rollouts grazed it).
const NEAR: f32 = 0.6;
const NEAR_W: f32 = 3.0;

/// A route through the caverns, with its length along each point.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Route {
    pub points: Vec<Vec3>,
    along: Vec<f32>,
    /// The last point is the target, not the nearest cell found to it.
    pub reached: bool,
}

pub(super) fn dist(a: Vec3, b: Vec3) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

pub(super) fn lerp(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

impl Route {
    pub fn new(points: Vec<Vec3>, reached: bool) -> Self {
        let mut along = Vec::with_capacity(points.len());
        let mut total = 0.0;
        for (i, &p) in points.iter().enumerate() {
            total += if i == 0 { 0.0 } else { dist(points[i - 1], p) };
            along.push(total);
        }
        Self { points, along, reached }
    }

    pub fn length(&self) -> f32 {
        self.along.last().copied().unwrap_or(0.0)
    }

    /// Of the point on the route nearest `p`: its length along the route, and the distance to it.
    pub fn nearest(&self, p: Vec3) -> (f32, f32) {
        let mut best = (0.0, self.points.first().map_or(f32::INFINITY, |&a| dist(a, p)));
        for i in 1..self.points.len() {
            let (a, b) = (self.points[i - 1], self.points[i]);
            let len = self.along[i] - self.along[i - 1];
            let t = if len > 0.0 { ((0..3).map(|k| (p[k] - a[k]) * (b[k] - a[k])).sum::<f32>() / (len * len)).clamp(0.0, 1.0) } else { 0.0 };
            let d = dist(p, lerp(a, b, t));
            if d < best.1 {
                best = (self.along[i - 1] + t * len, d);
            }
        }
        best
    }

    /// The point `s` blocks along the route (its end past the length).
    pub fn at(&self, s: f32) -> Vec3 {
        let i = self.along.partition_point(|&a| a < s);
        match i {
            0 => self.points.first().copied().unwrap_or_default(),
            i if i >= self.points.len() => self.points.last().copied().unwrap_or_default(),
            i => {
                let len = self.along[i] - self.along[i - 1];
                lerp(self.points[i - 1], self.points[i], if len > 0.0 { (s - self.along[i - 1]) / len } else { 1.0 })
            }
        }
    }
}

/// Cost of holding `pitch` facing `yaw` from `r` along `route`: blocks gained along it, less a charge for straying
/// out of the tube, and a hit (any collision, the ground, a liquid: the Nether's is lava) charged by how soon it comes.
/// `landing`: the route's end is the touchdown, scored like the surface landing's ([`super::solve::score`]): the
/// sink is capped, and touching down costs the distance from the end (a ledge above it is far) and any fall damage.
pub(super) fn tube_score(r: &Rollout, yaw: f32, pitch: f32, route: &Route, w: &(impl WorldView + ?Sized), landing: bool) -> f32 {
    let c = Controls { forward: 1.0, glide: true, yaw, pitch, ..Controls::default() };
    let level = Controls { pitch: pitch.min(0.0), ..c };
    let to = route.points.last().copied().unwrap_or(r.st.pos);
    let mut f = r.clone();
    let start = route.nearest(f.st.pos).0;
    let ticks = if landing { LANDING_TICKS } else { TUBE_TICKS };
    let mut cost = 0.0;
    let mut near = Vec::new();
    for t in 0..ticks {
        let fall = f.st.fall_distance;
        f.step(if landing && f.st.vel[1] < -MAX_SINK { &level } else { &c }, w);
        let wet = w.block(f.st.pos.map(|v| v.floor() as i32)).liquid.is_some();
        let wall = f.st.collide_x || f.st.collide_z || f.st.collide_y && !f.st.on_ground;
        if landing && f.st.on_ground && !wet && !wall {
            return cost + REST_W * dist(f.st.pos, to) + (fall - SAFE_FALL).max(0.0) * 100.0;
        }
        if wall || f.st.on_ground || wet {
            return cost + HIT * (ticks - t) as f32 / ticks as f32;
        }
        let (_, off) = route.nearest(f.st.pos);
        cost += (off - TUBE_RADIUS).max(0.0) * OFF_W;
        // Off the touchdown, room kept round the body: a pitch that grazes rock is hit by a late turn (Human aim).
        if !landing {
            near.clear();
            w.collisions(&f.st.bounding_box().grow(NEAR), &mut near);
            if !near.is_empty() {
                cost += NEAR_W;
            }
        }
    }
    let (end, off) = route.nearest(f.st.pos);
    if landing {
        return cost + REST_W * dist(f.st.pos, to);
    }
    cost - (end - start) + (off - TUBE_RADIUS).max(0.0)
}
