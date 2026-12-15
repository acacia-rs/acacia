//! Ground/air travel (bedsim `simulateMovement`).

use crate::block_effects::{apply_ascendable_movement, apply_stuck_speed_multiplier};
use crate::collide::overlapped_cells;
use crate::constants::*;
use crate::math::{BlockPos, block_pos, sub};
use crate::motion::*;
use crate::sim::Sim;
use crate::state::PlayerState;
use crate::world::{LiquidKind, Traversal, WorldView};

impl<W: WorldView + ?Sized> Sim<'_, W> {
    /// The vertical traversal the player is in: the feet's block, else scaffolding underfoot or overlapped by the
    /// box (BDS fuzz: a jump beside a column climbs it).
    pub(crate) fn traversal(&self, st: &PlayerState) -> Traversal {
        let own = self.w.block(block_pos(st.pos)).traversal;
        let is_scaffolding = |p: BlockPos| self.w.block(p).traversal == Traversal::Scaffolding;
        if own == Traversal::None
            && (st.supporting_block.is_some_and(is_scaffolding) || overlapped_cells(&st.bounding_box()).any(is_scaffolding))
        {
            return Traversal::Scaffolding;
        }
        own
    }

    /// Runs one tick of travel; false when part of the needed world is unknown.
    pub(crate) fn simulate_movement(&self, st: &mut PlayerState) -> bool {
        let mut vel = st.vel;
        if vel[1].abs() < 1e-8 {
            vel[1] = 0.0;
        }
        // Horizontal speeds under f32 epsilon stop, keeping their sign (strict BDS gdb watch: of 40 decaying z speeds,
        // up to 1.1915e-7 became -0.0 and from 1.2779e-7 friction went on; the leftover moved a walk start an ulp).
        for i in [0, 2] {
            if vel[i].abs() < f32::EPSILON {
                vel[i] = 0.0f32.copysign(vel[i]);
            }
        }
        st.set_vel(vel);

        let was_swim_pose = st.swim_pose();
        let grace = DEFAULT_SWIM_WATER_GRACE_TICKS;
        st.swim_water_grace_ticks = st.swim_water_grace_ticks.min(grace);
        let (water, lava) = self.touching_water_and_lava(st);
        let in_water = !water.is_empty();
        st.swim_water_contact = in_water;
        if was_swim_pose && !st.swim_pose() && !st.gliding {
            let available = self.pose_collisions_available(st);
            if !self.restore_upright_pose(st, available) {
                return false;
            }
        }
        if in_water && st.swimming {
            st.swim_water_grace_ticks = grace;
            st.set_swimming_pose_flags();
        }

        self.launch_spin(st, in_water);
        let mut known = self.travel(st, in_water, &water, &lava);
        st.spin.end_tick(st.collide_x || st.collide_z, st.on_ground);

        let had_swim_pose = st.swim_pose();
        if in_water {
            st.swim_water_grace_ticks = grace;
        } else if st.swim_water_grace_ticks > 0 {
            st.swim_water_grace_ticks -= 1;
        }
        if known && had_swim_pose && !st.swim_pose() && !st.gliding {
            let available = self.pose_collisions_available(st);
            known = self.restore_upright_pose(st, available);
        }
        known
    }

    fn travel(&self, st: &mut PlayerState, in_water: bool, water: &[[i32; 3]], lava: &[[i32; 3]]) -> bool {
        st.glide_wear.sync(st.equipment.elytra_uses, st.gliding);
        st.glide_impact = 0.0;
        // BDS `TravelTypeSensingSystem` picks flying over liquid travel.
        if st.flight.travel {
            return (!st.gliding || self.stop_gliding(st)) && self.fly(st);
        }
        // A flight's first tick: its vertical input on the walking travel (strict BDS, drill `flight`).
        let idle_friction = crate::flight::control_vertical(st);
        // Observed lava takes precedence over retained water evidence.
        let water_travel = in_water || (st.swimming && st.swim_water_grace_ticks > 0 && lava.is_empty());
        if water_travel || !lava.is_empty() {
            attempt_knockback(st);
            if water_travel {
                if st.gliding {
                    if !self.stop_gliding(st) {
                        return false;
                    }
                    st.glide_boost_ticks = 0;
                }
                let can_sink = st.want_down || !st.swimming && self.standing_head_in(st, LiquidKind::Water);
                return self.apply_liquid_flow(st, water, LiquidKind::Water)
                    && self.simulate_liquid_travel(st, LiquidKind::Water, in_water, can_sink);
            }
            return self.apply_liquid_flow(st, lava, LiquidKind::Lava)
                && self.simulate_liquid_travel(st, LiquidKind::Lava, true, true);
        }

        let mut under = self.w.block(block_pos(sub(st.pos, [0.0, 0.5, 0.0])));
        let mut block_friction = DEFAULT_AIR_FRICTION;
        let mut speed = st.air_speed;
        if st.on_ground {
            block_friction *= under.friction;
            let mut accel_mult = under.acceleration_friction_multiplier;
            if st.equipment.soul_speed > 0 && under.soul_speed_neutralizes {
                accel_mult = 1.0;
            }
            let accel_friction = (under.friction * accel_mult) * DEFAULT_AIR_FRICTION;
            // BDS's f32 order, read off its move-relative speed on soul sand: the ratio cubed, then times the speed
            // (multiplying in turn is one ulp off sprinting; dividing by a cube is further off).
            let ratio = (DEFAULT_AIR_FRICTION * DEFAULT_BLOCK_FRICTION) / accel_friction;
            speed = st.movement_speed * ((ratio * ratio) * ratio);
        }
        block_friction *= idle_friction.unwrap_or(1.0);
        if st.gliding && st.effects.levitation.is_some() && !self.stop_gliding(st) {
            return false;
        }
        if st.gliding {
            if st.equipment.elytra && st.glide_wear.usable(st.equipment.elytra_uses) && !st.on_ground {
                st.glide_wear.step();
                return self.glide(st);
            }
            if !self.stop_gliding(st) {
                return false;
            }
        }

        attempt_knockback(st);
        let traversal = self.traversal(st);
        // Scaffolding's climb replaces the jump outright, sprint boost included (BDS fuzz). The jump goes before
        // the walk impulse, as Linux BDS writes them (DESIGN.md "Off-axis ulp corrections").
        if traversal != Traversal::Scaffolding {
            self.attempt_jump(st);
        }
        move_relative(st, speed);
        let inside = self.w.block(block_pos(st.pos));
        let scaffold_descend = apply_ascendable_movement(st, traversal);

        let near_climbable = inside.climbable;
        if near_climbable {
            let mut v = st.vel;
            if v[1] < -CLIMB_SPEED {
                v[1] = -CLIMB_SPEED;
            }
            if st.effective_jumping {
                v[1] = CLIMB_SPEED;
                // A jump the climb takes over starts no jump delay (BDS fuzz 145851, one sample: it jumped again
                // 6 ticks later on landing).
                st.jump_delay = 0;
            }
            if st.sneaking && v[1] < 0.0 {
                v[1] = 0.0;
            }
            st.set_vel(v);
        }

        let stuck = apply_stuck_speed_multiplier(st);
        let before_edge = st.vel;
        if !self.sweep_loaded(st) || !self.avoid_edge(st) {
            return false;
        }
        let mut old_vel = st.vel;
        let old_on_ground = st.on_ground;
        let old_y = st.pos[1];
        if !self.try_collisions(st) {
            return false;
        }
        update_fall_distance(st, old_y);
        if scaffold_descend || near_climbable {
            st.fall_distance = 0.0;
        }

        under = match st.supporting_block {
            Some(sp) => self.w.block(sp),
            None => {
                let b = self.w.block(block_pos(sub(st.pos, [0.0, 0.2, 0.0])));
                let [x, y, z] = block_pos(st.pos);
                match b.air.then(|| self.w.block([x, y - 1, z])) {
                    Some(below) if below.fence_or_wall => below,
                    _ => b,
                }
            }
        };
        st.mov = st.vel;
        // The edge stop shortens the move but keeps the velocity, unless it stopped that axis outright (BDS fuzz
        // 145851 tick 281, `edge` drills).
        for i in [0, 2] {
            if st.mov[i] != 0.0 {
                st.vel[i] = before_edge[i];
            }
        }
        if stuck {
            st.set_vel([0.0; 3]);
            old_vel = [0.0; 3];
        }
        set_post_collision_motion(st, old_vel, old_on_ground, &under, st.gravity);

        let mut v = st.vel;
        if !scaffold_descend {
            if let Some(amp) = st.effects.levitation {
                let lev = LEVITATION_GRAVITY_MULTIPLIER * (amp + 1) as f32;
                // The 0.98 applies here too (BDS, as Java; a steady climb is 0.04537, not bedsim's 0.05).
                v[1] = (v[1] + (lev - v[1]) * 0.2) * NORMAL_GRAVITY_MULTIPLIER;
            } else if st.has_gravity {
                v[1] -= effective_gravity(st, v);
                v[1] *= NORMAL_GRAVITY_MULTIPLIER;
            }
        }
        v[0] *= block_friction;
        v[2] *= block_friction;
        // A wall climb sets the speed after the move and gravity, from this tick's collision (vanilla client).
        if self.w.block(block_pos(st.pos)).climbable && (st.collide_x || st.collide_z) {
            v[1] = CLIMB_SPEED;
        }
        st.set_vel(v);
        if self.support_under_box(st).is_some() {
            walk_on_block(st, &self.w.block(self.standing_on_block(st)), v[1]);
        }
        self.apply_inside_block_effects(st);
        self.apply_honey_wall_slide(st);
        self.apply_bubble_columns(st);
        true
    }

    fn glide(&self, st: &mut PlayerState) -> bool {
        st.on_ground = false;
        simulate_glide(st);
        let stuck = apply_stuck_speed_multiplier(st);
        if !self.sweep_loaded(st) {
            return false;
        }
        let (old_y, pre) = (st.pos[1], st.vel);
        if !self.try_collisions(st) {
            return false;
        }
        update_fall_distance(st, old_y);
        st.glide_impact = glide_impact(pre, st.vel);
        st.mov = st.vel;
        if stuck {
            st.set_vel([0.0; 3]);
        }
        self.apply_inside_block_effects(st);
        self.apply_honey_wall_slide(st);
        self.apply_bubble_columns(st);
        true
    }

    fn attempt_jump(&self, st: &mut PlayerState) {
        if !st.jumping || !st.on_ground || st.jump_delay > 0 || st.swim_exit_jump_delay > 0 {
            return;
        }
        let mut height = st.jump_height;
        let inside = self.w.block(block_pos(st.pos));
        let below = self.w.block(block_pos(sub(st.pos, [0.0, 0.1, 0.0])));
        if inside.honey || below.honey {
            height *= 0.6;
        }
        let v = jump_impulse(st.vel, height, st.yaw, st.sprinting);
        st.jump_delay = JUMP_DELAY_TICKS;
        st.set_vel(v);
        st.jumped = true;
    }
}
