// SPDX-License-Identifier: GPL-3.0-only

//! What was on the screen as the app closed, so that a Back too many loses nothing. Momentum's calculators keep nothing,
//! so there is no format to follow, and none of them looks at this file.

use oxiflipper_design::{LONGEST, Line};
use oxiflipper_files::{Data, Header, Kind, Line as Written, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};

const FILE: &str = "last.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Calculator Last", versions: 1..=1, kind: () }];

/// A card that has this from the last time, for a [`Scene`](oxiflipper_kit::Scene).
#[macro_export]
macro_rules! last_card {
    ($last:literal) => {
        $crate::Card::In(&[(
            "last.txt",
            concat!("Filetype: Oxiflipper Calculator Last\nVersion: 1\nLast: ", $last, "\n"),
        )])
    };
}

#[expect(clippy::large_enum_variant, reason = "there is no heap, and it is gone as soon as it is read")]
enum Found {
    Last(Line),
    Nothing,
    /// Something else has the name, or the card does not say what.
    Other,
}

fn find(files: &mut dyn Files) -> Found {
    let mut start = Header::new(KINDS);
    let mut last = Line::default();
    let result = read_lines::<{ 4 * LONGEST + 16 }>(files, FILE, |part| {
        start.read(&part)?;
        if let Some(field) = part.field.filter(|field| field.key == "Last") {
            last = Line::from_format(format_args!("{}", field.value.text()?.trim()));
        }
        Ok(())
    });
    match result {
        Ok(()) if start.missing().is_none() => Found::Last(last),
        Err(Fault::Card(Trouble::Gone)) => Found::Nothing,
        _ => Found::Other,
    }
}

/// What [`keep`] saved in the folder of this app, or an empty text. Someone may have changed it, so the app reads it as
/// it reads the keys of a person.
pub fn kept(files: &mut dyn Files) -> Line {
    if let Found::Last(last) = find(files) { last } else { Line::default() }
}

/// Keeps this for the next time. The app is closing and has no screen left to say that the card did not take it. Then
/// the next time begins with what the card has, or with nothing.
pub fn keep(files: &mut dyn Files, last: &str) {
    let is_new = match find(files) {
        Found::Last(before) => before.as_str() != last,
        Found::Nothing => !last.is_empty(),
        Found::Other => false,
    };
    if is_new {
        let last = Written::Field("Last", Data::Text(last));
        let _ = save_lines(files, FILE, Over::Itself, header(KINDS[0].name, 1).into_iter().chain([last]));
    }
}
