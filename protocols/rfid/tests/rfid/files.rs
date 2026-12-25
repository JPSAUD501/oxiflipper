// SPDX-License-Identifier: GPL-3.0-only

//! The `.rfid` files, the recordings and the list of countries, against what Momentum reads in them and saves.

use oxiflipper_files::{Error, Fault, Header, Writer, parts};
use oxiflipper_golden::{Case, unpack_pulses};
use oxiflipper_rfid::{
    COUNTRY_KINDS, Card, CardReader, Chunk, CountryReader, Demodulation, KINDS, RawError, RawHeader, RawReader, Wave,
};
use proptest::prelude::*;

use crate::{hex, name};

fn read(text: &[u8]) -> Result<Card, Error> {
    let mut header = Header::new(KINDS);
    let mut reader = CardReader::new();
    let mut card = None;
    parts(text, |part| {
        header.read(&part)?;
        card = card.or(reader.read(&part)?);
        Ok(())
    })?;
    if let Some(fault) = header.missing() {
        return Err(Error { line: 0, fault });
    }
    card.ok_or_else(|| reader.finish().expect("a file without a card has something wrong"))
}

fn save(card: &Card) -> String {
    let mut writer = Writer::new(card.lines());
    let mut text = String::new();
    let mut piece = [0; 16];
    loop {
        match writer.fill(&mut piece) {
            0 => return text,
            length => text.push_str(str::from_utf8(&piece[..length]).expect("it is ASCII")),
        }
    }
}

#[test]
fn a_file_is_read_and_saved_as_upstream_does() {
    for case in oxiflipper_golden::open("lfrfid/files").cases() {
        let card = read(&case.quoted("file"));
        assert_eq!(card.as_ref().map_or("none".to_owned(), name), case.get("card"), "{}", case.name());
        if let Ok(card) = card {
            assert_eq!(save(&card).into_bytes(), case.quoted("saved"), "{}", case.name());
        }
    }
}

#[test]
fn a_file_says_where_it_is_wrong() {
    let fault = |rest: &str| read(format!("Filetype: Flipper RFID key\nVersion: 1\n{rest}").as_bytes());
    let error = |line, fault| Err(Error { line, fault });
    assert_eq!(fault("Key type: EM5000\nData: 01\n"), error(3, Fault::Unknown));
    assert_eq!(fault("Key type: EM4100\nData: 01 02 0G 04 05\n"), error(4, Fault::NotHex));
    assert_eq!(fault("Key type: EM4100\nData: 01 02\n"), error(4, Fault::TooFew));
    assert_eq!(fault("Key type: EM4100\n"), error(3, Fault::Missing("Data")));
}

fn bytes(case: &Case) -> Vec<u8> {
    case.hex("file")
}

struct Recording {
    header: Option<RawHeader>,
    waves: Vec<Wave>,
    error: Option<RawError>,
}

fn open(bytes: &[u8]) -> Recording {
    let mut reader = RawReader::new();
    let mut waves = Vec::new();
    let fed = bytes.iter().try_for_each(|byte| {
        waves.extend(reader.feed(*byte)?);
        Ok(())
    });
    Recording { header: reader.header().copied(), waves, error: fed.and_then(|()| reader.finish()).err() }
}

fn waves(case: &Case) -> Vec<Wave> {
    let all = case.find("waves").map(unpack_pulses).unwrap_or_default();
    all.chunks(2).map(|wave| Wave { high: wave[0] as u32, period: wave[1] as u32 }).collect()
}

#[test]
fn a_recording_is_read_as_upstream_does() {
    for case in oxiflipper_golden::open("lfrfid_tools/raw").cases() {
        let recording = open(&bytes(case));
        let field = recording.header.map(|header| {
            let duty = f64::from(header.field.duty) / 1e6;
            format!("{} {duty}", header.field.frequency)
        });
        assert_eq!(field.as_deref(), case.find("field"), "{}", case.name());
        let is_whole = recording.error.is_none();
        assert_eq!(
            is_whole,
            case.find("is_whole").unwrap_or("false") == "true",
            "{}: {:?}",
            case.name(),
            recording.error
        );
        // Upstream gives nothing of a buffer that the file has only in part. We give what there is of it.
        assert!(recording.waves.starts_with(&waves(case)), "{}", case.name());
        assert!(!is_whole || recording.waves.len() == waves(case).len(), "{}", case.name());
    }
}

#[test]
fn a_recording_says_what_is_wrong_with_it() {
    let golden = oxiflipper_golden::open("lfrfid_tools/raw");
    let error = |name: &str| {
        let case = golden.cases().iter().find(|case| case.name() == name).expect("it is recorded");
        open(&bytes(case)).error
    };
    assert_eq!(error("another kind of file"), Some(RawError::OtherKind));
    assert_eq!(error("another version"), Some(RawError::OtherVersion(2)));
    assert_eq!(error("a buffer longer than the start says"), Some(RawError::TooLong));
    assert_eq!(error("a buffer that ends in a wave"), Some(RawError::Cut));
    assert_eq!(error("a file that ends in a buffer"), Some(RawError::Cut));
}

#[test]
fn a_recording_is_saved_as_upstream_does() {
    let golden = oxiflipper_golden::open("lfrfid_tools/raw");
    for name in ["some waves", "more than one buffer"] {
        let case = golden.cases().iter().find(|case| case.name() == name).expect("it is recorded");
        let mut file = RawHeader::new(Demodulation::Ask).bytes().to_vec();
        let mut chunk = Chunk::new();
        for wave in waves(case) {
            if !chunk.push(wave) {
                file.extend(chunk.take());
                assert!(chunk.push(wave));
            }
        }
        file.extend(chunk.take());
        assert_eq!(chunk.take(), []);
        assert_eq!(open(&file).waves, waves(case));
        assert_eq!(hex(&file), case.get("file"), "{name}");
    }
}

proptest! {
    #[test]
    fn any_recording_ends(bytes in prop::collection::vec(any::<u8>(), 0..300), is_started: bool) {
        let start = RawHeader::new(Demodulation::Psk).bytes();
        let start = if is_started { start.as_slice() } else { &[] };
        open(&[start, &bytes].concat());
    }
}

/// Some lines of the file that Momentum puts on the SD card (`lfrfid/assets/iso3166.lfrfid`).
const COUNTRIES: &str = "Filetype: Flipper LFRFID resources\nVersion: 1\n\
    # country code: 2-letter name  3-letter name  full name\n\
    0004: AF AFG Afghanistan \n0248: AX ALA Åland Islands \n0076: BR BRA Brazil \n";

#[test]
fn a_country_has_the_names_of_the_file() {
    let find = |code: u16| {
        let reader = CountryReader::new(code);
        let mut header = Header::new(COUNTRY_KINDS);
        let mut found = None;
        parts(COUNTRIES.as_bytes(), |part| {
            header.read(&part)?;
            if let Some(country) = reader.read(&part)? {
                found = Some(format!("{}|{}|{}", country.two_letters, country.three_letters, country.name));
            }
            Ok::<(), Error>(())
        })
        .map(|()| found)
    };
    assert_eq!(find(76), Ok(Some("BR|BRA|Brazil".to_owned())));
    assert_eq!(find(248), Ok(Some("AX|ALA|Åland Islands".to_owned())));
    assert_eq!(find(999), Ok(None));
}
