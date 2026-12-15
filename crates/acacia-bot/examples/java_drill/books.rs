//! `book`: a book and quill in hand. The bot writes two pages, moves the book away and back by clicks (a page-less
//! hash would miss), replaces the second page, then signs it; the server's copy of the held item is read back after
//! each step.

use acacia_bot::books::PageEdit;
use acacia_bot::items::SlotRef;

use crate::drills::{check, server_nbt, start, Outcome};
use crate::Drill;

pub const NAMES: &[&str] = &["book"];

pub async fn run(d: &mut Drill, x: i32) -> Outcome {
    let base = start(d, x, &["give @s writable_book"]).await?;
    let wrote = d.bot.write_book(&["drill-one", "drill-two"]).await;
    d.ticks(10).await?;
    let written = server_nbt(d, "book-written", "SelectedItem").await?;
    let pages = d.bot.held_book_pages();
    d.bot.swap_items(SlotRef::Main(0), SlotRef::Main(9)).await.map_err(|e| format!("swap out: {e}"))?;
    d.bot.swap_items(SlotRef::Main(9), SlotRef::Main(0)).await.map_err(|e| format!("swap back: {e}"))?;
    d.ticks(10).await?;
    let resent = d.bot.java().map_or(0, |j| j.client().inventory.resent);
    let edited = d.bot.edit_book(&PageEdit::Replace { page: 1, text: "drill-three".into() });
    d.ticks(10).await?;
    let signed = d.bot.sign_book("Drill Title").await;
    d.ticks(10).await?;
    let held = server_nbt(d, "book-signed", "SelectedItem").await?;
    let ok = wrote.is_ok()
        && written.contains("drill-one")
        && written.contains("drill-two")
        && pages.as_ref().is_some_and(|(p, writable)| *writable && p.len() == 2)
        && resent == 0
        && edited.is_ok()
        && signed.is_ok()
        && held.contains("written_book")
        && held.contains("Drill Title")
        && held.contains("drill-three");
    let what = || format!("write {wrote:?} -> {written:?}, mirrored {pages:?}, {resent} resent, edit {edited:?}, sign {signed:?} -> {held:?}");
    Ok((base, check(ok, what)))
}
