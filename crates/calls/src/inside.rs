// SPDX-License-Identifier: GPL-3.0-only

use core::{cell::RefCell, fmt::Write as _};

use oxiflipper_design::{Line, Reached, Turn};
use oxiflipper_kit::{
    Answer as Known, App, Ask, Bytes, Change, Deed, Device, Entry, Files, Glow, Language, News, NoRandom, Note, Over,
    Random, Rgb, SAMPLES, STROKES, Sound, Stroke, Trouble, Typed, With, bluetooth::Name,
};

use crate::{
    Answer, Beats, Called, DESK, Did, Ends, Event, LONGEST_NAME, REQUEST, Request, Tune, Wish, entries,
    event::NEWS,
    hardware::{Letter, Parts},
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
        let mut from = Reader::new(desk.get(..length).ok_or(TooMuch)?);
        let called: Called<'_> = from.take().map_err(|Bad| TooMuch)?;
        let event = match called.event {
            Event::News if Parts::<A>::HEARS => return self.news(length, firmware),
            // Any other was for an app that hears more than this one.
            Event::News => from.take().map_or(Kept::Look, |Letter::Typed(letter)| Kept::Letter(letter)),
            event => event.keep(&mut word)?,
        };
        let Called { now, language, units, name, turn, clock, battery, reached, .. } = called;
        let name = &Name::<LONGEST_NAME>::new(name);
        if matches!(event, Kept::Secret) {
            desk[..length].fill(0);
        }

        self.reach(language, reached);
        let app = &mut self.app;
        if let Kept::Open { random, .. } = event {
            self.random = Random::new(random);
        }
        let firmware = &RefCell::new(firmware);
        let (random, files) = (&mut self.random, &mut Card(firmware));
        let (sound, device) = (&mut Speaker(firmware), &mut Body(firmware));
        let hardware = &mut Parts::<A>::new(firmware);
        let name = name.as_str();
        let with =
            &mut With { now, language, units, name, turn, clock, battery, random, files, sound, device, hardware };
        let (app, did) = match (event, app) {
            (Kept::Open { has_file, .. }, app) => {
                (&*app.insert(A::open(has_file.then_some(word.as_str()), with)), Some(Change::Opened))
            }
            (_, None) => return Err(TooMuch),
            (Kept::Samples, Some(app)) => return Ok(samples(app, with, firmware)),
            (Kept::Strokes { from, most }, Some(app)) => return Ok(strokes(app, from, most, with, firmware)),
            (event, Some(app)) => {
                let did = act(app, event, &word, with);
                if matches!(event, Kept::Secret) {
                    word.wipe();
                }
                (&*app, did)
            }
        };
        say(app, did, language, turn, now, firmware.borrow_mut().desk())
    }

    /// The person moved the page of the screen that is on.
    fn reach(&self, language: Language, reached: Option<Reached>) {
        if let (Some(app), Some(reached)) = (&self.app, reached) {
            app.show(language, &mut |view| {
                if let Some(scroll) = scroll_of(view) {
                    scroll.reach(reached);
                }
            });
        }
    }

    /// Apart from the rest, because it takes a kilobyte of the stack.
    #[inline(never)]
    fn news(&mut self, length: usize, firmware: &mut dyn Firmware) -> Result<usize, TooMuch> {
        let mut bytes = [0; NEWS];
        let bytes = bytes.get_mut(..length).ok_or(TooMuch)?;
        bytes.copy_from_slice(&firmware.desk()[..length]);
        let mut from = Reader::new(bytes);
        let Called { now, language, units, name, turn, clock, battery, reached, event: _ } =
            from.take().map_err(|Bad| TooMuch)?;
        self.reach(language, reached);
        let firmware = &RefCell::new(firmware);
        let (random, files) = (&mut self.random, &mut Card(firmware));
        let (sound, device) = (&mut Speaker(firmware), &mut Body(firmware));
        let hardware = &mut Parts::<A>::new(firmware);
        let with =
            &mut With { now, language, units, name, turn, clock, battery, random, files, sound, device, hardware };
        let app = self.app.as_mut().ok_or(TooMuch)?;
        // A firmware that came after this app has news that it does not know.
        let did = Some(from.take().map_or(Change::Stay, |news| app.news(news, with)));
        say(&*app, did, language, turn, now, firmware.borrow_mut().desk())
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
    Hex(Bytes),
    Number(i32),
    OneOf { left: usize },
    Secret,
    Typed(Typed),
    Nothing,
    Wake,
    Pause,
    Look,
    Leave,
    ClockSet,
    Samples,
    Strokes { from: u32, most: u8 },
    Letter(char),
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
            // It was taken before.
            Event::News => return Err(TooMuch),
        })
    }
}

/// None when the app is over.
fn act<A: App>(app: &mut A, event: Kept, word: &Line, with: &mut With<'_>) -> Option<Change> {
    Some(match event {
        // It is open, and the samples and the strokes were given before.
        Kept::Open { .. } | Kept::Look | Kept::Samples | Kept::Strokes { .. } => Change::Stay,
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
        Kept::Hex(bytes) => app.answered(Known::Hex(bytes.as_slice()), with),
        Kept::Number(number) => app.answered(Known::Number(number), with),
        Kept::OneOf { left } => app.answered(Known::OneOf { file: word, left }, with),
        Kept::Secret => app.answered(Known::Secret(word.as_str()), with),
        Kept::Typed(typed) => app.answered(Known::Typed(typed), with),
        Kept::Nothing => app.answered(Known::Nothing, with),
        Kept::Wake => app.wake(with),
        Kept::ClockSet => app.clock_set(with),
        Kept::Letter(letter) => app.news(News::Typed(letter), with),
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

/// Writes a [`Said`](crate::Said).
fn say<A: App>(
    app: &A,
    did: Option<Change>,
    language: Language,
    turn: Turn,
    now: u32,
    desk: &mut [u8; DESK],
) -> Result<usize, TooMuch> {
    let letters = |count: usize| u16::try_from(count).unwrap_or(u16::MAX);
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
            Ask::Text { title, longest, text } => Wish::Text { title, longest: letters(*longest), text: text.as_str() },
            Ask::Exact { title, longest, text } => {
                Wish::Exact { title, longest: letters(*longest), text: text.as_str() }
            }
            Ask::Secret { title, longest } => Wish::Secret { title, longest: letters(*longest) },
            Ask::Name { title, ends, name, own } => {
                Wish::Name { title, ends, name: name.as_str(), own: own.as_ref().map(Line::as_str) }
            }
            Ask::File { title, ends, empty } => Wish::File { title, ends, empty },
            Ask::Browse { title, ends, empty, top, at } => {
                let ends = Ends::new(ends).ok_or(TooMuch)?;
                Wish::Browse { title, ends, empty, top, at: at.as_ref().map(Line::as_str) }
            }
            Ask::Several { title, ends, empty, top, most } => {
                let (ends, most) = (Ends::new(ends).ok_or(TooMuch)?, u8::try_from(*most).map_err(|_| TooMuch)?);
                Wish::Several { title, ends, empty, top, most }
            }
            Ask::Type { title, through, count } => Wish::Type { title, through: *through, count: *count },
            Ask::Hex { title, least, most, bytes } => {
                let size = |count: usize| u16::try_from(count).map_err(|_| TooMuch);
                Wish::Hex { title, least: size(*least)?, most: size(*most)?, bytes: bytes.as_slice() }
            }
            Ask::Number { title, least, most, number, unit } => {
                Wish::Number { title, least: *least, most: *most, number: *number, unit }
            }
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

/// The files, the speaker and all else that the app has ask the firmware, and they do it one after the other.
pub(crate) type Shared<'f> = RefCell<&'f mut dyn Firmware>;

/// No answer is like this. The firmware is broken, and the card may as well be.
fn odd(_: Bad) -> Trouble {
    Trouble::Damaged
}

/// Gives what the firmware wrote after the reply.
pub(crate) fn ask<'d>(firmware: &'d mut dyn Firmware, request: Request<'_>) -> Result<Reader<'d>, Trouble> {
    ask_with(firmware, request, |_| {})
}

/// The same, for a request that has more after it.
pub(crate) fn ask_with<'d>(
    firmware: &'d mut dyn Firmware,
    request: Request<'_>,
    more: impl FnOnce(&mut Writer<'_>),
) -> Result<Reader<'d>, Trouble> {
    let mut to = Writer::new(&mut firmware.desk()[..REQUEST]);
    to.put(request);
    more(&mut to);
    // Only a name is longer than there is room for.
    let length = to.finish().ok_or(Trouble::BadName)?;
    send(firmware, length)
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
        let mut firmware = self.0.borrow_mut();
        let mut from = 0;
        loop {
            let mut answer = ask(&mut **firmware, Request::List { folder, from })?;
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

    fn make(&mut self, name: &str, size: u32) -> Result<(), Trouble> {
        self.act(Request::Make { name, size })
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

/// All else that the device does for the app.
struct Body<'a, 'f>(&'a Shared<'f>);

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
}
