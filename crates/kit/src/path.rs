// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::Write as _;

use oxiflipper_design::Line;

use crate::Trouble;

/// The file with this name and this ending, as [`Files`](crate::Files) takes it: in the folder of `beside`, which is
/// another file of the app, or else in the folder of the app itself. One that is too long is refused, because cut short
/// it would be another file.
pub fn file_named(name: &str, ends: &str, beside: Option<&Line>) -> Result<Line, Trouble> {
    let folder = beside.map_or("", |file| file.as_str().trim_end_matches(|letter| letter != '/'));
    let mut file = Line::default();
    match write!(file, "{folder}{name}{ends}") {
        Ok(()) => Ok(file),
        Err(_) => Err(Trouble::BadName),
    }
}

/// What a person calls this file: no folder, and no ending. `Gate.SUB` ends with ".sub" too, as in Momentum.
pub fn name_of<'a>(file: &'a str, ends: &str) -> &'a str {
    let name = file.rsplit('/').next().unwrap_or(file);
    let parts = name.len().checked_sub(ends.len()).and_then(|at| name.split_at_checked(at));
    parts.filter(|(_, end)| end.eq_ignore_ascii_case(ends)).map_or(name, |(start, _)| start)
}
