// SPDX-License-Identifier: GPL-3.0-only

//! The controllers of the Wii against Momentum's Wii EC Analyser.

mod bench;

use bench::{Bench, Registers, fact, named, numbers};
use oxiflipper_chips::wii::{Button, ClassicSpans, Extension, Fact, Input, Kind, NunchukSpans, Pressed, Span};
use oxiflipper_golden::Case;

/// One time that the controller was read: what upstream did with its ends, the bytes, and the words of what it read
/// and of where it drew it.
struct Line<'a> {
    word: &'a str,
    data: [u8; 6],
    read: Vec<&'a str>,
    drawn: Vec<i8>,
}

fn lines(case: &Case) -> impl Iterator<Item = Line<'_>> {
    case.fields().filter_map(|(word, line)| {
        let (data, line) = line.split_once(" read ")?;
        let (read, drawn) = line.split_once(" drawn ")?;
        let byte = |at: usize| u8::from_str_radix(&data[at * 2..][..2], 16).expect("a byte");
        let data = std::array::from_fn(byte);
        Some(Line { word, data, read: read.split(' ').collect(), drawn: numbers(drawn) })
    })
}

fn words(values: impl IntoIterator<Item = u16>, buttons: impl IntoIterator<Item = bool>) -> Vec<String> {
    let buttons = buttons.into_iter().map(|is_down| if is_down { '1' } else { '0' }).collect();
    values.into_iter().map(|value| value.to_string()).chain([buttons]).collect()
}

fn check_ends(case: &Case, key: &str, span: Span) {
    let ends = [span.lowest, span.low, span.middle, span.high, span.highest];
    assert_eq!(ends.as_slice(), numbers::<u16>(case.get(key)), "{}: {key}", case.name());
}

#[test]
fn a_nunchuk_is_read_learned_and_drawn_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/wii_ec_anal");
    for (name, case) in named(golden.cases(), "nunchuk ") {
        let factory = case.hex("ends").try_into().expect("16 bytes");
        let mut spans = NunchukSpans::default();
        for (at, line) in lines(case).enumerate() {
            let Input::Nunchuk(now) = Kind::Nunchuk.read(line.data) else { panic!("it is a Nunchuk") };
            assert_eq!(words(now.stick.into_iter().chain(now.acceleration), [now.c, now.z]), line.read, "{name}.{at}");
            if line.word == "factory" {
                spans.reset();
                spans.use_factory(&factory);
            }
            spans.track(&now);
            match line.word {
                "learn" => spans.widen(&now),
                "center" => spans.center(&now),
                _ => {}
            }
            let stick = spans.stick.iter().zip(now.stick).map(|(span, now)| span.stick(now, true));
            // Upstream has the middle of an axis at 7.
            let axes = spans.acceleration.iter().zip(now.acceleration).map(|(span, now)| span.axis(now) + 7);
            assert_eq!(stick.chain(axes).collect::<Vec<_>>(), line.drawn, "{name}.{at}: {spans:?}");
        }
        for (key, span) in ["stick x", "stick y"].into_iter().zip(spans.stick) {
            check_ends(case, key, span);
        }
        for (key, span) in ["axis x", "axis y", "axis z"].into_iter().zip(spans.acceleration) {
            check_ends(case, key, span);
        }
    }
}

const BUTTONS: [Button; 15] = [
    Button::Zl,
    Button::Zr,
    Button::L,
    Button::R,
    Button::Up,
    Button::Down,
    Button::Left,
    Button::Right,
    Button::Minus,
    Button::Home,
    Button::Plus,
    Button::X,
    Button::Y,
    Button::A,
    Button::B,
];

#[test]
fn a_classic_controller_is_read_learned_and_drawn_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/wii_ec_anal");
    for (name, case) in named(golden.cases(), "classic ") {
        let factory = case.hex("ends").try_into().expect("16 bytes");
        let mut spans = ClassicSpans::default();
        for (at, line) in lines(case).enumerate() {
            let Input::Classic(now) = Kind::Classic.read(line.data) else { panic!("it is a Classic Controller") };
            let values = now.triggers.into_iter().chain(now.left).chain(now.right);
            assert_eq!(words(values, BUTTONS.map(|button| now.pressed.has(button))), line.read, "{name}.{at}");
            if line.word == "factory" {
                spans.reset(&now);
                spans.use_factory(&factory);
            }
            // Where the button of a trigger closes is learned apart from what is recorded here.
            spans.track(&now, now.pressed);
            match line.word {
                "learn" => spans.widen(&now),
                "center" => spans.center(&now),
                _ => {}
            }
            let triggers = spans.triggers.iter().zip(now.triggers).map(|(span, now)| span.trigger(now));
            let sticks = spans.left.iter().zip(now.left).chain(spans.right.iter().zip(now.right));
            let sticks = sticks.map(|(span, now)| span.stick(now, false));
            assert_eq!(triggers.chain(sticks).collect::<Vec<_>>(), line.drawn, "{name}.{at}: {spans:?}");
        }
        let spans = spans.triggers.into_iter().chain(spans.left).chain(spans.right);
        for (key, span) in ["trigger l", "trigger r", "left x", "left y", "right x", "right y"].into_iter().zip(spans) {
            check_ends(case, key, span);
        }
    }
}

#[test]
fn a_trigger_learns_where_its_button_closes() {
    let read = |data| match Kind::Classic.read(data) {
        Input::Classic(now) => now,
        other => panic!("{other:?}"),
    };
    // ZL at 22 of 31, with its button up and then down.
    let (up, down) = (read([0, 0, 0x40, 0xC0, 0xFF, 0xFF]), read([0, 0, 0x40, 0xC0, 0xDF, 0xFF]));
    let mut spans = ClassicSpans::default();
    spans.reset(&up);
    spans.track(&up, Pressed::default());
    assert_ne!(spans.triggers[0].middle, 22);
    spans.track(&down, up.pressed);
    assert_eq!(spans.triggers[0].middle, 22);
}

/// What is plugged in, or nothing.
struct Plug(Option<Registers>);

impl Bench for Plug {
    fn write(&mut self, bytes: &[u8]) {
        if let Some(registers) = &mut self.0 {
            registers.write(bytes);
        }
    }

    fn read(&mut self, count: usize) -> Vec<u8> {
        self.0.as_mut().map(|registers| registers.read(count)).unwrap_or_default()
    }

    fn is_there(&self, address: Option<u8>) -> bool {
        self.0.is_some() && address == Some(0x52)
    }
}

#[test]
fn a_controller_is_found_when_it_is_plugged_in_and_missed_when_it_is_not() {
    let (id, factory, data) = ([0, 0, 0xA4, 0x20, 0, 0], [7; 16], [1, 2, 3, 4, 5, 6]);
    let mut nunchuk = Registers::new();
    nunchuk.put(0xFA, &id);
    nunchuk.put(0x20, &factory);
    nunchuk.put(0x00, &data);
    let (mut extension, mut plug) = (Extension::new(), Plug(None));
    assert_eq!(fact(&mut extension, &mut plug), Fact::Missing);
    plug.0 = Some(nunchuk);
    assert_eq!(fact(&mut extension, &mut plug), Fact::Connected { kind: Kind::Nunchuk, id, factory });
    assert_eq!(fact(&mut extension, &mut plug), Fact::Data(data));
    assert_eq!(fact(&mut extension, &mut plug), Fact::Data(data));
    let registers = plug.0.take().expect("it is there");
    assert_eq!((registers.bytes[0xF0], registers.bytes[0xFB]), (0x55, 0));
    assert_eq!(fact(&mut extension, &mut plug), Fact::Missing);
}
