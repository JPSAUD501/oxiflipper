// SPDX-License-Identifier: GPL-3.0-only

//! The counts, in a file of ours, so that a game goes on after the app was closed. Momentum's app keeps nothing.
//! Each count has three digits: the balls, the strikes and the outs. The last one is there now.

use core::fmt;

use oxiflipper_files::{Data, Header, Items, Kind, Line, header};
use oxiflipper_kit::{Files, Over, Trouble, read_lines, save_lines};

use crate::count::{Count, Counts};

const FILE: &str = "count.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Umpire Count", versions: 1..=1, kind: () }];

/// From zero when there are none, or none that make sense.
pub fn read(files: &mut dyn Files) -> Counts {
    let mut start = Header::new(KINDS);
    let mut counts = None;
    let result = read_lines::<128>(files, FILE, |part| {
        start.read(&part)?;
        if let Some(field) = part.field.filter(|field| field.key == "Counts") {
            // Of two lines for the same, the first one counts.
            let all = field.value.beginning().split_ascii_whitespace().map(count);
            counts.get_or_insert_with(|| Counts::from_all(all));
        }
        Ok(())
    });
    counts.flatten().filter(|_| result.is_ok() && start.missing().is_none()).unwrap_or(Counts::new())
}

pub fn write(files: &mut dyn Files, counts: &Counts) -> Result<(), Trouble> {
    let line = Line::Field("Counts", Data::Items(&All(counts.all())));
    save_lines(files, FILE, Over::Itself, header(KINDS[0].name, 1).into_iter().chain([line]))
}

struct All<'a>(&'a [Count]);

impl Items for All<'_> {
    fn count(&self) -> usize {
        self.0.len()
    }

    fn write(&self, at: usize, out: &mut dyn fmt::Write) -> fmt::Result {
        let Count { balls, strikes, outs } = self.0[at];
        write!(out, "{balls}{strikes}{outs}")
    }
}

fn count(text: &str) -> Option<Count> {
    let &[balls, strikes, outs] = text.as_bytes() else { return None };
    let digit = |letter: u8| letter.is_ascii_digit().then(|| letter - b'0');
    Some(Count { balls: digit(balls)?, strikes: digit(strikes)?, outs: digit(outs)? })
}
