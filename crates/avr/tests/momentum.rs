// SPDX-License-Identifier: GPL-3.0-only

//! Against AVR ISP of Momentum. `tools/codes/memories/avr.c` says what is in the lines.

#![allow(clippy::unwrap_used, reason = "a test that cannot go on has failed")]

mod pretend;

use oxiflipper_avr::{
    CHIPS, Chip, Dump, DumpReader, Enter, Entered, Erase, Fault, Fuse, Fuses, Level, Memory, Programmer, Read,
    ReadFuses, Signature, Step, Turn, Verify, Write, WriteFuses, find, hex,
};
use oxiflipper_files::{Writer, parts};
use oxiflipper_golden::{Case, Golden, open};
use pretend::{Pretend, content, hex_of, unhex};

/// Does all that a job wants, and gives its end. What it read goes to `$keep`.
macro_rules! run {
    ($pretend:expr, $job:expr, $keep:expr) => {{
        let mut job = $job;
        let mut heard = Vec::new();
        loop {
            match job.step(&heard) {
                Step::Done(end) => break end,
                Step::Content { at, bytes } => {
                    heard.clear();
                    $keep(at, bytes);
                }
                step => heard = $pretend.obey(step),
            }
        }
    }};
    ($pretend:expr, $job:expr) => {
        run!($pretend, $job, |_, _: &[u8]| {})
    };
}

fn chip(name: &str) -> &'static Chip {
    CHIPS.iter().find(|chip| chip.name == name).unwrap()
}

/// The cases for one word of the recorder, each with the other words.
fn cases<'a>(golden: &'a Golden, act: &'a str) -> impl Iterator<Item = (&'a Case, Vec<&'a str>)> {
    let cases = golden.cases().iter().map(|case| (case, case.name().split(' ').collect::<Vec<_>>()));
    cases.filter(move |(_, words)| words[0] == act)
}

fn fuses_of(chip: &Chip, text: &str) -> Fuses {
    let mut fuses = Fuses::default();
    for (fuse, value) in Fuse::ALL.into_iter().zip(unhex(text)).filter(|(fuse, _)| chip.has(*fuse)) {
        fuses.set(fuse, value);
    }
    fuses
}

fn leave(pretend: &mut Pretend) {
    pretend.obey(Step::<()>::Reset(Level::High));
    pretend.obey(Step::<()>::Release);
}

/// The steps without what came back, and without two things that differ: how often the signature is asked, and that pins
/// which are taken again are let go of in between.
fn outline<'a>(steps: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut steps: Vec<&str> = steps
        .filter(|step| !step.starts_with("3000"))
        .map(|step| step.split_once(" > ").map_or(step, |(sent, _)| sent))
        .collect();
    for at in (1..steps.len()).rev() {
        if steps[at].starts_with("take") && steps[at - 1] == "release" {
            steps.remove(at - 1);
        }
    }
    steps
}

#[test]
fn every_chip_is_the_one_of_momentum() {
    let golden = open("apps/avr");
    let (table, _) = cases(&golden, "table").next().unwrap();
    let mut rows = table.all("chip");
    for chip in CHIPS {
        let row = rows.next().unwrap();
        let words: Vec<&str> = row.split(' ').collect();
        let [signature, start, flash, page, eeprom, fuses, locks, name] = words[..] else { panic!("{row}") };
        // It has -1 for what nobody knows.
        let number = |text: &str| text.parse::<i64>().unwrap().max(0);
        assert_eq!((hex_of(&chip.signature.0).as_str(), chip.name), (signature, name));
        assert_eq!((number(start), number(flash)), (chip.flash_start.into(), chip.flash.into()), "{row}");
        assert_eq!(number(page).max(2), chip.page.unwrap_or(2).into(), "{row}");
        assert_eq!(number(eeprom), chip.eeprom.into(), "{row}");
        let count = [Fuse::Low, Fuse::High, Fuse::Extended].into_iter().filter(|fuse| chip.has(*fuse)).count();
        assert_eq!((number(fuses), number(locks)), (count as i64, chip.has(Fuse::Lock).into()), "{row}");
    }
    assert_eq!(rows.next(), None);
}

#[test]
fn a_chip_is_held_with_a_clock_that_it_can_follow() {
    let golden = open("apps/avr");
    for (case, words) in cases(&golden, "enter") {
        let mut pretend = Pretend::new(chip(words[1]));
        (pretend.clock, pretend.nearly) = (words[2].parse().unwrap(), words[3].parse().unwrap());
        let end = run!(pretend, Enter::new());
        assert_eq!(end.map(|entered| entered.signature), (case.get("end") == "1").then_some(pretend.chip.signature));
        let mut ours = outline(pretend.told.iter().map(String::as_str));
        if end.is_none() {
            // It lets go of the pins while RESET is still low.
            assert_eq!(ours.remove(ours.len() - 2), "reset high");
        }
        assert_eq!(ours, outline(case.all("step")), "{}", case.name());
        if words[2] == words[3] && words[2] == "1000000" {
            assert_eq!(pretend.told, case.all("step").collect::<Vec<_>>());
        }
    }
}

#[test]
fn a_chip_says_what_it_is() {
    let golden = open("apps/avr");
    for (case, words) in cases(&golden, "detect") {
        let Some(chip) = CHIPS.iter().find(|chip| chip.name == words[1]) else {
            // The ATtiny10 has another way to be programmed.
            assert_eq!((case.get("found"), find(Signature([0x1E, 0x90, 0x03])).count()), ("0 No detect 0", 0));
            continue;
        };
        let mut pretend = Pretend::new(chip);
        pretend.fuses.copy_from_slice(&unhex(words[2]));
        let Entered { signature, clock } = run!(pretend, Enter::new()).unwrap();
        assert_eq!(clock, 1_000_000);
        let first = find(signature).next().unwrap();
        assert_eq!(case.get("found"), format!("1 {} {}", first.name, first.flash));
        assert!(find(signature).any(|other| other == chip));
        assert_eq!(run!(pretend, ReadFuses::new(first)), Ok(fuses_of(chip, words[2])));
        leave(&mut pretend);
        assert_eq!(outline(pretend.told.iter().map(String::as_str)), outline(case.all("step")));
    }
}

#[test]
fn a_chip_is_saved_as_momentum_saves_it() {
    let golden = open("apps/avr");
    for (case, words) in cases(&golden, "read") {
        let mut pretend = Pretend::new(chip(words[1]));
        let chip = find(pretend.chip.signature).next().unwrap();
        pretend.fuses.copy_from_slice(&unhex(words[2]));

        let fuses = run!(pretend, ReadFuses::new(chip)).unwrap();
        let dump = Dump::new(chip, fuses, "gate").unwrap();
        let mut text = [0; 1024];
        let length = Writer::new(dump.lines()).fill(&mut text);
        let about: String = case.all("about").map(|line| format!("{line}\n")).collect();
        assert_eq!(str::from_utf8(&text[..length]), Ok(about.as_str()));

        let mut reader = DumpReader::new();
        parts(about.as_bytes(), |part| reader.read(&part)).unwrap();
        assert_eq!(reader.finish(), Ok(dump));

        for (key, memory) in [("flash", Memory::Flash), ("eeprom", Memory::Eeprom)] {
            let mut writer = hex::Writer::new(0);
            let mut lines = Vec::new();
            let read = Read::new(chip, memory, 0..chip.size(memory));
            let end = run!(pretend, read, |_, bytes: &[u8]| {
                // Its lines end with a page.
                let page = if memory == Memory::Flash { chip.page.unwrap().min(32) } else { 32 };
                for mut piece in bytes.chunks(page.into()) {
                    lines.extend(core::iter::from_fn(|| writer.next(&mut piece)).map(|line| line.to_vec()));
                }
            });
            assert_eq!(end, Ok(()));
            lines.push(hex::END.to_vec());
            let expected: Vec<_> = case.all(key).map(|line| format!("{line}\r\n").into_bytes()).collect();
            assert_eq!(lines, expected, "{} {key}", case.name());
        }
    }
}

#[test]
fn a_large_flash_is_read_segment_by_segment() {
    let golden = open("apps/avr");
    let (case, words) = cases(&golden, "segments").next().unwrap();
    let mut pretend = Pretend::new(chip(words[1]));
    let mut next = 0;
    let end = run!(pretend, Read::new(pretend.chip, Memory::Flash, 0..u32::MAX), |at, bytes: &[u8]| {
        assert_eq!(at, next);
        assert!(bytes.iter().zip(at..).all(|(byte, at)| *byte == content(at)));
        next += bytes.len() as u32;
    });
    assert_eq!((end, next), (Ok(()), 1 << 18));
    let told = &pretend.told;
    let ours = (0..told.len()).filter(|at| told[*at].starts_with("4D") || (*at > 0 && told[at - 1].starts_with("4D")));
    assert_eq!(ours.map(|at| told[at].as_str()).collect::<Vec<_>>(), case.all("step").collect::<Vec<_>>());
}

/// Every record of a file.
fn records(text: &str) -> Vec<(u32, Vec<u8>)> {
    let mut text = text.as_bytes();
    let mut reader = hex::Reader::new();
    let mut records = Vec::new();
    while let Some(record) = reader.next(&mut text) {
        let record = record.unwrap();
        records.push((record.at, record.bytes.to_vec()));
    }
    assert_eq!(reader.finish(), Ok(()));
    records
}

fn write_flash(pretend: &mut Pretend, records: &[(u32, Vec<u8>)]) {
    let mut blocks = hex::Blocks::new();
    let mut write = |block: hex::Block| {
        let write = Write::new(pretend.chip, Memory::Flash, block.at(), block.bytes()).unwrap();
        assert_eq!(run!(pretend, write), Ok(()));
    };
    for (at, bytes) in records {
        let mut record = hex::Record { at: *at, bytes };
        while let Some(block) = blocks.next(&mut record) {
            write(block);
        }
    }
    blocks.finish().into_iter().for_each(&mut write);
    for (at, bytes) in records {
        assert_eq!(run!(pretend, Verify::new(pretend.chip, Memory::Flash, *at, bytes).unwrap()), Ok(()));
    }
}

#[test]
fn a_file_ends_up_in_the_chip_as_with_momentum() {
    let golden = open("apps/avr");
    for (case, words) in cases(&golden, "write") {
        let mut pretend = Pretend::new(chip(words[1]));
        let text = |key| case.all(key).map(|line| format!("{line}\r\n")).collect::<String>();
        run!(pretend, Erase::new());
        run!(pretend, Enter::new()).unwrap();
        write_flash(&mut pretend, &records(&text("file")));
        for (at, bytes) in records(&text("eeprom_file")) {
            assert_eq!(run!(pretend, Write::new(pretend.chip, Memory::Eeprom, at, &bytes).unwrap()), Ok(()));
        }
        for (key, memory) in [("flash", &pretend.flash), ("eeprom", &pretend.eeprom)] {
            assert_eq!(case.all(key).flat_map(unhex).collect::<Vec<_>>(), *memory, "{} {key}", case.name());
        }
    }
}

#[test]
fn only_the_fuses_that_change_are_written() {
    let golden = open("apps/avr");
    for (case, words) in cases(&golden, "fuses") {
        let mut pretend = Pretend::new(chip(words[1]));
        pretend.fuses.copy_from_slice(&unhex(words[2]));
        let now = run!(pretend, ReadFuses::new(pretend.chip)).unwrap();
        assert_eq!(run!(pretend, WriteFuses::new(pretend.chip, &now, &fuses_of(pretend.chip, words[3]))), Ok(()));
        let told: Vec<&str> = pretend.told.iter().map(String::as_str).filter(|step| step.starts_with("AC")).collect();
        assert_eq!(told, case.all("step").collect::<Vec<_>>());
        assert_eq!(hex_of(&pretend.fuses), case.get("fuses"));
    }
}

#[test]
fn a_text_is_good_or_not_as_with_momentum() {
    let golden = open("apps/avr");
    for (case, _) in cases(&golden, "hex") {
        let text = case.quoted("text");
        let mut reader = hex::Reader::new();
        let (mut ours, mut is_good) = (Vec::new(), true);
        for mut piece in text.chunks(7) {
            while let Some(record) = reader.next(&mut piece) {
                match record {
                    Ok(record) => ours.push(record.bytes.to_vec()),
                    Err(_) => is_good = false,
                }
            }
        }
        assert_eq!(is_good, case.get("good") == "1", "{}", case.name());
        let theirs: Vec<_> = case.all("line").filter_map(|line| line.strip_prefix("2 ")).map(unhex).collect();
        assert_eq!(ours, theirs, "{}", case.name());
    }
}

/// What the programmer replies to this.
fn converse(programmer: &mut Programmer, pretend: &mut Pretend, mut said: &[u8]) -> Vec<u8> {
    let (mut replies, mut heard) = (Vec::new(), Vec::new());
    loop {
        programmer.listen(&mut said);
        heard = match programmer.turn(&heard) {
            Turn::Do(step) => pretend.obey(step),
            Turn::Reply(reply) => {
                replies.extend_from_slice(reply);
                Vec::new()
            }
            Turn::Listen if said.is_empty() => return replies,
            Turn::Listen => Vec::new(),
        };
    }
}

#[test]
fn a_computer_hears_what_momentum_tells_it() {
    let golden = open("apps/avr");
    let (case, words) = cases(&golden, "serial").next().unwrap();
    let mut pretend = Pretend::new(chip(words[1]));
    let mut programmer = Programmer::new();
    for (said, theirs) in case.all("say").zip(case.all("hear")) {
        assert_eq!(hex_of(&converse(&mut programmer, &mut pretend, &unhex(said))), theirs, "{said}");
    }
    assert!(!programmer.is_holding() && !pretend.is_held);
    assert_eq!(case.all("flash").flat_map(unhex).collect::<Vec<_>>(), pretend.flash[..1024]);
    assert_eq!(case.all("eeprom").flat_map(unhex).collect::<Vec<_>>(), pretend.eeprom[..64]);
}

#[test]
fn a_computer_hears_what_went_wrong() {
    let mut pretend = Pretend::new(chip("ATmega328P"));
    let mut programmer = Programmer::new();
    let say = |programmer: &mut Programmer, pretend: &mut Pretend, said: &str| {
        hex_of(&converse(programmer, pretend, &unhex(said)))
    };
    // Nobody holds the chip yet.
    assert_eq!(say(&mut programmer, &mut pretend, "7520"), "1411");
    pretend.clock = 0;
    pretend.nearly = 0;
    assert_eq!(say(&mut programmer, &mut pretend, "5020"), "1413");
    assert!(!pretend.is_held);
    pretend.nearly = 1_000_000;
    pretend.clock = 1_000_000;
    // More than a page has, and then the next command.
    assert_eq!(say(&mut programmer, &mut pretend, "5020"), "1410");
    let long = format!("64012C46{}20", "20".repeat(300));
    assert_eq!(say(&mut programmer, &mut pretend, &(long + "3020")), "14111410");
    // The person takes the pins back.
    programmer.stop();
    assert_eq!(say(&mut programmer, &mut pretend, ""), "");
    assert!(!pretend.is_held);
}

#[test]
fn a_program_with_a_gap_stays_where_it_belongs() {
    // A bootloader at the end of an ATmega2560, once with each kind of address.
    let chip = chip("ATmega2560");
    for text in [
        ":020000000102FB\n:020000040003F7\n:03E0010003040510\n:00000001FF\n",
        ":020000000102FB\r\n\r\n:020000023000CC\r\n:03E0010003040510\r\n:0400000300003000C9\r\n:00000001FF",
    ] {
        let mut pretend = Pretend::new(chip);
        run!(pretend, Erase::new());
        run!(pretend, Enter::new()).unwrap();
        write_flash(&mut pretend, &records(text));
        let written = pretend.flash.iter().enumerate().filter(|(_, byte)| **byte != 0xFF);
        let written: Vec<_> = written.map(|(at, byte)| (at, *byte)).collect();
        assert_eq!(written, [(0, 1), (1, 2), (0x3_E001, 3), (0x3_E002, 4), (0x3_E003, 5)]);
    }
}

#[test]
fn an_old_chip_takes_byte_after_byte() {
    let mut pretend = Pretend::new(chip("AT90S1200"));
    pretend.flash.fill(0xFF);
    let bytes = [0x00, 0xFF, 0x7F, 0x12];
    assert_eq!(run!(pretend, Write::new(pretend.chip, Memory::Flash, 511, &bytes).unwrap()), Ok(()));
    assert_eq!(pretend.flash[510..516], [0xFF, 0x00, 0xFF, 0x7F, 0x12, 0xFF]);
}

#[test]
fn what_the_chip_does_not_keep_is_noticed() {
    let mut pretend = Pretend::new(chip("ATmega328P"));
    // It was not erased.
    let write = Write::new(pretend.chip, Memory::Flash, 256, &[0xFF, 0xFE]).unwrap();
    assert_eq!(run!(pretend, write), Err(Fault::Unwritten(257)));
    let verify = |at, bytes: &[u8]| Verify::new(pretend.chip, Memory::Flash, at, bytes);
    let found: Vec<u8> = (1000..1128).map(content).collect();
    let mut wrong = found.clone();
    wrong[101] ^= 1;
    let (right, wrong) = (verify(1000, &found).unwrap(), verify(1000, &wrong).unwrap());
    assert!(verify(0x7FFF, &[1, 2]).is_none() && verify(0, &[0; 257]).is_none());
    assert_eq!(run!(pretend, right), Ok(()));
    assert_eq!(run!(pretend, wrong), Err(Fault::Unwritten(1101)));
    let past = Write::new(pretend.chip, Memory::Eeprom, 1023, &[1, 2]);
    assert!(past.is_none());

    let mut wanted = Fuses::default();
    wanted.set(Fuse::Extended, 0x05);
    pretend.missing_fuse_bits = 0xF8;
    let end = run!(pretend, WriteFuses::new(pretend.chip, &Fuses::default(), &wanted));
    assert_eq!(end, Err(Fault::Unset { fuse: Fuse::Extended, found: 0xFD }));

    let read = Read::new(chip("ATmega168"), Memory::Eeprom, 0..1);
    assert_eq!(run!(pretend, read), Err(Fault::OtherChip(pretend.chip.signature)));
}
