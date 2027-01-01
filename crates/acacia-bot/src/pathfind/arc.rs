//! The open-air jump arc: how far and how high a sprint-jump at the fastest steady pace is on each air tick, by
//! simulation. It bounds every leap from above: which landing cells any jump can reach, and in how few ticks.

use super::reach::Flat;
use crate::movement::{Controls, Motion, StepIn};

/// Ticks of sprint-jumping on flat ground before the pace is steady.
const SETTLE: usize = 80;
/// Height the measured jump starts at over the flat floor: the deepest landing the arc covers.
const DEPTH: f32 = 24.0;
/// Half the player's width: the feet may be this far past a block's edge at takeoff and at landing.
const HALF_WIDTH: f32 = 0.3;

#[derive(Debug, Clone)]
pub(crate) struct JumpArc {
    /// (blocks along, feet above the takeoff) at each tick of the jump; index 0 is the takeoff.
    pts: Vec<(f32, f32)>,
    /// Speed (blocks/tick) on the ground at the takeoff.
    pub speed: f32,
}

impl JumpArc {
    /// The arc of a simulation with `base`'s attributes and effects.
    pub fn new<S: StepIn<Flat>>(base: &S) -> Self {
        let flat = Flat(S::envelope().friction);
        let hold = Controls { forward: 1.0, sprint: true, jump: true, yaw: -90.0, ..Controls::default() };
        let start = Motion { pos: [0.5, 0.0, 0.5], yaw: -90.0, on_ground: true, ..Motion::default() };
        let mut r = base.synth(&start);
        let mut fastest: Option<Motion> = None;
        for _ in 0..SETTLE {
            r.step(&hold, &flat);
            let b = r.body();
            if b.on_ground && fastest.is_none_or(|m| b.h_speed() >= m.vel[0].hypot(m.vel[2])) {
                fastest = Some(r.motion());
            }
        }
        let mut takeoff = fastest.unwrap_or(start);
        takeoff.pos = [0.5, DEPTH, 0.5];
        let mut r = base.synth(&takeoff);
        let mut pts = vec![(0.0, 0.0)];
        while pts.len() < 200 {
            r.step(&hold, &flat);
            let b = r.body();
            if b.on_ground {
                break;
            }
            pts.push((b.pos[0] - 0.5, b.pos[1] - DEPTH));
        }
        Self { pts, speed: takeoff.vel[0].hypot(takeoff.vel[2]) }
    }

    /// Highest the feet rise.
    pub fn apex(&self) -> f32 {
        self.pts.iter().map(|p| p.1).fold(0.0, f32::max)
    }

    /// The tick the jump comes down onto a floor `dy` from the takeoff's, and how far along it is by then; `None`
    /// for a floor over the apex or under the arc's depth.
    pub fn landing(&self, dy: f32) -> Option<(usize, f32)> {
        let k = (1..self.pts.len()).find(|&k| self.pts[k].1 <= dy && self.pts[k].1 < self.pts[k - 1].1)?;
        (self.apex() >= dy).then_some((k, self.pts[k].0))
    }

    /// Whether any jump covers a way of `path` blocks from the takeoff block's centre to the landing block's, its
    /// floor `dy` from the takeoff's.
    pub fn covers(&self, path: f32, dy: f32) -> bool {
        self.landing(dy).is_some_and(|(_, d)| path <= d + 1.0 + 2.0 * HALF_WIDTH)
    }

    /// Whether any jump from a block lands on the block `(dx, dz)` cells away, its floor `dy` from the takeoff's.
    pub fn spans(&self, (dx, dz): (i32, i32), dy: f32) -> bool {
        let gap = ((dx.abs() - 1).max(0) as f32).hypot((dz.abs() - 1).max(0) as f32);
        self.landing(dy).is_some_and(|(_, d)| gap <= d + 2.0 * HALF_WIDTH)
    }
}
