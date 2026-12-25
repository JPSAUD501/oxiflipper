// SPDX-License-Identifier: GPL-3.0-only

//! The same talks with a board here and in the flasher that Momentum's app has: the same bytes go out, with as much time for
//! each answer, and the same is found.

use oxiflipper_esp_boot::layout::{Firmware, choice};
use oxiflipper_esp_boot::{Chip, Fault, Found, Job, Loader, Step};
use oxiflipper_golden::{Case, open};

/// As the recorder makes its files.
fn byte_of(at: u32) -> u8 {
    match at {
        at if at % 5 == 0 => 0xC0,
        at if at % 7 == 0 => 0xDB,
        at => (at * 31 + (at >> 8)) as u8,
    }
}

fn hex(text: &str) -> Vec<u8> {
    let digits: Vec<_> = text.bytes().map(|digit| (digit as char).to_digit(16).expect("it is hex") as u8).collect();
    digits.chunks(2).map(|pair| pair[0] << 4 | pair[1]).collect()
}

/// What is left of a recorded talk.
struct Talk<'a> {
    lines: std::iter::Peekable<std::vec::IntoIter<(&'a str, &'a str)>>,
    name: &'a str,
}

impl<'a> Talk<'a> {
    fn of(case: &'a Case) -> Self {
        Self { lines: case.fields().collect::<Vec<_>>().into_iter().peekable(), name: case.name() }
    }

    fn take(&mut self, wanted: &str) -> &'a str {
        let (key, value) = self.lines.next().expect("there is more");
        assert_eq!(key, wanted, "{}: {value}", self.name);
        value
    }

    /// Before it asks for the sum of a file, theirs says once more how big the flash is.
    fn skip_parameters(&mut self) {
        let mut ahead = self.lines.clone();
        let is_time = ahead.next().is_some_and(|(key, _)| key == "time");
        if is_time && ahead.next().is_some_and(|(_, sent)| sent.starts_with("C0000B")) {
            self.lines.by_ref().take(3).for_each(drop);
        }
    }
}

struct Result {
    end: std::result::Result<Found, Fault>,
    read: Vec<u8>,
    speed: Option<u32>,
}

/// Does a job against what was recorded.
fn follow(loader: &mut Loader, talk: &mut Talk, job: Job, now: &mut u64) -> Result {
    let mut result = Result { end: Err(Fault::Silent), read: Vec::new(), speed: None };
    let mut time = 0;
    let mut file = None;
    loader.begin(job);
    loop {
        match loader.next(*now) {
            Step::Idle => panic!("{}: it stopped", talk.name),
            Step::Send(packet) => {
                let sent: Vec<_> = packet.collect();
                if sent[2] == 0x13 {
                    talk.skip_parameters();
                }
                time = *now + talk.take("time").parse::<u64>().expect("it is a time");
                let theirs = hex(talk.take("send"));
                assert!(sent == theirs, "{}\n{sent:02X?}\n{theirs:02X?}", talk.name);
            }
            Step::Listen { until } => {
                assert_eq!(until, time, "{}", talk.name);
                match talk.lines.next() {
                    Some(("hear", heard)) => loader.hear(&hex(heard)),
                    Some(("silence", _)) => *now = until,
                    other => panic!("{}: {other:?}", talk.name),
                }
            }
            Step::Wait { until } => {
                assert_eq!((until - *now).to_string(), talk.take("rest"));
                *now = until;
            }
            Step::Load { at, length } => file = Some((at, length)),
            Step::Speed(speed) => result.speed = Some(speed),
            Step::Read { at, bytes } => {
                assert_eq!(at as usize, result.read.len());
                result.read.extend(bytes);
            }
            Step::Done(found) => {
                result.end = Ok(found);
                return result;
            }
            Step::Failed(fault) => {
                result.end = Err(fault);
                return result;
            }
        }
        if let Some((at, length)) = file.take() {
            let bytes: Vec<_> = (at..at + length as u32).map(byte_of).collect();
            // A card does not have to give all of it at once.
            let (first, second) = bytes.split_at(length / 3);
            assert_eq!(loader.load(first) + loader.load(second), length);
        }
    }
}

/// What their numbers for how it went are here.
fn is_same(end: &std::result::Result<Found, Fault>, theirs: &str) -> bool {
    match theirs {
        "0" => end.is_ok(),
        "2" => *end == Err(Fault::Silent),
        "3" => matches!(end, Err(Fault::TooLong(_))),
        "6" => *end == Err(Fault::UnknownChip),
        "8" => *end == Err(Fault::Unable),
        _ => false,
    }
}

#[test]
fn a_board_is_told_the_same() {
    for case in open("apps/esp_boot").cases() {
        let chip = Chip::ALL.into_iter().find(|chip| chip.name() == case.get("chip")).expect("it is known");
        let mut talk = Talk::of(case);
        talk.take("chip");
        let mut loader = Loader::new();
        let mut now = 5;
        while talk.lines.peek().is_some() {
            let words: Vec<_> = talk.take("job").split(' ').collect();
            let numbers: Vec<u32> = words[1..].iter().map(|number| number.parse().expect("it is a number")).collect();
            let job = match (words[0], numbers.as_slice()) {
                ("connect", _) => Job::Connect,
                ("write", [address, length]) => Job::Write { address: *address, length: *length, is_checked: true },
                ("read", [address, length]) => Job::Read { address: *address, length: *length },
                ("speed", [speed]) => Job::Speed(*speed),
                ("address", _) => Job::Address,
                ("end", _) => Job::End { is_starting: true },
                other => panic!("{other:?}"),
            };
            let result = follow(&mut loader, &mut talk, job, &mut now);
            match result.end {
                Ok(Found::Chip(found)) => assert_eq!(found, chip),
                Ok(Found::Written { is_checked }) => assert_eq!(is_checked, chip != Chip::Esp8266),
                Ok(Found::Address(address)) => assert_eq!(address, *hex(talk.take("address"))),
                Ok(_) if matches!(job, Job::Read { .. }) => assert_eq!(result.read, hex(talk.take("bytes"))),
                _ => {}
            }
            if let (Job::Speed(speed), Ok(_)) = (job, result.end) {
                assert_eq!(result.speed, Some(speed));
            }
            let theirs = talk.take("done");
            assert!(is_same(&result.end, theirs), "{}: {job:?} {:?} {theirs}", case.name(), result.end);
        }
    }
}

/// Momentum's app counts on, and the chip then has a block that is none of its next.
#[test]
fn a_block_that_was_not_taken_goes_again_with_its_number() {
    // The magic of an ESP8266, which also says that its flash is done, and nothing of how big it is.
    let answer = |code: u8, error: u8| [0xC0, 1, code, 2, 0, 0x01, 0xC1, 0xF0, 0xFF, u8::from(error != 0), error, 0xC0];
    let mut loader = Loader::new();
    let mut blocks = Vec::new();
    let mut code = 0;
    loader.begin(Job::Connect);
    loop {
        match loader.next(0) {
            Step::Send(packet) => {
                let sent: Vec<_> = packet.collect();
                code = sent[2];
                if code == 0x03 {
                    blocks.push(sent[13]);
                }
            }
            Step::Listen { .. } => {
                let is_refused = code == 0x14 || code == 0x03 && blocks.len() == 2;
                loader.hear(&answer(code, if is_refused { 7 } else { 0 }));
            }
            Step::Load { length, .. } => assert_eq!(loader.load(&vec![0; length]), length),
            Step::Done(Found::Chip(_)) => loader.begin(Job::Write { address: 0, length: 3000, is_checked: false }),
            Step::Done(_) => break,
            step => panic!("{step:?}"),
        }
    }
    assert_eq!(blocks, [0, 1, 1, 2]);
}

/// The bytes are the ones in Momentum's app.
#[test]
fn a_choice_is_what_the_app_writes() {
    let [a, b] = choice(Firmware::B);
    assert_eq!((a.address, b.address), (0xE000, 0xF000));
    assert_eq!((&a.bytes[..5], &a.bytes[27..]), (&[1, 0, 0, 0, 0xFF][..], &[0xFF, 0x9A, 0x98, 0x43, 0x47][..]));
    assert_eq!((&b.bytes[..5], &b.bytes[27..]), (&[2, 0, 0, 0, 0xFF][..], &[0xFF, 0x74, 0x37, 0xF6, 0x55][..]));
    let [_, unset] = choice(Firmware::A);
    assert_eq!((&unset.bytes[..5], &unset.bytes[27..]), (&[0, 0, 0, 0, 0xFF][..], &[0xFF; 5][..]));
}
