// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_console::{Arguments, Around, Command, Commands, Effect, Hears, List, Next, Wrong, Row, commands};

use crate::kept::Name;

/// How often it looks for news that nobody can wake it for.
const LOOK_EVERY: u64 = 20;

/// What runs the scripts of a person.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Scripts {
    /// Starts one, and says false when there is no such file.
    async fn run(&mut self, path: &str) -> bool;
    /// What it said since the last time, with its text in `into`.
    fn said(&mut self, into: &mut [u8]) -> Option<Said>;
    /// Stops it, wherever it is.
    fn stop(&mut self);
}

/// The numbers say how much of the room has something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said {
    /// A part of a line that it prints.
    Text(usize),
    LineEnd,
    /// Why it ended before its time, and after that where.
    Error(usize),
    Trace(usize),
    Done,
}

const LIST: List = commands![Row::new("js", "<path>", "Runs a script").alone()];

/// `js`.
pub struct ScriptCommands<S> {
    scripts: S,
}

pub struct Run {
    path: Name,
    is_on: bool,
}

impl<S: Scripts> ScriptCommands<S> {
    pub const fn new(scripts: S) -> Self {
        Self { scripts }
    }
}

impl<S: Scripts> Commands for ScriptCommands<S> {
    type Run = Run;

    const LIST: &'static List = &LIST;

    async fn start(&mut self, _: Command, arguments: &mut Arguments<'_>) -> Result<Run, Wrong> {
        if arguments.is_empty() {
            return Err(Wrong::Say("Usage:\r\njs <path>\r\n"));
        }
        Ok(Run { path: Name::of(arguments.rest())?, is_on: false })
    }

    /// It is the strongest that a script can do.
    fn effect(_: &Run) -> Effect {
        Effect::WritesTag
    }

    fn hears(_: &Run) -> Hears {
        Hears::OnlyStop
    }

    async fn next(&mut self, run: &mut Run, around: Around<'_, '_>) -> Next {
        const ERROR: &str = "---- ERROR ----\r\n";
        const TRACE: &str = "Trace:\r\n";
        let page = around.page;
        if !run.is_on {
            run.is_on = true;
            if !self.scripts.run(run.path.text()).await {
                run.is_on = false;
                page.text("Can not open file ").text(run.path.text()).text("\r\n");
                return Next::Done;
            }
            page.text("Running script ").text(run.path.text()).text(", press CTRL+C to stop\r\n");
            return Next::More;
        }
        // With room for the words around it.
        let room = page.room() - ERROR.len() - "\r\n".len();
        let Some(said) = self.scripts.said(&mut page.spare()[ERROR.len()..][..room]) else {
            return Next::At(around.now + LOOK_EVERY);
        };
        let (title, count) = match said {
            Said::Text(count) => ("", count),
            Said::LineEnd => ("", 0),
            Said::Error(count) => (ERROR, count),
            Said::Trace(count) => (TRACE, count),
            Said::Done => ("Script done!", 0),
        };
        let count = count.min(room);
        page.spare().copy_within(ERROR.len()..ERROR.len() + count, title.len());
        page.text(title).keep(count);
        if !matches!(said, Said::Text(_)) {
            page.text("\r\n");
        }
        if let Said::Trace(_) | Said::Done = said {
            self.scripts.stop();
            return Next::Done;
        }
        Next::More
    }

    async fn stop(&mut self, run: &mut Run) {
        if run.is_on {
            self.scripts.stop();
        }
    }
}
