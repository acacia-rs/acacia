//! A leap's controls tick by tick ([`LeapCtl::keys`](super::leap::LeapCtl::keys)), as the tick-level search
//! (`keyed`) finds them for a leap no shape lands. Each tick's yaw is kept as a turn off the line at the target, so
//! a start a little off the planned one still steers at it.

/// Ticks a keyed leap may take, run-up included.
pub(crate) const MAX_KEYS: usize = 40;
/// Degrees per turn step: a 64th of a circle.
const STEP: f32 = 360.0 / 64.0;
const TURN_BITS: u8 = 0x3f;
const JUMP: u8 = 1 << 6;
const COAST: u8 = 1 << 7;

/// One tick: the turn off the target line in steps (-32..=31), whether jump is pressed, whether forward is let go.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Key(u8);

impl Key {
    pub fn new(turn: i32, jump: bool, coast: bool) -> Self {
        Self((turn.rem_euclid(64) as u8) | if jump { JUMP } else { 0 } | if coast { COAST } else { 0 })
    }

    /// The turn step nearest `degrees` off the target line.
    pub fn turn_of(degrees: f32) -> i32 {
        (degrees / STEP).round() as i32
    }

    /// Degrees off the line at the target.
    pub fn yaw_off(self) -> f32 {
        let turn = i32::from(self.0 & TURN_BITS);
        (if turn >= 32 { turn - 64 } else { turn }) as f32 * STEP
    }

    pub fn jump(self) -> bool {
        self.0 & JUMP != 0
    }

    pub fn coast(self) -> bool {
        self.0 & COAST != 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keys {
    keys: [Key; MAX_KEYS],
    len: u8,
}

impl Keys {
    pub const NONE: Keys = Keys { keys: [Key(0); MAX_KEYS], len: 0 };

    /// The key of the move's `tick`-th tick; past the last one, straight at the target.
    pub fn get(&self, tick: u16) -> Key {
        if tick < u16::from(self.len) { self.keys[usize::from(tick)] } else { Key::default() }
    }

    pub fn len(&self) -> usize {
        usize::from(self.len)
    }

    /// With `key` after the last, if there is room.
    pub fn with(mut self, key: Key) -> Option<Self> {
        let len = self.len();
        *self.keys.get_mut(len)? = key;
        self.len += 1;
        Some(self)
    }

    /// With every tick from `from` on turned `steps` more.
    pub fn turned(mut self, from: usize, steps: i32) -> Self {
        let len = self.len();
        for k in &mut self.keys[from.min(len)..len] {
            let off = Key::turn_of(k.yaw_off()) + steps;
            *k = Key::new(off, k.jump(), k.coast());
        }
        self
    }
}
