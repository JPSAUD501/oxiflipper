// SPDX-License-Identifier: GPL-3.0-only

//! The passphrase of BIP39, which is not a part of the phrase and is never on the card.

use oxiflipper_design::cut;

/// Letters of the keyboard with an accent, the letter in each, and the accent by itself.
const ACCENTS: [(&str, &str, &str); 6] = [
    ("àèìòùÀÈÌÒÙ", "aeiouAEIOU", "\u{300}"),
    ("áéíóúÁÉÍÓÚ", "aeiouAEIOU", "\u{301}"),
    ("âêîôûÂÊÎÔÛ", "aeiouAEIOU", "\u{302}"),
    ("ãõñÃÕÑ", "aonAON", "\u{303}"),
    ("äëïöüÄËÏÖÜ", "aeiouAEIOU", "\u{308}"),
    ("çÇ", "cC", "\u{327}"),
];

fn split(letter: char) -> Option<(&'static str, &'static str)> {
    ACCENTS.iter().find_map(|(whole, plain, accent)| {
        let at = whole.chars().position(|other| other == letter)?;
        Some((cut(plain, at..=at), *accent))
    })
}

/// Whether BIP39 is followed for every letter in it. For the letters of all alphabets that takes a table that is
/// larger than all of the rest, so these are the ones of the keyboard.
pub fn can_be(text: &str) -> bool {
    text.chars().all(|letter| letter.is_ascii() || split(letter).is_some())
}

/// Gives it as BIP39 wants it, with each accent after its letter (NFKD), piece by piece.
pub fn spell(text: &str, each: &mut dyn FnMut(&str)) {
    for letter in text.chars() {
        match split(letter) {
            Some((plain, accent)) => {
                each(plain);
                each(accent);
            }
            None => each(letter.encode_utf8(&mut [0; 4])),
        }
    }
}
