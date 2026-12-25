// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::Write as _;

use oxiflipper_design::{Line, Turn};
use oxiflipper_kit::{Answer as Known, App, Ask, Change, Entry, Files, Language, Over, Random, Trouble, With};

use crate::{
    Answer, Called, DESK, Did, Event, REQUEST, Request, Wish, entries, read_reply,
    view::{put_view, scroll_of},
    wire::{Bad, Reader, Writer},
};

/// The firmware, as an app sees it.
pub trait Firmware {
    /// Where both write their messages.
    fn desk(&mut self) -> &mut [u8; DESK];

    /// Gives the first bytes of the desk as a [`Request`], and says how long the answer there is.
    fn ask(&mut self, length: usize) -> usize;
}

/// The app has more to say than there is room for, or something that is not an app's to say.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TooMuch;

/// Runs an [`App`] on its side: from what the firmware called it for to what it says. The app itself knows nothing of it.
pub struct Inside<A> {
    app: Option<A>,
    random: Random,
}

impl<A: App> Default for Inside<A> {
    fn default() -> Self {
        Self::new()
    }
}

impl<A: App> Inside<A> {
    pub const fn new() -> Self {
        Self { app: None, random: Random::new(0) }
    }

    /// Does what the message on the desk is about, and leaves what the app has to say there. It says how long that is.
    pub fn answer(&mut self, length: usize, firmware: &mut dyn Firmware) -> Result<usize, TooMuch> {
        // Out of the desk, because the app may ask for something while it is at it.
        let mut word = Line::default();
        let desk = firmware.desk();
        let called: Called<'_> =
            desk.get(..length).ok_or(TooMuch).and_then(|bytes| Reader::new(bytes).take().map_err(|Bad| TooMuch))?;
        let event = called.event.keep(&mut word)?;
        let Called { now, language, turn, reached, .. } = called;

        let app = &mut self.app;
        if let (Some(app), Some(reached)) = (&*app, reached) {
            app.show(language, &mut |view| {
                if let Some(scroll) = scroll_of(view) {
                    scroll.reach(reached);
                }
            });
        }
        if let Kept::Open { random, .. } = event {
            self.random = Random::new(random);
        }
        let mut files = Asking(firmware);
        let with = &mut With { now, language, turn, random: &mut self.random, files: &mut files };
        let (app, did) = match (event, app) {
            (Kept::Open { has_file, .. }, app) => {
                (&*app.insert(A::open(has_file.then_some(word.as_str()), with)), Some(Change::Opened))
            }
            (_, None) => return Err(TooMuch),
            (event, Some(app)) => {
                let did = act(app, event, &word, with);
                (&*app, did)
            }
        };
        say(app, did, language, turn, now, firmware.desk())
    }
}

/// An [`Event`] with its text somewhere else.
#[derive(Clone, Copy)]
enum Kept {
    Open { has_file: bool, random: u32 },
    Touch { touch: oxiflipper_design::Touch, is_ok: bool },
    Back,
    Text,
    Name,
    File,
    Nothing,
    Wake,
    Pause,
    Look,
    Leave,
}

impl Event<'_> {
    fn keep(self, word: &mut Line) -> Result<Kept, TooMuch> {
        let mut keep = |text: &str| word.write_str(text).map_err(|_| TooMuch);
        Ok(match self {
            Event::Open { file, random } => {
                file.map_or(Ok(()), &mut keep)?;
                Kept::Open { has_file: file.is_some(), random }
            }
            Event::Answered(Answer::Text(text)) => keep(text).map(|()| Kept::Text)?,
            Event::Answered(Answer::Name(name)) => keep(name).map(|()| Kept::Name)?,
            Event::Answered(Answer::File(file)) => keep(file).map(|()| Kept::File)?,
            Event::Answered(Answer::Nothing) => Kept::Nothing,
            Event::Touch { touch, is_ok } => Kept::Touch { touch, is_ok },
            Event::Back => Kept::Back,
            Event::Wake => Kept::Wake,
            Event::Pause => Kept::Pause,
            Event::Look => Kept::Look,
            Event::Leave => Kept::Leave,
        })
    }
}

/// None when the app is over.
fn act<A: App>(app: &mut A, event: Kept, word: &Line, with: &mut With<'_>) -> Option<Change> {
    Some(match event {
        // It is open.
        Kept::Open { .. } | Kept::Look => Change::Stay,
        Kept::Touch { touch, is_ok } => app.touch(touch, is_ok, with),
        Kept::Back => match app.back(with) {
            Some(change) => change,
            None => {
                app.leave(with);
                return None;
            }
        },
        Kept::Text => app.answered(Known::Text(word.as_str()), with),
        Kept::Name => app.answered(Known::Name(word.as_str()), with),
        Kept::File => app.answered(Known::File(word), with),
        Kept::Nothing => app.answered(Known::Nothing, with),
        Kept::Wake => app.wake(with),
        Kept::Pause => {
            app.pause(with);
            Change::Stay
        }
        Kept::Leave => {
            app.leave(with);
            return None;
        }
    })
}

/// Writes a [`Said`](crate::Said).
fn say<A: App>(
    app: &A,
    did: Option<Change>,
    language: Language,
    turn: Turn,
    now: u32,
    desk: &mut [u8; DESK],
) -> Result<usize, TooMuch> {
    let did = match &did {
        None => Did::Closed,
        Some(Change::Stay) => Did::Stay,
        Some(Change::Progress) => Did::Progress,
        Some(Change::Moved) => Did::Moved,
        Some(Change::Felt) => Did::Felt,
        Some(Change::Keys) => Did::Keys,
        Some(Change::Says(signal)) => Did::Says(*signal),
        Some(Change::Opened) => Did::Opened,
        Some(Change::Returned) => Did::Returned,
        Some(Change::Ask(ask)) => Did::Ask(match ask {
            Ask::Text { title, longest, text } => {
                let longest = u16::try_from(*longest).unwrap_or(u16::MAX);
                Wish::Text { title, longest, text: text.as_str() }
            }
            Ask::Name { title, ends, name, own } => {
                Wish::Name { title, ends, name: name.as_str(), own: own.as_ref().map(Line::as_str) }
            }
            Ask::File { title, ends, empty } => Wish::File { title, ends, empty },
        }),
    };
    let mut to = Writer::new(desk);
    to.put(did);
    to.put(app.is_playing());
    to.put(app.keeps_light());
    to.put(app.wakes());
    let mut count = 0;
    app.show(language, &mut |view| {
        to.put(scroll_of(view).map(|scroll| scroll.reached()));
        put_view(&mut to, view, turn, now);
        count += 1;
    });
    to.finish().filter(|_| count == 1).ok_or(TooMuch)
}

/// The files of the app, which are the firmware's to read and write.
struct Asking<'f>(&'f mut dyn Firmware);

/// No answer to a file is like this. The firmware is broken, and the card may as well be.
fn odd(_: Bad) -> Trouble {
    Trouble::Damaged
}

impl Asking<'_> {
    /// What the firmware wrote after the reply.
    fn ask(&mut self, request: Request<'_>) -> Result<Reader<'_>, Trouble> {
        let mut to = Writer::new(&mut self.0.desk()[..REQUEST]);
        to.put(request);
        // Only a name is longer than there is room for.
        let length = to.finish().ok_or(Trouble::BadName)?;
        self.send(length)
    }

    fn send(&mut self, length: usize) -> Result<Reader<'_>, Trouble> {
        let length = self.0.ask(length);
        let mut from = Reader::new(self.0.desk().get(..length).ok_or(Trouble::Damaged)?);
        read_reply(&mut from).map_err(odd)??;
        Ok(from)
    }
}

impl Files for Asking<'_> {
    fn list(&mut self, folder: &str, each: &mut dyn FnMut(Entry<'_>) -> bool) -> Result<(), Trouble> {
        let mut from = 0;
        loop {
            let mut answer = self.ask(Request::List { folder, from })?;
            let is_all = answer.take().map_err(odd)?;
            let before = from;
            for entry in entries(&mut answer) {
                from += 1;
                if !each(entry.map_err(odd)?) {
                    return Ok(());
                }
            }
            if is_all || from == before {
                return Ok(());
            }
        }
    }

    fn read(&mut self, name: &str, from: u32, into: &mut [u8]) -> Result<usize, Trouble> {
        let mut done = 0;
        while done < into.len() {
            let most = u16::try_from(into.len() - done).unwrap_or(u16::MAX);
            let from = from.checked_add(done as u32).ok_or(Trouble::Damaged)?;
            let bytes = self.ask(Request::Read { name, from, most })?.rest();
            if bytes.is_empty() {
                break;
            }
            into.get_mut(done..done + bytes.len()).ok_or(Trouble::Damaged)?.copy_from_slice(bytes);
            done += bytes.len();
        }
        Ok(done)
    }

    fn save(&mut self, name: &str, over: Over, fill: &mut dyn FnMut(&mut [u8]) -> usize) -> Result<(), Trouble> {
        self.ask(Request::Save { name, over })?;
        loop {
            let mut to = Writer::new(&mut self.0.desk()[..REQUEST]);
            // The app writes right behind the start of the request, which is only complete when it is known how much.
            to.put(Request::Piece(&[]));
            let start = to.length();
            to.fill(&mut *fill);
            let count = to.length() - start;
            let [low, high, ..] = (count as u16).to_le_bytes();
            to.change(start - 2, low);
            to.change(start - 1, high);
            let length = to.length();
            if count == 0 {
                return self.ask(Request::Keep).map(drop);
            }
            self.send(length)?;
        }
    }

    fn rename(&mut self, name: &str, to: &str) -> Result<(), Trouble> {
        self.ask(Request::Rename { name, to }).map(drop)
    }

    fn delete(&mut self, name: &str) -> Result<(), Trouble> {
        self.ask(Request::Delete { name }).map(drop)
    }
}
