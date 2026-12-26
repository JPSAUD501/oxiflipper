// SPDX-License-Identifier: GPL-3.0-only

//! The field while a blank is written, against that of Momentum for the same blocks.

use oxiflipper_golden::{Golden, pack_pulses};
use oxiflipper_rfid::t5577::{Page, PskCarrier};
use oxiflipper_rfid::{Progress, Writing, em4305, t5577};
use oxiflipper_signal::{Level, Pulse};

use crate::card;

const CARD: &str = "EM4100 5800856402";
const OLD: Option<u32> = Some(0x1234_5678);
const NEW: Option<u32> = Some(0xCAFE_BABE);

fn field(write: impl Iterator<Item = Pulse>) -> String {
    let signed = |pulse: Pulse| {
        let length = pulse.length() as i32;
        if pulse.level() == Level::High { length } else { -length }
    };
    pack_pulses(&write.map(signed).collect::<Vec<_>>())
}

/// What upstream does for one block after the other, without the stop in between.
fn blocks(golden: &Golden, names: &[&str]) -> String {
    let mut all: Vec<i32> = Vec::new();
    for name in names {
        let case = golden.cases().iter().find(|case| case.name() == *name).expect("it is recorded");
        // The first reset comes after each block, and the second one only after the last. One gap is part of both.
        if !all.is_empty() {
            all.truncate(all.len() - 4);
            *all.last_mut().expect("there is a gap") = -144;
        }
        all.extend(case.pulses("field"));
    }
    pack_pulses(&all)
}

#[test]
fn a_t5577_is_written_with_every_kind_of_password() {
    let golden = oxiflipper_golden::open("lfrfid_tools/t5577");
    let image = card(CARD).t5577().expect("a reader hears it");
    let write = |old, new| field(image.write(old, new).expect("it has place for a password"));

    let plain = ["0 00148040", "1 FFAA2004", "2 54C480A0"];
    assert_eq!(write(None, None), blocks(&golden, &plain));

    // The password is there before the card asks for it, and is sent twice because nobody could know another one.
    let locked = ["7 12345678", "7 12345678", "0 00148050", "1 FFAA2004 with 12345678", "2 54C480A0 with 12345678"];
    assert_eq!(write(None, OLD), blocks(&golden, &locked));

    let same = ["0 00148050 with 12345678", "1 FFAA2004 with 12345678", "2 54C480A0 with 12345678"];
    assert_eq!(write(OLD, OLD), blocks(&golden, &same));

    // From the moment that block 7 has the new one, the card wants that.
    let changed = [
        "7 CAFEBABE with 12345678",
        "0 00148050 with CAFEBABE",
        "1 FFAA2004 with CAFEBABE",
        "2 54C480A0 with CAFEBABE",
    ];
    assert_eq!(write(OLD, NEW), blocks(&golden, &changed));
    let opened = ["0 00148040 with 12345678", "1 FFAA2004", "2 54C480A0", "7 00000000"];
    assert_eq!(write(OLD, None), blocks(&golden, &opened));
}

/// A line of the person's password list is read as upstream would want it, and a line that is none is skipped.
#[test]
fn a_line_of_the_password_list_is_a_password_or_nothing() {
    use oxiflipper_rfid::t5577::{BadLine, password_in};

    assert_eq!(password_in("51243648"), Ok(Some(0x5124_3648)));
    assert_eq!(password_in("0x51243648"), Ok(Some(0x5124_3648)));
    assert_eq!(password_in("51 24 36 48"), Ok(Some(0x5124_3648)));
    assert_eq!(password_in("  \tFFFFFFFF  "), Ok(Some(0xFFFF_FFFF)));
    assert_eq!(password_in("\u{feff}00000000"), Ok(Some(0)));
    // An empty line and a comment are nothing, not a bad line.
    assert_eq!(password_in(""), Ok(None));
    assert_eq!(password_in("# the gate"), Ok(None));
    // Too few digits, too many, and a letter that is not hex.
    assert_eq!(password_in("512436"), Err(BadLine));
    assert_eq!(password_in("5124364812"), Err(BadLine));
    assert_eq!(password_in("5124364Z"), Err(BadLine));
}

/// A T5577 as its data sheet has it: a write has as many bits as the password bit of block 0 asks for, and the password is
/// what block 7 has.
#[derive(Clone)]
struct Chip([u32; 8]);

impl Chip {
    /// Takes all but the command that is lost, and says how many there were.
    fn take(&mut self, write: t5577::Write, lost: Option<usize>) -> usize {
        // A command starts after the field was on for long, and the shorter of its bits is a zero.
        let times: Vec<u32> = write.filter(|pulse| pulse.level() == Level::High).map(Pulse::length).collect();
        let bits = |command: &[u32]| command.iter().fold(0, |bits, time| bits << 1 | u128::from(*time > 40 * 8));
        // Two bits are no more than a new start.
        let commands: Vec<&[u32]> = times.split(|time| *time > 100 * 8).filter(|command| command.len() > 2).collect();
        for (at, command) in commands.iter().enumerate() {
            let bits = bits(command);
            let is_right = match self.0[0] & 1 << 4 {
                0 => command.len() == 38,
                _ => command.len() == 70 && (bits >> 36) as u32 == self.0[7],
            };
            if is_right && lost != Some(at) {
                self.0[(bits & 7) as usize] = (bits >> 3) as u32;
            }
        }
        commands.len()
    }
}

#[test]
fn the_next_try_makes_good_what_a_t5577_has_lost() {
    let image = card(CARD).t5577().expect("a reader hears it");
    for (old, new) in [(None, None), (None, NEW), (OLD, NEW), (OLD, OLD), (OLD, None)] {
        let write = || image.write(old, new).expect("it has place for a password");
        let lock = |password: Option<u32>| if password.is_some() { 1 << 4 } else { 0 };
        let mut before = Chip([0; 8]);
        before.0[0] = lock(old);
        before.0[7] = old.unwrap_or(0);
        for lost in 0..before.clone().take(write(), None) {
            let mut chip = before.clone();
            chip.take(write(), Some(lost));
            chip.take(write(), None);
            let blocks = image.blocks();
            let expected = [blocks[0] | lock(new), blocks[1], blocks[2], 0, 0, 0, 0, new.unwrap_or(0)];
            assert_eq!(chip.0, expected, "from {old:X?} to {new:X?} without command {lost}");
        }
    }
}

#[test]
fn a_password_is_taken_away() {
    let golden = oxiflipper_golden::open("lfrfid_tools/t5577");
    let expected = blocks(&golden, &["7 00000000 with 12345678", "0 00148040 with 00000000"]);
    assert_eq!(field(t5577::unlock(0x1234_5678)), expected);
}

/// It sends all eight blocks, and the password would be the last one.
#[test]
fn an_instafob_gets_no_password() {
    let image = card("InstaFob 0010706012345678").t5577().expect("a reader hears it");
    assert!(image.write(None, OLD).is_none());
    assert!(image.write(None, None).is_some());
}

#[test]
fn an_em4305_is_written() {
    let golden = oxiflipper_golden::open("lfrfid_tools/em4305");
    let mut expected: Vec<i32> = Vec::new();
    for name in ["5 200455FF", "6 0501232A", "4 0001805F"] {
        let case = golden.cases().iter().find(|case| case.name() == name).expect("it is recorded");
        let word = case.pulses("field");
        // The field stays on from one word to the next.
        let before = expected.pop().unwrap_or(0);
        expected.push(before + word[0]);
        expected.extend(&word[1..]);
    }
    let image = card(CARD).em4305().expect("the chip sends it");
    assert_eq!(field(image.write(None)), pack_pulses(&expected));
}

/// A card that asks for a password before it takes a word gets a login command first, with that password.
#[test]
fn an_em4305_is_written_after_a_login() {
    let image = card(CARD).em4305().expect("the chip sends it");
    let plain: Vec<Pulse> = image.write(None).collect();
    let logged_in: Vec<Pulse> = image.write(Some(0x1234_5678)).collect();
    // The login is one command more, so the write is longer, and it holds the field steady at the end either way.
    assert!(logged_in.len() > plain.len(), "a login goes out first");
    assert_eq!(logged_in.last(), plain.last());
}

#[test]
fn one_block_of_the_second_page_is_written() {
    let golden = oxiflipper_golden::open("lfrfid_tools/t5577");
    let write = |page, at, is_locked| t5577::write_block(page, at, 0x89AB_CDEF, is_locked, OLD).map(field);
    assert_eq!(write(Page::Second, 3, false), Some(blocks(&golden, &["3 89ABCDEF of page 1 with 12345678"])));
    assert_ne!(write(Page::Second, 3, true), write(Page::Second, 3, false));
    assert_eq!(write(Page::Second, 4, false), None);
}

#[test]
fn only_the_blocks_that_are_asked_for_are_written() {
    let golden = oxiflipper_golden::open("lfrfid_tools/t5577");
    let block = |page, at, data| t5577::Block { page, at, data };
    let write = |blocks: &[t5577::Block], password| t5577::write_blocks(blocks, password).map(field);
    let two = [block(Page::First, 1, 0xFFAA_2004), block(Page::First, 2, 0x54C4_80A0)];
    assert_eq!(write(&two, None), Some(blocks(&golden, &["1 FFAA2004", "2 54C480A0"])));
    let second = [block(Page::First, 2, 0x54C4_80A0), block(Page::Second, 3, 0x89AB_CDEF)];
    let expected = blocks(&golden, &["2 54C480A0 with 12345678", "3 89ABCDEF of page 1 with 12345678"]);
    assert_eq!(write(&second, OLD), Some(expected));
    assert_eq!(write(&[], None), None);
    assert_eq!(write(&[two[0]; 10], None), None);
    assert_eq!(write(&[block(Page::Second, 4, 0)], None), None);
}

/// What no protocol uses, and a person may want for a reader that nobody knows.
#[test]
fn a_chip_can_be_set_to_all_that_it_has() {
    let golden = oxiflipper_golden::open("lfrfid_tools/settings");
    let bits = |name: &str| u32::from_str_radix(golden.cases()[0].get(name), 16).expect("it is hex");

    use t5577::{Config, Modulation, Rate};
    let block = |config| t5577::Image::new(config, &[0; 2]).expect("the chip has it").blocks()[0] & !(2 << 5);
    let plain = Config::new(Modulation::Direct, Rate::Rf8);
    for (name, modulation) in [
        ("DIRECT", Modulation::Direct),
        ("PSK1", Modulation::Psk1),
        ("PSK2", Modulation::Psk2),
        ("PSK3", Modulation::Psk3),
        ("FSK1", Modulation::Fsk1),
        ("FSK2", Modulation::Fsk2),
        ("FSK1a", Modulation::Fsk1a),
        ("FSK2a", Modulation::Fsk2a),
        ("MANCHESTER", Modulation::Manchester),
        ("BIPHASE", Modulation::Biphase),
        ("DIPHASE", Modulation::Diphase),
    ] {
        assert_eq!(block(Config { modulation, ..plain }), bits(&format!("LFRFID_T5577_MODULATION_{name}")), "{name}");
    }
    for (name, rate) in [
        ("8", Rate::Rf8),
        ("16", Rate::Rf16),
        ("32", Rate::Rf32),
        ("40", Rate::Rf40),
        ("50", Rate::Rf50),
        ("64", Rate::Rf64),
        ("100", Rate::Rf100),
        ("128", Rate::Rf128),
    ] {
        assert_eq!(block(Config { rate, ..plain }), bits(&format!("LFRFID_T5577_BITRATE_RF_{name}")), "RF/{name}");
    }
    for (name, carrier) in [("2", PskCarrier::Rf2), ("4", PskCarrier::Rf4), ("8", PskCarrier::Rf8)] {
        assert_eq!(block(Config { carrier, ..plain }), bits(&format!("LFRFID_T5577_PSKCF_RF_{name}")), "RF/{name}");
    }
    assert_eq!(block(Config { waits_for_password: true, ..plain }), bits("LFRFID_T5577_AOR"));
    assert_eq!(block(Config { has_terminator: true, ..plain }), bits("LFRFID_T5577_ST_TERMINATOR"));
    assert_eq!(block(Config { starts_late: true, ..plain }), bits("LFRFID_T5577_POR_DELAY"));
    assert!(t5577::Image::new(Config { rate: Rate::Extended(33), ..plain }, &[0; 2]).is_none());
    assert!(t5577::Image::new(plain, &[0; 8]).is_none());

    use em4305::{Config as EmConfig, Modulation as EmModulation, Rate as EmRate};
    let word = |config| {
        let image = em4305::Image::new(config, &[0; 2]).expect("the chip has it");
        image.words().find(|(at, _)| *at == 4).expect("it is the one that says it").1 & !(6 << 14)
    };
    let plain = EmConfig::new(EmModulation::Direct, EmRate::Rf8);
    let start = bits("EM4x05_SET_BITRATE(8)");
    for (name, modulation) in [
        ("NRZ", EmModulation::Direct),
        ("MANCHESTER", EmModulation::Manchester),
        ("BIPHASE", EmModulation::Biphase),
        ("MILLER", EmModulation::Miller),
        ("PSK1", EmModulation::Psk1),
        ("PSK2", EmModulation::Psk2),
        ("PSK3", EmModulation::Psk3),
        ("FSK1", EmModulation::Fsk1),
        ("FSK2", EmModulation::Fsk2),
    ] {
        let right = start | bits(&format!("EM4x05_MODULATION_{name}"));
        assert_eq!(word(EmConfig { modulation, ..plain }), right, "{name}");
    }
    for rate in [EmRate::Rf8, EmRate::Rf16, EmRate::Rf32, EmRate::Rf40, EmRate::Rf64] {
        assert_eq!(word(EmConfig { rate, ..plain }), bits(&format!("EM4x05_SET_BITRATE({})", rate as u8)), "{rate:?}");
    }
    for (name, carrier) in [("2", PskCarrier::Rf2), ("4", PskCarrier::Rf4), ("8", PskCarrier::Rf8)] {
        assert_eq!(word(EmConfig { carrier, ..plain }), start | bits(&format!("EM4x05_PSK_RF_{name}")), "RF/{name}");
    }
    for (name, config) in [
        ("READ_LOGIN_REQ", EmConfig { locks_reading: true, ..plain }),
        ("READ_HK_LOGIN_REQ", EmConfig { locks_reading_system: true, ..plain }),
        ("WRITE_LOGIN_REQ", EmConfig { locks_writing: true, ..plain }),
        ("WRITE_HK_LOGIN_REQ", EmConfig { locks_writing_system: true, ..plain }),
        ("READ_AFTER_WRITE", EmConfig { shows_what_was_written: true, ..plain }),
        ("DISABLE_ALLOWED", EmConfig { can_be_disabled: true, ..plain }),
        ("READER_TALK_FIRST", EmConfig { waits_for_reader: true, ..plain }),
        ("INVERT", EmConfig { is_inverted: true, ..plain }),
        ("PIGEON", EmConfig { is_for_pigeons: true, ..plain }),
    ] {
        assert_eq!(word(config), start | bits(&format!("EM4x05_{name}")), "{name}");
    }
}

#[test]
fn a_write_is_over_when_the_card_says_what_it_should() {
    let other = card("EM4100 0000000000");
    let mut writing = Writing::new(&card(CARD)).expect("a reader hears it");
    assert_eq!(writing.judge(None, 2000), Progress::Again);
    for _ in 0..4 {
        assert_eq!(writing.judge(Some(other), 4000), Progress::Again);
    }
    assert_eq!(writing.judge(Some(other), 5000), Progress::Refused);
    assert_eq!(writing.judge(Some(card(CARD)), 6000), Progress::Written);

    let mut writing = Writing::new(&card(CARD)).expect("a reader hears it");
    assert_eq!(writing.judge(None, 10_001), Progress::Slow);
}

/// Upstream writes the same, compares what it reads with the bytes as they were typed, and never finds them.
#[test]
fn what_is_read_back_is_the_card_as_it_was_written() {
    let expect = |typed: &str, read: &str| {
        let mut writing = Writing::new(&card(typed)).expect("a reader hears it");
        assert_eq!(writing.judge(Some(card(read)), 0), Progress::Written, "{typed}");
    };
    expect("Keri 01234567", "Keri 81234567");
    expect("AWID 5800856402FC31EA7D", "AWID 1A00856402FC31EA40");
    expect("FDX-A 5800856402", "FDX-A 5880856402");
    assert!(Writing::new(&card("Noralsy 000000000000000000000000")).is_none());
}
