//! `destroy`: ten dirt in the first hotbar slot. In survival `destroy_item` is refused; in creative it deletes three,
//! then the other seven, each read back from the server's copy of the slot. Then the own inventory opens and closes.

use acacia_bot::items::SlotRef;

use crate::drills::{check, server_nbt, start, Outcome};
use crate::Drill;

pub const NAMES: &[&str] = &["destroy"];

const SLOT_0_COUNT: &str = "Inventory[{Slot:0b}].count";

pub async fn run(d: &mut Drill, x: i32) -> Outcome {
    let base = start(d, x, &["give @s dirt 10"]).await?;
    let survival = d.bot.destroy_item(SlotRef::Main(0), 3).await;
    d.bot.command("gamemode creative @s");
    d.ticks(10).await?;
    let some = d.bot.destroy_item(SlotRef::Main(0), 3).await;
    let after_some = server_nbt(d, "destroy-3", SLOT_0_COUNT).await?;
    let rest = d.bot.destroy_item(SlotRef::Main(0), 7).await;
    let after_rest = server_nbt(d, "destroy-all", SLOT_0_COUNT).await?;
    d.bot.open_inventory();
    d.ticks(2).await?;
    let closed = d.bot.close_container().await;
    d.ticks(5).await?;
    let ok = survival.is_err() && some.is_ok() && after_some == "destroy-3 7" && rest.is_ok() && after_rest == "destroy-all" && closed.is_ok();
    let what = || format!("survival {survival:?}, 3: {some:?} -> {after_some:?}, 7: {rest:?} -> {after_rest:?}, close {closed:?}");
    Ok((base, check(ok, what)))
}
