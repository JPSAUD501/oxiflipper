// SPDX-License-Identifier: GPL-3.0-only

//! What a script prints, for whoever started it from a command line. The screens only have the end of it. This has all of
//! it, and a script that prints faster than somebody reads waits.

use core::cell::RefCell;
use core::fmt::Write as _;
use core::iter;

use oxiflipper_design::Text;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_script::Fault;
use oxiflipper_ui::{Ending, Language};

use super::texts::{Long, Printed};
use crate::words::reason;
use crate::work::Wrong;

/// How much waits for the reader.
const ROOM: usize = 256;

/// One script at a time, as the engine.
#[derive(Default)]
pub struct Console(RefCell<Option<State>>);

struct State {
    bytes: [u8; ROOM],
    count: usize,
    /// How much of all that was printed is in there, or was read.
    taken: usize,
    /// What was read last is not a whole line yet.
    is_in_line: bool,
    end: Option<End>,
}

#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the reason in")]
enum End {
    Done,
    Wrong(Wrong),
    /// The reason was read.
    Trace(Wrong),
    /// It did not run, or not to its end.
    Not(&'static str),
}

/// The next of what a script said. The numbers say how much of the room has something.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Say {
    /// A part of a line that it printed.
    Text(usize),
    LineEnd,
    /// Why it ended before its time. The places come next, and are empty when there are none.
    Error(usize),
    Trace(usize),
    Done,
}

impl Console {
    /// From here on it has what the next script prints. Before that script runs.
    pub fn open(&self) {
        let new = State { bytes: [0; ROOM], count: 0, taken: 0, is_in_line: false, end: None };
        self.0.replace(Some(new));
    }

    /// Nobody reads any more, and the script does not wait.
    pub fn close(&self) {
        self.0.replace(None);
    }

    /// What the script said since the last time. After [`Say::Trace`] and [`Say::Done`] it is closed.
    pub fn said(&self, into: &mut [u8]) -> Option<Say> {
        let mut here = self.0.borrow_mut();
        let state = here.as_mut()?;
        if state.count > 0 {
            let line = state.bytes[..state.count].iter().position(|byte| *byte == b'\n');
            let is_line_end = line == Some(0);
            let used = if is_line_end { 1 } else { line.unwrap_or(state.count).min(into.len()) };
            if !is_line_end {
                into[..used].copy_from_slice(&state.bytes[..used]);
            }
            state.bytes.copy_within(used..state.count, 0);
            state.count -= used;
            state.is_in_line = !is_line_end;
            return Some(if is_line_end { Say::LineEnd } else { Say::Text(used) });
        }
        let end = state.end.take()?;
        if core::mem::take(&mut state.is_in_line) {
            state.end = Some(end);
            return Some(Say::LineEnd);
        }
        let mut put = |text: &str| {
            let count = text.floor_char_boundary(into.len());
            into[..count].copy_from_slice(&text.as_bytes()[..count]);
            count
        };
        let say = match end {
            End::Done => Say::Done,
            // The sentences are made for whoever reads them, so a script has nothing to do with them.
            End::Wrong(wrong) => {
                let count = put(reason(wrong.why, wrong.about.as_str(), Language::English).as_str());
                state.end = Some(End::Trace(wrong));
                return Some(Say::Error(count));
            }
            End::Trace(wrong) => Say::Trace(put(trace(&wrong).as_str())),
            End::Not(why) => {
                state.end = Some(End::Trace(Wrong::of(Fault::Busy)));
                return Some(Say::Error(put(why)));
            }
        };
        *here = None;
        Some(say)
    }

    /// Takes what was printed since the last time, and says whether that is all of it.
    pub(super) fn takes(&self, printed: &Printed<'_>) -> bool {
        let mut here = self.0.borrow_mut();
        let Some(State { bytes, count, taken, .. }) = here.as_mut() else { return true };
        let all = printed.range();
        *taken = (*taken).max(all.start);
        for (place, at) in bytes[*count..].iter_mut().zip(*taken..all.end) {
            *place = printed.byte(at);
            (*count, *taken) = (*count + 1, at + 1);
        }
        *taken == all.end
    }

    pub(super) fn is_done(&self) {
        self.ends(|| End::Done);
    }

    pub(super) fn is_wrong(&self, wrong: &Wrong) {
        self.ends(|| End::Wrong(wrong.clone()));
    }

    /// The work is over, and nothing of the above came.
    pub(super) fn is_over(&self, ending: Ending) {
        let why = match ending {
            Ending::Done => "Another script is paused on the device",
            Ending::Stopped => "It is paused on the device",
            Ending::Failed(ProblemCode::NotFound) => "The file is not there",
            Ending::Failed(_) => "It could not be read",
        };
        self.ends(|| End::Not(why));
    }

    fn ends(&self, end: impl FnOnce() -> End) {
        if let Some(state) = self.0.borrow_mut().as_mut().filter(|state| state.end.is_none()) {
            state.end = Some(end());
        }
    }
}

/// The places that were on their way to where it went wrong, one to a line.
fn trace(wrong: &Wrong) -> Text<200> {
    let mut trace = Text::default();
    for spot in iter::once(&wrong.at).chain(&wrong.callers).take_while(|spot| spot.line > 0) {
        let between = if trace.as_str().is_empty() { "" } else { "\r\n" };
        let mut with = trace.clone();
        // What does not fit is only who called.
        if write!(with, "{between}at {}:{}", spot.file.as_str(), spot.line).is_err() {
            break;
        }
        trace = with;
    }
    trace
}
