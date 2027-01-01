use acacia_bot::survival::{Destination, EquipMethod};
use acacia_bot::Bot;

use crate::support::{Error, Pad};

/// Gives `item[:enchantment:level]`, enchants it in the hand and puts it on.
pub async fn wear(bot: &mut Bot, pad: &Pad, piece: &str) -> Result<(), Error> {
    let mut parts = piece.split(':');
    let item = parts.next().unwrap_or_default();
    let name = format!("minecraft:{item}");
    pad.run(bot, &format!("/clear @s {item}"));
    pad.run(bot, &format!("/give @s {item}"));
    bot.wait_ticks(20).await?;
    if let (Some(enchantment), Some(level)) = (parts.next(), parts.next()) {
        let given = bot.find_item_named(&name).ok_or_else(|| format!("{item} was not given"))?;
        bot.equip(given, Destination::Hand).await?;
        bot.wait_ticks(10).await?;
        pad.run(bot, &format!("/enchant @s {enchantment} {level}"));
        bot.wait_ticks(20).await?;
    }
    let to = match item {
        i if i.ends_with("_helmet") => Destination::Head,
        i if i.ends_with("_leggings") => Destination::Legs,
        i if i.ends_with("_boots") => Destination::Feet,
        _ => Destination::Chest,
    };
    let from = bot.find_item_named(&name).ok_or_else(|| format!("{item} was not given"))?;
    let method = if std::env::var_os("FUZZ_EQUIP_USE").is_some() { EquipMethod::Use } else { EquipMethod::Inventory };
    bot.equip_by(from, to, method).await?;
    bot.wait_ticks(20).await?;
    println!("wearing {piece}: {:?}", bot.bedrock().and_then(|b| b.movement()).map(|m| m.equipment()));
    if std::env::var_os("FUZZ_DEBUG").is_some() {
        let inv = &bot.state().inventory;
        println!("  armor {:?}\n  hand {:?}", inv.armor, inv.main[usize::from(inv.selected_hotbar_slot)]);
    }
    Ok(())
}
