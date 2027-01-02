// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_console::{Arguments, Around, Command, Commands, Effect, List, Next, Page, Row, Wrong, commands};

use crate::kept::Name;

/// What a person can open.
pub trait Apps {
    /// By number, first all the apps and then all the settings.
    fn listed(&self, number: usize) -> Option<(Shelf, &str)>;
    /// The one that has the screen.
    fn running(&self) -> Option<&str>;
    /// By the name that is listed. `arguments` are for the app, and are empty when there are none.
    fn open(&mut self, name: &str, arguments: &str) -> Result<(), NotOpened>;
    /// Asks the app to close, and says if it does.
    fn close(&mut self) -> bool;
    /// Tells the app something that only it knows the meaning of, and says if it did.
    fn signal(&mut self, signal: u32, argument: u32) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shelf {
    App,
    Setting,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotOpened {
    /// Another one is open.
    Busy,
    Unknown,
    Failed,
}

const LIST: List = commands![
    Row::new("loader", "<cmd> <args>", "Opens an app, or closes it")
        .words(&["close", "info", "list", "open", "signal"])
];

const USAGE: Wrong = Wrong::Say(
    "Usage:\r\n\
    loader <cmd> <args>\r\n\
    Cmd list:\r\n\
    \tlist\t - List available applications\r\n\
    \topen <Application Name:string>\t - Open application by name\r\n\
    \tinfo\t - Show loader state\r\n\
    \tclose\t - Close the current application\r\n\
    \tsignal <signal:number> [arg:hex]\t - Send a signal with an optional argument\r\n",
);
/// The most that a line of the list takes.
const LINE: usize = 80;

/// `loader`.
pub struct AppCommands<A> {
    apps: A,
}

#[allow(clippy::large_enum_variant, reason = "there is only one, and no heap for it")]
pub enum Run {
    List {
        number: usize,
        shelf: Option<Shelf>,
    },
    /// The name and the arguments, as they were typed.
    Open(Name),
    Info,
    Close,
    Signal(u32, u32),
}

impl<A: Apps> AppCommands<A> {
    pub const fn new(apps: A) -> Self {
        Self { apps }
    }

    fn list(&self, number: &mut usize, shelf: &mut Option<Shelf>, page: &mut Page<'_>) -> Next {
        while page.room() > LINE {
            let next = self.apps.listed(*number);
            // Both shelves have their title, also when nothing is on them.
            let title = match (*shelf, next) {
                (None, _) => Some((Shelf::App, "Apps:\r\n")),
                (Some(Shelf::App), None | Some((Shelf::Setting, _))) => Some((Shelf::Setting, "Settings:\r\n")),
                _ => None,
            };
            if let Some((next, title)) = title {
                *shelf = Some(next);
                page.text(title);
                continue;
            }
            let Some((_, name)) = next else { return Next::Done };
            page.text("\t").text(name).text("\r\n");
            *number += 1;
        }
        Next::More
    }

    fn open(&mut self, typed: &str, page: &mut Page<'_>) {
        let mut arguments = Arguments::new(typed);
        let Some(name) = arguments.quoted() else { return };
        match self.apps.open(name, arguments.rest()) {
            Ok(()) => return,
            Err(NotOpened::Unknown) => _ = page.text("Application \"").text(name).text("\" not found"),
            Err(NotOpened::Failed) => _ = page.text("Application \"").text(name).text("\" did not start"),
            Err(NotOpened::Busy) => match self.apps.running() {
                Some(name) => _ = page.text("Loader is locked, please close the \"").text(name).text("\" first"),
                None => _ = page.text("Loader is locked"),
            },
        }
        page.text("\r\n");
    }

    fn close(&mut self, page: &mut Page<'_>) {
        let Some(name) = self.apps.running() else {
            page.text("No application is running\r\n");
            return;
        };
        // Its name is gone once it is closed.
        page.text("Application \"").text(name);
        let is_closed = self.apps.close();
        page.text(if is_closed { "\" was closed\r\n" } else { "\" has to be closed manually\r\n" });
    }
}

impl<A: Apps> Commands for AppCommands<A> {
    type Run = Run;

    const LIST: &'static List = &LIST;

    async fn start(&mut self, _: Command, arguments: &mut Arguments<'_>) -> Result<Run, Wrong> {
        Ok(match arguments.word() {
            Some("list") => Run::List { number: 0, shelf: None },
            Some("open") => {
                let mut after = *arguments;
                after.quoted().ok_or(Wrong::Say("No application provided\r\n"))?;
                Run::Open(Name::of(arguments.rest())?)
            }
            Some("info") => Run::Info,
            Some("close") => Run::Close,
            Some("signal") => {
                let signal = arguments.number().ok_or(Wrong::Say("Signal must be a decimal number\r\n"))?;
                let argument = match arguments.is_empty() {
                    true => 0,
                    false => arguments.number_in(16).ok_or(Wrong::Say("The argument must be a hex number\r\n"))?,
                };
                Run::Signal(signal, argument)
            }
            _ => return Err(USAGE),
        })
    }

    fn effect(run: &Run) -> Effect {
        match run {
            Run::List { .. } | Run::Info => Effect::Open,
            Run::Open(_) | Run::Close | Run::Signal(..) => Effect::Changes,
        }
    }

    async fn next(&mut self, run: &mut Run, around: Around<'_, '_>) -> Next {
        let page = around.page;
        match run {
            Run::List { number, shelf } => return self.list(number, shelf, page),
            Run::Open(typed) => self.open(typed.text(), page),
            Run::Info => match self.apps.running() {
                Some(name) => _ = page.text("Application \"").text(name).text("\" is running\r\n"),
                None => _ = page.text("No application is running\r\n"),
            },
            Run::Close => self.close(page),
            Run::Signal(..) if self.apps.running().is_none() => _ = page.text("No application is running\r\n"),
            Run::Signal(signal, argument) => {
                let is_handled = self.apps.signal(*signal, *argument);
                page.text("Signal ").number((*signal).into()).text(" with argument 0x");
                page.hex(&argument.to_be_bytes()).text(" was ");
                page.text(if is_handled { "handled\r\n" } else { "ignored\r\n" });
            }
        }
        Next::Done
    }
}
