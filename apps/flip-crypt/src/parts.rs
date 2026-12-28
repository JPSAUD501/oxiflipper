// SPDX-License-Identifier: GPL-3.0-only

//! What of a text is changed at once, when all of it is more than the keyboard takes.

use core::{iter, ops::Range};

use oxiflipper_design::{LONGEST, cut};

/// The parts of a text, one after the other. Each is a text that the keyboard gives back as it got it: it has no more
/// letters than can be typed, and no spaces but one between two words. Whatever else is between two parts, such as the
/// end of a line, is in neither of them, so it stays when they change.
pub fn parts(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut from = 0;
    iter::from_fn(move || {
        let start = from + cut(text, from..).find(|letter: char| !letter.is_whitespace())?;
        from = start + first(cut(text, start..));
        Some(start..from)
    })
}

/// How long the first part is of a text that begins with a word.
fn first(text: &str) -> usize {
    let mut whole_words = 0;
    for ((at, letter), count) in text.char_indices().zip(0..) {
        if letter.is_whitespace() {
            whole_words = at;
            let has_word_after = cut(text, at + letter.len_utf8()..).starts_with(|next: char| !next.is_whitespace());
            if letter != ' ' || !has_word_after {
                return at;
            }
        }
        if count == LONGEST {
            return if whole_words > 0 { whole_words } else { at };
        }
    }
    text.len()
}

/// Where a text goes on: at its last word, because the keyboard takes away a space that nothing comes after, and so
/// nobody could begin a new word. One that would leave little room is left as it is.
pub fn end(text: &str) -> Range<usize> {
    let last = text.rsplit(char::is_whitespace).next().unwrap_or_default();
    let is_short = last.chars().count() <= LONGEST / 2;
    text.len() - if is_short { last.len() } else { 0 }..text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_is_what_the_keyboard_gives_back() {
        let all = |text: &str| parts(text).map(|part| text[part].to_owned()).collect::<Vec<_>>();
        let word = |count| "ã".repeat(count);
        assert_eq!(all(" one two\nthree  four\r\n\tfive "), ["one two", "three", "four", "five"]);
        assert_eq!(all(&word(LONGEST)), [word(LONGEST)]);
        assert_eq!(all(&word(LONGEST + 1)), [word(LONGEST), word(1)]);
        // A word is only cut when it is too long by itself.
        assert_eq!(all(&format!("{} b", word(LONGEST - 2))), [format!("{} b", word(LONGEST - 2))]);
        assert_eq!(all(&format!("{} b", word(LONGEST - 1))), [word(LONGEST - 1), "b".to_owned()]);
        assert_eq!(all(&format!("b {}", word(LONGEST + 1))), ["b".to_owned(), word(LONGEST), word(1)]);
        assert_eq!(all(" \n").len(), 0);
    }
}
