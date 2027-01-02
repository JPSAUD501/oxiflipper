// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::RefCell,
    mem,
    ops::Deref,
    task::{Context, Poll},
};

use embassy_sync::waitqueue::WakerRegistration;
use oxiflipper_console::{Arguments, Around, Command, Commands, Effect, Hears, LONGEST_LINE, List, Next, Wrong};
use oxiflipper_kit::{
    By, News, Part, Refusal, Terminal, Word,
    terminal::{Held, Key, Keys, Pressed},
};

use crate::{
    NEWS,
    place::{Closes, Opened, Place},
    ring::Ring,
    told::{Told, Use},
};

const _: () = assert!(LONGEST_LINE <= NEWS);

/// How often the command line looks for what the app printed, in milliseconds. That is less than a frame.
const OFTEN: u64 = 20;
const CTRL_C: u8 = 0x03;
const MOST_KEYS: usize = 32;
const NO_KEY: Pressed = Pressed { key: Key::Unknown, held: Held::NOTHING };

/// Between an app that has a command in the terminal and the command line. Neither waits for the other, and what one of
/// them leaves here the other takes.
pub struct TerminalDesk {
    table: RefCell<Table>,
}

struct Table {
    name: [u8; Word::LONGEST],
    name_length: usize,
    answer: Answer,
    /// The line until the app has it, and then what the app printed.
    text: Ring<u8, LONGEST_LINE>,
    keys: Ring<Pressed, MOST_KEYS>,
    reader: Keys,
    /// The app heard that there was no room for all.
    is_short: bool,
    /// The app does not know yet that nobody waits for its answer any more.
    is_interrupted: bool,
    is_closed: bool,
    app: WakerRegistration,
}

/// How far the app is with the line that came last.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Answer {
    /// There is no line.
    Free,
    /// The person did not say yet whether whoever typed it may do that.
    Held,
    /// The app has to hear of it.
    Asked,
    Runs {
        takes_keys: bool,
    },
    /// Some of it may not be shown yet.
    Whole {
        took_keys: bool,
    },
}

impl Default for TerminalDesk {
    fn default() -> Self {
        Self::new()
    }
}

impl TerminalDesk {
    pub const fn new() -> Self {
        let table = Table {
            name: [0; _],
            name_length: 0,
            answer: Answer::Free,
            text: Ring::new(0),
            keys: Ring::new(NO_KEY),
            reader: Keys::new(),
            is_short: false,
            is_interrupted: false,
            is_closed: false,
            app: WakerRegistration::new(),
        };
        Self { table: RefCell::new(table) }
    }
}

impl Closes for TerminalDesk {
    fn close(&self) {
        self.table.borrow_mut().is_closed = true;
    }
}

impl Table {
    /// Nobody waits for the answer any more.
    fn hang_up(&mut self) {
        self.is_interrupted |= matches!(self.answer, Answer::Runs { .. });
        self.answer = Answer::Free;
        self.text.clear();
        self.keys.clear();
        self.is_short = false;
        self.app.wake();
    }
}

/// The [`Terminal`] of the app that is open.
pub struct AppTerminal<'p, D: Deref<Target = TerminalDesk> + Clone, M> {
    place: &'p Place<D>,
    make: M,
    is_known: fn(&str) -> bool,
    opened: Option<Opened<'p, D>>,
}

impl<'p, D: Deref<Target = TerminalDesk> + Clone, M: Fn() -> Option<D>> AppTerminal<'p, D, M> {
    /// `make` gives a new desk, or none when there is no memory for it. `is_known` says whether the firmware has a command
    /// with this name, as `List::knows` does.
    pub const fn new(place: &'p Place<D>, make: M, is_known: fn(&str) -> bool) -> Self {
        Self { place, make, is_known, opened: None }
    }

    fn desk(&self) -> Result<&TerminalDesk, Refusal> {
        self.opened.as_deref().ok_or(Refusal::NotPossible)
    }
}

impl<D: Deref<Target = TerminalDesk> + Clone, M: Fn() -> Option<D>> Use for AppTerminal<'_, D, M> {
    fn stop(&mut self) {
        self.opened = None;
    }

    fn poll_told(&mut self, cx: &mut Context<'_>, into: &mut [u8; NEWS]) -> Poll<Told> {
        let Some(desk) = &self.opened else { return Poll::Pending };
        let table = &mut *desk.table.borrow_mut();
        table.app.register(cx.waker());
        if mem::take(&mut table.is_interrupted) {
            return Poll::Ready(Told::News(News::Interrupted));
        }
        if table.answer == Answer::Asked {
            table.answer = Answer::Runs { takes_keys: false };
            return Poll::Ready(Told::Command(table.text.take(into)));
        }
        let mut key = [NO_KEY];
        if table.keys.take(&mut key) == 1 {
            return Poll::Ready(Told::News(News::Key(key[0])));
        }
        if table.is_short && table.text.room() >= LONGEST_LINE / 2 {
            table.is_short = false;
            return Poll::Ready(Told::News(News::Room(Part::Terminal, 0)));
        }
        Poll::Pending
    }
}

impl<D: Deref<Target = TerminalDesk> + Clone, M: Fn() -> Option<D>> Terminal for AppTerminal<'_, D, M> {
    fn open(&mut self, name: &str) -> Result<(), Refusal> {
        if !Word::new(name, "", "").is_right() {
            return Err(Refusal::NotPossible);
        }
        if (self.is_known)(name) {
            return Err(Refusal::InUse(By::Other));
        }
        self.opened = None;
        let opened = Opened::new(self.place, &self.make).ok_or(Refusal::InUse(By::Other))?;
        {
            let table = &mut *opened.table.borrow_mut();
            table.name[..name.len()].copy_from_slice(name.as_bytes());
            table.name_length = name.len();
        }
        self.opened = Some(opened);
        Ok(())
    }

    fn print(&mut self, text: &str) -> Result<usize, Refusal> {
        let table = &mut *self.desk()?.table.borrow_mut();
        match table.answer {
            Answer::Runs { .. } => {
                let count = text.floor_char_boundary(table.text.room());
                table.text.put(&text.as_bytes()[..count]);
                table.is_short = count < text.len();
                Ok(count)
            }
            // The app hears next that nobody reads it.
            _ if table.is_interrupted => Ok(text.len()),
            _ => Err(Refusal::NotPossible),
        }
    }

    fn take_keys(&mut self) -> Result<(), Refusal> {
        let table = &mut *self.desk()?.table.borrow_mut();
        match &mut table.answer {
            Answer::Runs { takes_keys } => *takes_keys = true,
            _ if table.is_interrupted => {}
            _ => return Err(Refusal::NotPossible),
        }
        Ok(())
    }

    fn done(&mut self) -> Result<(), Refusal> {
        let table = &mut *self.desk()?.table.borrow_mut();
        if let Answer::Runs { takes_keys } = table.answer {
            table.answer = Answer::Whole { took_keys: takes_keys };
            table.keys.clear();
            table.is_short = false;
        }
        Ok(())
    }
}

/// The command of the app that is open, for the command line to have beside those of the firmware. There is none while no
/// app has one.
pub struct AppCommands<D: 'static> {
    place: &'static Place<D>,
}

impl<D> AppCommands<D> {
    pub const fn new(place: &'static Place<D>) -> Self {
        Self { place }
    }
}

/// A line that the app answers. When this is dropped, nobody waits for the answer.
pub struct Answers<D: Deref<Target = TerminalDesk>> {
    desk: D,
}

impl<D: Deref<Target = TerminalDesk>> Answers<D> {
    fn next(&self, Around { now, heard, page }: Around<'_, '_>) -> Next {
        let table = &mut *self.desk.table.borrow_mut();
        match table.answer {
            Answer::Held => {
                table.answer = Answer::Asked;
                table.app.wake();
            }
            Answer::Runs { takes_keys: true } => {
                while table.keys.room() > 0 {
                    let key = match heard.byte() {
                        Some(CTRL_C) => {
                            table.hang_up();
                            while heard.byte().is_some() {}
                            return Next::Done;
                        }
                        Some(byte) => table.reader.feed(byte, now),
                        None => {
                            table.keys.put(table.reader.wait(now).as_slice());
                            break;
                        }
                    };
                    table.keys.put(key.as_slice());
                }
                if !table.keys.is_empty() {
                    table.app.wake();
                }
            }
            _ => {}
        }
        if let Answer::Runs { .. } | Answer::Whole { .. } = table.answer {
            let count = table.text.take(page.spare());
            page.keep(count);
            if table.is_short {
                table.app.wake();
            }
        }
        if !page.is_empty() {
            return Next::More;
        }
        if table.is_closed || matches!(table.answer, Answer::Whole { .. }) {
            if let Answer::Runs { takes_keys: true } | Answer::Whole { took_keys: true } = table.answer {
                // It was for the app, and is no line.
                while heard.byte().is_some() {}
            }
            table.answer = Answer::Free;
            return Next::Done;
        }
        Next::At(now + OFTEN)
    }
}

impl<D: Deref<Target = TerminalDesk>> Drop for Answers<D> {
    fn drop(&mut self) {
        let table = &mut *self.desk.table.borrow_mut();
        if table.answer != Answer::Free {
            table.hang_up();
        }
    }
}

impl<D: Deref<Target = TerminalDesk> + Clone> Commands for AppCommands<D> {
    type Run = Answers<D>;

    const LIST: &'static List = &List::These(&[]);

    async fn start(&mut self, command: Command, _: &mut Arguments<'_>) -> Result<Self::Run, Wrong> {
        Err(Wrong::Argument(command.name(), command.usage()))
    }

    fn other(&mut self, name: &str, rest: &str) -> Option<Self::Run> {
        let desk = self.place.look()?;
        {
            let table = &mut *desk.table.borrow_mut();
            if table.name[..table.name_length] != *name.as_bytes() || table.answer != Answer::Free {
                return None;
            }
            table.answer = Answer::Held;
            table.reader = Keys::new();
            table.text.put(rest.as_bytes());
        }
        Some(Answers { desk })
    }

    /// Nothing that takes a key on the device begins from here, and the app can do no more than the person let it.
    fn effect(_: &Self::Run) -> Effect {
        Effect::Reads
    }

    fn hears(run: &Self::Run) -> Hears {
        let table = run.desk.table.borrow();
        match table.answer {
            Answer::Runs { takes_keys: true } if table.keys.room() > 0 => Hears::All,
            // The app did not say yet that it takes keys, or it is slow, or it hangs. What was typed waits for it, or for
            // the prompt, and Ctrl+C does not.
            _ => Hears::Stop,
        }
    }

    async fn next(&mut self, run: &mut Self::Run, around: Around<'_, '_>) -> Next {
        run.next(around)
    }

    async fn stop(&mut self, run: &mut Self::Run) {
        run.desk.table.borrow_mut().hang_up();
    }
}
