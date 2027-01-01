//! Fireworks, instruments, ominous bottles and shield bases. Layouts from the 26.4.1 `FireworkExplosion.STREAM_CODEC`
//! (shape, colour list, fade list, trail, twinkle), `Fireworks.STREAM_CODEC` (var-int flight, list of explosions),
//! `Instrument.STREAM_CODEC` (a registry holder), and the var-int `ominous_bottle_amplifier` and `base_color`.

use super::{BASE_COLOR, ComponentValue, FIREWORKS, FIREWORK_EXPLOSION, INSTRUMENT, OMINOUS_BOTTLE_AMPLIFIER, read_holder};
use crate::wire::read_len;
use crate::{Error, Wire, read_varint, write_varint};

/// `FireworkExplosion.Shape` by id: small ball, large ball, star, creeper, burst.
pub type FireworkShape = i32;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FireworkExplosion {
    pub shape: FireworkShape,
    /// RGB ints, written as plain 4-byte values.
    pub colors: Vec<i32>,
    pub fade_colors: Vec<i32>,
    pub trail: bool,
    pub twinkle: bool,
}

impl FireworkExplosion {
    fn read(input: &mut &[u8]) -> Result<Self, Error> {
        let ints = |input: &mut &[u8]| -> Result<Vec<i32>, Error> { (0..read_len(input)?).map(|_| i32::read(input)).collect() };
        let shape = read_varint(input)?;
        let (colors, fade_colors) = (ints(input)?, ints(input)?);
        Ok(Self { shape, colors, fade_colors, trail: bool::read(input)?, twinkle: bool::read(input)? })
    }

    fn write(&self, out: &mut Vec<u8>) {
        write_varint(self.shape, out);
        for list in [&self.colors, &self.fade_colors] {
            write_varint(list.len() as i32, out);
            list.iter().for_each(|c| c.write(out));
        }
        self.trail.write(out);
        self.twinkle.write(out);
    }
}

component_value!(FireworkExplosion, FIREWORK_EXPLOSION, |input| FireworkExplosion::read(input), |v, out| FireworkExplosion::write(v, out));

/// A rocket: flight duration in gunpowder units and its stars. Stars past 256 fail the client's decode.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Fireworks {
    pub flight_duration: i32,
    pub explosions: Vec<FireworkExplosion>,
}

pub const MAX_EXPLOSIONS: usize = 256;

component_value!(
    Fireworks,
    FIREWORKS,
    |input| Ok(Self {
        flight_duration: read_varint(input)?,
        explosions: (0..read_len(input)?).map(|_| FireworkExplosion::read(input)).collect::<Result<_, _>>()?,
    }),
    |v, out| {
        write_varint(v.flight_duration, out);
        write_varint(v.explosions.len().min(MAX_EXPLOSIONS) as i32, out);
        v.explosions.iter().take(MAX_EXPLOSIONS).for_each(|e| e.write(out));
    }
);

/// A goat horn's `instrument` by registry id, written as a holder (id + 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstrumentHolder(pub i32);
component_value!(InstrumentHolder, INSTRUMENT, |input| read_holder(input).map(Self), |v, out| write_varint(v.0 + 1, out));

/// An ominous bottle's amplifier (0-4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OminousBottleAmplifier(pub i32);
component_value!(OminousBottleAmplifier, OMINOUS_BOTTLE_AMPLIFIER, |input| read_varint(input).map(Self), |v, out| write_varint(v.0, out));

/// A shield's base colour: a Java `DyeColor` id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BaseColor(pub i32);
component_value!(BaseColor, BASE_COLOR, |input| read_varint(input).map(Self), |v, out| write_varint(v.0, out));
