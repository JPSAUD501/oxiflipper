// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_can::{Amount, Bits, Dbc, Id, KEYS, Message, Number, Order, Side, Signal, SignalReader, Word, lines};
use oxiflipper_files::{Error, Fault, Writer, parts};

fn signal(bits: &str, factor: &str, offset: &str) -> Signal {
    let words: Vec<&str> = bits.split(' ').collect();
    let [start, length, order, sign] = words[..] else { panic!("{bits}") };
    let order = if order == "little" { Order::Little } else { Order::Big };
    let small = |text: &str| text.parse().expect("a small number");
    Signal {
        name: Word::cut("Test"),
        id: Id::of(0x2C1).expect("it is short"),
        bits: Bits::new(small(start), small(length), order).expect("a message has them"),
        is_signed: sign == "signed",
        factor: factor.parse().expect("a number"),
        offset: offset.parse().expect("a number"),
        unit: Word::default(),
        least: Number::ZERO,
        most: Number::ZERO,
    }
}

fn message(text: &str) -> Message {
    let bytes = text.split_ascii_whitespace().map(|byte| u8::from_str_radix(byte, 16).expect("a byte"));
    Message::new(Id::of(0x2C1).expect("it is short"), &bytes.collect::<Vec<_>>()).expect("it is short enough")
}

/// cantools is a program for Python that many use with `.dbc` files.
#[test]
fn cantools_reads_the_same_bits_and_writes_the_same_lines() {
    let golden = oxiflipper_golden::open("apps/can");
    for case in golden.cases() {
        let two = |key| case.get(key).split_once(' ').expect("two numbers");
        let (factor, offset) = two("scale");
        let (least, most) = two("range");
        let ranged = Signal {
            id: Id::from_dbc(case.get("id")).expect("it is one"),
            unit: Word::cut(case.get("unit")),
            least: least.parse().expect("a number"),
            most: most.parse().expect("a number"),
            ..signal(case.get("bits"), factor, offset)
        };
        let lines = format!("{}\n {}", case.get("message"), case.get("signal"));
        assert_eq!(Dbc(&ranged).to_string(), lines, "{}", case.name());
        let value = signal(case.get("bits"), "1", "0").read(&message(case.get("bytes"))).expect("it is long enough");
        assert_eq!(value.to_string(), case.get("whole"), "{}", case.name());
    }
}

/// These were worked out by hand, from the description of the format.
#[test]
fn a_value_has_all_of_its_digits() {
    let cases = [
        ("A0 3F", "4 12 little unsigned", "0.25", "-50", Some("204.5")),
        ("00 00 38 FF", "16 16 little signed", "0.1", "0", Some("-20")),
        ("00 00 38 FF", "16 16 little unsigned", "0.1", "0", Some("6533.6")),
        ("03", "0 8 little signed", "-1.5", "0.25", Some("-4.25")),
        ("07", "0 8 little unsigned", "0.0625", "0", Some("0.4375")),
        ("01 00 00 00 00 00 00 80", "0 64 little unsigned", "1", "0", Some("9223372036854775809")),
        ("0B B8 00 00", "7 16 big unsigned", "0.25", "0", Some("750")),
        ("0F 9C", "3 12 big signed", "0.5", "10", Some("-40")),
        ("00 00 00 00 00 00 00 1E", "63 8 big unsigned", "1", "0", Some("30")),
        ("40 1F", "0 16 little unsigned", "0.00390625", "0", Some("31.25")),
        // Nothing is there where the message ended.
        ("34", "0 16 little unsigned", "1", "0", None),
        ("", "0 8 little unsigned", "0.5", "-40", None),
        ("12 34", "7 24 big unsigned", "1", "0", None),
    ];
    for (bytes, bits, factor, offset, value) in cases {
        let read = signal(bits, factor, offset).read(&message(bytes)).map(|value| value.to_string());
        assert_eq!(read.as_deref(), value, "{bytes}: {bits}");
    }
    // The largest that there is still has a value, without the last places of the offset.
    let largest = signal("0 64 little unsigned", "999999999999999999", "0.000000000000000001");
    let value = largest.read(&message("FF FF FF FF FF FF FF FF")).expect("it is long enough");
    assert_eq!(value.to_string(), (i128::from(u64::MAX) * 999_999_999_999_999_999).to_string());
}

#[test]
fn a_number_is_read_as_it_was_written() {
    let read = |text: &str| text.parse::<Number>().map(|number| number.to_string());
    let right = [
        ("-40.50", "-40.5"),
        ("0_25", "0.25"),
        (".5", "0.5"),
        ("1e3", "1000"),
        ("1E-007", "0.0000001"),
        ("-0", "0"),
        ("0.3333333333333333333333", "0.333333333333333333"),
        ("0.9999999999999999999", "1"),
        ("999999999999999999", "999999999999999999"),
    ];
    for (text, number) in right {
        assert_eq!(read(text).as_deref(), Ok(number), "{text}");
    }
    for text in ["", "-", ".", "1,5", "5 km", "inf", "nan", "0x10", "1e", "--1"] {
        assert_eq!(read(text), Err(Fault::NotNumber), "{text}");
    }
    for text in ["1000000000000000000", "999999999999999999.9", "1e18", "1e-30", "1e2147483647", "1e-2147483648"] {
        assert_eq!(read(text), Err(Fault::OutOfRange), "{text}");
    }
    let rounded = |text: &str| Amount::from(text.parse::<Number>().expect("a number")).rounded(3).to_string();
    assert_eq!(["-0.0005", "0.0004", "2.9996", "7"].map(rounded), ["-0.001", "0", "3", "7"]);
}

const OIL: &str = "Filetype: DBC_SIGNAL\nVersion: 1\nSignalName: OilTemp\nCanID: 0x2C1\nStartBit: 4\nBitLength: 12\n\
     Endianness: l\nSignedness: u\nOffset: -50\nScalar: 0.25\nUnit: degC\nMin: -50\nMax: 205\n";

fn read(text: &str) -> Result<Signal, Error> {
    let mut reader = SignalReader::default();
    parts(text.as_bytes(), |part| reader.read(&part))?;
    reader.finish()
}

fn written(signal: &Signal) -> String {
    let (mut writer, mut text) = (Writer::new(lines(signal)), Vec::new());
    loop {
        let mut piece = [0; 7];
        let count = writer.fill(&mut piece);
        if count == 0 {
            return String::from_utf8(text).expect("a text");
        }
        text.extend_from_slice(&piece[..count]);
    }
}

#[test]
fn a_file_is_written_as_it_was_read() {
    let oil = read(OIL).expect("it is whole");
    assert_eq!(written(&oil), OIL);
    // Momentum's app does not open a file with a value that is empty.
    let bare = Signal { unit: Word::default(), ..oil };
    assert_eq!(written(&bare), OIL.replace("Unit: degC", "Unit:  "));
    assert_eq!(read(&written(&bare)), Ok(bare));
    // The same number in 29 bits is another message.
    let long = Signal { id: Id::long(0x2C1).expect("it is one"), ..oil };
    assert_eq!(read(&written(&long)), Ok(long));
}

#[test]
fn what_a_person_typed_in_momentum_is_read() {
    let oil = read(OIL).expect("it is whole");
    let typed = OIL.replace("0x2C1", "705").replace(": l", ": Little").replace(": u", ": 0").replace("0.25", "0_25");
    assert_eq!(read(&typed.replace('\n', "\r\n")), Ok(oil));
    let big = read(&OIL.replace(": l", ": 1").replace(": u", ": -")).expect("it is whole");
    assert_eq!((big.bits.order(), big.is_signed), (Order::Big, true));
}

#[test]
fn a_damaged_file_is_no_signal() {
    let fault = |text: &str| read(text).expect_err("it is damaged").fault;
    for key in &KEYS[..8] {
        let without: String = OIL.lines().filter(|line| !line.starts_with(key)).flat_map(|line| [line, "\n"]).collect();
        assert_eq!(fault(&without), Fault::Missing(key));
    }
    assert_eq!(fault(&OIL.replace(": 12", ": 65")), Fault::OutOfRange);
    assert_eq!(fault(&OIL.replace("0x2C1", "0x20000000")), Fault::OutOfRange);
    assert_eq!(fault(&OIL.replace("0.25", "fast")), Fault::NotNumber);
    assert_eq!(fault(&OIL.replace(": l", ": intel")), Fault::Unknown);
}

#[test]
fn a_line_of_a_dbc_file_says_the_same() {
    let oil = read(OIL).expect("it is whole");
    let text = "BO_ 705 OilTemp: 8 Vector__XXX\n SG_ OilTemp : 4|12@1+ (0.25,-50) [-50|205] \"degC\" Vector__XXX";
    assert_eq!(Dbc(&oil).to_string(), text);
    let long = Signal {
        name: Word::cut("2nd speed"),
        id: Id::from_hex("18FEF100").expect("it is one"),
        bits: Bits::new(7, 16, Order::Big).expect("a message has them"),
        is_signed: true,
        unit: Word::default(),
        ..oil
    };
    let text = "BO_ 2566844672 _2nd_speed: 8 Vector__XXX\n \
                SG_ _2nd_speed : 7|16@0- (0.25,-50) [-50|205] \"\" Vector__XXX";
    assert_eq!(Dbc(&long).to_string(), text);
    assert_eq!(Id::from_dbc("2566844672"), Ok(long.id));
}

#[test]
fn a_value_outside_the_range_is_told() {
    let oil = read(OIL).expect("it is whole");
    let side = |signal: &Signal, bytes: &str| signal.side(signal.read(&message(bytes)).expect("it is long enough"));
    assert_eq!(["A0 3F", "F0 FF", "00 00"].map(|bytes| side(&oil, bytes)), [Side::Within, Side::Over, Side::Within]);
    let warm = Signal { least: "-49.75".parse().expect("a number"), ..oil };
    assert_eq!(["00 00", "10 00"].map(|bytes| side(&warm, bytes)), [Side::Under, Side::Within]);
    // 0 and 0 is how a `.dbc` file says that there is none.
    let free = Signal { least: Number::ZERO, most: Number::ZERO, ..oil };
    assert_eq!(side(&free, "F0 FF"), Side::Within);
}
