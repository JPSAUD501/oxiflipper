// SPDX-License-Identifier: GPL-3.0-only

//! Recordings, against the files that Momentum wrote.

use std::pin::pin;
use std::task::{Context, Poll, Waker};

use oxiflipper_files::{Error, Fault, parts};
use oxiflipper_signal::{Level, Pulse, Source};
use oxiflipper_subghz::{BinRaw, Player, Recorder, Recording, Signal, SubReader};
use proptest::prelude::*;

use crate::support::{pulse, text, write};

const START: &str = "Filetype: Flipper SubGhz RAW File\nVersion: 1\nFrequency: 433920000\n\
    Preset: FuriHalSubGhzPresetOok650Async\nProtocol: RAW\n";

fn record(pulses: impl IntoIterator<Item = Pulse>) -> String {
    let mut recorder = Recorder::default();
    let mut file = START.as_bytes().to_vec();
    for pulse in pulses {
        file.extend_from_slice(&recorder.feed(pulse));
    }
    file.extend_from_slice(&recorder.finish());
    String::from_utf8(file).expect("it is text")
}

/// A card that gives a few bytes at a time.
struct Card<'f> {
    file: &'f [u8],
    piece: usize,
}

impl Recording for Card<'_> {
    type Error = Error;

    async fn read(&mut self, out: &mut [u8]) -> Result<usize, Error> {
        let size = self.piece.min(out.len()).min(self.file.len());
        let (now, rest) = self.file.split_at(size);
        out[..size].copy_from_slice(now);
        self.file = rest;
        Ok(size)
    }
}

/// Nothing here waits, so the answer is there at once.
fn now<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(done) => done,
        Poll::Pending => panic!("it waits"),
    }
}

fn play(file: &str, piece: usize, room: usize) -> Result<Vec<Pulse>, Error> {
    let mut bin_raw = BinRaw::EMPTY;
    let mut reader = SubReader::new(Some(&mut bin_raw));
    parts(file.as_bytes(), |part| reader.read(&part).map(drop))?;
    let Signal::Raw(place) = reader.finish()?.signal else { panic!("it is no recording") };
    let mut player = Player::new(Card { file: &file.as_bytes()[place.offset as usize..], piece }, place);
    let mut pulses = Vec::new();
    let mut some = vec![Pulse::low(0); room];
    loop {
        match now(player.fill(&mut some))? {
            0 => return Ok(pulses),
            count => pulses.extend(&some[..count]),
        }
    }
}

/// Those that the card of the firmware has.
#[test]
fn the_recordings_for_the_card_play_to_their_end() {
    for file in [
        include_str!("../../recordings/Tesla/Tesla_EU_AM270.sub"),
        include_str!("../../recordings/Tesla/Tesla_EU_AM650.sub"),
        include_str!("../../recordings/Tesla/Tesla_US_AM270.sub"),
        include_str!("../../recordings/Tesla/Tesla_US_AM650.sub"),
    ] {
        let numbers = file.lines().filter_map(|line| line.strip_prefix("RAW_Data: ")).flat_map(str::split_whitespace);
        assert_eq!(play(file, 64, 32).expect("it is whole").len(), numbers.count());
    }
}

#[test]
fn a_recording_is_written_as_upstream_writes_it_and_comes_back() {
    for case in oxiflipper_golden::open("subghz-engine/recordings").cases() {
        let pulses: Vec<Pulse> = case.pulses("pulses").into_iter().map(pulse).collect();
        let file = text(case, "file");
        assert_eq!(record(pulses.iter().copied()), file, "{}", case.name());

        let mut bin_raw = BinRaw::EMPTY;
        let mut reader = SubReader::new(Some(&mut bin_raw));
        let mut is_over = false;
        for line in file.split_inclusive('\n').take(6) {
            parts::<Error>(line.as_bytes(), |part| reader.read(&part).map(|over| is_over = over)).expect("it is good");
        }
        assert!(is_over, "nobody has to read more of {}", case.name());
        assert_eq!(write(reader.finish().expect("it is good").radio.recording_lines()), START);

        let from = pulses.iter().position(|pulse| pulse.level() == Level::High).expect("it has one");
        for (piece, room) in [(1, 1), (7, 5), (1000, 64)] {
            assert_eq!(play(&file, piece, room).as_deref(), Ok(&pulses[from..]), "{}", case.name());
        }
    }
}

/// Upstream leaves out what is too short or too long, and then the next pulse too, so the rest comes too early.
#[test]
fn noise_does_not_make_a_recording_shorter() {
    let pulses = [Pulse::high(400), Pulse::low(30), Pulse::high(270), Pulse::low(2_000_000), Pulse::high(500)];
    assert_eq!(record(pulses), format!("{START}RAW_Data: 700 -1000000 500\n"));
}

#[test]
fn a_recording_goes_on_after_a_pause() {
    let mut recorder = Recorder::default();
    let mut file = Vec::new();
    file.extend_from_slice(&recorder.feed(Pulse::high(400)));
    file.extend_from_slice(&recorder.pause());
    assert_eq!(recorder.count(), 1);
    // Still high, so it is no pulse of its own.
    file.extend_from_slice(&recorder.feed(Pulse::high(300)));
    file.extend_from_slice(&recorder.feed(Pulse::low(600)));
    file.extend_from_slice(&recorder.finish());
    assert_eq!(file, b"RAW_Data: 400 -600\n");
}

#[test]
fn a_person_can_write_a_recording_by_hand() {
    let file = format!("{START}RAW_Data: +100, -200,300  0 -400\r\n# mine\n\nOther: 5\nRAW_Data: 5000000 -7");
    let expected = [100, -200, 300, -400, 1_000_000, -7].map(pulse);
    assert_eq!(play(&file, 3, 4).as_deref(), Ok(&expected[..]));
    let bad = format!("{START}RAW_Data: 100 -200\nRAW_Data: 300 4x0\n");
    assert_eq!(play(&bad, 3, 4), Err(Error { line: 7, fault: Fault::NotNumber }));
}

proptest! {
    #[test]
    fn what_is_recorded_is_played(
        lengths in prop::collection::vec((any::<bool>(), 1_u32..1_200_000), 1..1500),
        piece in 1_usize..200,
        room in 1_usize..100,
    ) {
        let pulses: Vec<Pulse> = lengths.into_iter().map(|(is_high, length)| {
            Pulse::new(if is_high { Level::High } else { Level::Low }, length)
        }).collect();
        let file = record(pulses);
        if file != START {
            let played = play(&file, piece, room).expect("it is good");
            prop_assert_eq!(record(played), file);
        }
    }

    #[test]
    fn no_text_is_too_strange(text in "[ -~\r\n]{0,300}", piece in 1_usize..200) {
        let _ = play(&format!("{START}RAW_Data: {text}"), piece, 16);
    }
}
