// SPDX-License-Identifier: GPL-3.0-only

use core::{cell::RefCell, future::poll_fn};

use oxiflipper_calls::{
    Asked, Asks, BLOCKS, Bad, Beats, Call, Called, DESK, Did, Event, LONGEST_FACTS, LONGEST_NAME, LONGEST_SAMPLES,
    LONGEST_TOLD, REQUEST, Said, Tune, What, Wish, Writer, put_answer, put_reply, read_facts, read_samples, show,
};
use oxiflipper_design::{Canvas, Edit, Frame, Key, Line, Moment, Scroll, Signal, Text, Touch, Turn, View};
use oxiflipper_kit::{
    Battery, Block, Clock, Crypt, Device, LONGEST_LOG, Language, LogLevel, NOTES, Naming, Next, NoKey, Note, Refusal,
    Rgb, Right, SAMPLES, SLOTS, Sound, Trouble, Units, bluetooth::Name, shipped_name,
};
use oxiflipper_ports::{Errands, Missed, Saving, Stand, Stop, Stopped};

use crate::{
    cage::{Cage, Gets, Left},
    drivers::Can,
    fault::Fault,
    files::{Home, Open, Why},
    guard::Press,
    secrets::Slots,
    window::{Hears, Window, Wonders},
};

/// How long an app sleeps at least, in milliseconds. The display does not show more pictures than that.
const LEAST_SLEEP: u32 = 10;

/// How an app ended without being asked to. It never runs again, and what it did not save is lost.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum End {
    /// It took too long to answer.
    Hung,
    /// It did what the chip does not let it do.
    Broke(Fault),
    /// It said something that no app says.
    Nonsense,
    /// It noticed a mistake of its own, by its own word at this address in its code. 0 is that it does not know.
    Failed(u32),
    /// Its screen was larger than what it can say at a time.
    TooMuch,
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
    /// Where the picture begins in it.
    view: usize,
    scroll: Scroll,
    /// The screen is a page, or details, and so the app hears how far into it the person is.
    has_page: bool,
    is_playing: bool,
    keeps_light: bool,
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
            view: 0,
            scroll: Scroll::down(0),
            has_page: false,
            is_playing: false,
            keeps_light: false,
            wakes: None,
            is_at_work: false,
            end: None,
        }))
    }

    /// Gives the screen, if the app has said one.
    pub fn show(&self, each: &mut dyn FnMut(&View<'_>)) -> bool {
        self.0.borrow().show(each)
    }

    /// Whether each key goes to the app as it is pressed, as [`App::is_playing`](oxiflipper_kit::App::is_playing) says.
    pub fn is_playing(&self) -> bool {
        let last = self.0.borrow();
        last.end.is_none() && last.is_playing
    }

    pub fn keeps_light(&self) -> bool {
        let last = self.0.borrow();
        last.end.is_none() && last.keeps_light
    }

    /// When to tell the app [`Event::Wake`].
    pub fn wakes(&self) -> Option<u32> {
        let last = self.0.borrow();
        last.wakes.filter(|_| last.end.is_none() && !last.is_at_work)
    }
}

impl Last {
    /// Nothing of the app before is left, for one that says its first screen.
    const fn begin(&mut self) {
        (self.length, self.wakes, self.is_at_work, self.end) = (0, None, false, None);
        (self.has_page, self.is_playing, self.keeps_light) = (false, false, false);
    }

    fn show(&self, each: &mut dyn FnMut(&View<'_>)) -> bool {
        let view = self.said.get(self.view..self.length).filter(|view| !view.is_empty());
        view.is_some_and(|view| show(view, &self.scroll, each).is_ok())
    }

    /// Takes over what the app said, once it is known that all of it makes sense, and gives what it did.
    fn take(&mut self, given: &[u8], time: u32) -> Result<Did<'_>, Bad> {
        (self.length, self.has_page, self.is_playing, self.keeps_light) = (0, false, false, false);
        let length = given.len();
        let place = self.said.get_mut(..length).ok_or(Bad)?;
        place.copy_from_slice(given);
        let Said { did, is_playing, keeps_light, wakes, reached, view } = Said::read(place)?;
        show(view, &Scroll::default(), &mut |_| {})?;
        (self.length, self.view) = (length, length - view.len());
        (self.has_page, self.is_playing, self.keeps_light) = (reached.is_some(), is_playing, keeps_light);
        self.scroll = Scroll::default();
        if let Some(reached) = reached {
            self.scroll.reach(reached);
        }
        // One that always wants to go on at once would leave no time to sleep, and draw more than anyone sees. What it
        // hears meanwhile does not put that off, or one that hears something all the time would never go on.
        let is_soon = |then: &u32| (then.wrapping_sub(time) as i32) < LEAST_SLEEP as i32;
        let soonest = self.wakes.filter(is_soon).unwrap_or(time.wrapping_add(LEAST_SLEEP));
        self.wakes = wakes.map(|then| if is_soon(&then) { soonest } else { then });
        self.end = did.has_closed().then_some(End::Stopped);
        Ok(did)
    }

    /// What this does on the picture that the person sees. It draws it once more, so it is only asked for when something
    /// hangs on it, and apart from the rest, because that takes a kilobyte of the stack.
    #[inline(never)]
    fn press(&self, touched: Option<(Touch, bool)>, turn: Turn) -> Press {
        let Some((touch, is_ok)) = touched else { return Press::default() };
        let Some(key) = touch.key() else {
            // What a computer types is only for the text, and Enter saves it.
            return Press { commits: touch == Touch::Edit(Edit::Save), ..Press::default() };
        };
        // The shell already waited for a long name to go by.
        let moment = Moment { age: 1_000_000, ..Moment::default() };
        let mut frame = Frame::new();
        let canvas = &mut Canvas::new(&mut frame, turn, moment);
        if !self.show(&mut |view| view.draw(canvas)) {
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
/// Nothing that it says is believed. Its memory is looked at only while it stands still, each message once and whole, and
/// what has to stay is copied.
///
/// To tell it something takes three steps: [`begin`](Self::begin), [`cross`](Self::cross), which is all that waits, and
/// then to take what it gave. When it is dropped before that is over, so is the app.
pub struct Guest<'s, 'c, C, E, S, D> {
    cage: C,
    home: Home<'c>,
    errands: &'s E,
    sound: S,
    device: D,
    screen: &'s Screen,
    window: &'s Window,
    told: Told,
}

/// What of an event counts until the app has answered to it.
#[derive(Clone, Copy)]
struct Told {
    time: u32,
    turn: Turn,
    /// The key that it is about, and whether it is OK.
    touched: Option<(Touch, bool)>,
    /// It is a key that a program presses, which leads the app, as the person let it.
    is_led: bool,
    /// A key goes down with it.
    is_press: bool,
    /// The person did it.
    is_from_person: bool,
}

impl Told {
    const NOTHING: Self =
        Self { time: 0, turn: Turn::Landscape, touched: None, is_led: false, is_press: false, is_from_person: false };
}

impl<'s, 'c, C: Cage, E: Errands, S: Sound, D: Device + Slots> Guest<'s, 'c, C, E, S, D> {
    /// The first thing to tell it is [`Event::Open`]. The screen is for this app from here on, and so is the window, which
    /// is a new one.
    ///
    /// Whoever has the speaker knows what is on the display, so `sound` takes nothing while something else is. The same is
    /// so for what `device` does once. It also knows the rights of the app, for [`Fact::right`](oxiflipper_kit::Fact::right).
    pub fn new(
        cage: C,
        home: Home<'c>,
        errands: &'s E,
        sound: S,
        device: D,
        screen: &'s Screen,
        window: &'s Window,
    ) -> Self {
        screen.0.borrow_mut().begin();
        Self { cage, home, errands, sound, device, screen, window, told: Told::NOTHING }
    }

    pub const fn window(&self) -> &'s Window {
        self.window
    }

    /// To say what the person chose, before the app hears of it.
    pub const fn home(&mut self) -> &mut Home<'c> {
        &mut self.home
    }

    /// Does something with the files of the app that somebody else wants to know.
    pub(crate) async fn on_card(&mut self, work: &mut dyn FnMut(&Home<'c>, Stand<'_>)) {
        let home = &self.home;
        errand(self.errands, &mut |here| work(home, here)).await;
    }

    /// Puts what happened in front of the app, and says how long that is. What a program presses that leads the app `is_led`:
    /// it is a key that the person let it press.
    pub fn begin(&mut self, event: &Event<'_>, is_led: bool, now: &Now) -> Result<usize, End> {
        let reached = {
            let mut last = self.screen.0.borrow_mut();
            let is_dropped = core::mem::replace(&mut last.is_at_work, true);
            if let Some(end) = last.end.or(is_dropped.then_some(End::Stopped)) {
                return Err(end);
            }
            if let Event::Wake = event {
                last.wakes = None;
            }
            last.has_page.then(|| last.scroll.reached())
        };
        let Now { time, language, units, ref name, turn, clock, battery, naming } = *now;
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
            event: *event,
        });
        if let Event::News(_) = event {
            to.raw(&self.window.message());
        }
        // Only a name that is longer than the card can have would not fit.
        let Some(length) = to.finish() else { return Err(self.over(End::Nonsense)) };
        let touched = if let Event::Touch { touch, is_ok } = *event { Some((touch, is_ok)) } else { None };
        let is_from_person = touched.is_some() || matches!(event, Event::Back | Event::Answered(_));
        let is_press = is_led || matches!(touched, Some((Touch::Press(_), _)));
        self.told = Told { time, turn, touched, is_led, is_press, is_from_person };
        // A key that repeats or comes up is still the same one.
        if is_press || matches!(touched, Some((Touch::Hold(_), _))) {
            self.window.guard().pressed();
            self.window.key(true);
        } else if let Some((Touch::Release(_), _)) = touched {
            self.window.key(false);
        }
        Ok(length)
    }

    /// Has the app do what it was told, with all that it asks for meanwhile, and says how long its answer is, which is on
    /// the desk. Everything else goes on.
    pub async fn cross(&mut self, length: usize) -> Result<usize, End> {
        let end = self.talk(length).await;
        self.screen.0.borrow_mut().is_at_work = false;
        end.map_err(|end| self.over(end))
    }

    async fn talk(&mut self, length: usize) -> Result<usize, End> {
        let (mut with, mut length, mut open) = (Gets::Event, length, Open::default());
        let errands = self.errands;
        loop {
            length = match came_out(self.cage.run(with, length).await)? {
                Came::Ended(length) if open.saves.is_none() => return Ok(length),
                Came::Ended(_) => return Err(End::Nonsense),
                Came::Asks(length) => length,
            };
            let Self { cage, home, sound, device, window, .. } = self;
            // Until the answer is there the desk is borrowed from the cage, so the app stands still.
            let desk = cage.desk();
            let (message, answer) = desk.split_at_mut_checked(REQUEST).ok_or(End::Nonsense)?;
            let message = message.get(..length).ok_or(End::Nonsense)?;
            let asked = Asked::read(message).map_err(|Bad| End::Nonsense)?;
            let who = who(window, &asked).map_err(|Bad| End::Nonsense)?;
            if open.saves.is_some() != matches!(who, Who::Saving) {
                return Err(End::Nonsense);
            }
            let given = match who {
                Who::Device => serve(sound, device, &asked, answer),
                Who::Driver(can) if window.ask(can, asked.what == What::Stop, message) => loop {
                    match poll_fn(|cx| window.poll_hears(cx)).await {
                        Hears::Done(done) => {
                            let said = window.message();
                            answer[..said.len()].copy_from_slice(&said);
                            break done.map(|()| said.len());
                        }
                        Hears::Wonders(Wonders::Press) => window.pressed(self.told.press(self.screen)),
                        Hears::Wonders(Wonders::Place { is_written }) => {
                            errand(errands, &mut |here| window.placed(here, home, is_written)).await;
                        }
                    }
                },
                Who::Driver(_) => {
                    let is_end = asked.what == What::Stop;
                    let mut to = Writer::new(answer);
                    put_answer(&mut to, if is_end { Ok(()) } else { Err(Refusal::NotPossible) });
                    Ok(to.length())
                }
                Who::Card | Who::Saving | Who::Chip => {
                    let mut given = Err(Bad);
                    while {
                        let work = &mut |here: Stand<'_>| {
                            let done = match who {
                                Who::Card => home.order(here, &asked, &mut open, answer),
                                Who::Saving => save(here, &asked, &mut open.saves).map(|()| reply(answer, Ok(()))),
                                _ => return given = crypt(here, device, &asked, answer),
                            };
                            given = Ok(done.unwrap_or_else(|Why(trouble)| reply(answer, Err(trouble))));
                        };
                        errand(errands, work).await;
                        open.grows.is_some()
                    } {}
                    given
                }
            };
            let given = given.map_err(|Bad| End::Nonsense)?;
            desk.copy_within(REQUEST..REQUEST + given, 0);
            (with, length) = (Gets::Answer, given);
        }
    }

    /// It goes on never again. Whoever wrote it reads why in the log.
    #[cold]
    fn over(&mut self, end: End) -> End {
        self.screen.0.borrow_mut().end = Some(end);
        let text = match end {
            End::Hung => Text::of("It took too long and was closed"),
            End::Broke(fault) => Text::from_format(format_args!("It was closed: {fault:?}")),
            End::Nonsense => Text::of("It said what no app says and was closed"),
            End::Failed(0) => Text::of("It failed, and does not know where"),
            End::Failed(at) => Text::from_format(format_args!("It failed at {at:#x}")),
            End::TooMuch => Text::of("Its screen was too much and it was closed"),
            End::Stopped => return end,
        };
        log(&mut self.device, LogLevel::Error, text);
        end
    }

    /// What is on the desk now, of this length. The app stands still for as long as somebody looks at it.
    fn given(&mut self, length: usize, most: usize) -> Result<&[u8], End> {
        self.cage.desk().get(..length).filter(|given| given.len() <= most).ok_or(End::Nonsense)
    }

    /// Takes the screen that the app gave, and `hear` what it did.
    pub fn said(&mut self, length: usize, hear: &mut dyn FnMut(Did<'_>)) -> Result<(), End> {
        let (Told { time, is_from_person, is_press, .. }, screen) = (self.told, self.screen);
        // Nobody hears of it when that one comes up.
        if is_press {
            self.window.key(false);
        }
        let (may_type, told) = (self.home.may(Right::Keyboard), self.told);
        let types = self.window.types();
        let taken = self.given(length, DESK).and_then(|given| {
            // The picture that the key was for is gone after this.
            types.allow(may_type && asks_to_type(given) && told.press(screen).sends);
            let mut last = screen.0.borrow_mut();
            let did = last.take(given, time).map_err(|Bad| End::Nonsense)?;
            hear(match did {
                // That something is sent is for the firmware to say, and only when it is so.
                Did::Says(Signal::Sending) => Did::Moved,
                // Nothing opens by itself. It has closed all the same.
                Did::Open { .. } if !is_from_person => Did::Closed,
                did => did,
            });
            Ok(())
        });
        taken.map_err(|end| self.over(end))
    }

    /// What the app wants to have opened after it, when it said so as it closed: with its whole path, a file that it may
    /// read itself, and that may be gone. None is also for what is in its package, which nobody else opens.
    pub(crate) fn opens(&self) -> Option<Next> {
        let last = self.screen.0.borrow();
        let Did::Open { file, comes_back } = Said::read(&last.said[..last.length]).ok()?.did else { return None };
        let file = self.home.whole(file).ok().filter(|_| shipped_name(file).is_none())?;
        Some(Next { file, comes_back })
    }

    /// Takes the next samples of its stream, and says how many it gave. Fewer than there is room for is the end of the
    /// stream. Its screen stays as it is.
    pub fn samples(&mut self, length: usize, into: &mut [i16; SAMPLES]) -> Result<usize, End> {
        let given = self.given(length, LONGEST_SAMPLES);
        let count = given.and_then(|given| read_samples(given, into).map_err(|Bad| End::Nonsense));
        count.map_err(|end| self.over(end))
    }

    /// Passes on what the app gave for what a driver [wanted](Window::take) of it. Its screen stays as it is.
    pub async fn gives(&mut self, length: usize) -> Result<(), End> {
        let window = self.window;
        let is_given = match self.given(length, LONGEST_TOLD) {
            Ok(given) => window.give(given).await.map_err(|Bad| End::Nonsense),
            Err(end) => Err(end),
        };
        is_given.map_err(|end| self.over(end))
    }

    /// Asks an app that is not open what is on the card in this file, which it may read for that and which it was told to
    /// [`home`](Self::home) before. It has nothing to do with the hardware meanwhile. After this the app is over. It gives
    /// what the app said, as [`read_facts`] takes it.
    pub async fn explain(&mut self, now: &Now, file: &str) -> Result<&[u8], End> {
        self.window.guard().close();
        let length = self.begin(&Event::Explain { file }, false, now)?;
        let length = self.cross(length).await?;
        let facts = self.given(length, LONGEST_FACTS)?;
        read_facts(facts, &mut |_| {}).map_err(|Bad| End::Nonsense)?;
        Ok(facts)
    }
}

impl Told {
    /// What the key does that the app hears of.
    fn press(self, screen: &Screen) -> Press {
        if self.is_led {
            return Press { sends: true, commits: false };
        }
        screen.0.borrow().press(self.touched, self.turn)
    }
}

/// Runs this on the stack of the errands. Each kind of work would bring the way there once more.
pub(crate) async fn errand<E: Errands>(errands: &E, work: &mut dyn FnMut(Stand<'_>)) {
    errands.run(&Stop::new(), work).await;
}

/// What belongs to a file that is saved. All of it is on the card in the end, or nothing.
fn save(here: Stand<'_>, asked: &Asked<'_>, saves: &mut Option<Saving<'_>>) -> Result<(), Why> {
    let Some(mut saving) = saves.take() else { return Ok(()) };
    if asked.what == What::Keep {
        return Ok(here.wait(saving.finish()).map_err(|Stopped| Missed::Stopped)??);
    }
    here.wait(saving.write(asked.bytes)).map_err(|Stopped| Missed::Stopped)??;
    *saves = Some(saving);
    Ok(())
}

fn asks_to_type(given: &[u8]) -> bool {
    matches!(Said::read(given), Ok(Said { did: Did::Ask(Wish { kind: Asks::Type(_), .. }), .. }))
}

/// An app came out by itself and goes on. It wrote so many bytes on the desk.
enum Came {
    Ended(usize),
    Asks(usize),
}

fn came_out(left: Left) -> Result<Came, End> {
    let (number, length) = match left {
        Left::Called { number, length } => (number, length),
        Left::Broke(fault) => return Err(End::Broke(fault)),
        Left::Hung => return Err(End::Hung),
    };
    match Call::of(number).ok_or(End::Nonsense)? {
        Call::Next => Ok(Came::Ended(length as usize)),
        Call::Ask => Ok(Came::Asks(length as usize)),
        Call::Fail => Err(End::Failed(length)),
        Call::TooMuch => Err(End::TooMuch),
    }
}

/// Who does what an app asks for.
enum Who {
    /// It is done at once.
    Device,
    Card,
    /// It belongs to what is saved now.
    Saving,
    /// The keys inside the chip, which take a while.
    Chip,
    Driver(Can),
}

fn who(window: &Window, asked: &Asked<'_>) -> Result<Who, Bad> {
    Ok(Who::Driver(match asked.what {
        What::List
        | What::Read
        | What::Save
        | What::Write
        | What::Add
        | What::AddFrom
        | What::Lengthen
        | What::Shorten
        | What::Replace
        | What::Rename
        | What::Delete
        | What::Size
        | What::Space
        | What::MakeFolder => return Ok(Who::Card),
        What::Piece | What::Keep => return Ok(Who::Saving),
        What::UseSlot => return Ok(Who::Chip),
        What::Stop => {
            let part = asked.rest.open()?;
            window.guard().stop(part);
            Can::of(part)
        }
        What::KeepSending => Can::of(asked.rest.open()?).and(Can::KEEPS),
        What::OnAir => Can::on_air(asked.rest.reader().take()?)?,
        What::Nfc => Can::on_nfc(asked.rest.reader().take()?)?,
        What::Rfid => Can::RFID,
        What::ContactKey => Can::CONTACT_KEY,
        What::OneWire => Can::ONE_WIRE,
        What::Wired => Can::WIRED,
        What::Bluetooth => Can::BLUETOOTH,
        What::Computer => Can::COMPUTER,
        _ => return Ok(Who::Device),
    }))
}

/// That it went well, or not, and nothing else.
fn reply(answer: &mut [u8], reply: Result<(), Trouble>) -> usize {
    let mut to = Writer::new(answer);
    put_reply(&mut to, reply);
    to.length()
}

/// Does what the speaker and the device do at once, and says how long the answer is.
fn serve(sound: &mut impl Sound, device: &mut impl Device, asked: &Asked<'_>, answer: &mut [u8]) -> Result<usize, Bad> {
    let to = &mut Writer::new(answer);
    put_reply(to, Ok(()));
    let rest = asked.rest;
    match asked.what {
        What::Play | What::PlayNext => {
            let (tune, mut notes) = (rest.open::<Tune<'_>>()?, [Note::rest(0); NOTES]);
            let count = notes.iter_mut().zip(tune.notes()).map(|(place, note)| *place = note).count();
            let notes = &notes[..count];
            let took = if asked.what == What::Play { sound.play(notes) } else { sound.add(notes) };
            // There are never more notes than that.
            to.put(took as u8);
        }
        What::Stream => to.put(sound.stream(asked.at)),
        What::Silence => {
            sound.stop();
            to.put(false);
        }
        What::Light => device.light(rest.open()?),
        What::Blink => {
            let mut from = rest.reader();
            let (color, milliseconds) = (from.take::<Rgb>()?, from.take()?);
            from.finish()?;
            device.blink(color, milliseconds);
        }
        What::Backlight => device.backlight(rest.open::<Option<u8>>()?.map(|percent| percent.min(100))),
        What::Tell => device.did(rest.open()?),
        // There are never more of them than that.
        What::Vibrate => to.put(device.vibrate(rest.open::<Beats>()?.as_slice()) as u8),
        What::RandomBytes => {
            let count = asked.most.min(REQUEST as u16 / 2);
            let are_there = to.try_to(|to| {
                to.put(true);
                to.put(count);
                let mut given = Ok(());
                to.fill(|room| {
                    given = device.random_bytes(&mut room[..count.into()]);
                    count.into()
                });
                if given.is_err() {
                    to.refuse();
                }
            });
            if !are_there {
                to.put(false);
            }
        }
        What::Fact => to.put(device.fact(rest.open()?).as_ref().map(Line::as_str)),
        What::BatteryDetails => to.put(device.battery_details()),
        What::Modules => to.put(device.modules()),
        What::Log => {
            let mut from = rest.reader();
            let (level, text) = (from.take::<LogLevel>()?, from.take::<&str>()?);
            from.finish()?;
            // The app asked for this before, unless it does as it likes.
            if device.log_level().is_some_and(|most| level <= most) {
                log(device, level, Text::of(text));
            }
        }
        What::LogLevel => to.put(device.log_level()),
        What::Micros => to.put(device.micros()),
        What::OwnKey => {
            let key = device.own_key();
            to.put(key.err());
            to.raw(&key.unwrap_or_default());
        }
        _ => return Err(Bad),
    }
    Ok(to.length())
}

/// Letters that a terminal takes for an order, or for the start of another line, are not the app's to send there.
fn log(device: &mut impl Device, level: LogLevel, text: Text<LONGEST_LOG>) {
    let mut line = Text::<LONGEST_LOG>::EMPTY;
    text.as_str().chars().all(|letter| line.push(if letter.is_control() { ' ' } else { letter }));
    device.log(level, line.as_str());
}

/// The same with a key inside the chip, in the place where the app finds its blocks again.
fn crypt(here: Stand<'_>, slots: &mut impl Slots, asked: &Asked<'_>, answer: &mut [u8]) -> Result<usize, Bad> {
    let mut from = asked.rest.reader();
    let (slot, crypt, start) = (from.take()?, from.take::<Crypt>()?, from.take::<Block>()?);
    let blocks = from.take::<&[u8]>()?;
    from.finish()?;
    // It went well so far, and so did this.
    let (said, room) = answer.split_at_mut(2);
    let (room, rest) = room.get_mut(..blocks.len()).ok_or(Bad)?.as_chunks_mut();
    if room.len() > BLOCKS || !rest.is_empty() {
        return Err(Bad);
    }
    room.as_flattened_mut().copy_from_slice(blocks);
    let done = match SLOTS.contains(&slot) {
        true => here.wait(slots.work(slot, crypt, &start, room)).unwrap_or(Err(NoKey::Silent)),
        false => Err(NoKey::Empty),
    };
    said.fill(0);
    let Err(why) = done else { return Ok(2 + blocks.len()) };
    let mut to = Writer::new(answer);
    put_reply(&mut to, Ok(()));
    to.put(Some(why));
    Ok(to.length())
}
