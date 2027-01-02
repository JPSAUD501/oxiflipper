// SPDX-License-Identifier: GPL-3.0-only

//! The report of a crash, as a file that the area of home shows and a person can send to somebody.

use oxiflipper_ports::{Files, Folder, Saving};
use oxiflipper_services::{
    Text, Writes,
    calendar::Stamp,
    record::{Cause, Record},
};
use oxiflipper_storage::Error;

const FOLDER: Folder = Folder::new("oxiflipper/crashes");
/// How much of a value the area of home can show.
const LONGEST: usize = 112;

/// Writes it, under the date of the start that told it. The names sort as the dates do. The keys up to "Registers" are
/// those that the area of home knows, and it leaves out the others, which are for a developer.
pub async fn keep_crash(files: &mut Files<'_>, record: &Record, when: Stamp) -> Result<(), Error> {
    let Stamp { year, month, day, hour, minute, second } = when;
    let mut name = Text::<32>::EMPTY;
    let mut to = name.writes();
    let parts = [(month, "-"), (day, "-"), (hour, " "), (minute, "-"), (second, "-")];
    to.digits(year.into(), 10, 4);
    for (number, before) in parts {
        to.text(before).digits(number.into(), 10, 2);
    }
    to.text(".txt");
    let mut file = files.save(FOLDER.path(name.as_str())?).await?;
    for (key, say) in LINES {
        let mut value = Text::EMPTY;
        say(record, &mut value.writes());
        line(&mut file, key, &value).await?;
    }
    file.finish().await
}

/// The keys, and what says the value of each. One without a value is left out.
type Line = (&'static str, fn(&Record, &mut Writes<'_>));

static LINES: [Line; 12] = [
    ("Doing", |record, to| _ = to.text(record.doing())),
    ("Reason", |record, to| match record.message() {
        "" => record.cause().say(to),
        // It says more than that it was a panic.
        message => _ = to.text(message),
    }),
    ("Where", |record, to| match (record.place(), record.at()) {
        ("", 0) => {}
        ("", at) => _ = to.hex(at),
        (place, _) => _ = to.text(place),
    }),
    ("Version of the firmware", Record::say_firmware),
    ("On for", |record, to| {
        if !record.is_silent() {
            on_for(record.uptime(), to)
        }
    }),
    ("Stack left", |record, to| {
        if !record.is_silent() {
            grouped(record.stack_left(), to)
        }
    }),
    ("Memory free", |record, to| {
        if let Some(left) = record.memory_left() {
            grouped(left, to)
        }
    }),
    ("Bluetooth core", |record, to| {
        if !record.is_silent() {
            record.radio_core().say(to)
        }
    }),
    ("Registers", |record, to| registers(record, 0, to)),
    ("R12, stack, caller, place, status", |record, to| registers(record, 12, to)),
    // Each takes nine letters, so they go on two lines.
    ("Callers", |record, to| callers(record, 0, to)),
    ("Callers", |record, to| callers(record, 8, to)),
];

/// From this one on, in groups of twelve. A panic is an ordinary call, so its registers say nothing.
fn registers(record: &Record, from: usize, to: &mut Writes<'_>) {
    if record.cause() != Cause::Panic && !record.is_silent() {
        listed(record.registers().iter().skip(from).take(12), to);
    }
}

/// Eight of those who called, from this one on.
fn callers(record: &Record, from: usize, to: &mut Writes<'_>) {
    let (callers, count) = record.callers();
    listed(callers[..count].iter().skip(from).take(8), to);
}

fn listed<'n>(numbers: impl Iterator<Item = &'n u32>, to: &mut Writes<'_>) {
    for (at, number) in numbers.enumerate() {
        to.text(if at == 0 { "" } else { " " }).hex(*number);
    }
}

fn on_for(seconds: u32, to: &mut Writes<'_>) {
    match seconds {
        ..60 => to.number(seconds).text(" s"),
        60..3600 => to.number(seconds / 60).text(" min"),
        _ => to.number(seconds / 3600).text(" h ").number(seconds / 60 % 60).text(" min"),
    };
}

/// With a comma between the thousands.
fn grouped(number: u32, to: &mut Writes<'_>) {
    if number < 1000 {
        to.number(number);
    } else {
        grouped(number / 1000, to);
        to.text(",").digits(number % 1000, 10, 3);
    }
}

async fn line(file: &mut Saving<'_>, key: &str, value: &Text<LONGEST>) -> Result<(), Error> {
    if value.as_str().is_empty() {
        return Ok(());
    }
    for part in [key, ": "] {
        file.write(part.as_bytes()).await?;
    }
    // What a panic says can have lines of its own, and this is one.
    for part in value.as_str().split_inclusive(['\n', '\r']) {
        let words = part.trim_end_matches(['\n', '\r']);
        file.write(words.as_bytes()).await?;
        if words.len() < part.len() {
            file.write(b" ").await?;
        }
    }
    file.write(b"\n").await
}
