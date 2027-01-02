// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_console::{Arguments, Around, Command, Commands, Effect, List, Next, Row, Wrong, commands};

use crate::kept::Name;

/// How often it looks if the work is done.
const LOOK_EVERY: u64 = 100;

/// Packages of a firmware, and copies of what the person set.
pub trait Updates {
    /// Starts one of these with the file at `path`. It takes a while, and nobody waits for it here.
    fn start(&mut self, work: Work, path: &str);
    /// How it ended. An error is a sentence without its point.
    fn ended(&mut self) -> Option<Result<(), &'static str>>;
    /// It is not wanted any more, and leaves nothing half done.
    fn stop(&mut self);
    /// Starts the device again to install what was checked.
    fn restart(&mut self);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    /// Reads the whole package, and gets ready to install it.
    Check,
    /// Puts all that the person set into an archive.
    Backup,
    /// Takes it out of one.
    Restore,
}

impl Work {
    pub const fn effect(self) -> Effect {
        match self {
            Self::Check => Effect::Critical,
            Self::Backup => Effect::Changes,
            Self::Restore => Effect::Replaces,
        }
    }
}

pub const LIST: List = commands![
    Row::new("update", "<install|backup|restore> <path>", "Installs a firmware, or copies the settings",)
        .words(&["backup", "help", "install", "restore"])
        .alone()
];

const USAGE: Wrong = Wrong::Say(
    "Commands:\r\n\
    \tinstall /ext/path/to/update.fuf - verify & apply update package\r\n\
    \tbackup /ext/path/to/backup.tar - create internal storage backup\r\n\
    \trestore /ext/path/to/backup.tar - restore internal storage backup\r\n",
);

/// `update`.
pub struct UpdateCommands<U> {
    updates: U,
}

pub struct Run {
    work: Work,
    path: Name,
    step: Step,
}

#[derive(Clone, Copy)]
enum Step {
    Begins,
    Works,
    /// The answer has time to leave before the device starts again.
    Restarts(u64),
}

impl<U: Updates> UpdateCommands<U> {
    pub const fn new(updates: U) -> Self {
        Self { updates }
    }
}

impl<U: Updates> Commands for UpdateCommands<U> {
    type Run = Run;

    const LIST: &'static List = &LIST;

    async fn start(&mut self, _: Command, arguments: &mut Arguments<'_>) -> Result<Run, Wrong> {
        let work = arguments.one_of(&[("install", Work::Check), ("backup", Work::Backup), ("restore", Work::Restore)]);
        let work = work.filter(|_| !arguments.is_empty()).ok_or(USAGE)?;
        Ok(Run { work, path: Name::of(arguments.rest())?, step: Step::Begins })
    }

    fn effect(run: &Run) -> Effect {
        run.work.effect()
    }

    async fn next(&mut self, run: &mut Run, around: Around<'_, '_>) -> Next {
        let Around { now, page, .. } = around;
        match run.step {
            Step::Begins => {
                page.text(match run.work {
                    Work::Check => "Verifying update package at '",
                    Work::Backup => "Backup /int to '",
                    Work::Restore => "Restore /int from '",
                });
                page.text(run.path.text()).text("'\r\n");
                run.step = Step::Works;
                self.updates.start(run.work, run.path.text());
                return Next::More;
            }
            Step::Works => match (self.updates.ended(), run.work) {
                (None, _) => return Next::At(now + LOOK_EVERY),
                (Some(Ok(())), Work::Check) => {
                    page.text("OK.\r\nRestarting to apply update. BRB\r\n");
                    run.step = Step::Restarts(now + LOOK_EVERY);
                    return Next::At(now + LOOK_EVERY);
                }
                (Some(Err(reason)), Work::Check) => {
                    page.text("Error: ").text(reason).text(". Stopping update.\r\n");
                }
                (Some(Ok(())), _) => _ = page.text("Result: OK\r\n"),
                (Some(Err(_)), _) => _ = page.text("Result: FAIL\r\n"),
            },
            Step::Restarts(at) if now < at => return Next::At(at),
            Step::Restarts(_) => self.updates.restart(),
        }
        Next::Done
    }

    async fn stop(&mut self, run: &mut Run) {
        if let Step::Works | Step::Restarts(_) = run.step {
            self.updates.stop();
        }
    }
}
