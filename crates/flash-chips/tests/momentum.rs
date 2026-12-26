// SPDX-License-Identifier: GPL-3.0-only

//! Against SPI Mem Manager of Momentum. `tools/codes/memories/flash.c` says what is in the lines.

use oxiflipper_flash_chips::{CHIPS, Chip, Detect, Fault, Job, Step, Then, Vendor, Writes, difference, find};
use oxiflipper_golden::{Case, open};

fn chip(name: &str) -> &'static Chip {
    CHIPS.iter().find(|chip| chip.name == name).expect("it is in the table")
}

/// As the C fills its chip and its file.
fn content(at: u32) -> u8 {
    (at * 31 + (at >> 8) * 7 + 5) as u8
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("it is hex")).collect()
}

/// What went over the wire there, and what came back.
struct Wire<'a> {
    steps: Vec<(&'a str, &'a str)>,
    at: usize,
}

impl<'a> Wire<'a> {
    fn new(case: &'a Case) -> Self {
        let mut steps: Vec<_> = case.all("step").map(|step| step.split_once(" > ").unwrap_or((step, ""))).collect();
        // Before it writes it asks twice whether the chip has time.
        steps.dedup_by(|step, before| step == before && *step == ("05", "00"));
        Self { steps, at: 0 }
    }

    /// The answer, when this is what comes next there.
    fn take(&mut self, sent: &str) -> Option<&'a str> {
        let (expected, answer) = self.steps.get(self.at)?;
        (sent == *expected).then(|| {
            self.at += 1;
            *answer
        })
    }

    fn end(&self) {
        assert_eq!(self.steps.get(self.at), None);
    }
}

#[test]
fn every_chip_is_the_one_of_momentum() {
    let golden = open("apps/flash");
    let table = golden.cases().iter().find(|case| case.name() == "table").expect("it is recorded");
    let rows: Vec<&str> = table.all("chip").collect();
    assert_eq!(rows.len(), CHIPS.len());
    for (row, chip) in rows.iter().zip(CHIPS) {
        let (writes, page) = match chip.writes {
            // It has these as chips with pages.
            Writes::Bytes | Writes::Words if chip.vendor == Vendor::Pct => ("pages", 256),
            Writes::DataFlash(page) | Writes::Pages(page) => ("pages", page),
            Writes::Bytes => ("bytes", 1),
            Writes::Words => ("words", 1),
        };
        let ours = format!("{} {writes} {} {page} {}, {}", hex(&chip.id.0), chip.size, chip.name, chip.vendor.name());
        assert_eq!(*row, ours);
    }
}

#[test]
fn a_chip_is_found_as_soon_as_it_is_there() {
    let golden = open("apps/flash");
    let case = golden.cases().iter().find(|case| case.name().starts_with("detect")).expect("it is recorded");
    let mut wire = Wire::new(case);
    let mut detect = Detect::new();
    let mut heard = Vec::new();
    let id = loop {
        match detect.step(&heard) {
            Step::Exchange { send, then: Then::Answer(_) } => {
                heard = unhex(wire.take(&hex(&send)).expect("it asks the same"))
            }
            // It does not wake a chip up.
            Step::Exchange { .. } | Step::Wait(_) => heard.clear(),
            Step::Done(id) => break id,
        }
    };
    wire.end();
    let found: Vec<&str> = case.all("found").map(|row| row.split([' ', ',']).nth(4).expect("it has a name")).collect();
    assert_eq!(find(id).map(|chip| chip.name).collect::<Vec<_>>(), found);
}

#[test]
fn a_chip_is_read_erased_and_written_with_the_steps_of_momentum() {
    let golden = open("apps/flash");
    let mut done = 0;
    for case in golden.cases() {
        let words: Vec<&str> = case.name().split(' ').collect();
        let [act @ ("read" | "verify" | "erase" | "write"), name, count, ..] = words[..] else { continue };
        let chip = chip(name);
        let count: u32 = count.parse().expect("it is a number");
        let mut job = match act {
            "read" => Job::read(chip, u32::MAX, 256),
            // It reads a whole number of these.
            "verify" => Job::read(chip, count.next_multiple_of(256), 256),
            "erase" => Job::erase(chip),
            _ => Job::write(chip, count),
        };
        let mut wire = Wire::new(case);
        let mut heard = Vec::new();
        let mut differs = None;
        let mut next = 0;
        let end = loop {
            let (send, then) = match job.step(&heard) {
                Step::Exchange { send, then } => (send, then),
                Step::Wait(_) => {
                    heard.clear();
                    continue;
                }
                Step::Done(end) => break end,
            };
            let mut sent = hex(&send);
            if let Then::File(span) = then {
                assert_eq!(span.at, next);
                next += span.count as u32;
                sent += &format!(" file {}", span.count);
            }
            heard = match (wire.take(&sent), then) {
                (Some(_), Then::Content(span)) => {
                    let mut content: Vec<u8> = (0..span.count as u32).map(|at| content(span.at + at)).collect();
                    let file = content.clone();
                    let changed = count.wrapping_sub(10).wrapping_sub(span.at) as usize;
                    if words.last() == Some(&"other") && changed < span.count {
                        content[changed] ^= 1;
                    }
                    let left = count.saturating_sub(span.at) as usize;
                    differs = differs.or(difference(span.at, &content, &file[..left.min(span.count)]));
                    content
                }
                (Some(answer), _) => unhex(answer),
                // We also ask at the end, and before a chip is erased.
                (None, Then::Answer(3)) => chip.id.0.to_vec(),
                (None, _) => panic!("{}: {sent} is not step {}, {:?}", case.name(), wire.at, wire.steps.get(wire.at)),
            };
            if differs.is_some() {
                job.stop();
            }
        };
        wire.end();
        match case.get("end") {
            "chip" => assert!(matches!(end, Err(Fault::OtherChip(id)) if id.is_nobody()), "{end:?}"),
            "other" => assert_eq!((end, differs), (Err(Fault::Stopped), Some(count - 10))),
            _ => assert_eq!((end, differs), (Ok(()), None), "{}", case.name()),
        }
        done += 1;
    }
    assert_eq!(done, 8);
}

/// A chip that is not as those of Momentum's app, and what it hears. The answers are for the questions in their order.
#[track_caller]
fn hears(mut job: Job, answers: &[&[u8]], expected: &str) -> Result<(), Fault> {
    let mut answers = answers.iter();
    let mut heard: &[u8] = &[];
    let mut told = Vec::new();
    let end = loop {
        match job.step(heard) {
            Step::Exchange { send, then } => {
                told.push(match then {
                    Then::File(span) => format!("{} +{}", hex(&send), span.count),
                    _ => hex(&send),
                });
                heard = if then.reads() > 0 { answers.next().expect("there is an answer") } else { &[] };
            }
            Step::Wait(_) => heard = &[],
            Step::Done(end) => break end,
        }
    };
    assert_eq!(told.join(", "), expected);
    assert!(answers.next().is_none());
    end
}

const READY: &[u8] = &[0];
const ALLOWED: &[u8] = &[2];

#[test]
fn a_chip_of_sst_takes_words() {
    // SST25VF016B, DS20005044C, figures 7 and 8.
    let chip = chip("SST25VF016B");
    let id: &[u8] = &chip.id.0;
    let end = hears(
        Job::write(chip, 5),
        &[READY, id, ALLOWED, &[0x43], &[0x42], &[0x42], ALLOWED, READY, id],
        "05, 9F, 06, 05, AD000000 +2, 05, 05, AD +2, 05, 04, 06, 05, 02000004 +1, 05, 9F",
    );
    assert_eq!(end, Ok(()));
}

#[test]
fn a_protected_chip_says_so_and_can_be_opened() {
    let chip = chip("SST25VF016B");
    assert_eq!(hears(Job::erase(chip), &[&[0x1C]], "05"), Err(Fault::Protected));
    assert_eq!(hears(Job::unprotect(chip), &[&[0x1C], READY], "05, 50, 0100, 05"), Ok(()));
    assert_eq!(
        hears(
            Job::unprotect(chip),
            &[&[0x5C], &[0x5C], &[0x5C], &[0x5C]],
            "05, 50, 0140, 05, 06, 0140, 05, 06, 0140, 05"
        ),
        Err(Fault::Protected),
    );
}

#[test]
fn a_chip_that_ignores_an_order_is_noticed() {
    let chip = chip("W25Q80BV");
    let id: &[u8] = &chip.id.0;
    assert_eq!(hears(Job::erase(chip), &[READY, id, READY], "05, 9F, 06, 05"), Err(Fault::Refused));
    assert_eq!(hears(Job::erase(chip), &[READY, id, ALLOWED, ALLOWED], "05, 9F, 06, 05, C7, 05"), Err(Fault::Refused));
}

#[test]
fn more_than_16_mib_takes_long_addresses_and_leaves_them() {
    for (name, long, short) in
        [("W25Q256FV", "B7", "E9"), ("N25Q256A", "06, B7", "06, E9"), ("S25FL256S", "1780", "1700")]
    {
        let chip = CHIPS.iter().find(|chip| chip.name.starts_with(name)).expect("it is in the table");
        let id: &[u8] = &chip.id.0;
        let end = hears(
            Job::read(chip, 256, 256),
            &[READY, id, &[0; 256], id],
            &format!("05, {long}, 9F, 0300000000, 9F, {short}"),
        );
        assert_eq!(end, Ok(()), "{name}");
    }
}

#[test]
fn a_data_flash_counts_pages() {
    // AT45DB161D, document 3500: a page of 528 bytes, and ten bits to count them.
    let chip = chip("AT45DB161D");
    let id: &[u8] = &chip.id.0;
    let ready: &[u8] = &[0xAC];
    assert_eq!(
        hears(
            Job::write(chip, 528 + 100),
            &[ready, id, &[0x2C], ready, id, ready, ready, id],
            "D7, 9F, 82000000 +528, D7, D7, 9F, 53000400, D7, 82000400 +100, D7, 9F",
        ),
        Ok(()),
    );
    // One that was set to pages of 512.
    assert_eq!(
        hears(
            Job::write(chip, 513),
            &[&[0xAD], id, &[0xAD], id, &[0xAD], &[0xAD], id],
            "D7, 9F, 82000000 +512, D7, 9F, 53000200, D7, 82000200 +1, D7, 9F"
        ),
        Ok(()),
    );
    assert_eq!(hears(Job::write(chip, 1), &[&[0xAE]], "D7"), Err(Fault::Protected));
    assert_eq!(hears(Job::unprotect(chip), &[&[0xAE], ready], "D7, 3D2A7F9A, D7"), Ok(()));
}

#[test]
fn a_stopped_job_leaves_the_chip_in_order() {
    let chip = chip("SST25VF016B");
    let mut job = Job::write(chip, 100);
    let mut heard: Vec<u8> = Vec::new();
    let mut told = Vec::new();
    let end = loop {
        match job.step(&heard) {
            Step::Exchange { send, then } => {
                told.push(hex(&send));
                heard = match then {
                    Then::Answer(3) => chip.id.0.to_vec(),
                    Then::Answer(_) => ALLOWED.to_vec(),
                    _ => Vec::new(),
                };
                if let Then::File(_) = then {
                    job.stop();
                }
            }
            Step::Wait(_) => heard.clear(),
            Step::Done(end) => break end,
        }
    };
    assert_eq!(told.join(", "), "05, 9F, 06, 05, AD000000, 05, 04");
    assert_eq!(end, Err(Fault::Stopped));
}

#[test]
fn a_chip_that_never_answers_is_given_up() {
    let mut job = Job::read(chip("W25Q80BV"), 1, 256);
    let mut waited = 0;
    let end = loop {
        match job.step(&[0xFF]) {
            Step::Exchange { .. } => {}
            Step::Wait(milliseconds) => waited += u32::from(milliseconds),
            Step::Done(end) => break end,
        }
    };
    assert_eq!(end, Err(Fault::Silent));
    assert!(waited < 11_000);
}
