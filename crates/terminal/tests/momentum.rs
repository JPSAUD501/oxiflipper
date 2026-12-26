// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_golden::open;
use oxiflipper_terminal::{Code, Color, Held, Key, Keys, Part, Pressed};

/// The keys of what came at once, moment after moment, with nothing between them.
fn keys(moments: &[&[u8]]) -> Vec<Pressed> {
    let (mut keys, mut pressed) = (Keys::new(), Vec::new());
    for (moment, bytes) in moments.iter().enumerate() {
        let now = moment as u64 * 100;
        pressed.extend(bytes.iter().filter_map(|byte| keys.feed(*byte, now)));
        pressed.extend(keys.wait(now + 9));
        assert!(keys.wakes_at().is_none_or(|at| at == now + 10));
        pressed.extend(keys.wait(now + 10));
        assert_eq!(keys.wakes_at(), None);
    }
    pressed
}

const fn plain(key: Key) -> Pressed {
    Pressed { key, held: Held::NOTHING }
}

const fn ctrl(key: Key) -> Pressed {
    Pressed { key, held: Held::CTRL }
}

const fn alt(key: Key) -> Pressed {
    Pressed { key, held: Held::ALT }
}

const fn unhex(digits: &str) -> Option<u8> {
    match u8::from_str_radix(digits, 16) {
        Ok(byte) => Some(byte),
        Err(_) => None,
    }
}

/// A key of Momentum: the sum of what is held, and a letter or a number of its own.
fn theirs(text: &str) -> Pressed {
    let (held, code) = text.split_once(' ').expect("it has two parts");
    let held: u8 = held.parse().expect("it is a number");
    let mut held = Held { shift: false, alt: held & 2 != 0, ctrl: held & 4 != 0, meta: held & 8 != 0 };
    let key = match unhex(code).expect("it is hex") {
        0x81 => Key::Left,
        0x82 => Key::Right,
        0x83 => Key::Up,
        0x84 => Key::Down,
        0x85 => Key::Home,
        0x86 => Key::End,
        0x08 | 0x7F => Key::Backspace,
        0x09 => Key::Tab,
        0x0D => Key::Enter,
        0x1B => Key::Escape,
        // It gives the byte as it is, and its shell knows which of them are Ctrl with a letter.
        byte @ 0x01..=0x1A => {
            held.ctrl = true;
            Key::Letter(char::from(byte + b'a' - 1))
        }
        byte @ b' '..=b'~' => Key::Letter(char::from(byte)),
        _ => Key::Unknown,
    };
    Pressed { key, held }
}

const RIGHT: Key = Key::Right;

/// Where we hear something else on purpose.
const DIFFERENT: &[(&str, &[Pressed])] = &[
    // It takes Shift for Alt, Shift with Alt for Ctrl, and all three for Meta.
    (
        "right with each modifier",
        &[
            plain(RIGHT),
            Pressed { key: RIGHT, held: Held::SHIFT },
            alt(RIGHT),
            Pressed { key: RIGHT, held: Held { shift: true, ..Held::ALT } },
            ctrl(RIGHT),
            Pressed { key: RIGHT, held: Held { shift: true, ..Held::CTRL } },
            Pressed { key: RIGHT, held: Held { alt: true, ..Held::CTRL } },
            Pressed { key: RIGHT, held: Held { shift: true, alt: true, ..Held::CTRL } },
            Pressed { key: RIGHT, held: Held { meta: true, ..Held::NOTHING } },
        ],
    ),
    // Its end is typed into the line.
    ("a key with a number", &[plain(Key::Delete), plain(Key::Letter('a'))]),
    // This is how Shift+Tab comes.
    ("a key without a name", &[Pressed { key: Key::Tab, held: Held::SHIFT }, plain(Key::Letter('a'))]),
    // Alt+O and a capital A.
    ("arrows of another mode", &[plain(Key::Up)]),
    // Two broken letters.
    ("a letter of two bytes", &[plain(Key::Letter('é'))]),
];

#[test]
fn keys_are_those_that_momentum_hears_or_better() {
    let golden = open("library/keys");
    for case in golden.cases() {
        let moments: Vec<Vec<u8>> = case
            .all("bytes")
            .map(|hex| (0..hex.len()).step_by(2).filter_map(|at| unhex(&hex[at..at + 2])).collect())
            .collect();
        let ours = keys(&moments.iter().map(Vec::as_slice).collect::<Vec<_>>());
        let theirs: Vec<Pressed> = case.all("key").map(theirs).collect();
        match DIFFERENT.iter().find(|(name, _)| *name == case.name()) {
            Some((name, wanted)) => {
                assert_eq!(ours, *wanted, "{name}");
                assert_ne!(ours, theirs, "{name} is not different any more");
            }
            None => assert_eq!(ours, theirs, "{}", case.name()),
        }
    }
}

/// From the control sequences of xterm, for the keys that Momentum does not know.
#[test]
fn a_whole_keyboard_is_heard() {
    let functions = "\x1bOP\x1bOQ\x1bOR\x1bOS\x1b[15~\x1b[17~\x1b[18~\x1b[19~\x1b[20~\x1b[21~\x1b[23~\x1b[24~";
    let numbers: Vec<Pressed> = (1..=12).map(|number| plain(Key::Function(number))).collect();
    assert_eq!(keys(&[functions.as_bytes()]), numbers);
    assert_eq!(keys(&[b"\x1b[2~\x1b[5~\x1b[6~"]), [Key::Insert, Key::PageUp, Key::PageDown].map(plain));
    assert_eq!(keys(&[b"\x1b[3;5~\x1b[1;5P"]), [Key::Delete, Key::Function(1)].map(ctrl));
    assert_eq!(keys(&[b"\x1b\r\x1b\xC3\xA9", b"\x1bO"]), [Key::Enter, Key::Letter('é'), Key::Letter('O')].map(alt));
    assert_eq!(keys(&[b"\0\x1C\x1F"]), [' ', '\\', '_'].map(|letter| ctrl(Key::Letter(letter))));
    // A line that ends with both bytes is one line.
    assert_eq!(keys(&[b"\r\n\n"]), [plain(Key::Enter); 2]);
}

#[test]
fn codes_are_those_of_momentum() {
    use Color::*;
    let colors = [
        ("BLACK", Black, BrightBlack),
        ("RED", Red, BrightRed),
        ("GREEN", Green, BrightGreen),
        ("YELLOW", Yellow, BrightYellow),
        ("BLUE", Blue, BrightBlue),
        ("MAGENTA", Magenta, BrightMagenta),
        ("CYAN", Cyan, BrightCyan),
        ("WHITE", White, BrightWhite),
    ];
    let mut codes = vec![
        ("RESET".to_owned(), Code::Plain),
        ("BOLD".to_owned(), Code::Bold),
        ("FAINT".to_owned(), Code::Faint),
        ("INVERT".to_owned(), Code::Inverted),
        ("FLIPPER_BRAND_ORANGE".to_owned(), Code::Text(Color::ORANGE)),
        ("CURSOR_UP_BY".to_owned(), Code::Up(3)),
        ("CURSOR_DOWN_BY".to_owned(), Code::Down(3)),
        ("CURSOR_RIGHT_BY".to_owned(), Code::Right(3)),
        ("CURSOR_LEFT_BY".to_owned(), Code::Left(3)),
        ("CURSOR_DOWN_BY_AND_FIRST_COLUMN".to_owned(), Code::LinesDown(3)),
        ("CURSOR_UP_BY_AND_FIRST_COLUMN".to_owned(), Code::LinesUp(3)),
        ("CURSOR_HOR_POS".to_owned(), Code::Column(3)),
        ("CURSOR_POS".to_owned(), Code::Place { row: 3, column: 14 }),
        ("ERASE_SCROLLBACK_BUFFER".to_owned(), Code::EraseHistory),
        ("INSERT_MODE_ENABLE".to_owned(), Code::Inserting(true)),
        ("INSERT_MODE_DISABLE".to_owned(), Code::Inserting(false)),
    ];
    for (name, part) in [("AFTER", Part::After), ("BEFORE", Part::Before), ("ALL", Part::All)] {
        codes.push((format!("ERASE_DISPLAY_{name}"), Code::EraseScreen(part)));
        codes.push((format!("ERASE_LINE_{name}"), Code::EraseLine(part)));
    }
    for (name, color, bright) in colors {
        codes.push((format!("FG_{name}"), Code::Text(color)));
        codes.push((format!("FG_BR_{name}"), Code::Text(bright)));
        codes.push((format!("BG_{name}"), Code::Behind(color)));
        codes.push((format!("BG_BR_{name}"), Code::Behind(bright)));
    }
    let golden = open("library/codes");
    let [case] = golden.cases() else { panic!("it is one case") };
    assert_eq!(codes.len(), case.fields().count());
    for (name, code) in codes {
        assert_eq!(code.to_string().as_bytes(), case.quoted(&format!("ANSI_{name}")), "{name}");
    }
}
