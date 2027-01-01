# acacia-physics

Bedrock player movement simulation: a network-free, dependency-free (by default) Rust port of
[oomph-ac/bedsim](https://github.com/oomph-ac/bedsim) (MIT), commit
`34d11dc576aeb56a7f7f0541dbb5a600cc443488` (2026-09-16). The f32 operation order of bedsim is
kept except where BDS's own differs: the sine table and the walk acceleration (see "Deliberate deviations"). Module names follow the
bedsim files (`movement.rs` = `simulateMovement`, `collide.rs` = `tryCollisions`, `liquid*.rs` = `liquid.go`).

## API
- `tick(&mut PlayerState, &Input, &impl WorldView) -> TickOutput`: one 50 ms client tick. The
  output holds the feet/eye position, `delta` (velocity at the end of the tick, i.e. `PlayerAuthInput.delta`),
  `on_ground`, `vertical_collision`, `horizontal_collision`, `jumped`, `teleported`, and the processed `move_vector`.
- `apply_current(&mut PlayerState, &impl WorldView)`: one tick of liquid current added to the velocity
  without moving (BDS pushes a player it holds after a teleport).
- `Input`: held controls (raw move vector, yaw/pitch, jump, sneak, want_down, sprint, swim, glide, using_item);
  a flight toggles on a jump double tap (see "Flight").
  Start and stop edges are derived from the state, the same way as `toInputState` in the harness.
- `PlayerState`: `queue_teleport(feet)` (applied on the next tick, velocity reset to zero),
  `queue_knockback(vel)`, `apply_correction(feet, delta, on_ground)` (`apply_small_correction` with the states
  of the ticks before it keeps the server's box, see below), `set_movement_attribute(v)`,
  `set_freeze(f)`, `eye_position()`. Effects and equipment are set on `state.effects` and `state.equipment`
  (`acacia-bot` sets the effects from `MobEffect` and the equipment from the worn armour).
- `WorldView`: `block_collisions(pos)` (block-local boxes), `block(pos) -> BlockPhysics`, plus the defaulted
  `collisions(area)` and `is_area_loaded(area)`. `test_world::TestWorld` is a synthetic grid.
- Feature `acacia-world` (the crate's one dependency, off by default): `registry_world::RegistryWorld { view,
  registry }` is the `WorldView` of any `Terrain` (acacia-world's `BlockAccess` plus loaded columns) whose ids
  an acacia-world `BlockRegistry` names: the bot's `ChunkView`, or a server's level (sapling).
  `block_physics(registry, id, liquid_layer)` is the per-cell rule on its own; `liquid_of(state)` decodes a
  liquid's state.
- `collide_box(world, &Aabb, motion) -> Vec3`: how far a box that is not a player's (an item, orb, falling block
  or mob, as sapling moves them) gets, swept Y, X, Z with the player's clip and no step-up.
- Vehicles a player drives, not from bedsim but fitted to strict BDS (docs/research/riding-fishing-elytra.md
  "Horse", "Boat"): `horse(feet, yaw, speed)` + `horse_tick(state, &mut HorseJump, &RiderInput, world)` run a
  horse as a `PlayerState` with its own box, step and unscaled keys; `boat_tick(&mut BoatState, keys, world)`
  paddles a boat, and `wave_phases`/`wave_step` read its wave back out of a server correction.

## Ported
Gravity and drag, per-block friction (ice, blue ice, slime, honey) and soul sand acceleration, walk, sprint and
sneak speeds with the swift-sneak and item-use slowdowns, and sneak edge avoidance. Jumping includes the sprint
boost, the 10-tick jump delay and honey's reduced jump. Collisions sweep Y, then X, then Z, with a 0.5625 auto-step,
depenetration and one-way stuck handling. Also ported: supporting-block lookup; ladders and vines; cobweb and
Weaving; powder snow and berry-bush stuck multipliers; powder snow freeze (`frozen_ticks`, synced from the server's
"Freeze effect" modifier); scaffolding and powder-snow traversal; slime and bed bounce;
honey wall slide; and bubble columns. Liquids cover water and lava travel, swimming (with the swim hitbox and
water grace), currents including falling water, Depth Strider and the dolphin multiplier, and the ledge-exit
boost. Effects: jump boost, levitation, slow falling. Also ported: elytra gliding (including the firework boost
ticks), sneak, crawl and swim pose fitting under ceilings, teleports, knockback, and loaded-area freezing. Since
bedsim: riptide (launch, spin box, stop rules; the caller decides water or rain), spectator no-clip, crawl entry, and
powder snow's player-dependent shape (leather boots, a long fall).

## Not ported
Bedsim's client-drift correction and reconciliation, the step tie-breaker (always accepted, as with
`IgnoreClientStepTiebreaker`), slide offset, legacy sprint timing, server-forced sprint, the `AutoJumpingInWater`
input flag, and scaffolding's unsupported-bottom lip. Open residuals are tracked in docs/physics-gaps.md. Scaffolding
collides only under a player standing above it who isn't descending (`Sim::collides_for`). Speed and Slowness
come in through `set_movement_attribute`, which takes the server's `minecraft:movement` without its sprint and
freeze modifiers (the simulation adds both itself).

## Server moves
`queue_slide(feet, on_ground)` is a `MovePlayer` in Normal mode: over 3 ticks the player covers 1/(steps left) of the
way and loses its velocity, then moves as usual within the same tick. It is not acknowledged with `HandledTeleport`,
and a target that is not loaded is taken at once. Bedsim and Oomph skip movement on those ticks; this follows Boar,
which names the client's `onMovePlayerPacketNormal` and `MovementInterpolatorSystem`. `immobile` (the server's `NO_AI`
flag) stops all movement, gravity included, and movement resumes from zero velocity. Neither has been checked against
a vanilla capture of ours.

## Deliberate deviations from bedsim
Each was found by fuzzing against strict BDS (`acacia-bot` examples `fuzz` and `replay`) and fixes
mismatches there; `tests/bedsim_diff.rs` lists the bedsim scenarios that diverge because of them.
- The sine table (sprint-jump boost, glide look, swim pitch, horse leap) is Linux BDS's: `sinf(i / 10430.378f)`
  with glibc's `sinf` (`sinf.rs`), dumped from a live BDS 1.26.52.3 and matched in all 65536 entries. Go's
  table (bedsim) is a correctly rounded one and differs in two thirds of the entries by an ulp, which moved
  every off-axis sprint jump by 1–8 ulps. Windows BDS fills it with MSVC's `sinf`; old Windows traces do not
  see the difference at their 0.001 tolerance.
- Walk acceleration (`motion::move_relative`) rotates the impulse with libm `sinf`/`cosf` (glibc's, `sinf.rs`)
  instead of bedsim's chewxy/math32 `Sin`/`Cos`, and in BDS's order: impulse times speed factor first, then
  `x*cos - z*sin`, `x*sin + z*cos` (docs/DESIGN.md "Off-axis ulp corrections").
- The jump impulse comes before the walk impulse in `travel` (bedsim: after), and the sprint air speed is
  0.025999999 (`0x3cd4fdf3`, BDS's constant; Java's literal is 0.026). Both read live off Linux BDS.
- Corrections (`correction.rs`): BDS keeps its box and never rebuilds it from the position, so after a
  correction of an ulp or so the corrected centre does not say where its faces are, and rebuilding ours from it
  starts a run of ±1-ulp corrections. `PlayerState::apply_small_correction` keeps the faces that, moved by our
  own displacements of the last 20 ticks, land on every centre we shared with the server and then on the
  corrected one (else the faces nearest ours around it); corrections over 1e-4 still rebuild.
- Gliding follows BDS: the look vector from -pitch, its real horizontal length,
  BDS's gravity form (docs/research/riding-fishing-elytra.md). Over a long glide this drifts up to 1e-5
  from bedsim, which uses cos(pitch) (with BDS's sine table, under the fixture's 1e-5). Strict BDS showed 0 corrections over 14 live glides.
- The sneak slowdown lasts through the tick sneaking stops, and a sprint cannot start on that tick.
- A crouch forced by a low ceiling (sneak key up) is no sneak for edge avoidance; a held sneak avoids edges
  on the jump tick too.
- A sprint starts when the forward input, normalised and after the sneak slowdown, is at least 0.70710677,
  and lasts while the input's length is, with forward above 0 and strafe within 0.70710677 (BDS
  `IntentSprintTriggerSystem`). So sneaking blocks a sprint except with Swift Sneak 3 (0.75) going straight.
- Sneak ticks in water count towards the Swift Sneak warm-up although the slowdown is skipped there.
- Depth Strider: the water speed halves the level by the ground state before the move and the drag by the one
  after it, and on the tick a swim stops the speed still takes the sprint.
- No sneak slowdown in water (contact this tick), where sneak means sink. Sinking needs `want_down`
  (the vanilla client's `WantDown`, sent with every sneak) or else the top of a standing head (feet +
  1.8, whatever the pose) under water (a still source's surface is 8/9 high) and not swimming. Without
  `want_down` it loses to a held jump; with it, both apply and cancel out.
- In water (not swimming), a jump held on the previous tick ends a sprint and blocks one (the vanilla
  client's rule, seen in captures; it is what makes BDS drag sprinters heavily after a jump);
  sprinting with the breathing point under water swims (see below), and movement input with the sprint input
  held, or a ceiling too low to stand under, keeps the swim going; sneaking neither blocks a sprint (or sprint swim) start nor ends a sprint; a swimming jump lifts only with
  feet + 0.3 under the surface (else vertical speed is zeroed); and cobwebs slow travel as on land. The light
  water drag (0.9) follows the sprint alone: a swim whose sprint was cancelled drags at 0.8.
- Sprint swim start (from BDS 1.26.52's `SwimTriggerSystem` and `UnderWaterSensingSystem`): the breathing
  point (the eyes, feet + 1.62 standing) must be under its water cell's surface, cell + 1 - d/9 for liquid
  depth d (sources and falling water are full). Looking up, look y >= 0.15 from the pitch two inputs back (BDS reads
  the previous rotation before applying this input's),
  the breathing point's block and the block above the box centre's must also be non-air. A swim ends when its
  breathing point (feet + 0.4) is in an air block while looking up past acos(cos²(pitch)) > 45° (`SwimTriggerSystem`),
  again from the pitch two inputs back.
- Swimming up, the steering stops (vertical speed zeroed) only without liquid at the swim eye, feet + 0.4
  (bedsim: feet + 0.42).
- The supporting block is the colliding block whose centre is closest to the feet (bedsim: to the centre of
  the feet's cell).
- A cobweb is an inside-block effect like powder snow (BDS `EntityInsideSystem`): queued at the end of a tick
  from that tick's box and applied on the next, so a sneak that shrinks the box out of a web is still slowed.
- Powder snow has no sneak descent (bedsim: -0.15); a sneaker sinks at gravity and can jump.
- A fall that ends exactly on a surface lands, though the sweep clipped nothing.
- A box rebuilt from a corrected position snaps to a wall face it is inside by less than 1e-5 (the server's box
  touches it; its reported centre is rounded), and an axis it does not move on keeps its position.
- Sneak edge avoidance applies on the ground in liquid too.
- A crawl ends on any tick standing (else sneaking) fits, not only when a swim or glide ends, and its
  slowdown starts the tick after it begins.
- Ending a swim blocks jumping for 10 ticks, whether or not jump is held meanwhile.
- Liquid contact during a tick uses the box from before that tick's pose change (a swim ending at a
  ledge still gets water physics on that tick).
- While swimming, the sprint ends with the swim (on the same tick, with StopSwimming): when the player leaves
  the water or releases the sprint input, unless a ceiling is too low to stand. A swim start sees the sprint before the jump-in-water rule
  cancels it (the vanilla client then sends StartSprinting, StopSprinting and StartSwimming together).
- The slime and honey slowdown applies in water too and on landing ticks, keyed on the vertical speed at the
  end of the tick (any vy < 0.1, so a fast fall too), and only while the box is over the supporting block's collision
  shape (not one just walked off, nor honey's 1/16 inset rim). The block that slows is BDS
  `CurrentlyStandingOnBlockSystem`'s, not the supporting one: of the collision boxes crossing the plane 0.2 below
  the feet, the highest-topped, ties going to the centre closest to the feet; so slime under a carpet slows, but
  only while the player's centre is over it.
- A current takes no flow towards a dry neighbour that blocks motion (a fence or wall too, whatever its
  solid faces, but not a carpet); bedsim only stops it at a closed face.
- Climbing against a wall sets the vertical speed to 0.2 after the move and gravity, from that tick's
  collision; a held jump still sets it before the move, as in bedsim.
- Slime bounces with the speed at impact, `sqrt(v² + 2·g·fallen)` over the distance fallen that tick, also
  under liquid (where g is the liquid's gravity, 0.005 in water), but only from a downward speed of 0.08000012
  (BDS `ComputeBlockRestitutionSystem`): not a step down at the standing 0.0784, nor a slow sink in water.
- Water contact counts any liquid cell the shrunk box overlaps, however shallow, and so does the
  ledge-exit probe (but only by more than 1e-5: a box flush against the cell does not count).
- `apply_current` adds liquid currents while BDS holds a teleported player.
- Inside-block effects (powder snow, berry bushes, bubble columns) visit BDS's entity-inside cells,
  floor(min + 0.001)..=floor(max - 0.001), so a cell the box only grazes does nothing.
- A box overlapping a collider is never moved out of it (bedsim depenetrates until stuck for two ticks): along
  the shallowest axis it may move out but not further in, and BDS `MoveTowardsClosestSpaceSystem` pins the x/z
  velocity at 0.1 away from the mean centre of the overlapped boxes (+x+z when centred; an axis whose next block
  is taken turns round, or drops out if both sides are). Seen after a teleport into snow layers or a block
  placed on the player. The exception is an overlap of at most 0.01, which the sweep does move out along that
  axis (zeroing its velocity as a collision), because:
- A crouch ends, and any taller pose fits, with the box still up to 0.01 under a ceiling's edge (the fit test's
  box is 0.01 narrower each side): BDS stood up at 0.0083 and not at 0.0103 (drills `duck*`).
- The honey wall slowdown (x/z × 0.4) applies on the ground and rising too, up to the block's full height
  (bedsim and Java: its 15/16 top), and in lava, but never while the box touches water. It
  is an inside-block effect, once per honey cell the box is in (see the cells above): honey's box is inset
  1/16, so a box against it is in its cell, and one flush against a full block beside it is not.
- Levitation's vertical speed takes the 0.98 air drag too: v = (v + (0.05·level − v)·0.2)·0.98, a steady
  climb of 0.04537 a tick at level 1 (bedsim: 0.05); water and lava drilled (`levitation-liquids` trace).
- Weaving replaces any queued inside-block slowdown with (0.5, 0.25, 0.5), not only a cobweb's (BDS).
- A horizontal axis counts as collided when the move was cut by more than 1.19e-7 (BDS `FinalizeMoveSystem`).
- The standing eye offset is 1.62001 (BDS; bedsim: 1.62), so `PlayerAuthInput.position` matches the server's
  to the bit; with 1.62 it is an f32 ulp low at most heights and strict BDS corrects nearly every tick.
- Powder snow freezes: +1/140 a tick inside (not with leather boots), -1/70 outside, and the movement speed
  takes freeze × -0.05; bedsim has no freezing. BDS steps it per world tick, not per input,
  which drifts a step either way; `server_freeze` takes the server's value for a tick (the "Freeze effect"
  modifier on the movement attribute / -0.05) in place of the step.
  Freeze: the server reports it once per world tick, stamped with the last input it had processed. An input
  uses the last report stamped before it, so inputs processed in one world tick share a value, and a stamp
  repeated (a world tick without input) moves only the next input (`acacia-bot` `movement/rewind.rs`).
- StopSprinting always drops the sprint modifier, also while the server streams movement attributes.
- Scaffolding's climb replaces the jump outright, sprint boost included.
- A wall that stalled a sprint keeps blocking the next sprint start while the player stands still in liquid
  (zero horizontal velocity), however long: the sprint, and a swim with it, then starts a tick late. Not on
  land, and not when the wall was walked into (drills `pin*`).
- A sneak edge stop shortens the move but keeps the velocity of an axis it did not stop outright, on land
  and in liquid.

## Flight
Not in bedsim; read out of BDS 1.26.52 (Windows build, bdsre labels in brackets) and checked live: the
`acacia-bot` example `flight` (take off, hover, forward, sprint, diagonal, strafe-descend, up+down, land, drop)
drew 0 corrections in 3 rounds on strict BDS, recorded as `tests/traces/drills-flight.btrc.gz`.
`PlayerState::flight` holds the abilities (`may_fly`, `fly_speed`, `vertical_fly_speed`, `creative`) and state.
- Toggle (`FlyTriggerIntentSystem::fn0`): a jump press opens a 7-tick window; a press inside it toggles the
  flight (and leaves the window open). Needs `may_fly`, or flying to stop. BDS ignores the input's
  StartFlying flag, and grants the toggle only after a `PlayerAction` StartFlying (its handler adds the
  `PermissionFlyFlagComponent` that `FlyTriggerActionSystem` checks).
- `flying` follows the toggle at once, `travel` a tick later (the ability request is granted after the move):
  the toggle-on tick walks with gravity and 0.98 drag but already takes the vertical input; the toggle-off tick
  keeps the flight's speed and drag without the vertical input.
- Vertical input before the move (`VerticalFlySpeedControlSystem::fn0`): WantUp adds 0.15, WantDown -0.22
  (WantUpSlow 0.05 and WantDownSlow -0.15 are not sent), times `vertical_fly_speed`; WantUp and WantDown
  together zero the vertical speed. A tick with no horizontal input (both axes under 0.01) sets a friction
  override of 0.375 in creative, else 0.75 (`FrictionModifierOverrideComponent`), and in creative with no
  vertical input either scales the vertical speed by 0.375.
- Speed (`PlayerFlyingTravel::speed_flySpeed_sprintTimes2`, 141c89610): `fly_speed` x 2 sprinting.
- After the move: horizontal x 0.91 x friction (x the override; `PostMoveFriction::frictionOverride_x091`,
  141c72700; an axis within f32 epsilon stops), vertical x (1 - 0.39999998) = 0.6 and fall distance 0
  (`PlayerFlyingTravel::verticalDrag06_resetFall`, 141c6e4f0). No gravity or levitation (the levitation view
  excludes flyers). Flying takes precedence over liquid travel (`TravelTypeSensingSystem::fn0`).
- The sneak key only descends: no sneak pose or slowdown while flying. Landing does not end a flight (live: the
  landed and rise phases match with the flight continuing).
- A swim starting on the tick a flyer rests flush on a floor flies without the sprint boost, from the next tick
  with it; mid-water the same input keeps it (drill `flightw`).
- `FlyingPlayerStuckOnGroundWorkaroundSystem` turns a vertical speed of exactly 0 into the smallest f32, so
  `on_ground` stays false for a resting flyer.

## Entities
Not in bedsim; read out of BDS 1.26.52 (bdsre, labels in brackets) and drilled on strict BDS with the `acacia-bot`
example `entity_drill` (`tools/entity-drill.sh`): 9 phases (walk into, stand on, cross off-axis and side-swipe a
resting boat; walk into and stand on a minecart; stand inside, walk into and cross a cow held by slowness 255), 0
corrections, 2026-10-28.
- `WithEntities` adds the boxes of the solid entities around the player to `collisions(area)`; the caller picks them
  (`acacia-bot` `state::entities` solids). Only boats (and chest boats) are solid to a player: walking into a
  resting one steps up onto its top (box 1.4 x 0.455, wire y = box bottom + 0.375), as onto a block.
  `MoveCollisionSystem` fetches entity shapes only for a mover with `CollidableMobNearFlagComponent` (collidable
  mobs, 142fa64f0) or a minecart (stackables, 142fa6180), over the move's area grown by 0.25 (142f191b0).
- Minecarts are not solid to a player, and mobs neither block nor push a server-authoritative one: a player
  walking through a cow pushes the cow and keeps its own path, with no correction or motion packet.
- A tick collides with the boxes as the client tracked them a tick earlier: with same-tick boxes the off-axis phase
  missed the step-up on the tick a pushed boat moved (one correction, then two 2e-6 ones off the rebuilt box).
  `CopyCollisionShapesRewindSystem` (144843610) replays a player's stored shapes while it stays within 2 blocks.
- A boat drifting into a player standing flush beside it carries the player along: the player's box ends flush
  with the boat's on the axis it overlapped least (`PlayerState::push_out_of`; live 2026-11-11, boat drill after
  the dismount: per-tick pushes = the empty boat's steps, x0.81 a tick). A gdb watch saw it as a direct box write (Linux
  0x6d1391c, via 0x75897fc), not `MoveTowardsClosestSpace`'s velocity; the push lands a tick early or late from run to run (per-input push cadence), so
  `acacia-bot` also steps the player clear (docs/physics-gaps.md).
- Shulkers (`acacia-bot` solids, docs/research/shulker-peek-box.md): the shell's box steps 0.05 a tick toward
  the metadata peek, a 0.98 shell on its attach block, x/z inset 0.0001 (`entity-shulker` trace). Its solid-mob
  depenetration, which would lift a player off an opening shell, is not ported.

## WorldView contract
- `block_collisions`: block-local boxes (0..1, taller for fences and walls) of layer 0. They are used for collisions,
  support lookup and falling-liquid barriers. Liquids have none.
- `collisions(area)`: every non-empty world-space box with `Aabb::intersects(area)` (strict overlap greater than 1e-5
  on each axis). The default scans cells `floor(min)..=floor(max)`, starting y one cell lower.
- `block`: `BlockPhysics` holds air, friction, the acceleration multiplier, the climbable, cobweb, honey,
  bounce, inside and traversal flags, fence_or_wall, `liquid` from either layer (Bedrock `liquid_depth` d:
  `depth = 8 - (d & 7)`, `falling = d >= 8`), a solid-faces bitmask for liquid flow, and `bubble_column`.

## Differential tests
`tests/bedsim_diff.rs` replays `tests/fixtures/bedsim.json`: 40 scenarios and 2231 ticks, driven through the Go
original. Every tick must match position, velocity and fall distance within 1e-5, and all flags must match exactly.
The current maximum deviation is 0 (bit-exact). To regenerate after changing
`tools/diffharness/scenarios.go` or bumping bedsim in `tools/diffharness/go.mod`:

    go -C crates/acacia-physics/tools/diffharness run . ../../tests/fixtures/bedsim.json

`tools/diffharness/world.go` must stay in sync with `src/test_world.rs`.
