// SPDX-License-Identifier: GPL-3.0-only

//! The report of a crash, as a file that the area of home shows and a person can send to somebody.

use core::fmt;

use oxiflipper_ports::{Files, Folder, Saving};
use oxiflipper_services::{
    Text,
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
    let name =
        Text::<32>::from_format(format_args!("{year:04}-{month:02}-{day:02} {hour:02}-{minute:02}-{second:02}.txt"));
    let mut file = files.save(FOLDER.path(name.as_str())?).await?;
    write(&mut file, record).await?;
    file.finish().await
}

async fn write(file: &mut Saving<'_>, record: &Record) -> Result<(), Error> {
    let registers = &record.registers;
    let is_panic = record.cause == Cause::Panic;
    line(file, "Doing", format_args!("{}", record.doing)).await?;
    match record.message.as_str() {
        "" => line(file, "Reason", format_args!("{}", record.cause)).await?,
        // It says more than that it was a panic.
        message => line(file, "Reason", format_args!("{message}")).await?,
    }
    match record.place.as_str() {
        "" if registers.at == 0 => {}
        "" => line(file, "Where", format_args!("{:08x}", registers.at)).await?,
        place => line(file, "Where", format_args!("{place}")).await?,
    }
    line(file, "Version of the firmware", format_args!("{}", record.firmware())).await?;
    if record.is_silent() {
        return Ok(());
    }
    line(file, "On for", format_args!("{}", OnFor(record.uptime))).await?;
    line(file, "Stack left", format_args!("{}", Grouped(record.stack_left))).await?;
    if let Some(left) = record.memory_left {
        line(file, "Memory free", format_args!("{}", Grouped(left))).await?;
    }
    line(file, "Bluetooth core", format_args!("{}", record.radio_core)).await?;
    // A panic is an ordinary call, so its registers say nothing.
    if !is_panic {
        let [first @ .., last] = &registers.general;
        line(file, "Registers", format_args!("{}", Words(first))).await?;
        let others = [*last, registers.stack, registers.caller, registers.at, registers.status];
        line(file, "R12, stack, caller, place, status", format_args!("{}", Words(&others))).await?;
    }
    // Each takes nine letters, so they go on two lines.
    let known = record.trail.iter().position(|caller| *caller == 0).unwrap_or(record.trail.len());
    for callers in record.trail[..known].chunks(8) {
        line(file, "Callers", format_args!("{}", Words(callers))).await?;
    }
    Ok(())
}

async fn line(file: &mut Saving<'_>, key: &str, value: fmt::Arguments<'_>) -> Result<(), Error> {
    let value = Text::<LONGEST>::from_format(value);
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

struct OnFor(u32);

impl fmt::Display for OnFor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            seconds @ ..60 => write!(f, "{seconds} s"),
            seconds @ ..3600 => write!(f, "{} min", seconds / 60),
            seconds => write!(f, "{} h {} min", seconds / 3600, seconds / 60 % 60),
        }
    }
}

/// With a comma between the thousands.
struct Grouped(u32);

impl fmt::Display for Grouped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            number @ ..1000 => write!(f, "{number}"),
            number => write!(f, "{},{:03}", Grouped(number / 1000), number % 1000),
        }
    }
}

struct Words<'w>(&'w [u32]);

impl fmt::Display for Words<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().enumerate().try_for_each(|(at, word)| {
            let space = if at == 0 { "" } else { " " };
            write!(f, "{space}{word:08X}")
        })
    }
}
