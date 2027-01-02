// SPDX-License-Identifier: GPL-3.0-only

use std::fmt;

use oxiflipper_files::{
    Change, Data, Decimal, Error, Fault, Field, Header, Items, Key, Kind, Line, Part, Piece, Place, Reader, Update,
    Writer, header, parts,
};
use proptest::prelude::*;

const KINDS: &[Kind<()>] = &[Kind { name: "Flipper Format test", versions: 666..=666, kind: () }];

/// The texts of upstream's own test of the format (applications/debug/unit_tests/tests/flipper_format), one as it is
/// written, one from Windows, and one as people leave it after they edit it. The last one is ours, with the commas that
/// upstream has in one of its recordings (hormann_hsm_raw.sub).
const WRITTEN: &str = "Filetype: Flipper Format test\nVersion: 666\n# This is comment\nString data: String\n\
    Int32 data: 1234 -6345 7813 0\nUint32 data: 1234 0 5678 9098 7654321\nFloat data: 1.5 1000.0\n\
    Bool data: true false\nHex data: DE AD BE";
const FROM_WINDOWS: &str = "Filetype: Flipper Format test\r\nVersion: 666\r\n# This is comment\r\nString data: String\r\n\
    Int32 data: 1234 -6345 7813 0\r\nUint32 data: 1234 0 5678 9098 7654321\r\nFloat data: 1.5 1000.0\r\n\
    Bool data: true false\r\nHex data: DE AD BE";
const EDITED: &str = "Filetype: Flipper Format test\nVersion: 666\t\t \n# This is comment\nString data: String\n\
    Int32 data: 1234   -6345  7813 0\nUint32 data:   1234  0   5678 9098  7654321\n\
    Float data: 1.5\t \t1000.0\nBool data:\t\ttrue   false\nHex data: DE\t\tAD   BE";
const WITH_COMMAS: &str = "Filetype: Flipper Format test\nVersion: 666\n# This is comment\nString data: String\n\
    Int32 data: 1234, -6345, 7813, 0, \nUint32 data: 1234,0,5678,9098,7654321\nFloat data: 1.5, 1000.0\n\
    Bool data: true, false\nHex data: DE, AD, BE";

#[derive(Default, PartialEq, Debug)]
struct Contents {
    is_known: bool,
    text: String,
    signed: [i32; 4],
    numbers: [u32; 5],
    decimals: [Option<Decimal>; 2],
    switches: [bool; 2],
    bytes: [u8; 3],
}

fn contents(text: &str) -> Result<Contents, Error> {
    let mut contents = Contents::default();
    let mut header = Header::new(KINDS);
    parts(text.as_bytes(), |part| {
        contents.is_known |= header.read(&part)?.is_some();
        let Some(Field { key, value }) = part.field else { return Ok(()) };
        match key {
            "String data" => contents.text = value.text()?.into(),
            "Int32 data" => contents.signed = value.numbers().all()?,
            "Uint32 data" => contents.numbers = value.numbers().all()?,
            "Float data" => contents.decimals = value.decimals().all()?,
            "Bool data" => contents.switches = value.switches().all()?,
            "Hex data" => contents.bytes = value.bytes().all()?,
            _ => {}
        }
        Ok(())
    })?;
    Ok(contents)
}

#[test]
fn a_file_reads_the_same_however_its_lines_end_and_its_words_are_spaced() {
    for text in [WRITTEN, FROM_WINDOWS, EDITED, WITH_COMMAS] {
        let expected = Contents {
            is_known: true,
            text: "String".into(),
            signed: [1234, -6345, 7813, 0],
            numbers: [1234, 0, 5678, 9098, 7_654_321],
            decimals: [Some(Decimal(1_500_000)), Some(Decimal(1_000_000_000))],
            switches: [true, false],
            bytes: [0xDE, 0xAD, 0xBE],
        };
        assert_eq!(contents(text), Ok(expected));
    }
}

#[test]
fn what_is_wrong_is_told_with_its_line() {
    let fault = |line, fault| Err(Error { line, fault });
    assert_eq!(contents("Filetype: Another\nVersion: 1\n"), fault(1, Fault::OtherKind));
    assert_eq!(contents("\nFiletype: Flipper Format test\nVersion: 7\n"), fault(3, Fault::OtherVersion(7)));
    assert_eq!(contents("Uint32 data: 1 2 3 4"), fault(1, Fault::TooFew));
    assert_eq!(contents("Uint32 data: 1 2 3 4 5 6"), fault(1, Fault::TooMany));
    assert_eq!(contents("Uint32 data: 1 2 3 4 4294967296"), fault(1, Fault::OutOfRange));
    assert_eq!(contents("Uint32 data: 1 2 3Hz 4 5"), fault(1, Fault::NotNumber));
    assert_eq!(contents("Uint32 data: 1,,3,4,5"), fault(1, Fault::NotNumber));
    assert_eq!(contents("Uint32 data: 1, , 3, 4, 5"), fault(1, Fault::NotNumber));
    assert_eq!(contents("#\n#\nHex data: DE A BE"), fault(3, Fault::NotHex));
    assert_eq!(contents("Hex data: +1 02 03"), fault(1, Fault::NotHex));
    assert_eq!(contents("Bool data: true 1"), fault(1, Fault::NotSwitch));
    assert_eq!(contents("Float data: 1.5 ."), fault(1, Fault::NotNumber));
    assert_eq!(contents("Float data: 1.5x 2"), fault(1, Fault::NotNumber));
}

#[test]
fn a_number_that_upstream_did_not_have_is_none_and_not_an_error() {
    let read = contents("Float data: nan -0.5").map(|contents| contents.decimals);
    assert_eq!(read, Ok([None, Some(Decimal(-500_000))]));
    assert_eq!(write([Line::Field("Lat", Data::Decimal(None))], 2), "Lat: nan\n");
}

#[test]
fn a_line_without_a_key_is_no_field() {
    let mut keys = Vec::new();
    let text = "# a: b\n\n: c\nno colon\n # d: e\nempty:\n  f  :  g \n\n";
    let read: Result<(), ()> = parts(text.as_bytes(), |part| {
        keys.extend(part.field.map(|field| (field.key.to_owned(), field.value.beginning().to_owned())));
        Ok(())
    });
    assert_eq!(read, Ok(()));
    let expected = [(" # d", "e"), ("empty", ""), ("  f  ", " g ")];
    assert_eq!(keys, expected.map(|(key, value)| (key.to_owned(), value.to_owned())));
}

/// What a reader with a small room gives for a text that comes in pieces of this size.
fn read<const ROOM: usize>(text: &[u8], size: usize) -> Vec<Seen> {
    let mut reader = Reader::<ROOM>::new();
    let mut seen = Vec::new();
    for mut piece in text.chunks(size) {
        while let Some(part) = reader.next(&mut piece) {
            seen.push(Seen::new(&part));
        }
    }
    seen.extend(reader.finish().map(|part| Seen::new(&part)));
    seen
}

#[derive(PartialEq, Debug)]
struct Seen {
    key: Option<String>,
    words: Vec<Result<String, Error>>,
    raw: Vec<u8>,
    place: Place,
    is_last: bool,
}

impl Seen {
    fn new(part: &Part<'_>) -> Self {
        let words = part.field.map(|field| field.value.words().map(|word| word.map(str::to_owned)).collect());
        Self {
            key: part.field.map(|field| field.key.to_owned()),
            words: words.unwrap_or_default(),
            raw: part.raw.to_vec(),
            place: part.place,
            is_last: part.is_last,
        }
    }
}

#[test]
fn a_list_longer_than_the_memory_is_read_whole() {
    let numbers: Vec<i32> = (0..5000).map(|at| if at % 2 == 0 { at * 37 } else { -at }).collect();
    let mut text = Vec::new();
    let mut writer =
        Writer::new([Line::Field("RAW_Data", Data::SignedNumbers(&numbers)), Line::Field("End", Data::Number(1))]);
    let mut piece = [0; 7];
    loop {
        match writer.fill(&mut piece) {
            0 => break,
            length => text.extend_from_slice(&piece[..length]),
        }
    }

    let written = String::from_utf8(text).expect("it writes UTF-8");
    let (key, list) = written.split_once(": ").expect("it has a key");
    for between in [" ", ", ", ","] {
        let text = format!("{key}: {}", list.replace(' ', between));
        let mut heard = Vec::new();
        let mut reader = Reader::<64>::new();
        for mut piece in text.as_bytes().chunks(100) {
            while let Some(part) = reader.next(&mut piece) {
                let field = part.field.expect("every line is a field");
                if field.key == "RAW_Data" {
                    heard.extend(field.value.numbers::<i32>().map(|number| number.expect("every word is a number")));
                }
            }
        }
        assert_eq!(heard, numbers, "with {between:?} between two");
    }
}

#[test]
fn a_word_longer_than_the_memory_is_an_error_and_the_next_line_is_fine() {
    let text = format!("Key: 1 {} 2\nNext: 3\n", "9".repeat(100));
    let seen = read::<32>(text.as_bytes(), 32);
    let (next, long) = seen.split_last().expect("there are lines");
    assert!(long.iter().any(|part| part.words == [Err(Error { line: 1, fault: Fault::TooLong })]));
    assert_eq!(next.words, [Ok("3".to_owned())]);
    assert_eq!(next.place.line, 2);
}

#[test]
fn reading_goes_on_from_a_place_that_was_seen() {
    let text = WRITTEN.as_bytes();
    for part in read::<256>(text, 50) {
        let mut rest = &text[part.place.offset as usize..];
        let mut reader = Reader::<256>::at(part.place);
        let again = reader.next(&mut rest).map(|part| Seen::new(&part));
        assert_eq!(again.or_else(|| reader.finish().map(|part| Seen::new(&part))), Some(part));
    }
}

fn write<'a, K: Key>(lines: impl IntoIterator<Item = Line<'a, K>>, size: usize) -> String {
    let mut writer = Writer::new(lines);
    let mut piece = vec![0; size];
    let mut text = Vec::new();
    loop {
        match writer.fill(&mut piece) {
            0 => return String::from_utf8(text).expect("it writes UTF-8"),
            length => text.extend_from_slice(&piece[..length]),
        }
    }
}

/// A page of a card on which some bytes could not be read, as upstream writes it.
struct Page([Option<u8>; 4]);

impl Items for Page {
    fn count(&self) -> usize {
        self.0.len()
    }

    fn write(&self, at: usize, out: &mut dyn fmt::Write) -> fmt::Result {
        match self.0[at] {
            Some(byte) => write!(out, "{byte:02X}"),
            None => out.write_str("??"),
        }
    }
}

#[test]
fn a_file_is_written_as_upstream_writes_it() {
    let page = Page([Some(4), None, None, Some(0xAB)]);
    let lines = || {
        let [kind, version] = header("Flipper Format test", 666);
        [
            kind,
            version,
            Line::Comment("This is comment"),
            Line::Field("String data", Data::Text("String")),
            Line::Field("Int32 data", Data::SignedNumbers(&[1234, -6345, 7813, 0])),
            Line::Field("Float data", Data::Decimal(Some(Decimal(-330_000)))),
            Line::Field("Bool data", Data::Switch(true)),
            Line::Field("Hex data", Data::Bytes(&[0xDE, 0xAD, 0xBE])),
            Line::Field("Key", Data::Hex(0xFFFF)),
            Line::Field("Page 0", Data::Items(&page)),
            Line::Field("Nothing", Data::Numbers(&[])),
            Line::Empty,
        ]
    };
    let expected = "Filetype: Flipper Format test\nVersion: 666\n# This is comment\nString data: String\n\
        Int32 data: 1234 -6345 7813 0\nFloat data: -0.330000\nBool data: true\nHex data: DE AD BE\n\
        Key: 000000000000FFFF\nPage 0: 04 ?? ?? AB\nNothing: \n\n";
    for size in [1, 2, 3, 16, 1000] {
        assert_eq!(write(lines(), size), expected);
    }
}

#[test]
fn a_name_cannot_write_a_line_of_its_own() {
    let line = Line::Field("name", Data::Text("TV\ntype: raw\r"));
    assert_eq!(write([line], 100), "name: TV type: raw \n");
}

fn update<const COUNT: usize>(old: &str, changes: [(&str, Change<'_>); COUNT]) -> String {
    let mut update = Update::new(changes);
    let mut reader = Reader::<16>::new();
    let mut text = old.as_bytes();
    while let Some(part) = reader.next(&mut text) {
        update.scan(&part);
    }
    if let Some(part) = reader.finish() {
        update.scan(&part);
    }
    update
        .pieces()
        .map(|piece| match piece {
            Piece::Old(range) => old[range.start as usize..range.end as usize].to_owned(),
            Piece::New(line) => write([line], 100),
        })
        .collect()
}

#[test]
fn a_save_keeps_what_it_does_not_change() {
    let old = "Filetype: Sub\r\n# mine\r\nNew: ??\r\nCnt: 1 2 3 4 5 6 7 8 9 10 11\r\nCnt: 5\r\nLast: 1";
    let set = |number| Change::Set(Data::Number(number));
    assert_eq!(update(old, [("Cnt", set(2))]), "Filetype: Sub\r\n# mine\r\nNew: ??\r\nCnt: 2\nCnt: 5\r\nLast: 1");
    assert_eq!(
        update(old, [("Added", set(3)), ("Last", set(4)), ("Cnt", Change::Remove), ("None", Change::Remove)]),
        "Filetype: Sub\r\n# mine\r\nNew: ??\r\nCnt: 5\r\nLast: 4\nAdded: 3\n"
    );
    assert_eq!(update("A: 1", [("B", set(2)), ("C", set(3))]), "A: 1\nB: 2\nC: 3\n");
    assert_eq!(update("A: 1\nB: 2", [("B", Change::Remove), ("C", set(3))]), "A: 1\nC: 3\n");
    assert_eq!(update("", [("B", set(2))]), "B: 2\n");
}

proptest! {
    #[test]
    fn a_number_has_the_digits_that_core_gives_it(number: u32, signed: i32, bits: u64) {
        let lines = [Data::Number(number), Data::Signed(signed), Data::Hex(bits), Data::EightBytes(bits.to_be_bytes())];
        let bytes = bits.to_be_bytes().map(|byte| format!("{byte:02X}")).join(" ");
        let expected = format!("A: {number}\nA: {signed}\nA: {bits:016X}\nA: {bytes}\n");
        prop_assert_eq!(write(lines.map(|data| Line::Field("A", data)), 100), expected);
    }

    #[test]
    fn any_text_passes_through_as_it_is(
        text in prop::collection::vec(prop_oneof![Just(b'\n'), Just(b' '), Just(b':'), Just(b'\r'), any::<u8>()], 0..300),
        size in 1_usize..40,
    ) {
        let seen = read::<16>(&text, size);
        let raw: Vec<u8> = seen.iter().flat_map(|part| part.raw.clone()).collect();
        prop_assert_eq!(&raw, &text);
        prop_assert_eq!(seen.iter().filter(|part| part.is_last).count(), text.split_inclusive(|byte| *byte == b'\n').count());
        prop_assert_eq!(seen, read::<16>(&text, 1000));
    }

    #[test]
    fn a_decimal_reads_as_it_was_written(millionths in -1_000_000_000_000_i64..1_000_000_000_000) {
        let number = Decimal(millionths);
        prop_assert_eq!(number.to_string().parse(), Ok(number));
    }
}
