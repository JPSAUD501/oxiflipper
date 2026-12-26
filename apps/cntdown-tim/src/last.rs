// SPDX-License-Identifier: GPL-3.0-only

//! The time that was set last, in a file of its own. Momentum's app keeps nothing, so there is no format to follow.

use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Files, Over, Trouble, read_lines, save_lines};

pub const FILE: &str = "last.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Countdown", versions: 1..=1, kind: () }];

/// In seconds. None is that there is none, or none that can be read, and then the first one of all is as good.
pub fn read(files: &mut dyn Files) -> Option<u32> {
    let mut start = Header::new(KINDS);
    let mut seconds = None;
    let result = read_lines::<64>(files, FILE, |part| {
        start.read(&part)?;
        if let Some(field) = part.field.filter(|field| field.key == "Seconds") {
            seconds = field.value.beginning().trim().parse().ok();
        }
        Ok(())
    });
    seconds.filter(|_| result.is_ok() && start.missing().is_none())
}

pub fn save(files: &mut dyn Files, seconds: u32) -> Result<(), Trouble> {
    let seconds = Line::Field("Seconds", Data::Number(seconds));
    save_lines(files, FILE, Over::Itself, header(KINDS[0].name, 1).into_iter().chain([seconds]))
}
