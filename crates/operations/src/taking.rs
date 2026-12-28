// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_app::Needs;
use oxiflipper_console::{
    Arguments, Around, Command, Commands, Effect, Ends, Hears, List, Next, Operation, Page, Wrong,
};
use oxiflipper_protocol::oxi::ProblemCode;

use crate::station::{Does, Station};

/// How often a command that waits for the person looks whether its job still goes on, in milliseconds.
const LOOK_EVERY: u64 = 50;

/// What the commands of an area take of the device.
pub trait Takes: Commands {
    /// There is nothing to take for what only says something, or reads files.
    fn needs(run: &Self::Run) -> Option<Needs>;

    /// Whether it goes on with what the last one left on, as [`Next::Keeps`] says. Any other command ends that.
    fn goes_on(_: &Self::Run) -> bool {
        false
    }
}

/// The commands of an area, each with its job: it is over before the next prompt, and why it failed is said when the
/// command has no word for that.
pub(crate) struct Taking<'s, 't, W, F, C> {
    station: &'s Station<'t, W, F>,
    commands: C,
}

impl<'s, 't, W, F, C> Taking<'s, 't, W, F, C> {
    pub const fn new(station: &'s Station<'t, W, F>, commands: C) -> Self {
        Self { station, commands }
    }
}

impl<W: Does, F, C: Takes> Takes for Taking<'_, '_, W, F, C> {
    fn needs(run: &C::Run) -> Option<Needs> {
        C::needs(run)
    }

    fn goes_on(run: &C::Run) -> bool {
        C::goes_on(run)
    }
}

impl<W: Does, F, C: Takes> Commands for Taking<'_, '_, W, F, C> {
    type Run = C::Run;

    const LIST: &'static List = C::LIST;

    async fn start(&mut self, command: &Command, arguments: &mut Arguments<'_>) -> Result<C::Run, Wrong> {
        self.commands.start(command, arguments).await
    }

    fn effect(run: &C::Run) -> Effect {
        C::effect(run)
    }

    fn needs_yes(run: &C::Run) -> Option<Operation> {
        C::needs_yes(run)
    }

    fn hears(run: &C::Run) -> Hears {
        C::hears(run)
    }

    fn ends(run: &C::Run) -> Ends {
        C::ends(run)
    }

    async fn next(&mut self, run: &mut C::Run, around: Around<'_, '_>) -> Next {
        let Around { now, heard, page } = around;
        let next = self.commands.next(run, Around { now, heard, page }).await;
        if let Some(code) = self.station.take_failure() {
            self.stop(run).await;
            say_failed(code, page);
            return Next::Done;
        }
        match next {
            Next::Done | Next::Unknown => {
                self.station.finish().await;
                next
            }
            // It waits only for the person, while its job goes on.
            Next::Listen if C::needs(run).is_some() => {
                self.station.pass_over();
                Next::At(now + LOOK_EVERY)
            }
            next => next,
        }
    }

    async fn stop(&mut self, run: &mut C::Run) {
        self.commands.stop(run).await;
        self.station.finish().await;
    }

    async fn release(&mut self) {
        self.commands.release().await;
        self.station.finish().await;
    }
}

fn say_failed(code: ProblemCode, page: &mut Page<'_>) {
    page.text("\r\nIt did not work: ").text(match code {
        ProblemCode::NotFound => "it is not there",
        ProblemCode::NoCard => "there is no SD card",
        ProblemCode::Full => "the card is full",
        ProblemCode::FolderFull => "the folder is full",
        ProblemCode::CardUnreadable => "the card cannot be read",
        ProblemCode::CardLocked | ProblemCode::Protected => "the card takes nothing",
        ProblemCode::Damaged => "the file is damaged",
        ProblemCode::Busy => "something else has what it needs",
        ProblemCode::Region => "nobody may send there where the device is",
        ProblemCode::Unsupported => "the device cannot do that",
        _ => "what goes out came apart, or a part of the device did not answer",
    });
    page.text("\r\n");
}
