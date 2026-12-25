// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::Fault;

use super::{Error, Format, Note, Trouble, Tune};

/// All of a song, a few notes at a time, as a player asks for them.
fn read(format: Format, text: &str) -> Result<(Tune, Vec<Note>), Fault> {
    let mut source = |from: u32, into: &mut [u8]| -> Result<usize, ()> {
        let rest = &text.as_bytes()[text.len().min(from as usize)..];
        let count = rest.len().min(into.len());
        into[..count].copy_from_slice(&rest[..count]);
        Ok(count)
    };
    let fault = |trouble| match trouble {
        Trouble::Content(Error { fault, .. }) => fault,
        Trouble::Source(()) => unreachable!(),
    };
    let tune = Tune::open(format, &mut source).map_err(fault)?;
    let (mut place, mut all) = (tune.start(), Vec::new());
    loop {
        let mut some = [Note::default(); 3];
        let count = tune.notes(&mut place, &mut some, &mut source).map_err(fault)?;
        if count == 0 {
            return Ok((tune, all));
        }
        all.extend_from_slice(&some[..count]);
    }
}

#[test]
fn a_song_has_the_notes_that_momentum_finds() {
    for case in oxiflipper_golden::open("apps/songs").cases() {
        let format = if case.get("format") == "fmf" { Format::Fmf } else { Format::Rtttl };
        let text = String::from_utf8(case.quoted("text")).expect("it is text");
        let expected: Vec<Vec<&str>> = case.all("note").map(|note| note.split(' ').collect()).collect();
        let Ok((tune, notes)) = read(format, &text) else {
            assert_eq!(case.find("result"), Some("no"), "{}", case.name());
            continue;
        };
        assert_eq!((notes.len(), tune.count as usize), (expected.len(), expected.len()), "{}", case.name());
        for (note, expected) in notes.iter().zip(expected) {
            let semitone = note.key.map_or(255, |key| key - 12);
            let found = [semitone, note.part, note.dots].map(|number| number.to_string());
            assert_eq!(found, expected[..3], "{}", case.name());
            let milliseconds: f64 = expected[3].parse().expect("it is a number");
            let difference = f64::from(note.microseconds) / 1000.0 - milliseconds;
            assert!(difference.abs() < 0.05, "{}: {note:?} is {milliseconds}", case.name());
        }
    }
}

#[test]
fn an_rtttl_is_read_as_the_phones_did() {
    let (_, expected) = read(Format::Rtttl, "x:d=8,o=6,b=200:c,4d5.").expect("it is a song");
    for text in ["x:b=200,o=6,d=8:c,4d.5", "x:O=6,D=8,L=2,B=200:c,\r\n4d5.\r\n", "x:d=8,b=200:c,4d5."] {
        assert_eq!(read(Format::Rtttl, text).map(|(_, notes)| notes), Ok(expected.clone()), "{text}");
    }
    assert_eq!(read(Format::Rtttl, "x:d=4,o=5,b=0:c"), Err(Fault::OutOfRange));
}
