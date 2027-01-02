// SPDX-License-Identifier: GPL-3.0-only

//! The `.sub` files, against those that Momentum wrote and what it said about them.

use oxiflipper_files::{Decimal, Error, Fault, parts};
use oxiflipper_golden::Case;
use oxiflipper_subghz::{BinRaw, Code, Extra, Maker, Name, Position, Preset, Protocol, Signal, SubReader};
use proptest::prelude::*;

use crate::support::{START, open, open_in, text, updated, write};

/// Opens a file and saves it again.
fn saved_again(file: &str) -> Result<String, Error> {
    let mut bin_raw = BinRaw::EMPTY;
    let mut reader = SubReader::new(Some(&mut bin_raw));
    parts(file.as_bytes(), |part| reader.read(&part).map(drop))?;
    let saved = reader.finish()?;
    let start = write(saved.radio.lines());
    Ok(match saved.signal {
        Signal::Code(code) => start + &write(code.lines()),
        Signal::BinRaw => start + &write(bin_raw.lines()),
        Signal::Raw(_) => write(saved.radio.recording_lines()),
    })
}

/// With the place that upstream writes when it has none.
fn whole(body: &str) -> String {
    format!("{START}Lat: nan\nLon: nan\n{body}")
}

#[test]
fn a_file_is_saved_again_byte_for_byte() {
    let check = |case: &Case, file: &str| {
        assert_eq!(saved_again(file).as_deref(), Ok(file), "{}", case.name());
    };
    for case in oxiflipper_golden::open("subghz/captures").cases() {
        check(case, &whole(&text(case, "file")));
    }
    for case in oxiflipper_golden::open("subghz-engine/bin_raw").cases() {
        case.all("file").for_each(|file| {
            check(case, &String::from_utf8(oxiflipper_golden::unquote(file)).expect("it is text"));
        });
    }
    for case in oxiflipper_golden::open("subghz-engine/starts").cases() {
        let file = text(case, "file");
        // Zero and zero is how some programs write that they do not know the place, and it is not one of a remote.
        let expected = file.replace("Lat: 0.000000\nLon: 0.000000\n", "Lat: nan\nLon: nan\n");
        assert_eq!(saved_again(&file).as_deref(), Ok(expected.as_str()), "{}", case.name());
    }
}

#[test]
fn a_file_says_how_and_where_it_was_heard() {
    let golden = oxiflipper_golden::open("subghz-engine/starts");
    let radio = |name: &str| {
        let case = golden.cases().iter().find(|case| case.name() == name).expect("it is recorded");
        open(&text(case, "file")).expect("it is a good file").radio
    };
    let position = Position { latitude: Decimal(-23_550_520), longitude: Decimal(-46_633_308) };
    let sao_paulo = radio("AM650 in Sao Paulo");
    assert_eq!(
        (sao_paulo.frequency, sao_paulo.preset, sao_paulo.position),
        (315_000_000, Preset::Am650, Some(position))
    );

    // The names of older files, one of them with a mistake in it.
    let case = golden.cases().iter().find(|case| case.name() == "AM650 in Sao Paulo").expect("it is recorded");
    let old = text(case, "file").replace("Lat:", "Latitute:").replace("Lon:", "Longitude:");
    assert_eq!(open(&old).expect("it is a good file").radio, sao_paulo);

    let Preset::Custom(registers) = radio("a preset of the person").preset else { panic!("it has registers") };
    assert_eq!(registers.pairs().next(), Some((0x02, 0x0D)));
    assert_eq!(registers.pairs().last(), Some((0x21, 0xB6)));
    assert_eq!(registers.power(), [0x00, 0xC0, 0, 0, 0, 0, 0, 0]);
}

#[test]
fn a_bad_file_is_refused_where_upstream_does() {
    for case in oxiflipper_golden::open("subghz/files").cases() {
        let file = text(case, "file");
        let opened = saved_again(&(START.to_owned() + &file)).map_err(|error| error.fault);
        let expected = match case.name() {
            // Upstream only finds the lines in its own order.
            "the lines in another order" => {
                Ok(whole("Protocol: Princeton\nBit: 24\nKey: 00 00 00 00 00 95 D5 D4\nTE: 400\nGuard_time: 30\n"))
            }
            // The name stays, because the key may only be missing on this card.
            "a maker that nobody knows" => Ok(whole(&file)),
            _ => match case.get("status") {
                "ok" => Ok(whole(&case.find("saved").map_or(file, |_| text(case, "saved")))),
                "no TE" => Err(Fault::Missing("TE")),
                "no Bit" => Err(Fault::Missing("Bit")),
                "wrong Bit" => Err(Fault::OutOfRange),
                "no Key" => Err(Fault::TooFew),
                "something else is missing" => Err(Fault::Missing("Secplus_packet_1")),
                status => panic!("{status} is new"),
            },
        };
        assert_eq!(opened, expected, "{}", case.name());
    }
}

/// Every field that a protocol has beside the key. Only a few of them are in what is recorded.
#[test]
fn what_only_one_protocol_has_comes_back() {
    let maker = Maker { name: Name::new("BFT"), seed: Some(0x1234_5678) };
    for (protocol, bits, extra) in [
        (Protocol::KeeLoq, 64, Extra::Maker(maker)),
        (Protocol::FaacSlh, 64, Extra::Seed(Some(0x1234_5678))),
        (Protocol::FaacSlh, 64, Extra::Seed(Some(0))),
        (Protocol::FaacSlh, 64, Extra::Seed(None)),
        (Protocol::AlutechAt4n, 72, Extra::Checksum(0x9C)),
        (Protocol::NiceFlorS, 72, Extra::More(0xF_1234)),
        (Protocol::SecurityPlus2, 62, Extra::FirstHalf(0x3C09_391C_FFEC)),
        (Protocol::KingGatesStylo4k, 89, Extra::Rest(0xF_1234_5670)),
        (Protocol::SomfyKeytis, 80, Extra::Held(12_845_081)),
        (Protocol::HormannBiSecur, 176, Extra::Long([7; 14])),
    ] {
        let code = Code::new(protocol, bits, 0x0123_4567_89AB_CDEF).expect("it can have so many").with(extra);
        let file = whole(&write(code.lines()));
        assert_eq!(open(&file).map(|saved| saved.signal), Ok(Signal::Code(code)));
    }
}

#[test]
fn sending_only_changes_the_code_in_a_file() {
    let old = "# my gate\nFiletype: Flipper SubGhz Key File\nVersion: 1\nNote: mine\nFrequency: 433920000\n\
        Preset: FuriHalSubGhzPresetOok650Async\nProtocol: KeeLoq\nBit: 64\nKey: 00 00 00 00 00 00 00 01\n\
        Manufacture: BFT\nSeed: 01 02 03 04\nCounterMode: 2";
    let saved = open(old).expect("it is a good file");
    let Signal::Code(code) = saved.signal else { panic!("it has a code") };
    assert_eq!(saved.mode, 2);
    let expected = old.replace("Key: 00 00 00 00 00 00 00 01", "Key: 00 00 00 00 00 00 00 02");
    assert_eq!(updated(old, &code.with_key(2)), expected);
}

/// Two halves are never one key or one list of registers, and the parts of one long line are.
#[test]
fn a_list_goes_on_in_its_line_and_not_in_the_next() {
    let good = |file: &str| {
        let saved = open(file).expect("it is a good file");
        assert_eq!(open_in::<64>(file), Ok(saved));
        saved
    };
    let refused = |file: &str| {
        let line = file.lines().count() as u32;
        assert_eq!(open(file), Err(Error { line, fault: Fault::TooMany }), "{file}");
        assert_eq!(open_in::<64>(file), open(file), "{file}");
    };

    let princeton = |key: &str| whole(&format!("Protocol: Princeton\nBit: 24\nTE: 400\nKey: {key}"));
    good(&princeton("00 00 00 00 00 95 D5 D4"));
    refused(&princeton("00 00 00 00\nKey: 00 95 D5 D4"));
    good(&whole(&format!("Protocol: Hormann BiSecur\nBit: 176\nKey:{}", " 07".repeat(22))));

    let custom = |data: &str| {
        let start = START.replace("FuriHalSubGhzPresetOok650Async", "FuriHalSubGhzPresetCustom");
        format!("{start}Protocol: Princeton\nBit: 24\nTE: 400\nKey: 00 00 00 00 00 95 D5 D4\nCustom_preset_data:{data}")
    };
    let (first, end) = (" 02 0D 03 07", " 00 00 00 C0 00 00 00 00 00 00");
    let Preset::Custom(longest) = good(&custom(&(" 02 0D".repeat(47) + end))).radio.preset else {
        panic!("it has registers")
    };
    assert_eq!(longest.pairs().count(), 47);
    // The first half alone is not enough already.
    let halves = custom(&format!("{first}\nCustom_preset_data: 08 32{end}"));
    assert_eq!(open(&halves).map_err(|error| error.fault), Err(Fault::TooFew));
    assert_eq!(open_in::<64>(&halves), open(&halves));
    refused(&custom(&format!("{first}{end}\nCustom_preset_data: 21 B6{end}")));

    let bin_raw = |data: &str| whole(&format!("Protocol: BinRAW\nBit: 16\nTE: 100\nBit_RAW: 16\nData_RAW: {data}"));
    good(&bin_raw("AA BB"));
    refused(&bin_raw("AA\nData_RAW: BB"));
}

/// Otherwise the counter of a rolling code would stay where it was, however often it is sent.
#[test]
fn a_line_that_is_there_twice_is_read_where_it_is_changed() {
    let code = |checksum| {
        let code = Code::new(Protocol::AlutechAt4n, 72, 0x0123_4567_89AB_CDEF).expect("it can have so many");
        code.with(Extra::Checksum(checksum))
    };
    let file = whole(&write(code(1).lines())) + "CRC: 3\n";
    assert_eq!(open(&file).map(|saved| saved.signal), Ok(Signal::Code(code(1))));
    assert_eq!(open(&updated(&file, &code(2))).map(|saved| saved.signal), Ok(Signal::Code(code(2))));
}

proptest! {
    #[test]
    fn a_damaged_file_is_never_too_strange(
        case in 0_usize..76,
        at in any::<prop::sample::Index>(),
        with in prop_oneof![Just(String::new()), "[ -~\n]{1,12}", "[0-9A-F ]{1,40}"],
        size in 0_usize..40,
    ) {
        let golden = oxiflipper_golden::open("subghz/captures");
        let mut file = whole(&text(&golden.cases()[case % golden.cases().len()], "file"));
        let from = at.index(file.len());
        let to = (from + size).min(file.len());
        file.replace_range(from..to, &with);
        // Whatever still opens is saved in a way that opens as the same.
        if let Ok(again) = saved_again(&file) {
            prop_assert_eq!(saved_again(&again), Ok(again));
        }
    }
}
