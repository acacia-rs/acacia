//! `EntityFluidInteraction`: what fluid a box touches and how its currents push.

use crate::aabb::Aabb;
use crate::collide::Blocks;
use crate::fluid::{camera_height, flow, fluid_at, height};
use crate::mth::{ceil, floor, horizontal_sqr, length_sqr, normalize};

const WATER_CURRENT: f64 = 0.014;
const LAVA_CURRENT: f64 = 0.0023333333333333335;
const FAST_LAVA_CURRENT: f64 = 0.007;
const MIN_IMPULSE: f64 = 0.0045000000000000005;

#[derive(Clone, Copy, Debug, Default)]
struct Accumulator {
    height: f64,
    total: [f64; 3],
    count: u32,
}

impl Accumulator {
    /// `getImpulse`: players take the mean current, everything else its direction.
    fn impulse(&self, scale: f64, player: bool) -> [f64; 3] {
        if self.count == 0 || length_sqr(self.total) < 1.0E-5_f32 as f64 {
            return [0.0; 3];
        }
        let share = 1.0 / self.count as f64;
        let current = if player { self.total.map(|v| v * share) } else { normalize(self.total) };
        current.map(|v| v * scale)
    }
}

/// What the last `updateFluidInteraction` saw: water, then lava.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FluidContact {
    heights: [f64; 2],
    eyes: [bool; 2],
    /// `touchedWhileMoving`, set by the tick's moves.
    touched: [bool; 2],
}

impl FluidContact {
    pub fn height(&self, lava: bool) -> f64 {
        self.heights[lava as usize]
    }

    pub fn eyes_in_water(&self) -> bool {
        self.eyes[0]
    }

    /// `getFluidsToJumpIn` isn't empty.
    pub(crate) fn deeper_than(&self, depth: f64) -> bool {
        self.heights.iter().any(|&h| h > depth)
    }

    pub(crate) fn touch(&mut self, lava: bool) {
        self.touched[lava as usize] = true;
    }

    /// `getFallDistanceMultiplier`: water 0 (even only passed through), lava 0.5.
    pub(crate) fn fall_multiplier(&self) -> f64 {
        if self.touched[0] || self.heights[0] > 0.0 {
            0.0
        } else if self.heights[1] > 0.0 {
            0.5
        } else {
            1.0
        }
    }

    /// `getDrag`: the lowest of the fluids touched.
    pub(crate) fn drag(&self) -> Option<f64> {
        if self.heights[1] > 0.0 {
            Some(0.5)
        } else {
            (self.heights[0] > 0.0).then_some(0.8_f32 as f64)
        }
    }
}

fn chunks_loaded(world: &impl Blocks, low: [i32; 3], high: [i32; 3]) -> bool {
    [low[0], high[0]].iter().all(|&x| [low[2], high[2]].iter().all(|&z| world.has_chunk([x, low[1], z])))
}

/// One `EntityFluidInteraction.update`: the contact and, for an entity fluids push, the currents.
pub(crate) struct FluidScan {
    pub contact: FluidContact,
    currents: [Accumulator; 2],
}

impl FluidScan {
    /// `bbox` is the entity's box; `eye` its eye height and block column, for the eye-in-fluid flags.
    pub(crate) fn of(world: &impl Blocks, bbox: Aabb, eye: Option<(f64, [i32; 3])>, pushed: bool) -> FluidScan {
        let mut scan = FluidScan { contact: FluidContact::default(), currents: [Accumulator::default(); 2] };
        let area = bbox.deflated(0.001);
        let low = area.min.map(floor);
        let high = area.max.map(|v| ceil(v) - 1);
        if !chunks_loaded(world, [low[0] - 1, low[1], low[2] - 1], [high[0] + 1, high[1], high[2] + 1]) {
            return scan;
        }
        let fluids = &mut scan.contact;
        for x in low[0]..=high[0] {
            for y in low[1]..=high[1] {
                for z in low[2]..=high[2] {
                    let pos = [x, y, z];
                    let Some(fluid) = fluid_at(world, pos) else { continue };
                    let bottom = y as f64;
                    let top = bottom + height(world, pos, fluid) as f64;
                    if top < area.min[1] {
                        continue;
                    }
                    let tracker = fluid.lava as usize;
                    if let Some((eye_y, here)) = eye
                        && x == here[0]
                        && z == here[2]
                        && eye_y >= bottom
                        && eye_y <= bottom + camera_height(world, pos, fluid) as f64
                    {
                        fluids.eyes[tracker] = true;
                    }
                    fluids.heights[tracker] = (top - bbox.min[1]).max(fluids.heights[tracker]);
                    if pushed {
                        let current = &mut scan.currents[tracker];
                        let mut push = flow(world, pos, fluid);
                        current.height = fluids.heights[tracker].max(current.height);
                        if current.height < 0.4 {
                            push = push.map(|v| v * current.height);
                        }
                        for axis in 0..3 {
                            current.total[axis] += push[axis];
                        }
                        current.count += 1;
                    }
                }
            }
        }
        scan
    }

    /// `EntityFluidInteraction.applyCurrentsTo`: the fluids' impulses summed, a weak one raised to the minimum when
    /// the entity would hardly move.
    pub(crate) fn push(&self, delta: &mut [f64; 3], fast_lava: bool, player: bool) {
        if self.currents.iter().all(|c| c.count == 0) {
            return;
        }
        let water = self.currents[0].impulse(WATER_CURRENT, player);
        let lava = self.currents[1].impulse(if fast_lava { FAST_LAVA_CURRENT } else { LAVA_CURRENT }, player);
        let mut impulse: [f64; 3] = std::array::from_fn(|i| 0.0 + water[i] + lava[i]);
        let after: [f64; 3] = std::array::from_fn(|i| delta[i] + impulse[i]);
        let length = length_sqr(impulse).sqrt();
        if horizontal_sqr(after) < 9.0E-6 && length > 1.0E-5_f32 as f64 && length < MIN_IMPULSE {
            impulse = normalize(impulse).map(|v| v * MIN_IMPULSE);
        }
        for axis in 0..3 {
            delta[axis] += impulse[axis];
        }
    }
}
