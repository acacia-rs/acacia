//! Play packets of the client's session and workstation data: the respawn request, swing animation and recipe sets.
//! Layouts were checked with `javap -p -c` on the 26.4.1 classes (`ServerboundClientCommandPacket`,
//! `ClientboundSwingAnimationPacket`, `ClientboundUpdateRecipesPacket`). Disconnect and custom payload bodies are
//! [`crate::server::config`]'s (same layout in play); movement, input and ability bodies are in [`crate::packets`].

use crate::actions::Hand;
use crate::{Error, VarInt, Wire, read_varint, write_varint};

/// `ServerboundClientCommandPacket.Action`, by ordinal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ClientAction {
    #[default]
    PerformRespawn,
    RequestStats,
    RequestGameruleValues,
}

impl Wire for ClientAction {
    fn read(input: &mut &[u8]) -> Result<Self, Error> {
        match read_varint(input)? {
            0 => Ok(Self::PerformRespawn),
            1 => Ok(Self::RequestStats),
            2 => Ok(Self::RequestGameruleValues),
            _ => Err(Error::Invalid("client command")),
        }
    }

    fn write(&self, out: &mut Vec<u8>) {
        write_varint(*self as i32, out);
    }
}

crate::packets::packet!(ClientCommand { action: ClientAction });

/// `ClientboundSwingAnimationPacket`: the entity, the hand, then a `SwingAnimation` (`kind`: none 0, whack 1, stab 2;
/// duration in ticks).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SwingAnimation {
    pub entity: VarInt,
    pub hand: Hand,
    pub kind: VarInt,
    pub duration: VarInt,
}

impl Wire for SwingAnimation {
    fn read(input: &mut &[u8]) -> Result<Self, Error> {
        Ok(Self { entity: VarInt::read(input)?, hand: Hand::read(input)?, kind: VarInt::read(input)?, duration: VarInt::read(input)? })
    }

    fn write(&self, out: &mut Vec<u8>) {
        self.entity.write(out);
        self.hand.write(out);
        self.kind.write(out);
        self.duration.write(out);
    }
}

/// `SlotDisplays` type id of `item`.
const SLOT_DISPLAY_ITEM: i32 = 4;

/// `RecipePropertySet`s by key (`minecraft:smithing_base`...), each the item registry ids it accepts.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PropertySet {
    pub key: String,
    pub items: Vec<VarInt>,
}

/// One stonecutter input and the item it can cut it into (`SelectableRecipe`'s display, an `item` slot display). The
/// input is a direct holder set of item ids.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StonecutterOption {
    pub input: Vec<VarInt>,
    pub result: VarInt,
}

impl Wire for StonecutterOption {
    fn read(input: &mut &[u8]) -> Result<Self, Error> {
        let n = match read_varint(input)? {
            0 => return Err(Error::Invalid("tag ingredient")),
            n => n - 1,
        };
        let items = (0..n).map(|_| VarInt::read(input)).collect::<Result<_, _>>()?;
        if read_varint(input)? != SLOT_DISPLAY_ITEM {
            return Err(Error::Invalid("slot display"));
        }
        Ok(Self { input: items, result: VarInt::read(input)? })
    }

    fn write(&self, out: &mut Vec<u8>) {
        write_varint(self.input.len() as i32 + 1, out);
        self.input.iter().for_each(|item| item.write(out));
        write_varint(SLOT_DISPLAY_ITEM, out);
        self.result.write(out);
    }
}

/// `ClientboundUpdateRecipesPacket`: the property sets, then the stonecutter's options in menu-button order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct UpdateRecipes {
    pub property_sets: Vec<PropertySet>,
    pub stonecutter: Vec<StonecutterOption>,
}

impl Wire for PropertySet {
    fn read(input: &mut &[u8]) -> Result<Self, Error> {
        Ok(Self { key: String::read(input)?, items: Vec::read(input)? })
    }

    fn write(&self, out: &mut Vec<u8>) {
        self.key.write(out);
        self.items.write(out);
    }
}

impl Wire for UpdateRecipes {
    fn read(input: &mut &[u8]) -> Result<Self, Error> {
        Ok(Self { property_sets: Vec::read(input)?, stonecutter: Vec::read(input)? })
    }

    fn write(&self, out: &mut Vec<u8>) {
        self.property_sets.write(out);
        self.stonecutter.write(out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(value: &impl Wire) -> Vec<u8> {
        let mut out = Vec::new();
        value.write(&mut out);
        out
    }

    #[test]
    fn bodies_round_trip() {
        let recipes = UpdateRecipes {
            property_sets: vec![PropertySet { key: "minecraft:smithing_base".into(), items: vec![VarInt(5), VarInt(300)] }],
            stonecutter: vec![StonecutterOption { input: vec![VarInt(6)], result: VarInt(700) }],
        };
        assert_eq!(UpdateRecipes::read(&mut &bytes(&recipes)[..]), Ok(recipes));
        let swing = SwingAnimation { entity: VarInt(300), hand: Hand::Main, kind: VarInt(1), duration: VarInt(6) };
        assert_eq!(bytes(&swing), [0xAC, 0x02, 0, 1, 6]);
        assert_eq!(bytes(&ClientCommand { action: ClientAction::RequestStats }), [1]);
    }

    #[test]
    fn the_stonecutter_reader_reads_what_this_writes() {
        let recipes = UpdateRecipes {
            property_sets: vec![PropertySet { key: "a:b".into(), items: vec![VarInt(1)] }],
            stonecutter: vec![StonecutterOption { input: vec![VarInt(6)], result: VarInt(700) }],
        };
        let parsed = crate::recipes::read_update_recipes(&mut &bytes(&recipes)[..]).unwrap();
        assert_eq!((parsed[0].input.accepts(6), parsed[0].result), (true, Some((700, 1))));
    }
}
