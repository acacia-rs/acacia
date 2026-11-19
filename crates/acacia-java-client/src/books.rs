//! The book and quill screens' answer, `EditBook`: the whole book at once, sent as the screen closes.

use acacia_java_proto::VarInt;
use acacia_java_proto::actions::EditBook;
use acacia_java_proto::ids::play::serverbound as to;

use crate::frame::Error;
use crate::inventory::window_slot;
use crate::join::Client;

impl Client {
    /// `BookEditScreen.saveChanges` (no title: the local copy takes the pages too) or `BookSignScreen.saveChanges`
    /// (a title signs it). `slot`: the hotbar slot holding the book, or 40 for the offhand. Queued like actions, so it
    /// follows a `UseItem` queued the same tick: Grim's ExploitB wants the book opened before each edit.
    pub fn edit_book(&mut self, slot: i32, pages: Vec<String>, title: Option<String>) -> Result<(), Error> {
        if title.is_none()
            && let Some(book) = window_slot(slot).and_then(|i| self.inventory.slots.get_mut(i)).and_then(Option::as_mut)
        {
            book.components.book_pages = Some(pages.clone());
        }
        self.queue(to::EDIT_BOOK, &EditBook { slot: VarInt(slot), pages, title })
    }
}
