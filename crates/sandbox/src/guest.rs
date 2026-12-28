// SPDX-License-Identifier: GPL-3.0-only

use core::{cell::RefCell, ops::Range};

use oxiflipper_calls::{
    BLOCKS, Bad, Call, Called, DESK, Did, Event, LONGEST_FACTS, LONGEST_MADE, LONGEST_NAME, LONGEST_SAMPLES,
    LONGEST_STROKES, NO_MORE, REQUEST, Reader, Request, Rest, Said, Tune, Writer, put_entry, put_news, put_reply,
    read_facts, read_pulses, read_samples, read_strokes, show,
};
use oxiflipper_design::{Canvas, Edit, Fact, Frame, Key, Line, Moment, Scroll, Signal, Text, Touch, Turn, View};
use oxiflipper_kit::{
    Battery, Block, Clock, Device, Entry, LONGEST_LOG, Language, Leaves, Led, LogLevel, MADE, NOTES, Naming, News,
    NoKey, Note, Part, Rights, SAMPLES, SLOTS, STROKES, Sound, Stroke, Trouble, Units, bluetooth::Name, signal::Pulse,
};

use crate::{
    apart::apart,
    cage::{Cage, Left},
    drivers::{Drivers, NoDrivers},
    fault::Fault,
    files::{Files, Piece, Pieces},
    guard::{Guard, Press},
    hardware,
    secrets::Slots,
};

/// How long an app sleeps at least, in milliseconds. The display does not show more pictures than that.
const LEAST_SLEEP: u32 = 10;
/// How much of what it says about its own failure is kept.
const LONGEST_PLACE: usize = 96;

/// How an app ended without being asked to. It never runs again, and what it did not save is lost.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum End {
    /// It took too long to answer.
    Hung,
    /// It did what the chip does not let it do.
    Broke(Fault),
    /// It said something that no app says.
    Nonsense,
    /// It noticed a mistake of its own. [`Guest::place`] says where.
    Failed,
    /// Whoever waited for it stopped waiting.
    Stopped,
}

/// What is the same for everything that an app hears.
#[derive(Clone, Copy, Debug)]
pub struct Now {
    /// In milliseconds, from a clock that goes round.
    pub time: u32,
    pub language: Language,
    pub units: Units,
    /// What the device is called.
    pub name: Name<LONGEST_NAME>,
    pub turn: Turn,
    /// As it is at that time.
    pub clock: Clock,
    pub battery: Battery,
    pub naming: Naming,
}

/// What an app last said, which is all of its screen. Whoever draws has it, so the screen is there also while the app is at
/// work, and while it hangs.
pub struct Screen(RefCell<Last>);

struct Last {
    said: [u8; DESK],
    length: usize,
    scroll: Scroll,
    wakes: Option<u32>,
    /// It was told something and has not answered.
    is_at_work: bool,
    end: Option<End>,
}

impl Default for Screen {
    fn default() -> Self {
        Self::new()
    }
}

impl Screen {
    pub const fn new() -> Self {
        Self(RefCell::new(Last {
            said: [0; _],
            length: 0,
            scroll: Scroll::down(0),
            wakes: None,
            is_at_work: false,
            end: None,
        }))
    }

    /// Gives the screen, if the app has said one.
    pub fn show(&self, each: &mut dyn FnMut(&View<'_>)) -> bool {
        let last = self.0.borrow();
        last.end != Some(End::Failed) && last.said().is_ok_and(|said| show(said.view, &last.scroll, each).is_ok())
    }

    /// Whether each key goes to the app as it is pressed, as [`App::is_playing`](oxiflipper_kit::App::is_playing) says.
    pub fn is_playing(&self) -> bool {
        let last = self.0.borrow();
        last.end.is_none() && last.said().is_ok_and(|said| said.is_playing)
    }

    pub fn keeps_light(&self) -> bool {
        let last = self.0.borrow();
        last.end.is_none() && last.said().is_ok_and(|said| said.keeps_light)
    }

    /// When to tell the app [`Event::Wake`].
    pub fn wakes(&self) -> Option<u32> {
        let last = self.0.borrow();
        last.wakes.filter(|_| last.end.is_none() && !last.is_at_work)
    }

    /// Where in its source the app failed, by its own word, for whoever writes it.
    pub fn place(&self, hear: &mut dyn FnMut(&str)) {
        let last = self.0.borrow();
        let place = last.said[..last.length].utf8_chunks().next().map(|chunk| chunk.valid());
        if let Some(place) = place.filter(|_| last.end == Some(End::Failed)) {
            hear(place);
        }
    }
}

impl Last {
    fn said(&self) -> Result<Said<'_>, Bad> {
        Said::read(&self.said[..self.length])
    }

    /// Takes over what the app said, once it is known that all of it makes sense. It says whether the app closed.
    fn take(&mut self, cage: &mut impl Cage, length: usize, time: u32) -> Result<bool, End> {
        self.length = 0;
        self.length = copy(cage, &mut self.said, length)?.len();
        let said = self.said().map_err(|Bad| End::Nonsense)?;
        show(said.view, &Scroll::default(), &mut |_| {}).map_err(|Bad| End::Nonsense)?;
        let Said { reached, wakes, did, .. } = said;
        let has_closed = did.has_closed();
        self.scroll = Scroll::default();
        if let Some(reached) = reached {
            self.scroll.reach(reached);
        }
        // One that always wants to go on at once would leave no time to sleep, and draw more than anyone sees.
        let is_soon = |then: u32| (then.wrapping_sub(time) as i32) < LEAST_SLEEP as i32;
        self.wakes = wakes.map(|then| if is_soon(then) { time.wrapping_add(LEAST_SLEEP) } else { then });
        Ok(has_closed)
    }

    /// What this does on the picture that the person sees. It draws it once more, so it is only asked for when something
    /// hangs on it, and apart from the rest, because that takes a kilobyte of the stack.
    #[inline(never)]
    fn press(&self, event: Event<'_>, turn: Turn) -> Press {
        let Event::Touch { touch, is_ok } = event else { return Press::default() };
        let Some(key) = touch.key() else {
            // What a computer types is only for the text, and Enter saves it.
            return Press { commits: touch == Touch::Edit(Edit::Save), ..Press::default() };
        };
        let Ok(said) = self.said() else { return Press::default() };
        // The shell already waited for a long name to go by.
        let moment = Moment { age: 1_000_000, ..Moment::default() };
        let mut frame = Frame::new();
        let canvas = &mut Canvas::new(&mut frame, turn, moment);
        if show(said.view, &self.scroll.clone(), &mut |view| view.draw(canvas)).is_err() {
            return Press::default();
        }
        // Where a held OK does nothing of its own, a slow press is still a press.
        let held = frame.held().filter(|_| touch == Touch::Hold(Key::Ok));
        let meaning = held.or_else(|| frame.meaning(key)).filter(|_| is_ok || key != Key::Ok);
        meaning.map_or(Press::default(), |meaning| Press { sends: meaning.sends, commits: meaning.commits })
    }
}

/// An app in its cage. The firmware tells it what happened, and it says what is on the screen from then on.
///
/// Nothing that it says is believed. It is copied first, since the app may change its own memory at any time, and then
/// looked at whole.
pub struct Guest<'s, C, F, S, D, H = NoDrivers> {
    cage: C,
    files: F,
    sound: S,
    device: D,
    screen: &'s Screen,
    /// What it asked for last, and what goes back. They are here because a future with them is too large to be moved about.
    request: [u8; REQUEST],
    reply: [u8; REQUEST],
    drivers: H,
    guard: Guard,
}

impl<'s, C: Cage, F: Files, S: Sound, D: Device + Slots> Guest<'s, C, F, S, D> {
    /// The first thing to tell it is [`Event::Open`]. The screen is for this app from here on.
    ///
    /// Whoever has the speaker knows what is on the display, so `sound` takes nothing while something else is. The same is
    /// so for what `device` does once. It also knows the rights of the app, for [`Fact::right`](oxiflipper_kit::Fact::right).
    pub fn new(cage: C, files: F, sound: S, device: D, screen: &'s Screen) -> Self {
        let mut last = screen.0.borrow_mut();
        (last.length, last.wakes, last.is_at_work, last.end) = (0, None, false, None);
        let guard = Guard::new(Rights::NONE, Rights::NONE);
        Self { cage, files, sound, device, screen, request: [0; _], reply: [0; _], drivers: NoDrivers, guard }
    }

    /// The same with the radios, the readers, the cable and the pins. `named` are the rights that the package names, and
    /// `given` those that the person gave.
    pub fn with_drivers<H: Drivers>(self, drivers: H, named: Rights, given: Rights) -> Guest<'s, C, F, S, D, H> {
        let Self { cage, files, sound, device, screen, request, reply, .. } = self;
        Guest { cage, files, sound, device, screen, request, reply, drivers, guard: Guard::new(named, given) }
    }
}

impl<C: Cage, F: Files, S: Sound, D: Device + Slots, H: Drivers> Guest<'_, C, F, S, D, H> {
    pub const fn drivers(&mut self) -> &mut H {
        &mut self.drivers
    }

    /// Under the lock the app gets nothing of the hardware, and what a key began is over but for the 5 V. Whoever has the
    /// drivers ends it there, and the app hears of it with [`news`](Self::news).
    pub fn lock(&mut self, is_locked: bool) {
        self.guard.lock(is_locked);
    }

    /// The same for what else a person does that ends what they have to watch.
    pub fn leaves(&mut self, how: Leaves) {
        self.guard.leaves(how);
    }

    /// To say what the person chose, before the app hears of it.
    pub const fn files(&mut self) -> &mut F {
        &mut self.files
    }

    /// Tells the app what happened, and `hear` what it did. Everything else goes on meanwhile. When this is dropped before
    /// it is over, so is the app.
    pub async fn tell<T>(&mut self, event: Event<'_>, now: Now, hear: impl FnOnce(Did<'_>) -> T) -> Result<T, End> {
        let is_from_person = matches!(event, Event::Touch { .. } | Event::Back | Event::Answered(_));
        let length = self.answer(event, None, now).await?;
        self.hear(length, now, is_from_person, hear)
    }

    /// The same for what came of the hardware. Whoever has the drivers gives only what the app listens to, as the bench of
    /// `stage` decides it. None is that it does not cross, and then the app heard nothing.
    pub async fn news<T>(
        &mut self,
        news: &News<'_>,
        now: Now,
        hear: impl FnOnce(Did<'_>) -> T,
    ) -> Result<Option<T>, End> {
        self.guard.told(news);
        if !put_news(news, &mut Writer::new(&mut [])) {
            return Ok(None);
        }
        let length = self.answer(Event::News(Rest::FOLLOWS), Some(&Came { news, put: put_news }), now).await?;
        self.hear(length, now, false, hear).map(Some)
    }

    fn hear<T>(
        &mut self,
        length: usize,
        now: Now,
        is_from_person: bool,
        hear: impl FnOnce(Did<'_>) -> T,
    ) -> Result<T, End> {
        let mut last = self.screen.0.borrow_mut();
        let taken = last.take(&mut self.cage, length, now.time);
        let has_closed = taken.inspect_err(|end| over(&mut last, &mut self.device, *end))?;
        last.end = has_closed.then_some(End::Stopped);
        Ok(hear(match last.said().map_err(|Bad| End::Nonsense)?.did {
            // That something is sent is for the firmware to say, and only when it is so.
            Did::Says(Signal::Sending) => Did::Moved,
            // Nothing opens by itself. It has closed all the same.
            Did::Open { .. } if !is_from_person => Did::Closed,
            did => did,
        }))
    }

    /// Asks the app for the next samples of its stream, a while before they are heard, and says how many it gave. Fewer than
    /// there is room for is the end of the stream. Its screen stays as it is.
    pub async fn samples(&mut self, now: Now, into: &mut [i16; SAMPLES]) -> Result<usize, End> {
        let length = self.answer(Event::Samples, None, now).await?;
        let mut bytes = [0; LONGEST_SAMPLES];
        let given = copy(&mut self.cage, &mut bytes, length);
        let count = given.and_then(|bytes| read_samples(bytes, into).map_err(|Bad| End::Nonsense));
        count.inspect_err(|end| over(&mut self.screen.0.borrow_mut(), &mut self.device, *end))
    }

    /// Asks the app for what is typed from this stroke on, as many as there is room for, which is at most [`STROKES`]. Fewer
    /// are the last ones. Whoever types them wipes each, and besides those the device keeps none.
    pub async fn strokes<'i>(&mut self, now: Now, from: u32, into: &'i mut [Stroke]) -> Result<&'i [Stroke], End> {
        // One more than it has room for is no answer.
        let most = into.len().min(STROKES) as u8;
        let length = self.answer(Event::Strokes { from, most }, None, now).await?;
        let mut bytes = [0; LONGEST_STROKES];
        let given = copy(&mut self.cage, &mut bytes, length);
        let strokes = given.and_then(|bytes| read_strokes(bytes, into).map_err(|Bad| End::Nonsense));
        // It may be a password. The compiler may not say that nobody reads this.
        core::hint::black_box(&mut bytes).fill(0);
        core::hint::black_box(&bytes);
        strokes.inspect_err(|end| over(&mut self.screen.0.borrow_mut(), &mut self.device, *end))
    }

    /// Asks the app for the next pulses of the signal that it makes with this part, as many as there is room for, which is at
    /// most [`MADE`]. [`Making`](oxiflipper_kit::Making) says when, and for how many. None is the end of the signal.
    pub async fn pulses<'i>(&mut self, now: Now, part: Part, into: &'i mut [Pulse]) -> Result<&'i [Pulse], End> {
        let most = into.len().min(MADE) as u8;
        let length = self.answer(Event::Pulses { part, most }, None, now).await?;
        let mut bytes = [0; LONGEST_MADE];
        let given = copy(&mut self.cage, &mut bytes, length);
        let pulses = given.and_then(|bytes| read_pulses(bytes, into).map_err(|Bad| End::Nonsense));
        pulses.inspect_err(|end| over(&mut self.screen.0.borrow_mut(), &mut self.device, *end))
    }

    /// How long its answer is, which is on the desk now.
    async fn answer(&mut self, event: Event<'_>, news: Option<&Came<'_>>, now: Now) -> Result<usize, End> {
        {
            let mut last = self.screen.0.borrow_mut();
            let is_dropped = core::mem::replace(&mut last.is_at_work, true);
            if let Some(end) = last.end.or(is_dropped.then_some(End::Stopped)) {
                return Err(end);
            }
        }
        let answer = apart(|| self.talk(event, news, now)).await;
        let mut last = self.screen.0.borrow_mut();
        last.is_at_work = false;
        answer.map_err(|quit| {
            let end = match quit {
                Quit::Is(end) => end,
                Quit::Fails(length) => {
                    let place = copy(&mut self.cage, &mut last.said[..LONGEST_PLACE], length);
                    last.length = place.map_or(0, |place| place.len());
                    End::Failed
                }
            };
            over(&mut last, &mut self.device, end);
            end
        })
    }

    /// Asks an app that is not open what is on the card in this file, which it may read for that and which it was told to
    /// [`files`](Self::files) before. It has nothing to do with the hardware meanwhile. After this the app is over.
    pub async fn explain(&mut self, now: Now, file: &str, hear: &mut dyn FnMut(Fact<'_>)) -> Result<(), End> {
        self.guard.close();
        let length = self.answer(Event::Explain { file }, None, now).await?;
        let mut bytes = [0; LONGEST_FACTS];
        let bytes = copy(&mut self.cage, &mut bytes, length)?;
        read_facts(bytes, hear).map_err(|Bad| End::Nonsense)
    }

    async fn talk(&mut self, event: Event<'_>, news: Option<&Came<'_>>, now: Now) -> Result<usize, Quit> {
        let Now { time, language, units, name, turn, clock, battery, naming } = now;
        let reached = {
            let last = self.screen.0.borrow();
            let has_page = last.said().is_ok_and(|said| said.reached.is_some());
            has_page.then(|| last.scroll.reached())
        };
        let mut to = Writer::new(self.cage.desk());
        to.put(Called {
            now: time,
            language,
            units,
            name: name.as_str(),
            turn,
            clock,
            battery,
            naming,
            reached,
            event,
        });
        if let Some(Came { news, put }) = news {
            put(news, &mut to);
        }
        // Only a name that is longer than the card can have would not fit.
        let length = to.finish().ok_or(End::Nonsense)?;
        // What the program presses that leads the app is a key that the person let it press.
        let is_led = matches!(news, Some(Came { news: News::Led(Led::Press(_) | Led::Tap(_)), .. }));
        // A key that repeats or comes up is still the same one.
        if is_led || matches!(event, Event::Touch { touch: Touch::Press(_) | Touch::Hold(_), .. }) {
            self.guard.pressed();
        }
        let mut left = self.cage.call(length).await;
        loop {
            left = match called(left)? {
                Wants::Next(length) => return Ok(length),
                Wants::Answer(length) => {
                    let request = asked(copy(&mut self.cage, &mut self.request, length)?)?;
                    let length = if hardware::is_asked(&request) {
                        let screen = self.screen;
                        let led = || Press { sends: true, commits: false };
                        let press = || if is_led { led() } else { screen.0.borrow().press(event, turn) };
                        let Self { cage, files, drivers, guard, reply, .. } = self;
                        apart(|| hardware::act(cage, files, drivers, guard, reply, press, request)).await?
                    } else if let Some(heard) = hear(&mut self.sound, request) {
                        heard.answer(&mut self.cage)
                    } else if let Some(length) = serve(&mut self.cage, &mut self.device, request) {
                        length
                    } else if let Some(length) = crypt(&mut self.cage, &mut self.device, request).await? {
                        length
                    } else {
                        apart(|| act(&mut self.cage, &mut self.files, &mut self.reply, request)).await?
                    };
                    self.cage.go_on(length).await
                }
            };
        }
    }
}

/// What came of the hardware, with what writes it. So only a firmware with something to tell has the code for that.
struct Came<'a> {
    news: &'a News<'a>,
    put: fn(&News<'_>, &mut Writer<'_>) -> bool,
}

/// It goes on never again. Whoever wrote it reads why in the log.
fn over(last: &mut Last, device: &mut impl Device, end: End) {
    last.end = Some(end);
    let place = last.said[..last.length].utf8_chunks().next().map_or("", |chunk| chunk.valid());
    let text = match end {
        End::Hung => Text::of("It took too long and was closed"),
        End::Broke(fault) => Text::from_format(format_args!("It was closed: {fault:?}")),
        End::Nonsense => Text::of("It said what no app says and was closed"),
        End::Failed => Text::from_format(format_args!("It failed at {place}")),
        End::Stopped => return,
    };
    log(device, LogLevel::Error, &text);
}

/// Letters that a terminal takes for an order, or for the start of another line, are not the app's to send there.
fn log(device: &mut impl Device, level: LogLevel, text: &Text<LONGEST_LOG>) {
    let mut line = Text::<LONGEST_LOG>::default();
    text.as_str().chars().all(|letter| line.push(if letter.is_control() { ' ' } else { letter }));
    device.log(level, line.as_str());
}

/// An app came out by itself and goes on. It wrote this many bytes on the desk.
enum Wants {
    Next(usize),
    Answer(usize),
}

/// It does not go on, wherever it was.
enum Quit {
    Is(End),
    /// By its own word. This many bytes on the desk say where.
    Fails(usize),
}

impl From<End> for Quit {
    fn from(end: End) -> Self {
        Self::Is(end)
    }
}

fn called(left: Left) -> Result<Wants, Quit> {
    let (number, length) = match left {
        Left::Called { number, length } => (number, length),
        Left::Broke(fault) => return Err(End::Broke(fault).into()),
        Left::Hung => return Err(End::Hung.into()),
    };
    let length = usize::try_from(length).map_err(|_| End::Nonsense)?;
    match Call::of(number).ok_or(End::Nonsense)? {
        Call::Next => Ok(Wants::Next(length)),
        Call::Ask => Ok(Wants::Answer(length)),
        Call::Fail => Err(Quit::Fails(length)),
    }
}

/// Copies a message out of the desk. Only what is in the copy counts from here on.
fn copy<'r>(cage: &mut impl Cage, room: &'r mut [u8], length: usize) -> Result<&'r [u8], End> {
    let from = cage.desk().get(..length).ok_or(End::Nonsense)?;
    let room = room.get_mut(..length).ok_or(End::Nonsense)?;
    room.copy_from_slice(from);
    Ok(room)
}

fn asked(request: &[u8]) -> Result<Request<'_>, End> {
    let mut from = Reader::new(request);
    let request = from.take().map_err(|Bad| End::Nonsense)?;
    from.finish().map_err(|Bad| End::Nonsense)?;
    Ok(request)
}

/// What the speaker says to an app.
enum Heard {
    Took(usize),
    Plays(bool),
}

impl Heard {
    fn answer(self, cage: &mut impl Cage) -> usize {
        with_reply(cage, &mut |to| match self {
            // There are never more notes than that.
            Self::Took(count) => to.put(count as u8),
            Self::Plays(is_on) => to.put(is_on),
        })
    }
}

/// None is that it was no question about sound.
fn hear(sound: &mut impl Sound, request: Request<'_>) -> Option<Heard> {
    let each = |tune: Tune<'_>, give: &mut dyn FnMut(&[Note]) -> usize| {
        let mut notes = [Note::rest(0); NOTES];
        let count = notes.iter_mut().zip(tune.notes()).map(|(place, note)| *place = note).count();
        Heard::Took(give(&notes[..count]))
    };
    Some(match request {
        Request::Play(tune) => each(tune, &mut |notes| sound.play(notes)),
        Request::PlayNext(tune) => each(tune, &mut |notes| sound.add(notes)),
        Request::Stream { rate } => Heard::Plays(sound.stream(rate)),
        Request::Silence => {
            sound.stop();
            Heard::Plays(false)
        }
        _ => return None,
    })
}

/// Does what is the device's to do, and says how long the answer is that is on the desk now. None is that it was something
/// else.
fn serve(cage: &mut impl Cage, device: &mut impl Device, request: Request<'_>) -> Option<usize> {
    match request {
        Request::Light(glow) => device.light(glow),
        Request::Blink { color, milliseconds } => device.blink(color, milliseconds),
        Request::Backlight(percent) => device.backlight(percent.map(|percent| percent.min(100))),
        Request::Tell(deed) => device.did(deed),
        Request::Vibrate(beats) => {
            // There are never more of them than that.
            let count = device.vibrate(beats.as_slice()) as u8;
            return Some(with_reply(cage, &mut |to| to.put(count)));
        }
        Request::RandomBytes { most } => {
            let mut bytes = [0; REQUEST / 2];
            let bytes = &mut bytes[..usize::from(most).min(REQUEST / 2)];
            let given = device.random_bytes(bytes);
            return Some(with_reply(cage, &mut |to| to.put(given.ok().map(|()| &*bytes))));
        }
        Request::Fact(fact) => {
            let known = device.fact(fact);
            return Some(with_reply(cage, &mut |to| to.put(known.as_ref().map(Line::as_str))));
        }
        Request::BatteryDetails => {
            let details = device.battery_details();
            return Some(with_reply(cage, &mut |to| to.put(details)));
        }
        Request::Modules => {
            let modules = device.modules();
            return Some(with_reply(cage, &mut |to| to.put(modules)));
        }
        Request::Log { level, text } => {
            // The app asked for this before, unless it does as it likes.
            if device.log_level().is_some_and(|most| level <= most) {
                log(device, level, &Text::of(text));
            }
        }
        Request::LogLevel => {
            let level = device.log_level();
            return Some(with_reply(cage, &mut |to| to.put(level)));
        }
        Request::Micros => {
            let time = device.micros();
            return Some(with_reply(cage, &mut |to| to.put(time)));
        }
        Request::OwnKey => {
            let key = device.own_key();
            return Some(with_reply(cage, &mut |to| {
                to.put(key.err());
                to.put(key.unwrap_or_default());
            }));
        }
        _ => return None,
    }
    Some(answer(cage, Ok(())))
}

/// The same for the keys inside the chip, which take a while.
async fn crypt(cage: &mut impl Cage, slots: &mut impl Slots, request: Request<'_>) -> Result<Option<usize>, End> {
    let Request::UseSlot { slot, crypt, start, blocks } = request else { return Ok(None) };
    let mut room = [Block::default(); BLOCKS];
    let (whole, rest) = blocks.as_chunks();
    let room = room.get_mut(..whole.len()).filter(|_| rest.is_empty()).ok_or(End::Nonsense)?;
    room.copy_from_slice(whole);
    let done = if SLOTS.contains(&slot) { slots.work(slot, crypt, &start, room).await } else { Err(NoKey::Empty) };
    Ok(Some(with_reply(cage, &mut |to| {
        to.put(done.err());
        if done.is_ok() {
            to.raw(room.as_flattened());
        }
    })))
}

/// Does what the app asked for, and says how long the answer is that is on the desk now.
async fn act(
    cage: &mut impl Cage,
    files: &mut impl Files,
    room: &mut [u8; REQUEST],
    request: Request<'_>,
) -> Result<usize, Quit> {
    let reply = match request {
        Request::List { folder, from } => {
            let mut to = Writer::new(room);
            put_reply(&mut to, Ok(()));
            let next_at = to.length();
            to.put(NO_MORE);
            let mut next = NO_MORE;
            let mut each = |entry: Entry<'_>| {
                let has_room = put_entry(&mut to, entry);
                if !has_room {
                    next = entry.place;
                }
                has_room
            };
            let found = files.list(folder, from, &mut each).await;
            if found.is_ok() {
                next.to_le_bytes().into_iter().enumerate().for_each(|(at, byte)| to.change(next_at + at, byte));
                let length = to.length();
                return Ok(give(cage, &room[..length]));
            }
            found
        }
        Request::Read { name, from, most } => {
            let most = usize::from(most).min(REQUEST);
            let read = files.read(name, from, &mut room[..most]).await;
            if let Ok(count) = read {
                let length = answer(cage, Ok(()));
                cage.desk()[length..length + count].copy_from_slice(&room[..count]);
                return Ok(length + count);
            }
            read.map(drop)
        }
        Request::Save { name, over } => {
            let mut pieces = Asked { cage, piece: room, quit: None };
            let saved = files.save(name, over, &mut pieces).await;
            if let Some(quit) = pieces.quit {
                return Err(quit);
            }
            saved
        }
        // Only `Asked` waits for the first two, and `hardware`, `hear`, `serve` and `crypt` took the others.
        Request::Piece(_)
        | Request::Keep
        | Request::Play(_)
        | Request::PlayNext(_)
        | Request::Stream { .. }
        | Request::Silence
        | Request::Light(_)
        | Request::Blink { .. }
        | Request::Vibrate(_)
        | Request::Backlight(_)
        | Request::RandomBytes { .. }
        | Request::Tell(_)
        | Request::Fact(_)
        | Request::BatteryDetails
        | Request::Modules
        | Request::Log { .. }
        | Request::LogLevel
        | Request::Micros
        | Request::Stop(_)
        | Request::KeepSending(_)
        | Request::OnAir(_)
        | Request::Nfc(_)
        | Request::Rfid(_)
        | Request::ContactKey(_)
        | Request::OneWire(_)
        | Request::Wired(_)
        | Request::Computer(_)
        | Request::Bluetooth(_)
        | Request::OwnKey
        | Request::UseSlot { .. } => return Err(End::Nonsense.into()),
        Request::Size { name } => {
            let size = files.size(name).await;
            if let Ok(size) = size {
                return Ok(with_reply(cage, &mut |to| to.put(size)));
            }
            size.map(drop)
        }
        Request::Write { name, at, bytes } => {
            let written = files.write(name, at, bytes).await;
            if let Ok(count) = written {
                // The whole request is shorter than that.
                return Ok(with_reply(cage, &mut |to| to.put(count as u16)));
            }
            written.map(drop)
        }
        Request::Add { name, bytes } => files.add(name, bytes).await,
        Request::Lengthen { name, size } => {
            let length = files.lengthen(name, size).await;
            if let Ok(length) = length {
                return Ok(with_reply(cage, &mut |to| to.put(length)));
            }
            length.map(drop)
        }
        Request::MakeFolder { name } => files.make_folder(name).await,
        Request::Shorten { name, size } => files.shorten(name, size).await,
        Request::AddFrom { name, from, at, most } => {
            let added = files.add_from(name, from, at, most).await;
            if let Ok(count) = added {
                return Ok(with_reply(cage, &mut |to| to.put(count)));
            }
            added.map(drop)
        }
        Request::Space => {
            let space = files.space().await;
            if let Ok(space) = space {
                return Ok(with_reply(cage, &mut |to| to.put(space)));
            }
            space.map(drop)
        }
        Request::Replace { name, to } => files.replace(name, to).await,
        Request::Rename { name, to } => files.rename(name, to).await,
        Request::Delete { name } => files.delete(name).await,
    };
    Ok(answer(cage, reply))
}

pub(crate) fn give(cage: &mut impl Cage, answer: &[u8]) -> usize {
    cage.desk()[..answer.len()].copy_from_slice(answer);
    answer.len()
}

/// It went well, and there is more to say.
fn with_reply(cage: &mut impl Cage, more: &mut dyn FnMut(&mut Writer<'_>)) -> usize {
    let mut to = Writer::new(cage.desk());
    put_reply(&mut to, Ok(()));
    more(&mut to);
    to.length()
}

fn answer(cage: &mut impl Cage, reply: Result<(), Trouble>) -> usize {
    let mut to = Writer::new(cage.desk());
    put_reply(&mut to, reply);
    to.length()
}

/// What the app gives to be saved, one piece for each time that it is asked.
struct Asked<'c, C> {
    cage: &'c mut C,
    piece: &'c mut [u8; REQUEST],
    /// It ended on the way.
    quit: Option<Quit>,
}

impl<C: Cage> Asked<'_, C> {
    /// Whether there is a piece, which is at this place then.
    async fn go_on(&mut self) -> Result<Option<Range<usize>>, Quit> {
        let length = answer(self.cage, Ok(()));
        let Wants::Answer(length) = called(self.cage.go_on(length).await)? else { return Err(End::Nonsense.into()) };
        let request = copy(self.cage, self.piece, length)?;
        match asked(request)? {
            Request::Piece(bytes) => Ok(Some(length - bytes.len()..length)),
            Request::Keep => Ok(None),
            _ => Err(End::Nonsense.into()),
        }
    }
}

impl<C: Cage> Pieces for Asked<'_, C> {
    async fn next(&mut self) -> Piece<'_> {
        match self.go_on().await {
            Ok(Some(place)) => Piece::Bytes(&self.piece[place]),
            Ok(None) => Piece::End,
            Err(quit) => {
                self.quit = Some(quit);
                Piece::Nobody
            }
        }
    }
}
