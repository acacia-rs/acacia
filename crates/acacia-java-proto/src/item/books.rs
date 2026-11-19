//! `writable_book_content`: a book and quill's pages, each a `Filterable<String>` (raw text, then the server's
//! filtered copy if it filtered any).

use crate::wire::read_len;
use crate::{Error, Wire};

/// The pages' raw text, and whether any page came with a filtered copy (which isn't kept).
pub(super) fn read_pages(input: &mut &[u8]) -> Result<(Vec<String>, bool), Error> {
    let mut filtered = false;
    let pages = (0..read_len(input)?)
        .map(|_| {
            let raw = String::read(input)?;
            if bool::read(input)? {
                String::read(input)?;
                filtered = true;
            }
            Ok(raw)
        })
        .collect::<Result<_, Error>>()?;
    Ok((pages, filtered))
}

pub(super) fn write_pages(pages: &[String], out: &mut Vec<u8>) {
    crate::write_varint(pages.len() as i32, out);
    for page in pages {
        page.write(out);
        false.write(out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_round_trip_and_note_filtering() {
        let pages = vec!["one".to_owned(), String::new()];
        let mut out = Vec::new();
        write_pages(&pages, &mut out);
        assert_eq!(read_pages(&mut &out[..]), Ok((pages, false)));
        let filtered = [1, 1, b'a', 1, 1, b'*'];
        assert_eq!(read_pages(&mut &filtered[..]), Ok((vec!["a".to_owned()], true)));
    }
}
