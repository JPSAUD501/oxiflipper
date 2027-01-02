// SPDX-License-Identifier: GPL-3.0-only

mod air;
mod bluetooth;
mod cards;
mod computer;
mod hardware;
mod nfc;
mod one_wire;
mod wires;

pub(crate) use hardware::has;
use hardware::has_any;

use core::{cell::RefCell, fmt::Write as _, slice};

use oxiflipper_design::{Line, Turn};
use oxiflipper_kit::{
    Answer as Known, App, Ask, BatteryDetails, Block, Bytes, Change, Crypt, Deed, Device, Entry, Fact, Files, Glow,
    Language, LogLevel, MOST_FACTS, Modules, News, NoKey, NoRandom, Note, Over, Part, Random, Rgb, Right, SAMPLES,
    STROKES, Sound, Space, Stroke, Trouble, Typed, With, bluetooth::Name, is_closed_known,
};

use crate::{
    Answer, Asks, BLOCKS, Beats, Called, DESK, Did, Ends, Event, LONGEST_FACTS, LONGEST_NAME, NO_MORE, REQUEST, ROW,
    Request, Told, Tune, Wish,
    computer::LONG,
    entries,
    news::Letter,
    read_reply,
    view::{put_view, scroll_of},
    wire::{Bad, Crosses, Reader, Writer},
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
    /// Also there before it is open, when it is an [`App::CLOSED`].
    app: Option<A>,
    is_open: bool,
    random: Random,
}

impl<A: App> Default for Inside<A> {
    fn default() -> Self {
        Self::new()
    }
}

impl<A: App> Inside<A> {
    pub const fn new() -> Self {
        Self { app: A::CLOSED, is_open: false, random: Random::new(0) }
    }

    /// Does what the message on the desk is about, and leaves what the app has to say there. It says how long that is.
    ///
    /// `room` is what [`App::ROOM`] asks for, and the same each time.
    pub fn answer(&mut self, length: usize, room: &mut [u8], firmware: &mut dyn Firmware) -> Result<usize, TooMuch> {
        // Out of the desk, because the app may ask for something while it is at it.
        let mut word = Line::default();
        let desk = firmware.desk();
        let called: Called<'_> =
            desk.get(..length).ok_or(TooMuch).and_then(|bytes| Reader::new(bytes).take().map_err(|Bad| TooMuch))?;
        let event = called.event.keep(&mut word)?;
        let Called { now, language, units, name, turn, clock, battery, naming, reached, .. } = called;
        let name = &Name::<LONGEST_NAME>::new(name);
        if matches!(event, Kept::Secret) {
            desk[..length].fill(0);
        }

        // It opens once, and may be asked what a card is before that.
        if self.is_open == matches!(event, Kept::Open { .. }) && !matches!(event, Kept::Explain) {
            return Err(TooMuch);
        }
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
        let firmware = &RefCell::new(firmware);
        let (random, files) = (&mut self.random, &mut Card(firmware));
        let (sound, device) = (&mut Speaker(firmware), &mut Body(firmware, None));
        let hardware = &mut hardware::Outer::<A>::new(firmware);
        let name = name.as_str();
        let with = &mut With {
            now,
            language,
            units,
            name,
            turn,
            clock,
            battery,
            naming,
            random,
            files,
            sound,
            device,
            hardware,
            room,
        };
        let mut did = Some(Change::Opened);
        let app = match (event, app) {
            (Kept::Open { has_file, .. }, app) => {
                self.is_open = true;
                let file = has_file.then_some(word.as_str());
                if const { !is_closed_known::<A>() } {
                    open(app, file, with);
                } else if let Some(app) = app {
                    apart(|| app.begin(file, with));
                }
                let app = app.as_mut().ok_or(TooMuch)?;
                apart(|| app.opened(file, with));
                &*app
            }
            (Kept::Explain, _) => return Ok(explain::<A>(&word, with, firmware)),
            (_, None) => return Err(TooMuch),
            (Kept::Samples, Some(app)) => return Ok(samples(app, with, firmware)),
            (Kept::Strokes { from, most }, Some(app)) => return Ok(strokes(app, from, most, with, firmware)),
            (Kept::Pulses { part, most }, Some(app)) => {
                let is_for_it = const { A::RIGHTS.has(Right::Radio) };
                return if is_for_it { Ok(air::pulses(app, part, most, with, firmware)) } else { Err(TooMuch) };
            }
            (Kept::News, Some(app)) => {
                hear(app, &mut did, length, with, firmware)?;
                close(app, &did, with);
                &*app
            }
            (event, Some(app)) => {
                act(app, &mut did, event, &word, with);
                close(app, &did, with);
                if matches!(event, Kept::Secret) {
                    word.wipe();
                }
                &*app
            }
        };
        say(app, &did, language, turn, now, firmware.borrow_mut().desk())
    }
}

/// An [`Event`] with its text somewhere else.
#[derive(Clone, Copy)]
enum Kept {
    Open {
        has_file: bool,
        random: u32,
    },
    Touch {
        touch: oxiflipper_design::Touch,
        is_ok: bool,
    },
    Back,
    Text,
    Name,
    File,
    Hex(Bytes),
    Number(i32),
    OneOf {
        left: usize,
    },
    Secret,
    Typed(Typed),
    Date([u16; 3]),
    Time([u8; 2]),
    Nothing,
    Wake,
    Pause,
    Look,
    Leave,
    ClockSet,
    Samples,
    Strokes {
        from: u32,
        most: u8,
    },
    CardChanged,
    /// It is still on the desk.
    News,
    Explain,
    Pulses {
        part: Part,
        most: u8,
    },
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
            Event::Answered(Answer::Hex(bytes)) => Kept::Hex(Bytes::new(bytes).ok_or(TooMuch)?),
            Event::Answered(Answer::Number(number)) => Kept::Number(number),
            Event::Answered(Answer::OneOf { file, left }) => keep(file).map(|()| Kept::OneOf { left: left.into() })?,
            Event::Answered(Answer::Secret(secret)) => keep(secret).map(|()| Kept::Secret)?,
            Event::Answered(Answer::Typed(typed)) => Kept::Typed(typed),
            Event::Answered(Answer::Date(date)) => Kept::Date(date),
            Event::Answered(Answer::Time(time)) => Kept::Time(time),
            Event::Answered(Answer::Nothing) => Kept::Nothing,
            Event::Touch { touch, is_ok } => Kept::Touch { touch, is_ok },
            Event::Back => Kept::Back,
            Event::Wake => Kept::Wake,
            Event::Pause => Kept::Pause,
            Event::Look => Kept::Look,
            Event::Leave => Kept::Leave,
            Event::ClockSet => Kept::ClockSet,
            Event::Samples => Kept::Samples,
            Event::Strokes { from, most } => Kept::Strokes { from, most },
            Event::CardChanged => Kept::CardChanged,
            Event::News(_) => Kept::News,
            Event::Explain { file } => keep(file).map(|()| Kept::Explain)?,
            Event::Pulses { part, most } => Kept::Pulses { part, most },
        })
    }
}

/// Calls the app with a frame of the stack that is gone afterwards. If not, what it works with as it opens and with each
/// key would be in one frame, and all of it would be there while it shows itself.
#[inline(never)]
fn apart<T>(call: impl FnOnce() -> T) -> T {
    call()
}

/// Until it is in its place the state is on the stack, so nothing else is done in the same function.
#[inline(never)]
fn open<A: App>(app: &mut Option<A>, file: Option<&str>, with: &mut With<'_>) {
    *app = Some(A::open(file, with));
}

/// What the app says to it goes where it is read, as it is half a kilobyte. None is that the app is over.
fn act<A: App>(app: &mut A, did: &mut Option<Change>, event: Kept, word: &Line, with: &mut With<'_>) {
    let answer = match &event {
        // It is open, and what is made or heard was before.
        Kept::Open { .. }
        | Kept::Look
        | Kept::Samples
        | Kept::Strokes { .. }
        | Kept::News
        | Kept::Explain
        | Kept::Pulses { .. } => return *did = Some(Change::Stay),
        Kept::Touch { touch, is_ok } => return *did = Some(apart(|| app.touch(*touch, *is_ok, with))),
        Kept::Back => {
            *did = apart(|| app.back(with));
            if did.is_none() {
                apart(|| app.leave(with));
            }
            return;
        }
        Kept::Wake | Kept::ClockSet | Kept::CardChanged => {
            match event {
                Kept::Wake => *did = Some(apart(|| app.wake(with))),
                Kept::ClockSet => *did = Some(apart(|| app.clock_set(with))),
                _ => *did = Some(apart(|| app.card_changed(with))),
            }
            return did.iter_mut().for_each(Change::by_itself);
        }
        Kept::Pause => {
            apart(|| app.pause(with));
            return *did = Some(Change::Stay);
        }
        Kept::Leave => {
            apart(|| app.leave(with));
            return *did = None;
        }
        Kept::Text => Known::Text(word.as_str()),
        Kept::Name => Known::Name(word.as_str()),
        Kept::File => Known::File(word),
        Kept::Hex(bytes) => Known::Hex(bytes.as_slice()),
        Kept::Number(number) => Known::Number(*number),
        Kept::OneOf { left } => Known::OneOf { file: word, left: *left },
        Kept::Secret => Known::Secret(word.as_str()),
        Kept::Typed(typed) => Known::Typed(*typed),
        Kept::Date(date) => Known::Date(*date),
        Kept::Time(time) => Known::Time(*time),
        Kept::Nothing => Known::Nothing,
    };
    *did = Some(apart(|| app.answered(answer, with)));
}

/// One that ends by itself hears of it as of any other end.
fn close<A: App>(app: &mut A, did: &Option<Change>, with: &mut With<'_>) {
    if matches!(did, Some(Change::Leave | Change::Open(_))) {
        apart(|| app.leave(with));
    }
}

/// Apart from the rest, because these take a kilobyte of the stack, and most apps have no stream.
#[inline(never)]
fn samples<A: App>(app: &mut A, with: &mut With<'_>, firmware: &Shared<'_>) -> usize {
    let mut samples = [0; SAMPLES];
    let count = app.samples(&mut samples, with).min(SAMPLES);
    let mut firmware = firmware.borrow_mut();
    let mut to = Writer::new(firmware.desk());
    samples[..count].iter().for_each(|sample| to.put(*sample));
    to.length()
}

#[inline(never)]
fn strokes<A: App>(app: &mut A, from: u32, most: u8, with: &mut With<'_>, firmware: &Shared<'_>) -> usize {
    let mut strokes = [Stroke::Rest(0); STROKES];
    let strokes = &mut strokes[..usize::from(most).min(STROKES)];
    let count = app.strokes(from, strokes, with).min(strokes.len());
    let mut firmware = firmware.borrow_mut();
    let mut to = Writer::new(firmware.desk());
    to.many(&strokes[..count], STROKES);
    to.length()
}

/// How long a message with news is at most. In front of them is what every event has.
const LONGEST_NEWS: usize = ROW + 128;
/// The same for an app that a program leads, or that answers in the terminal.
pub const LONGEST_TOLD: usize = LONG + 128;

/// As [`act`], for the news that are on the desk.
fn hear<A: App>(
    app: &mut A,
    did: &mut Option<Change>,
    length: usize,
    with: &mut With<'_>,
    firmware: &Shared<'_>,
) -> Result<(), TooMuch> {
    *did = Some(Change::Stay);
    let is_raw = const { A::RIGHTS.has(Right::Radio) } && air::raw(app, did, length, with, firmware);
    if is_raw {
    } else if const { !has_any::<A>() && !A::IS_LED } {
        // An app that uses nothing of the hardware only hears of letters, and then the others take no room in it.
        if let Some(letter) = letter(length, firmware) {
            *did = Some(apart(|| app.news(News::Typed(letter), with)));
        }
    } else if const { A::IS_LED || A::RIGHTS.has(Right::Terminal) } {
        news::<A, LONGEST_TOLD>(app, did, length, with, firmware)?;
    } else {
        news::<A, LONGEST_NEWS>(app, did, length, with, firmware)?;
    }
    did.iter_mut().for_each(Change::by_itself);
    Ok(())
}

#[inline(never)]
fn news<A: App, const MOST: usize>(
    app: &mut A,
    did: &mut Option<Change>,
    length: usize,
    with: &mut With<'_>,
    firmware: &Shared<'_>,
) -> Result<(), TooMuch> {
    let mut bytes = [0; MOST];
    let bytes = bytes.get_mut(..length).ok_or(TooMuch)?;
    // Out of the desk, because the app may ask for something while it is at it.
    bytes.copy_from_slice(&firmware.borrow_mut().desk()[..length]);
    let Ok(Called { event: Event::News(told), .. }) = Reader::new(bytes).take::<Called<'_>>() else {
        return Err(TooMuch);
    };
    let told: Told<'_> = told.open().map_err(|Bad| TooMuch)?;
    told.tell::<A, _>(|news| *did = Some(app.news(news, with))).map_err(|Bad| TooMuch)?;
    Ok(())
}

/// What a person typed on a computer.
fn letter(length: usize, firmware: &Shared<'_>) -> Option<char> {
    let mut firmware = firmware.borrow_mut();
    let called: Called<'_> = Reader::new(firmware.desk().get(..length)?).take().ok()?;
    let Event::News(told) = called.event else { return None };
    told.open().ok().map(|Letter::Typed(letter)| letter)
}

/// The facts wait here, because the app reads its file through the desk between two of them.
#[inline(never)]
fn explain<A: App>(file: &Line, with: &mut With<'_>, firmware: &Shared<'_>) -> usize {
    if const { A::EXPLAINS.is_empty() } {
        return 0;
    }
    let mut facts = [0; LONGEST_FACTS];
    let (mut to, mut count) = (Writer::new(&mut facts), 0);
    A::explain(file.as_str(), with, &mut |fact| {
        if count < MOST_FACTS && to.try_to(|to| to.put(fact)) {
            count += 1;
        }
    });
    let length = to.length();
    firmware.borrow_mut().desk()[..length].copy_from_slice(&facts[..length]);
    length
}

/// Writes a [`Said`](crate::Said).
#[inline(never)]
fn say<A: App>(
    app: &A,
    did: &Option<Change>,
    language: Language,
    turn: Turn,
    now: u32,
    desk: &mut [u8; DESK],
) -> Result<usize, TooMuch> {
    let did = match did {
        None | Some(Change::Leave) => Did::Closed,
        Some(Change::Open(next)) => Did::Open { file: next.file.as_str(), comes_back: next.comes_back },
        Some(Change::Stay) => Did::Stay,
        Some(Change::Progress) => Did::Progress,
        Some(Change::Moved) => Did::Moved,
        Some(Change::Felt) => Did::Felt,
        Some(Change::Keys) => Did::Keys,
        Some(Change::Says(signal)) => Did::Says(*signal),
        Some(Change::Opened) => Did::Opened,
        Some(Change::Returned) => Did::Returned,
        Some(Change::Refused(why)) => Did::Refused(why),
        Some(Change::Ask(ask)) => Did::Ask(wish_of(ask)?),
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

fn wish_of(ask: &Ask) -> Result<Wish<'_>, TooMuch> {
    let size = |count: usize| i32::try_from(count).map_err(|_| TooMuch);
    let (kind, title) = match ask {
        Ask::Text { title, .. } => (Asks::Text, title),
        Ask::Optional { title, .. } => (Asks::Optional, title),
        Ask::Exact { title, .. } => (Asks::Exact, title),
        Ask::Secret { title, .. } => (Asks::Secret, title),
        Ask::Name { title, .. } => (Asks::Name, title),
        Ask::File { title, .. } | Ask::Browse { title, .. } => (Asks::File, title),
        Ask::Several { title, .. } => (Asks::Files, title),
        Ask::Hex { title, .. } => (Asks::Hex, title),
        Ask::Number { title, .. } => (Asks::Number, title),
        Ask::Date { title, .. } => (Asks::Date, title),
        Ask::Time { title, .. } => (Asks::Time, title),
        Ask::Type { title, through, .. } => (Asks::Type(*through), title),
    };
    let mut wish = Wish::new(kind, title);
    let mut ends_with: &[&'static str] = &[];
    match ask {
        Ask::Text { longest, text, .. } | Ask::Optional { longest, text, .. } | Ask::Exact { longest, text, .. } => {
            (wish.text, wish.numbers) = (text.as_str(), [1, size(*longest)?, 0]);
        }
        Ask::Secret { longest, .. } => wish.numbers = [1, size(*longest)?, 0],
        Ask::Name { ends, name, own, .. } => {
            (wish.text, wish.at, ends_with) = (name.as_str(), own.as_ref().map(Line::as_str), slice::from_ref(ends));
        }
        Ask::File { ends, empty, .. } => {
            wish.empty = empty;
            if !ends.is_empty() {
                ends_with = slice::from_ref(ends);
            }
        }
        Ask::Browse { ends, empty, top, at, .. } => {
            (wish.text, wish.empty, wish.at, ends_with) = (top, empty, at.as_ref().map(Line::as_str), ends);
        }
        Ask::Several { ends, empty, top, most, .. } => {
            (wish.text, wish.empty, wish.numbers, ends_with) = (top, empty, [1, size(*most)?, 0], ends);
        }
        Ask::Hex { least, most, bytes, .. } => {
            (wish.bytes, wish.numbers) = (bytes.as_slice(), [size(*least)?, size(*most)?, 0]);
        }
        Ask::Number { least, most, number, unit, .. } => {
            (wish.text, wish.numbers) = (unit, [*least, *most, *number]);
        }
        Ask::Date { date, .. } => wish.numbers = date.map(i32::from),
        Ask::Time { time: [hour, minute], .. } => wish.numbers = [(*hour).into(), (*minute).into(), 0],
        Ask::Type { count, .. } => wish.numbers = [0, 0, count.cast_signed()],
    }
    wish.ends = Ends::new(ends_with).ok_or(TooMuch)?;
    Ok(wish)
}

/// The files, the speaker and the device of the app all ask the firmware, and they do it one after the other.
pub(crate) type Shared<'f> = RefCell<&'f mut dyn Firmware>;

/// No answer is like this. The firmware is broken, and the card may as well be.
fn odd(_: Bad) -> Trouble {
    Trouble::Damaged
}

/// Gives what the firmware wrote after the reply.
fn ask<'d>(firmware: &'d mut dyn Firmware, request: Request<'_>) -> Result<Reader<'d>, Trouble> {
    let length = put(firmware, request)?;
    send(firmware, length)
}

fn put(firmware: &mut dyn Firmware, request: Request<'_>) -> Result<usize, Trouble> {
    let mut to = Writer::new(&mut firmware.desk()[..REQUEST]);
    to.put(request);
    // Only a name is longer than there is room for.
    to.finish().ok_or(Trouble::BadName)
}

fn send(firmware: &mut dyn Firmware, length: usize) -> Result<Reader<'_>, Trouble> {
    let length = firmware.ask(length);
    let mut from = Reader::new(firmware.desk().get(..length).ok_or(Trouble::Damaged)?);
    read_reply(&mut from).map_err(odd)??;
    Ok(from)
}

/// The files of the app, which are the firmware's to read and write.
struct Card<'a, 'f>(&'a Shared<'f>);

/// What the card changes as one. A request has room for that many bytes and the longest name.
const BLOCK: usize = 512;

impl Card<'_, '_> {
    /// Asks for something that is only done or not.
    fn act(&mut self, request: Request<'_>) -> Result<(), Trouble> {
        ask(&mut **self.0.borrow_mut(), request).map(drop)
    }
}

impl Files for Card<'_, '_> {
    fn list(&mut self, folder: &str, each: &mut dyn FnMut(Entry<'_>) -> bool) -> Result<(), Trouble> {
        self.list_from(folder, 0, each)
    }

    fn list_from(&mut self, folder: &str, from: u32, each: &mut dyn FnMut(Entry<'_>) -> bool) -> Result<(), Trouble> {
        let (mut firmware, mut from) = (self.0.borrow_mut(), from);
        loop {
            let mut answer = ask(&mut **firmware, Request::List { folder, from })?;
            let next = answer.take().map_err(odd)?;
            for entry in entries(&mut answer) {
                if !each(entry.map_err(odd)?) {
                    return Ok(());
                }
            }
            if next == NO_MORE || next == from {
                return Ok(());
            }
            from = next;
        }
    }

    fn read(&mut self, name: &str, from: u32, into: &mut [u8]) -> Result<usize, Trouble> {
        let mut firmware = self.0.borrow_mut();
        let mut done = 0;
        while done < into.len() {
            let most = u16::try_from(into.len() - done).unwrap_or(u16::MAX);
            let from = from.checked_add(done as u32).ok_or(Trouble::Damaged)?;
            let bytes = ask(&mut **firmware, Request::Read { name, from, most })?.rest();
            if bytes.is_empty() {
                break;
            }
            into.get_mut(done..done + bytes.len()).ok_or(Trouble::Damaged)?.copy_from_slice(bytes);
            done += bytes.len();
        }
        Ok(done)
    }

    fn save(&mut self, name: &str, over: Over, fill: &mut dyn FnMut(&mut [u8]) -> usize) -> Result<(), Trouble> {
        let mut firmware = self.0.borrow_mut();
        ask(&mut **firmware, Request::Save { name, over })?;
        loop {
            let mut to = Writer::new(&mut firmware.desk()[..REQUEST]);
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
                return ask(&mut **firmware, Request::Keep).map(drop);
            }
            send(&mut **firmware, length)?;
        }
    }

    fn size(&mut self, name: &str) -> Result<u32, Trouble> {
        ask(&mut **self.0.borrow_mut(), Request::Size { name })?.take().map_err(odd)
    }

    fn write(&mut self, name: &str, at: u32, bytes: &[u8]) -> Result<usize, Trouble> {
        let mut firmware = self.0.borrow_mut();
        let mut done = 0;
        loop {
            // It goes from one block of the file to the next, so the new bytes and the old ones only meet between two.
            let Some(at) = at.checked_add(done as u32) else { return Ok(done) };
            let rest = &bytes[done..];
            let piece = &rest[..rest.len().min(BLOCK - at as usize % BLOCK)];
            let count: u16 = ask(&mut **firmware, Request::Write { name, at, bytes: piece })?.take().map_err(odd)?;
            done += piece.len().min(count.into());
            if done == bytes.len() || usize::from(count) < piece.len() {
                return Ok(done);
            }
        }
    }

    fn add(&mut self, name: &str, bytes: &[u8]) -> Result<(), Trouble> {
        let (first, others) = bytes.split_at(bytes.len().min(BLOCK));
        // It makes the file also when there is nothing to put in it.
        self.act(Request::Add { name, bytes: first })?;
        others.chunks(BLOCK).try_for_each(|bytes| self.act(Request::Add { name, bytes }))
    }

    fn add_from(&mut self, name: &str, from: &str, at: u32, most: u32) -> Result<u32, Trouble> {
        let mut done = 0;
        while done < most
            && let Some(at) = at.checked_add(done)
        {
            let most = u16::try_from(most - done).unwrap_or(u16::MAX);
            let mut firmware = self.0.borrow_mut();
            let count: u16 = ask(&mut **firmware, Request::AddFrom { name, from, at, most })?.take().map_err(odd)?;
            done += u32::from(count.min(most));
            if count < most {
                break;
            }
        }
        Ok(done)
    }

    fn shorten(&mut self, name: &str, size: u32) -> Result<(), Trouble> {
        self.act(Request::Shorten { name, size })
    }

    fn lengthen(&mut self, name: &str, size: u32) -> Result<u32, Trouble> {
        ask(&mut **self.0.borrow_mut(), Request::Lengthen { name, size })?.take().map_err(odd)
    }

    fn replace(&mut self, name: &str, to: &str) -> Result<(), Trouble> {
        self.act(Request::Replace { name, to })
    }

    fn rename(&mut self, name: &str, to: &str) -> Result<(), Trouble> {
        self.act(Request::Rename { name, to })
    }

    fn delete(&mut self, name: &str) -> Result<(), Trouble> {
        self.act(Request::Delete { name })
    }

    fn make_folder(&mut self, name: &str) -> Result<(), Trouble> {
        self.act(Request::MakeFolder { name })
    }

    fn space(&mut self) -> Result<Space, Trouble> {
        ask(&mut **self.0.borrow_mut(), Request::Space)?.take().map_err(odd)
    }
}

/// Asks for what is not on the card. Nothing comes of it while a call of [`Files`] runs: the desk has what that one is
/// about.
fn ask_beside<T: for<'r> Crosses<'r> + Default>(firmware: &Shared<'_>, request: Request<'_>) -> T {
    let Ok(mut firmware) = firmware.try_borrow_mut() else { return T::default() };
    let answer = ask(&mut **firmware, request).and_then(|mut answer| answer.take().map_err(odd));
    answer.unwrap_or_default()
}

/// The speaker, as far as the app has it.
struct Speaker<'a, 'f>(&'a Shared<'f>);

impl Sound for Speaker<'_, '_> {
    fn play(&mut self, notes: &[Note]) -> usize {
        ask_beside::<u8>(self.0, Request::Play(Tune::new(notes, &mut [0; _]))).into()
    }

    fn add(&mut self, notes: &[Note]) -> usize {
        ask_beside::<u8>(self.0, Request::PlayNext(Tune::new(notes, &mut [0; _]))).into()
    }

    fn stream(&mut self, rate: u32) -> bool {
        ask_beside(self.0, Request::Stream { rate })
    }

    fn stop(&mut self) {
        ask_beside::<bool>(self.0, Request::Silence);
    }
}

/// All else that the device does for the app, and what gets into the log, once it asked for that.
struct Body<'a, 'f>(&'a Shared<'f>, Option<Option<LogLevel>>);

/// Of random bytes there are at most this many in an answer.
const RANDOM: usize = 256;

impl Body<'_, '_> {
    /// Asks for something that has no answer.
    fn act(&mut self, request: Request<'_>) {
        if let Ok(mut firmware) = self.0.try_borrow_mut() {
            let _ = ask(&mut **firmware, request);
        }
    }
}

impl Body<'_, '_> {
    /// Asks for what nobody else may see, and leaves nothing of it on the desk.
    fn ask_secret<T>(
        &mut self,
        request: Request<'_>,
        take: impl FnOnce(&mut Reader<'_>) -> Result<T, Bad>,
    ) -> Result<T, NoKey> {
        let length = self.put_secret(request)?;
        self.take_secret(length, take)
    }

    fn put_secret(&mut self, request: Request<'_>) -> Result<usize, NoKey> {
        let mut firmware = self.0.try_borrow_mut().map_err(|_| NoKey::Silent)?;
        put(&mut **firmware, request).map_err(|_| NoKey::Silent)
    }

    fn take_secret<T>(
        &mut self,
        length: usize,
        take: impl FnOnce(&mut Reader<'_>) -> Result<T, Bad>,
    ) -> Result<T, NoKey> {
        let mut firmware = self.0.try_borrow_mut().map_err(|_| NoKey::Silent)?;
        let answer = send(&mut **firmware, length).map_err(|_| NoKey::Silent);
        let taken = answer.and_then(|mut answer| match answer.take::<Option<NoKey>>() {
            Ok(None) => take(&mut answer).map_err(|Bad| NoKey::Silent),
            Ok(Some(none)) => Err(none),
            Err(Bad) => Err(NoKey::Silent),
        });
        firmware.desk()[..REQUEST].fill(0);
        taken
    }
}

impl Device for Body<'_, '_> {
    fn light(&mut self, glow: Option<Glow>) {
        self.act(Request::Light(glow));
    }

    fn blink(&mut self, color: Rgb, milliseconds: u16) {
        self.act(Request::Blink { color, milliseconds });
    }

    fn vibrate(&mut self, beats: &[u16]) -> usize {
        ask_beside::<u8>(self.0, Request::Vibrate(Beats::new(beats))).into()
    }

    fn backlight(&mut self, percent: Option<u8>) {
        self.act(Request::Backlight(percent));
    }

    fn random_bytes(&mut self, into: &mut [u8]) -> Result<(), NoRandom> {
        into.fill(0);
        let mut fill = |piece: &mut [u8]| {
            let mut firmware = self.0.try_borrow_mut().map_err(|_| NoRandom)?;
            let most = piece.len() as u16;
            let mut answer = ask(&mut **firmware, Request::RandomBytes { most }).map_err(|_| NoRandom)?;
            let bytes = answer.take::<Option<&[u8]>>().map_err(|Bad| NoRandom)?.ok_or(NoRandom)?;
            piece.copy_from_slice(bytes.get(..piece.len()).ok_or(NoRandom)?);
            // They may become a key.
            firmware.desk()[..REQUEST].fill(0);
            Ok(())
        };
        let filled = into.chunks_mut(RANDOM).try_for_each(&mut fill);
        // One that is only random at its start would look like a good one.
        filled.inspect_err(|_| into.fill(0))
    }

    fn did(&mut self, deed: Deed) {
        self.act(Request::Tell(deed));
    }

    fn own_key(&mut self) -> Result<[u8; 32], NoKey> {
        self.ask_secret(Request::OwnKey, |answer| answer.take())
    }

    fn use_slot(&mut self, slot: u8, crypt: Crypt, start: &Block, blocks: &mut [Block]) -> Result<(), NoKey> {
        let mut start = *start;
        let mut work = |piece: &mut [Block]| {
            let before = piece.last().copied().unwrap_or_default();
            let request = Request::UseSlot { slot, crypt, start, blocks: piece.as_flattened() };
            let length = self.put_secret(request)?;
            self.take_secret(length, |answer| {
                let piece = piece.as_flattened_mut();
                piece.copy_from_slice(answer.raw(piece.len())?);
                Ok(())
            })?;
            // The next ones go on from the last that is encrypted.
            start = match crypt {
                Crypt::Encrypt => piece.last().copied().unwrap_or_default(),
                Crypt::Decrypt => before,
            };
            Ok(())
        };
        let done = blocks.chunks_mut(BLOCKS).try_for_each(&mut work);
        // What is only half done, and what is still open, would look as if it was locked.
        done.inspect_err(|_| blocks.fill(Block::default()))
    }

    fn fact(&mut self, fact: Fact) -> Option<Line> {
        let mut firmware = self.0.try_borrow_mut().ok()?;
        let mut answer = ask(&mut **firmware, Request::Fact(fact)).ok()?;
        Line::whole(answer.take::<Option<&str>>().ok()??)
    }

    fn battery_details(&mut self) -> Option<BatteryDetails> {
        ask_beside(self.0, Request::BatteryDetails)
    }

    fn modules(&mut self) -> Modules {
        ask_beside(self.0, Request::Modules)
    }

    fn log_level(&mut self) -> Option<LogLevel> {
        *self.1.get_or_insert_with(|| ask_beside(self.0, Request::LogLevel))
    }

    fn log(&mut self, level: LogLevel, text: &str) {
        self.act(Request::Log { level, text });
    }

    fn micros(&mut self) -> u32 {
        ask_beside(self.0, Request::Micros)
    }
}
