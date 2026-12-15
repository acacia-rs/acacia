//! Movement constants (bedsim `constants.go`).

pub const DEFAULT_JUMP_HEIGHT: f32 = 0.42;
pub const DEFAULT_AIR_FRICTION: f32 = 0.91;
pub const DEFAULT_BLOCK_FRICTION: f32 = 0.6;
/// Horizontal speed a walker keeps per tick on default ground.
pub const DEFAULT_GROUND_DRAG: f32 = DEFAULT_BLOCK_FRICTION * DEFAULT_AIR_FRICTION;
pub const NORMAL_GRAVITY_MULTIPLIER: f32 = 0.98;
pub const LEVITATION_GRAVITY_MULTIPLIER: f32 = 0.05;
pub const NORMAL_GRAVITY: f32 = 0.08;
pub const SLOW_FALLING_GRAVITY: f32 = 0.01;
pub const STEP_HEIGHT: f32 = 0.5625;
pub const SLIME_BOUNCE_MULTIPLIER: f32 = -1.0;
pub const SLIME_MIN_BOUNCE_SPEED: f32 = 0.08000012;
pub const BED_BOUNCE_MULTIPLIER: f32 = -0.75;
pub const CLIMB_SPEED: f32 = 0.2;
pub const MAX_CONSUMING_IMPULSE: f32 = 0.1225;
pub const MAX_SNEAK_IMPULSE: f32 = 0.3;
/// The forward input a sprint start needs and the input length keeping one needs (BDS, 1/sqrt 2).
pub const SPRINT_MIN_IMPULSE: f32 = std::f32::consts::FRAC_1_SQRT_2;
pub const DEFAULT_UNDERWATER_MOVEMENT_SPEED: f32 = 0.02;
pub const DEFAULT_LAVA_MOVEMENT_SPEED: f32 = 0.02;
pub const DEFAULT_SWIM_SPEED_MULTIPLIER: f32 = 1.0;
pub(crate) const GLIDE_FALL_DISTANCE_VELOCITY_THRESHOLD: f32 = -0.5;
/// Air acceleration picked by the sprint flag alone; it never scales with the movement attribute.
pub const WALK_AIR_SPEED: f32 = 0.02;
/// One ulp under 0.026 (Java's literal): read live from Linux BDS's move-relative (DESIGN.md "Off-axis ulp corrections").
pub const SPRINT_AIR_SPEED: f32 = 0.025999999;
pub const WATER_DRAG: f32 = 0.8;
pub const DEFAULT_MOVEMENT_SPEED: f32 = 0.1;
pub const SPRINT_SPEED_MULTIPLIER: f32 = 1.3;
/// BDS freezing: +1/140 a tick in powder snow, -1/70 out of it; the movement attribute takes
/// freeze * -0.05 ("Freeze effect").
pub const FREEZE_GAIN: f32 = 1.0 / 140.0;
pub const FREEZE_LOSS: f32 = 1.0 / 70.0;
pub const FREEZE_SPEED_MODIFIER: f32 = -0.05;

pub const DEFAULT_PLAYER_WIDTH: f32 = 0.6;
pub const DEFAULT_PLAYER_HEIGHT: f32 = 1.8;
pub const SNEAKING_PLAYER_HEIGHT: f32 = 1.49;
pub const CRAWLING_PLAYER_HEIGHT: f32 = 0.6;

/// Eye offsets above the feet; `PlayerAuthInput.position` is feet + this. 1.62001 is BDS's (see README).
pub const DEFAULT_PLAYER_HEIGHT_OFFSET: f32 = 1.62001;
pub const SNEAKING_PLAYER_HEIGHT_OFFSET: f32 = 1.27;
pub const COMPACT_PLAYER_HEIGHT_OFFSET: f32 = 0.4;

/// Emergent (never clamped): `(v - 0.08) * 0.98 = v`.
pub const TERMINAL_VELOCITY: f32 = -3.92;

pub const JUMP_DELAY_TICKS: u64 = 10;
pub const GLIDE_BOOST_TICKS: i64 = 20;
pub const DEFAULT_SWIM_WATER_GRACE_TICKS: i64 = 10;

/// Flight (BDS 1.26.52, README "Flight"): the default fly speed ability and the sprint's multiple of it.
pub const DEFAULT_FLY_SPEED: f32 = 0.05;
/// A second jump press within this many ticks of the first toggles the flight.
pub const FLY_TRIGGER_TICKS: i32 = 7;
pub const FLY_SPRINT_MULTIPLIER: f32 = 2.0;
/// Vertical speed added per tick holding WantUp / WantDown, times the vertical fly speed ability.
pub const FLY_UP_ACCELERATION: f32 = 0.15;
pub const FLY_DOWN_ACCELERATION: f32 = -0.22;
/// Vertical drag after the move: 1 - 0.39999998, which is 0.6 in f32.
pub const FLY_VERTICAL_DRAG: f32 = 0.6;
/// Friction multipliers of a flight tick without horizontal input; creative also scales the vertical speed by
/// its value before the move when there is no vertical input either.
pub const CREATIVE_IDLE_FLY_FRICTION: f32 = 0.375;
pub const IDLE_FLY_FRICTION: f32 = 0.75;

/// Grounded acceleration adjustment on soul sand; drag keeps the plain friction.
pub const SOUL_SAND_ACCELERATION_FRICTION_MULTIPLIER: f32 = 1.225;
