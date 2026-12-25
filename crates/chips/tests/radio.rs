// SPDX-License-Identifier: GPL-3.0-only

//! The two FM chips against Momentum's FM Radio, the regions of its FM Transmitter, and the datasheets.

mod bench;

use bench::{Bench, Registers, fact, named, number, numbers, turn};
use oxiflipper_chips::Chip;
use oxiflipper_chips::kt0803::{self, Transmitter};
use oxiflipper_chips::tea5767::{Direction, Fact, Quality, Radio, Region, Status};

#[derive(Default)]
struct Tuner {
    written: Vec<u8>,
    answer: Vec<u8>,
}

impl Bench for Tuner {
    fn write(&mut self, bytes: &[u8]) {
        self.written = bytes.to_vec();
    }

    fn read(&mut self, _: usize) -> Vec<u8> {
        self.answer.clone()
    }
}

const FLAGS: u8 = 0xC0;

fn sent(radio: &mut Radio) -> [u8; 5] {
    let mut tuner = Tuner::default();
    turn(radio, &mut tuner);
    tuner.written.try_into().expect("five bytes")
}

/// Upstream cuts the divider where the nearest one is up to a step above, sets the bit of a clock that the datasheet
/// does not allow with the crystal, and looks for a strong station also when it does not search.
#[test]
fn the_radio_is_tuned_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/fm_radio");
    for (name, case) in named(golden.cases(), "tune ") {
        let khz = name.parse::<u32>().expect("a frequency") * 100;
        let mut radio = Radio::new(Region::Americas, khz);
        let divider = |bytes: &[u8]| u16::from_be_bytes([bytes[0] & !FLAGS, bytes[1]]);

        let (ours, theirs) = (sent(&mut radio), case.hex("bytes"));
        assert!((0..=1).contains(&(divider(&ours) - divider(&theirs))), "{name}");
        assert_eq!((ours[0] & FLAGS, ours[2] & 0x90), (theirs[0] & FLAGS, theirs[2] & 0x90), "{name}");
        assert_eq!((ours[3], ours[4]), (theirs[3], theirs[4] & 0x40), "{name}");

        for (key, direction) in [("search up", Direction::Up), ("search down", Direction::Down)] {
            radio.search(direction);
            let (ours, theirs) = (sent(&mut radio), case.hex(key));
            assert_eq!((ours[0] & FLAGS, ours[2], ours[3]), (theirs[0] & FLAGS, theirs[2], theirs[3]), "{name} {key}");
        }
    }
}

/// The stereo is by the datasheet, as upstream looks at another bit.
#[test]
fn what_the_radio_says_is_what_momentum_makes_of_it() {
    let golden = oxiflipper_golden::open("apps/fm_radio");
    for (name, case) in named(golden.cases(), "answer ") {
        let mut radio = Radio::new(Region::Europe, 95_000);
        radio.search(Direction::Up);
        let mut tuner = Tuner { answer: case.hex("bytes"), ..Tuner::default() };
        let Fact::Playing(status) = fact(&mut radio, &mut tuner) else { panic!("{name} found nothing") };
        let quality = match case.get("quality") {
            "Poor" => Quality::Poor,
            "Fair" => Quality::Fair,
            "Good" => Quality::Good,
            _ => Quality::Excellent,
        };
        let khz = number::<f32>(case, "mhz") * 1000.0;
        assert!((status.khz as f32 - khz).abs() <= 25.0, "{name}: {} and not {khz}", status.khz);
        assert_eq!((status.level, status.quality()), (number(case, "level"), quality), "{name}");
        assert_eq!(status.is_stereo, tuner.answer[2] & 0x80 != 0, "{name}");
    }
}

#[test]
fn a_search_ends_at_the_station_it_found_or_where_it_was() {
    let mut radio = Radio::new(Region::Europe, 95_000);
    radio.search(Direction::Up);
    // Not ready, then a station at 100 MHz.
    let mut tuner = Tuner { answer: vec![0x2F, 0xCB, 0, 0xA0, 0], ..Tuner::default() };
    for _ in 0..10 {
        assert_eq!(turn(&mut radio, &mut tuner), None);
    }
    tuner.answer[0] |= 0x80;
    let found = Status { khz: 100_000, is_stereo: false, level: 10 };
    assert_eq!(fact(&mut radio, &mut tuner), Fact::Playing(found));
    assert_eq!(fact(&mut radio, &mut tuner), Fact::Playing(found));
    assert_eq!(tuner.written[0], 0x2F);

    radio.search(Direction::Down);
    tuner.answer = vec![0xE9, 0xD4, 0, 0, 0];
    assert_eq!(fact(&mut radio, &mut tuner), Fact::NothingFound);
    assert!(!radio.is_searching() && radio.khz() == 100_000);
}

#[test]
fn the_transmitter_has_the_regions_of_momentum() {
    let golden = oxiflipper_golden::open("apps/fmtx");
    for (region, (name, case)) in kt0803::Region::ALL.into_iter().zip(named(golden.cases(), "region ")) {
        let ours = [*region.band().start(), *region.band().end(), region.step()];
        assert_eq!(ours.as_slice(), numbers::<u32>(case.get("khz")), "{name}");
    }
}

/// The channel is twenty times the MHz, in twelve bits over three registers. What else is in them stays.
#[test]
fn the_transmitter_is_silent_until_it_is_told_and_while_it_moves() {
    let mut module = Registers::new();
    module.put(0x00, &[0xC8, 0xC3, 0x40]);
    module.put(0x0B, &[0x04]);
    let mut transmitter = Transmitter::new(kt0803::Region::Europe);
    assert_eq!(fact(&mut transmitter, &mut module), kt0803::Fact::Silent);
    assert_eq!(module.bytes[0x0B], 0x24);

    transmitter.start(100_050);
    let sending = loop {
        assert_eq!(module.bytes[0x0B], 0x24);
        if let Some(fact) = turn(&mut transmitter, &mut module) {
            break fact;
        }
    };
    assert_eq!(sending, kt0803::Fact::Sending(100_050));
    // 2001 is 0x7D1: its highest bits, the middle ones, and the lowest one beside the other settings.
    assert_eq!(module.bytes[..3], [0xE8, 0xC3, 0xC1]);
    assert_eq!(module.bytes[0x0B], 0x04);

    // It lost its power and came back, and sends by itself on a channel of its own.
    module.put(0x00, &[0x81, 0xC4, 0x40]);
    assert_eq!(fact(&mut transmitter, &mut module), kt0803::Fact::Silent);
    assert_eq!(module.bytes[0x0B], 0x24);
    assert!(transmitter.off().is_some());
}
