//! Java books: the book screens send the whole book in one `EditBook` as they close (acacia-java-client
//! `books.rs`), so an edit applies to the pages the client holds and all of them go out.

use super::{apply_edit, PageEdit};
use crate::bot::Backend;
use crate::Bot;

impl Bot {
    /// The pages of the book in hotbar `slot` as the client holds them; None off Java.
    fn java_book_pages(&self, slot: u8) -> Option<Vec<String>> {
        let Backend::Java(java) = &self.backend else { return None };
        let book = java.client.inventory.hotbar(usize::from(slot));
        Some(book.and_then(|b| b.components.book_pages.clone()).unwrap_or_default())
    }

    /// `BookEditScreen`'s Done: `edits` on the book in hotbar `slot`, trailing empty pages dropped, the whole book
    /// sent. `open`: right-click the book first, for an edit that didn't open it. False off Java.
    pub(super) fn java_save_book(&mut self, slot: u8, edits: &[PageEdit], open: bool) -> bool {
        let Some(mut pages) = self.java_book_pages(slot) else { return false };
        if open {
            self.use_item();
        }
        edits.iter().for_each(|edit| apply_edit(&mut pages, edit, str::to_owned));
        while pages.last().is_some_and(String::is_empty) {
            pages.pop();
        }
        self.java_send_book(slot, pages, None);
        true
    }

    /// `BookSignScreen`'s sign, from a book opened with a right-click: the pages as they stand (a blank book has one
    /// empty page) and the trimmed title. False off Java.
    pub(super) fn java_sign_book(&mut self, slot: u8, title: &str) -> bool {
        let Some(mut pages) = self.java_book_pages(slot) else { return false };
        self.use_item();
        if pages.is_empty() {
            pages.push(String::new());
        }
        self.java_send_book(slot, pages, Some(title.trim().to_owned()));
        true
    }

    fn java_send_book(&mut self, slot: u8, pages: Vec<String>, title: Option<String>) {
        let Backend::Java(java) = &mut self.backend else { return };
        if let Err(e) = java.client.edit_book(i32::from(slot), pages, title) {
            tracing::debug!(error = %e, "book edit not sent");
        }
        crate::state::java_inventory::mirror(&mut self.state.inventory, &java.client.inventory);
    }
}
