//! Components holding other stacks (`ItemStackTemplate`s), block predicates, a lodestone target and mob variants.

use super::{
    AXOLOTL_VARIANT, BUNDLE_CONTENTS, CAN_BREAK, CAN_PLACE_ON, CHARGED_PROJECTILES, CONTAINER, ComponentValue, LODESTONE_TRACKER, RARITY,
    TOOLTIP_DISPLAY, TROPICAL_FISH_BASE_COLOR, TROPICAL_FISH_PATTERN, TROPICAL_FISH_PATTERN_COLOR,
};
use crate::actions::BlockPos;
use crate::item::{Components, ItemStack, read_len};
use crate::{Error, VarInt, Wire, read_varint, write_varint};

/// `ItemStackTemplate`: item, count, patch; unlike `ItemStack` the item comes first.
fn read_template(input: &mut &[u8]) -> Result<ItemStack, Error> {
    let item = read_varint(input)?;
    let count = read_varint(input)?;
    Ok(ItemStack { item, count, components: Components::read(input)? })
}

fn write_template(stack: &ItemStack, out: &mut Vec<u8>) {
    write_varint(stack.item, out);
    write_varint(stack.count, out);
    stack.components.write(out);
}

fn read_templates(input: &mut &[u8]) -> Result<Vec<ItemStack>, Error> {
    (0..read_len(input)?).map(|_| read_template(input)).collect()
}

fn write_templates(stacks: &[ItemStack], out: &mut Vec<u8>) {
    write_varint(stacks.len() as i32, out);
    stacks.iter().for_each(|stack| write_template(stack, out));
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ChargedProjectiles(pub Vec<ItemStack>);
component_value!(ChargedProjectiles, CHARGED_PROJECTILES, |input| read_templates(input).map(Self), |v, out| write_templates(&v.0, out));

#[derive(Debug, Clone, PartialEq, Default)]
pub struct BundleContents(pub Vec<ItemStack>);
component_value!(BundleContents, BUNDLE_CONTENTS, |input| read_templates(input).map(Self), |v, out| write_templates(&v.0, out));

/// `ItemContainerContents`: one optional stack per slot, from slot 0.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Container(pub Vec<Option<ItemStack>>);
component_value!(
    Container,
    CONTAINER,
    |input| (0..read_len(input)?).map(|_| if bool::read(input)? { read_template(input).map(Some) } else { Ok(None) }).collect::<Result<_, _>>().map(Self),
    |v, out| {
        write_varint(v.0.len() as i32, out);
        for slot in &v.0 {
            slot.is_some().write(out);
            if let Some(stack) = slot {
                write_template(stack, out);
            }
        }
    }
);

/// One `BlockPredicate` naming `block` registry ids and nothing else, which is all this crate writes or reads back.
fn read_block_list(input: &mut &[u8]) -> Result<Vec<i32>, Error> {
    let only_blocks = Error::Invalid("block predicate beyond a block list");
    if read_len(input)? != 1 || !bool::read(input)? {
        return Err(only_blocks);
    }
    let size = read_varint(input)?.checked_sub(1).ok_or(Error::Invalid("block tag predicate"))?;
    let blocks = (0..size).map(|_| read_varint(input)).collect::<Result<_, _>>()?;
    // properties, nbt, exact components, partial components
    if bool::read(input)? || bool::read(input)? || read_len(input)? != 0 || read_len(input)? != 0 {
        return Err(only_blocks);
    }
    Ok(blocks)
}

fn write_block_list(blocks: &[i32], out: &mut Vec<u8>) {
    out.extend([1, 1]);
    write_varint(blocks.len() as i32 + 1, out);
    blocks.iter().for_each(|&id| write_varint(id, out));
    out.extend([0; 4]);
}

/// `AdventureModePredicate` of `block` registry ids.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CanPlaceOn(pub Vec<i32>);
component_value!(CanPlaceOn, CAN_PLACE_ON, |input| read_block_list(input).map(Self), |v, out| write_block_list(&v.0, out));

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CanBreak(pub Vec<i32>);
component_value!(CanBreak, CAN_BREAK, |input| read_block_list(input).map(Self), |v, out| write_block_list(&v.0, out));

/// Where a lodestone compass points: the dimension's key and the block, `None` once the lodestone is gone.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LodestoneTracker {
    pub target: Option<(String, BlockPos)>,
    pub tracked: bool,
}
component_value!(
    LodestoneTracker,
    LODESTONE_TRACKER,
    |input| Ok(Self {
        target: if bool::read(input)? { Some((String::read(input)?, BlockPos::read(input)?)) } else { None },
        tracked: bool::read(input)?,
    }),
    |v, out| {
        v.target.is_some().write(out);
        if let Some((dimension, pos)) = &v.target {
            dimension.write(out);
            pos.write(out);
        }
        v.tracked.write(out);
    }
);

/// `Rarity` by id: common, uncommon, rare, epic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rarity(pub i32);
component_value!(Rarity, RARITY, |input| read_varint(input).map(Self), |v, out| VarInt(v.0).write(out));

/// `TooltipDisplay`: the whole tooltip hidden, or just the listed component types' lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TooltipDisplay {
    /// Vanilla's default is true.
    pub split_lines: bool,
    pub hide_tooltip: bool,
    pub hidden: Vec<i32>,
}
component_value!(
    TooltipDisplay,
    TOOLTIP_DISPLAY,
    |input| Ok(Self { split_lines: bool::read(input)?, hide_tooltip: bool::read(input)?, hidden: (0..read_len(input)?).map(|_| read_varint(input)).collect::<Result<_, _>>()? }),
    |v, out| {
        v.split_lines.write(out);
        v.hide_tooltip.write(out);
        write_varint(v.hidden.len() as i32, out);
        v.hidden.iter().for_each(|&id| write_varint(id, out));
    }
);

/// `TropicalFish.Pattern`'s packed id: body size (0 small, 1 large) in the low byte, pattern index above it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TropicalFishPattern(pub i32);
component_value!(TropicalFishPattern, TROPICAL_FISH_PATTERN, |input| read_varint(input).map(Self), |v, out| VarInt(v.0).write(out));

/// A dye colour id (white 0 to black 15).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TropicalFishBaseColor(pub i32);
component_value!(TropicalFishBaseColor, TROPICAL_FISH_BASE_COLOR, |input| read_varint(input).map(Self), |v, out| VarInt(v.0).write(out));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TropicalFishPatternColor(pub i32);
component_value!(TropicalFishPatternColor, TROPICAL_FISH_PATTERN_COLOR, |input| read_varint(input).map(Self), |v, out| VarInt(v.0).write(out));

/// lucy, wild, gold, cyan, blue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AxolotlVariant(pub i32);
component_value!(AxolotlVariant, AXOLOTL_VARIANT, |input| read_varint(input).map(Self), |v, out| VarInt(v.0).write(out));
