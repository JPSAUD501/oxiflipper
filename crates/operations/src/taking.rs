// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_app::Needs;
use oxiflipper_console::{Arguments, Around, Command, Commands, Effect, Ends, Hears, List, Next, Page, Wrong};
use oxiflipper_protocol::oxi::ProblemCode;

use crate::{Station, station::Refused};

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

/// The commands of an area, each with what it takes: it is asked for before the command begins, and is free again before
/// the next prompt.
pub struct Taking<'s, C> {
    station: &'s Station,
    commands: C,
}

/// A command, and whether it has what it needs.
pub struct Run<R> {
    run: R,
    is_on: bool,
}

impl<'s, C: Takes> Taking<'s, C> {
    pub const fn new(station: &'s Station, commands: C) -> Self {
        Self { station, commands }
    }
}

impl<C: Takes> Commands for Taking<'_, C> {
    type Run = Run<C::Run>;

    const LIST: &'static List = C::LIST;

    fn start(&mut self, command: &Command, arguments: &mut Arguments<'_>) -> Result<Self::Run, Wrong> {
        self.commands.start(command, arguments).map(|run| Run { run, is_on: false })
    }

    fn effect(run: &Self::Run) -> Effect {
        C::effect(&run.run)
    }

    fn hears(run: &Self::Run) -> Hears {
        C::hears(&run.run)
    }

    fn ends(run: &Self::Run) -> Ends {
        C::ends(&run.run)
    }

    async fn next(&mut self, run: &mut Self::Run, around: Around<'_, '_>) -> Next {
        let Around { now, heard, page } = around;
        let needs = C::needs(&run.run);
        if !run.is_on && C::goes_on(&run.run) && self.station.take_kept() {
            run.is_on = true;
        }
        if !run.is_on {
            // The one before may have been dropped where it ended.
            self.station.end().await;
            if let Some(needs) = needs
                && let Err(why) = self.station.begin(C::effect(&run.run), needs).await
            {
                say_refused(why, self.station.holder().as_str(), page);
                return Next::Done;
            }
            run.is_on = true;
        }
        if self.station.is_stopped() {
            // The person pressed Back, and whoever has this command line stops it in a moment.
            return Next::At(now + LOOK_EVERY);
        }
        let next = self.commands.next(&mut run.run, Around { now, heard, page }).await;
        if let Some(code) = self.station.take_failure() {
            self.commands.stop(&mut run.run).await;
            self.station.end().await;
            say_failed(code, page);
            return Next::Done;
        }
        match next {
            Next::Done | Next::Unknown => {
                self.station.end().await;
                run.is_on = false;
                next
            }
            Next::Keeps => {
                self.station.keep();
                run.is_on = false;
                next
            }
            // It waits only for the person, while its job goes on.
            Next::Listen if needs.is_some() => {
                self.station.pass_over();
                Next::At(now + LOOK_EVERY)
            }
            next => next,
        }
    }

    async fn stop(&mut self, run: &mut Self::Run) {
        self.commands.stop(&mut run.run).await;
        self.station.end().await;
    }

    async fn release(&mut self) {
        self.commands.release().await;
        self.station.end().await;
    }

    async fn leave(&mut self) {
        self.commands.leave().await;
    }
}

fn say_refused(why: Refused, holder: &str, page: &mut Page<'_>) {
    match why {
        Refused::ByJob => _ = page.text("The device is busy with ").text(holder).text(". Stop that there first.\r\n"),
        Refused::ByService => {
            _ = page.text("Something that runs beside on the device has it. Turn that off first.\r\n")
        }
        Refused::Unsaved => _ = page.text("The device has a card that is not saved. Save it there first.\r\n"),
        Refused::Now(ProblemCode::Locked) => _ = page.text("The device is locked.\r\n"),
        Refused::Now(_) => _ = page.text("Somebody pressed Back on the device. Ask them before you go on.\r\n"),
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
