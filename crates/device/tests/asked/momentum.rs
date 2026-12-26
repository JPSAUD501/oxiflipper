// SPDX-License-Identifier: GPL-3.0-only

//! The same words and messages as Momentum's own command line got, and what it answered.

use oxiflipper_client::pb::{CommandStatus, Main, main::Content};
use oxiflipper_golden::{Case, quote, unquote};

use crate::{
    EXFAT, FAT32,
    card::Image,
    commands::Terminal,
    fake::{Fake, Files},
    messages::Desk,
};

/// Where we chose another answer, and why. A program that knows the old one can use ours.
const WE_CHOSE: &[(&str, &str)] = &[
    ("keys that a terminal has and Momentum does not know", "they move, and leave no letters behind"),
    ("several names fit", "they are in order"),
    ("the names are looked at and left", "the same"),
    ("exit", "there is nothing to leave, and there the cable is dead after it"),
    ("a day that is not in the calendar", "the clock is not set to a day that never comes"),
    ("a light that is not there", "it names the whole of what is wrong"),
    ("what only a debug build tracks", "it is not kept for one"),
    ("the pins with a wrong word", "the usage has the name of the command"),
    ("the space", "the numbers are not rounded down to half a megabyte, and the fake card does not say who made it"),
    ("the space of the old internal memory", "there is no hidden folder for it until something is put into it"),
    ("names in other languages", "they come as UTF-8, and in the messages they are not left out"),
    ("a text that is not typed", "Ctrl+C ends it"),
    ("the parts after an error", "one request gets one answer"),
    ("a pin with a wrong mode", "the numbers in what it says are not the other way around"),
    ("a note that is not there", "it names what is wrong, and not what comes after it"),
    ("a test of the radio with a wrong number", "nothing is sent with a number that nobody typed"),
    ("the signals of a remote", "they are in the order of the file"),
    ("a card of another kind after one that is kept", "it starts anew, with no word of a value that is right"),
    ("a password of a wrong size", "it says once what is wrong"),
];

/// The same for one part of one answer: the case, what was sent, what they say there, and what comes here instead.
const SMALL_CHOICES: &[(&str, &str, &str, &str)] = &[
    // Ctrl+C ends it at once, and not after one more line.
    ("the Bluetooth radio", "\x03", "RSSI:  -47.5 dB\r", ""),
    ("the Bluetooth radio", "\x03", "RSSI: -47.5 dB\r", ""),
    ("only a wave", "\x03", "RSSI: -63.5dbm\r", ""),
    // There it waits for one more letter before it goes.
    ("others are in the chat", "\x03", "\r\n", "\r\n\r\nExit chat\r\n\r\n>: "),
    // Two lines are two lines.
    ("all that an Ultralight card says", "mfu info\r", "grantedAccess write", "granted\r\nAccess write"),
];

/// What only the jobs of the areas can answer. `crates/operations` asks them.
const WITH_JOBS: &[&str] = &[
    "a library with a repeat and a signal that is none",
    "words that are longer than a command of infrared",
    "pulses come faster than they are read",
    "a chat where the radio does not start",
    "a file with a modulation of its own is sent",
    "a file that cannot be sent",
    "a recording of a tag that is read too slowly",
    "keys of the other types",
];

fn cases(file: &str) -> Vec<Case> {
    let chosen = |case: &Case| {
        let name = case.name().rsplit(": ").next().unwrap_or_default();
        WE_CHOSE.iter().any(|(chosen, _)| *chosen == name) || WITH_JOBS.contains(&name)
    };
    oxiflipper_golden::open(&format!("console/{file}")).into_cases().into_iter().filter(|case| !chosen(case)).collect()
}

fn files(case: &Case) -> Files {
    Files::new(Image::load(if case.get("card") == "exfat" { EXFAT } else { FAT32 }))
}

#[test]
fn a_terminal_sees_what_it_saw_there() {
    let mut differ = Vec::new();
    for case in ["shell", "device", "areas", "files"].into_iter().flat_map(cases) {
        let device = Fake::default();
        let did = device.did.clone();
        let mut terminal = Terminal::ready(files(&case), device);
        for (sent, said) in case.all("send").zip(case.all("said")) {
            let mut seen = terminal.send(&unquote(sent));
            // A key that starts like a longer one is over when nothing comes after it.
            seen.extend(terminal.wait(1_000));
            let mut there = unquote(said);
            for (_, _, old, new) in
                SMALL_CHOICES.iter().filter(|choice| (choice.0, choice.1.into()) == (case.name(), unquote(sent)))
            {
                there = String::from_utf8(there).expect("text").replace(old, new).into();
            }
            if seen != there {
                differ.push(format!("{}: {sent}\n  there {}\n  here  {}", case.name(), quote(&there), quote(&seen)));
            }
        }
        let there: Vec<_> = case.all("did").collect();
        let mut here = did.take();
        // Only ours asks the device for these. There a command reads them by itself.
        here.retain(|did| !did.starts_with("look") && !did.starts_with("follow"));
        if here != there {
            differ.push(format!("{}\n  there {there:?}\n  here  {here:?}", case.name()));
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

#[test]
fn a_program_gets_what_it_got_there() {
    let mut differ = Vec::new();
    for case in cases("messages") {
        let mut desk = Desk::new(files(&case));
        let id = desk.connect();
        for (sent, said) in case.all("send").zip(case.all("said")) {
            let seen = facts(Desk::read(&desk.answer(id, &hex(sent))));
            let there = facts(Desk::read(&hex(said)));
            if seen != there {
                differ.push(format!("{}: {sent}\n  there {there:?}\n  here  {seen:?}", case.name()));
            }
        }
        let there: Vec<_> = case.all("did").collect();
        let here = desk.device.did.take();
        if here != there {
            differ.push(format!("{}\n  there {there:?}\n  here  {here:?}", case.name()));
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

fn hex(digits: &str) -> Vec<u8> {
    let digit = |at: usize| digits.get(at..at + 2).and_then(|pair| u8::from_str_radix(pair, 16).ok());
    (0..digits.len()).step_by(2).map(|at| digit(at).expect("hex")).collect()
}

/// What a program makes of the answers. It may not count on how many files come in one message, and the link says of
/// itself that it knows our own messages.
fn facts(mains: Vec<Main>) -> Vec<(u32, CommandStatus, Option<Content>)> {
    let mut facts: Vec<(u32, CommandStatus, Option<Content>)> = Vec::new();
    for main in mains {
        match (facts.last_mut(), main.content) {
            (_, Some(Content::SystemDeviceInfoResponse(fact))) if fact.key == "oxiflipper_protocol" => {}
            (Some((id, _, Some(Content::StorageListResponse(all)))), Some(Content::StorageListResponse(more)))
                if *id == main.command_id =>
            {
                all.file.extend(more.file);
            }
            (_, content) => facts.push((
                main.command_id,
                CommandStatus::try_from(main.command_status).expect("a known one"),
                content,
            )),
        }
    }
    facts
}
