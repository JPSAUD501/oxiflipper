// SPDX-License-Identifier: GPL-3.0-only

//! The way to every screen, for its picture.

use oxiflipper_design::Key;
use oxiflipper_kit::{Card, Scene, Step};

/// 105 letters.
macro_rules! night {
    () => {
        "It was a dark and stormy night. The rain fell in torrents, except at times when a gust of wind stopped it. "
    };
}

macro_rules! nights {
    () => {
        concat!(night!(), night!(), night!(), night!(), night!(), night!())
    };
}

const OK: Step = Step::Press(Key::Ok);
const UP: Step = Step::Press(Key::Up);
const DOWN: Step = Step::Press(Key::Down);
const RIGHT: Step = Step::Press(Key::Right);
const BACK: Step = Step::Press(Key::Back);
const EMPTY: Card = Card::In(&[]);

const fn scene(name: &'static str, card: Card, steps: &'static [Step]) -> Scene {
    Scene { name, card, steps }
}

pub const SCENES: &[Scene] = &[
    scene("as it opens", EMPTY, &[]),
    scene("about it", EMPTY, &[UP, OK]),
    scene("the ciphers", EMPTY, &[OK]),
    scene("the hashes", EMPTY, &[DOWN, OK, UP]),
    scene("the encodings", EMPTY, &[DOWN, DOWN, OK]),
    scene("one of the ciphers", EMPTY, &[OK, UP, OK]),
    scene("one of the hashes", EMPTY, &[DOWN, OK, RIGHT, OK]),
    scene("one of the encodings", EMPTY, &[DOWN, DOWN, OK, OK, DOWN]),
    scene("a lesson", EMPTY, &[OK, RIGHT, OK, UP, OK]),
    scene("a number to choose, and no text yet", EMPTY, &[OK, RIGHT, OK, OK]),
    scene("two numbers", EMPTY, &[OK, DOWN, OK, OK]),
    scene("a key and a text to write", EMPTY, &[OK, UP, OK, OK]),
    scene("a key to write", EMPTY, &[OK, OK, OK, OK]),
    scene("all of it is there", EMPTY, &[OK, UP, OK, OK, OK, Step::Type("Lemon"), OK, Step::Type("Attack at dawn")]),
    scene(
        "the text of before, to be changed",
        EMPTY,
        &[OK, RIGHT, OK, OK, DOWN, OK, Step::Type("Attack at dawn"), UP, UP, UP],
    ),
    scene("a long text, to be changed", LONG, &[OK, RIGHT, OK, OK, DOWN, DOWN, OK, OK, UP, UP, UP]),
    scene("the parts of a text with lines", LINES, &[OK, RIGHT, OK, OK, DOWN, DOWN, OK, OK, UP, UP, UP, OK]),
    scene("another text in its place", LINES, &[OK, RIGHT, OK, OK, DOWN, DOWN, OK, OK, UP, UP, UP, OK, UP]),
    scene("a secret", EMPTY, &[OK, RIGHT, OK, OK, DOWN, OK, Step::Type("Attack at dawn"), OK]),
    scene(
        "a hash",
        EMPTY,
        &[DOWN, OK, RIGHT, DOWN, DOWN, OK, OK, OK, Step::Type("The quick brown fox jumps over the lazy dog"), OK],
    ),
    scene(
        "bytes that are no text",
        EMPTY,
        &[OK, RIGHT, RIGHT, OK, DOWN, OK, OK, Step::Type("Kay"), OK, Step::Type("bbf316e8d940af0ad3"), OK],
    ),
    scene("what to do with it", EMPTY, HASHED),
    scene("as a QR code", EMPTY, &[DOWN, DOWN, OK, OK, OK, OK, Step::Type("Hello"), OK, OK, DOWN, OK]),
    scene("the largest QR code", LONG, &[OK, RIGHT, OK, OK, DOWN, DOWN, OK, OK, OK, OK, DOWN, OK]),
    scene("as an NFC tag", EMPTY, &[DOWN, DOWN, OK, OK, OK, OK, Step::Type("Hello"), OK, OK, DOWN, DOWN, OK]),
    scene("a name for it", EMPTY, &[DOWN, DOWN, OK, OK, OK, OK, Step::Type("Hello"), OK, OK, OK]),
    scene("it is saved", EMPTY, &[DOWN, DOWN, OK, OK, OK, OK, Step::Type("Hello"), OK, OK, OK, Step::Type("Greeting")]),
    scene("the way back of it", EMPTY, &[DOWN, DOWN, OK, OK, OK, OK, Step::Type("Hello"), OK, OK, UP, OK]),
    scene("the texts on the card", SAVED, &[OK, RIGHT, OK, DOWN, OK, DOWN, DOWN, OK]),
    scene("a text from the card", SAVED, &[OK, RIGHT, OK, DOWN, OK, DOWN, DOWN, OK, OK]),
    scene(
        "a file in the place of what was typed",
        SAVED,
        &[
            OK,
            RIGHT,
            OK,
            OK,
            DOWN,
            OK,
            Step::Type("It was a dark and stormy night. The rain fell in torrents, but"),
            UP,
            UP,
            OK,
            Step::Type("but not for long"),
            UP,
            OK,
        ],
    ),
    scene("none on the card", EMPTY, &[OK, RIGHT, OK, DOWN, OK, DOWN, DOWN, OK]),
    scene("no card", Card::Out, &[OK, RIGHT, OK, DOWN, OK, DOWN, DOWN, OK]),
    scene(
        "no card to save to",
        EMPTY,
        &[DOWN, DOWN, OK, OK, OK, OK, Step::Type("Hello"), OK, OK, OK, Step::PullCard, Step::Type("Greeting")],
    ),
    scene("a file that is too long", LONGER, FIRST_FILE),
    scene("a result that is too long", LONG_RESULT, &[OK, DOWN, DOWN, DOWN, OK, OK, DOWN, OK, OK, OK]),
    scene("a file that is no text", Card::In(&[("Photo.txt", "\u{0}\u{1}\u{2}")]), FIRST_FILE),
    scene("an empty file", Card::In(&[("Empty.txt", "")]), FIRST_FILE),
    scene("a key without letters", EMPTY, &[OK, UP, OK, OK, OK, Step::Type("1234"), OK, Step::Type("Hello"), OK]),
    scene("a key that is too short", EMPTY, &[OK, OK, OK, OK, Step::Type("Lemon"), OK, Step::Type("Hello"), OK]),
    scene(
        "a secret that is not in hex",
        EMPTY,
        &[OK, OK, DOWN, OK, OK, Step::Type("Sixteen letters!"), OK, Step::Type("Hello"), OK],
    ),
    scene("not in Base32", EMPTY, &[DOWN, DOWN, OK, OK, DOWN, OK, OK, Step::Type("Hello 1"), OK]),
    scene("not in Base58", EMPTY, &[DOWN, DOWN, OK, DOWN, OK, DOWN, OK, OK, Step::Type("Hello"), OK]),
    scene("not in Base64", EMPTY, &[DOWN, DOWN, OK, UP, OK, DOWN, OK, OK, Step::Type("Hello!"), OK]),
    scene(
        "a letter of a pair is missing",
        EMPTY,
        &[OK, RIGHT, DOWN, OK, DOWN, OK, OK, Step::Type("Monarchy"), OK, Step::Type("Hello"), OK],
    ),
    scene("nothing comes out", EMPTY, &[OK, RIGHT, DOWN, DOWN, OK, OK, OK, Step::Type("42"), OK]),
    scene(
        "a result that is too long for a QR code",
        LONG,
        &[OK, DOWN, DOWN, DOWN, OK, OK, DOWN, OK, OK, OK, OK, DOWN, OK],
    ),
    scene(
        "a result that is too long for a tag",
        LONG,
        &[OK, DOWN, DOWN, DOWN, OK, OK, DOWN, OK, OK, OK, OK, DOWN, DOWN, OK],
    ),
    scene(
        "leaving with a text that was not saved",
        EMPTY,
        &[DOWN, DOWN, OK, OK, OK, OK, Step::Type("Hello"), BACK, BACK, BACK, BACK],
    ),
];

/// To the options of the SHA-512 of a word.
const HASHED: &[Step] = &[DOWN, OK, RIGHT, RIGHT, UP, OK, OK, OK, Step::Type("Hello"), OK, OK];
/// To encrypt with Caesar what the first file has.
const FIRST_FILE: &[Step] = &[OK, RIGHT, OK, OK, DOWN, DOWN, OK, OK];

const SAVED: Card = Card::In(&[("Letter.txt", "Dwwdfn dw gdzq"), ("aes_decrypt.txt", "Hello")]);

/// 315 letters.
const LONG: Card = Card::In(&[("Night.txt", concat!(night!(), night!(), night!()))]);
const LINES: Card = Card::In(&[("Lines.txt", "Meet me\nat the gate\nat dawn")]);
/// 630 letters. Bacon makes five of each.
const LONG_RESULT: Card = Card::In(&[("Nights.txt", nights!())]);
/// 3150 letters.
const LONGER: Card = Card::In(&[("Nights.txt", concat!(nights!(), nights!(), nights!(), nights!(), nights!()))]);
