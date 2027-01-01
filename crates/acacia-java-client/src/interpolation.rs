//! Other entities' positions as a vanilla client holds them: `SteppedInterpolationHandler` (26.4), positions
//! only; rotations are taken as sent. Anticheats judge reach against this lagging view, not the newest packet.
//! Non-living types get vanilla's linear or no-op handlers; this treats them as stepped, or snaps fast-updating
//! ones (projectiles, items), which nothing reaches for.

use std::collections::VecDeque;

use acacia_java_proto::entity::PositionPath;

/// Squared drift above which the entity moved outside interpolation (a snap) since the last tick.
const MOVED: f64 = 9.999999747378752E-6;

#[derive(Debug, Clone, PartialEq)]
pub struct Lerp {
    /// `interpolationSteps`: the ticks a new target is reached in; 0 snaps.
    ticks: u32,
    /// `EntityType.updateInterval`: the weight of a path without steps of its own.
    interval: u32,
    /// Waypoints and the weight left of each.
    queue: VecDeque<([f64; 3], f32)>,
    /// Final target and its rotation.
    target: ([f64; 3], f32, f32),
    current: [f64; 3],
    remaining: f32,
    weight: f32,
    last: [f64; 3],
}

impl Lerp {
    /// The handler for an entity type, by registry name.
    pub fn for_kind(name: &str) -> Self {
        let (ticks, interval) = steps(name);
        Lerp { ticks, interval, queue: VecDeque::new(), target: ([0.0; 3], 0.0, 0.0), current: [0.0; 3], remaining: 0.0, weight: 0.0, last: [0.0; 3] }
    }

    /// `interpolateTo`: queues `path` from the entity at `pos` facing `facing`; without a path, a hold where it is
    /// headed, and without a rotation, the one it is headed to.
    pub fn interpolate_to(&mut self, pos: &mut [f64; 3], facing: (f32, f32), path: Option<PositionPath>, rot: Option<(f32, f32)>) {
        let active = self.remaining > 0.0;
        let (base, by, bx) = if active { self.target } else { (*pos, facing.0, facing.1) };
        let path = path.unwrap_or(PositionPath::Linear(base));
        let (y, x) = rot.unwrap_or((by, bx));
        let end = path.end();
        if self.ticks == 0 {
            *pos = end;
            self.cancel();
            return;
        }
        if active && self.target == (end, y, x) {
            return;
        }
        if matches!(path, PositionPath::Stepped { immediately: true, .. }) {
            self.cancel();
        }
        if self.remaining <= 0.0 {
            self.current = *pos;
        }
        match path {
            PositionPath::Stepped { steps, .. } if end != self.target.0 => steps.into_iter().for_each(|(p, t)| self.push(p, t)),
            _ => self.push(end, self.interval),
        }
        self.target = (end, y, x);
        self.remaining = self.ticks as f32;
        self.last = *pos;
    }

    /// `interpolate`, once a client tick before the entity's own tick: moves `pos` along the queue. A snap (setting
    /// `pos` directly) since the last call moves the queued steps along by the jump, as vanilla's `snapTo` does.
    pub fn interpolate(&mut self, pos: &mut [f64; 3]) {
        if self.remaining <= 0.0 {
            self.cancel();
            return;
        }
        let delta = [0, 1, 2].map(|i| pos[i] - self.last[i]);
        // Vanilla moves the queue only if the entity's box fits there; no collision check here.
        if delta.iter().map(|d| d * d).sum::<f64>() > MOVED {
            let shift = |p: &mut [f64; 3]| (0..3).for_each(|i| p[i] += delta[i]);
            shift(&mut self.target.0);
            shift(&mut self.current);
            self.queue.iter_mut().for_each(|(p, _)| shift(p));
        }
        let advance = self.weight / self.remaining;
        self.weight -= advance;
        self.remaining -= 1.0;
        self.advance(advance);
        *pos = self.current;
        self.last = *pos;
    }

    /// `advanceToNextStep`: moves `current` along the queue by `weight`; past its end the interpolation is over.
    fn advance(&mut self, mut weight: f32) {
        while let Some((end, left)) = self.queue.front_mut() {
            if weight < *left {
                let a = weight / *left;
                if a > 0.0 {
                    let from = self.current;
                    self.current = [0, 1, 2].map(|i| from[i] + f64::from(a) * (end[i] - from[i]));
                }
                *left -= weight;
                return;
            }
            weight -= *left;
            self.current = *end;
            self.queue.pop_front();
        }
        self.cancel();
    }

    fn push(&mut self, pos: [f64; 3], weight: u32) {
        self.queue.push_back((pos, weight as f32));
        self.weight += weight as f32;
    }

    fn cancel(&mut self) {
        self.queue.clear();
        (self.remaining, self.weight) = (0.0, 0.0);
    }
}

/// `interpolationSteps` and `EntityType.updateInterval` where it is under 4 (26.4 `EntityTypes`; living ones default
/// to 3 and take their interval as steps, players 3 of 2); 0 for the fast-updating rest, which snap.
fn steps(name: &str) -> (u32, u32) {
    let interval = match name.strip_prefix("minecraft:").unwrap_or(name) {
        "player" => return (3, 2),
        "allay" | "mannequin" | "evoker_fangs" => 2,
        "block_display" | "item_display" | "text_display" => 1,
        "arrow" | "spectral_arrow" | "trident" | "item" | "experience_orb" | "falling_block" | "fishing_bobber" | "eye_of_ender" | "breeze_wind_charge"
        | "wind_charge" | "cushion" | "dragon_fireball" | "fireball" | "small_fireball" | "wither_skull" | "egg" | "ender_pearl" | "snowball" | "ice_ball"
        | "experience_bottle" | "splash_potion" | "lingering_potion" | "firework_rocket" | "llama_spit" | "tnt" => 0,
        _ => 3,
    };
    (interval, interval)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(x: f64, immediately: bool) -> Option<PositionPath> {
        Some(PositionPath::Stepped { steps: vec![([x, 0.0, 0.0], 3)], immediately })
    }

    fn run(lerp: &mut Lerp, pos: &mut [f64; 3], ticks: usize) -> Vec<f64> {
        (0..ticks)
            .map(|_| {
                lerp.interpolate(pos);
                (pos[0] * 1e4).round() / 1e4
            })
            .collect()
    }

    #[test]
    fn a_zombie_reaches_each_target_in_three_ticks() {
        let mut lerp = Lerp::for_kind("minecraft:zombie");
        let mut pos = [0.0; 3];
        lerp.interpolate_to(&mut pos, (0.0, 0.0), step(3.0, false), None);
        assert_eq!(pos[0], 0.0);
        assert_eq!(run(&mut lerp, &mut pos, 4), [1.0, 2.0, 3.0, 3.0]);
    }

    #[test]
    fn a_packet_mid_way_still_arrives_three_ticks_later() {
        let mut lerp = Lerp::for_kind("minecraft:zombie");
        let mut pos = [0.0; 3];
        lerp.interpolate_to(&mut pos, (0.0, 0.0), step(3.0, false), None);
        lerp.interpolate(&mut pos);
        lerp.interpolate_to(&mut pos, (0.0, 0.0), step(6.0, false), None);
        assert_eq!(run(&mut lerp, &mut pos, 4), [2.6667, 4.3333, 6.0, 6.0]);
    }

    #[test]
    fn an_immediate_path_drops_the_old_one() {
        let mut lerp = Lerp::for_kind("minecraft:zombie");
        let mut pos = [0.0; 3];
        lerp.interpolate_to(&mut pos, (0.0, 0.0), step(30.0, false), None);
        lerp.interpolate_to(&mut pos, (0.0, 0.0), step(3.0, true), None);
        assert_eq!(run(&mut lerp, &mut pos, 3), [1.0, 2.0, 3.0]);
    }

    #[test]
    fn a_player_takes_three_ticks_over_its_two_tick_interval() {
        let mut lerp = Lerp::for_kind("minecraft:player");
        let mut pos = [0.0; 3];
        lerp.interpolate_to(&mut pos, (0.0, 0.0), Some(PositionPath::Linear([3.0, 0.0, 0.0])), None);
        assert_eq!(run(&mut lerp, &mut pos, 3), [1.0, 2.0, 3.0]);
    }

    #[test]
    fn fast_types_snap() {
        let mut lerp = Lerp::for_kind("minecraft:arrow");
        let mut pos = [0.0; 3];
        lerp.interpolate_to(&mut pos, (0.0, 0.0), Some(PositionPath::Linear([1.0, 2.0, 3.0])), None);
        assert_eq!(pos, [1.0, 2.0, 3.0]);
    }
}
