// SPDX-License-Identifier: GPL-3.0-only

//! What is the same on every screen: what Back does when it is held, the quick panel, the lock, the signals, and which
//! touches count. A screen cannot forget any of it, because it does not do it: it says what it is like, in a
//! [`Nature`](crate::Nature), and only gets the touches that are meant for it. What each rule is for is in
//! docs/design/shell.md.

use core::{cell::RefCell, mem::MaybeUninit};
use oxiflipper_design::{
    Action, Begins, Canvas, Color, Content, Cue, Detail, Display, Fit, Frame, Icon, Key, Line, List, Meaning, Moment,
    Motion, NamesRead, Needs, Pattern, Picture, Row, Signal, Takes, Touch, Trail, Turn, View, leap,
    system::{self, ASKING, CLOSING, COMMAND, START},
    theme::Theme,
};
use oxiflipper_packed::{Letters, Room};
use oxiflipper_protocol::{
    KeptDetail, REFUSED_FOR,
    oxi::{Effect, ProblemCode},
};

use crate::{
    app::{App, Change, Device, End, Says, Wish},
    area::{Spot, Wrong},
    beside::{Beside, Marks},
    condition::Condition,
    favorites::Favorites,
    fingers::{Fingers, Later},
    guards::{ASKED, SETTLE},
    guests::Guests,
    lock::{self, Did, Locked, Tries},
    look::Digest,
    opening::{self, Opening, Problem, Said},
    options::Number,
    own::{self, Own},
    sdcard::SdCard,
    settings::{Lock, Settings},
    shown::{Eye, Known, Notice, Painter, Seen, Shown},
    system::DEEPEST_CHAIN,
    words::Voice,
    work::{By, Order, Permit, Place, Program, Told, Work, is_same, needs_permit},
};

mod agent;
mod behind;
mod doer;
mod feel;
mod home;
mod job;
mod kept;
mod lent;
mod locked;
mod meeting;
mod over;
mod pace;
mod passing;
mod shows;
mod side;
mod terminal;
mod typing;
mod whose;

pub use doer::Waited;
pub use kept::Unchanged;
use lent::Lent;
pub use lent::{LENT_PICTURE, LentPicture};
use locked::Keeper;
use over::Answered;
pub use over::Lets;
use passing::Passing;
use shows::Felt;
use side::{Moved, Side};
use whose::Askers;

/// The area that the quick panel opens.
const SETTINGS: &str = "settings";
/// The one that [`Shell::welcome`] opens.
const FIRST_START: &str = "home.start";
/// What an update brought, over the first screen. It is as that one while there is nothing.
const NEWS: &str = "home.news";
/// The place of the second use of OK in what the keys do.
const HELD: usize = Key::ALL.len();
/// The mark of a held action goes away and comes back this often after a tap, in milliseconds.
const BLINK: u32 = 160;
/// How long the light of the display stays on after the last key, in milliseconds.
const LIT: u32 = 30_000;
/// How long the lock waits before it calls the person again for the same, in milliseconds.
const ALONE: u32 = 5 * 60_000;
/// How long the picture says that a program did something, in milliseconds.
const ACTED: u32 = 2_000;
/// Under a question there may be work, and that in each area that can be open, and on the first screen.
const DEEPEST: usize = 2 * (DEEPEST_CHAIN + 1);

/// What the lock calls the person for, from less to more.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Call {
    Nothing,
    News,
    Answer,
}

#[derive(Clone, Copy)]
enum Quick {
    Lock,
    /// It was on when the panel opened. The row stays, so that what the next press is for does not change.
    Beside(Beside),
    Sound,
    Volume,
    Turn,
    Light,
    Settings,
    Bluetooth,
    Close,
    Off,
}

impl Quick {
    /// The lock stays the first one, for who does not look, and what goes on comes right after it.
    const ALL: &'static [Self] = &{
        use Quick::{Bluetooth, Close, Light, Lock, Off, Settings, Sound, Turn, Volume};
        const OTHERS: [Quick; 8] = [Sound, Volume, Turn, Light, Settings, Bluetooth, Close, Off];
        let mut rows = [Lock; 1 + Beside::ALL.len() + OTHERS.len()];
        let mut at = 1;
        while at < rows.len() {
            rows[at] = match at.checked_sub(1 + Beside::ALL.len()) {
                Some(other) => OTHERS[other],
                None => Self::Beside(Beside::ALL[at - 1]),
            };
            at += 1;
        }
        rows
    };
}

/// What this device can do of what the quick panel has. Whoever has the hardware says so, and does what the settings say.
#[derive(Clone, Copy, Default, Debug)]
pub struct Has {
    pub volume: bool,
    pub light: bool,
    pub bluetooth: bool,
    /// Whoever says so does it when [`Shell::is_off`] is true.
    pub turn_off: bool,
}

/// What a touch does on the picture that it was meant for.
#[derive(Clone, Copy, Default)]
struct Does {
    /// It does what the picture says OK does.
    is_ok: bool,
    sends: bool,
    commits: bool,
}

/// A work that a touch began and nobody took yet.
struct Pending<W> {
    work: W,
    by: By,
    /// It goes out whole, whatever comes after the touch.
    is_command: bool,
    /// Whoever runs it asked for it, and still ends the job before.
    is_asked_for: bool,
}

/// The last work that was given to whoever runs it, until it says that it is over.
struct Given<W> {
    number: u32,
    work: W,
    /// Where it is wanted. The same can be wanted in two areas, one over the other.
    place: Place,
    by: By,
    is_command: bool,
    /// A program asked for it by the name of the operation.
    is_by_name: bool,
    /// What the job that it is of may do.
    lets: Effect,
    /// How far it said last that it is.
    done: u32,
    /// It was still wanted whenever somebody asked. One that was not is over, also when the same is wanted again.
    is_wanted: bool,
}

/// What the device shows by itself, over everything.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Scene {
    /// It has just started. Any key goes on from there.
    Start,
    /// Up was held while it started, by somebody who forgot the passcode.
    Forgot,
    /// The person turned it off. Nothing comes back from this.
    Off,
}

// In this order, the small ones first: the chip reaches what is near the start with half the code.
#[repr(C)]
pub struct Shell<A: App> {
    /// Something changed since then.
    is_stale: bool,
    /// There is one in `shown`, which is empty before the first.
    has_picture: bool,
    /// Something came by itself, and no key was used since on the screen that shows it.
    is_unseen: bool,
    /// Something that came by itself already put the automatic lock off since then.
    is_delayed: bool,
    /// What is behind it is another screen by now.
    has_news: bool,
    /// It goes on for as long as an arrow is down, and not OK.
    sends_with_arrows: bool,
    /// The screen that the quick panel was to open found no room.
    is_full: bool,
    /// The display does not have it yet.
    is_new: bool,
    starts_again: bool,
    /// A computer or a phone is connected that may act. Whoever has the link says so.
    pub is_linked: bool,
    /// It began in the middle of something, for a picture, so nothing has to do what its screen says.
    is_of_scene: bool,
    pub has: Has,
    /// The person started what is being sent, and nothing ended it.
    allowed: Option<Says>,
    card: Option<SdCard>,
    /// The areas do not know yet how it is.
    card_news: Option<SdCard>,
    /// What somebody did with it just now, and hears of.
    card_moved: Option<Moved>,
    now: u32,
    /// When the last change was.
    changed: u32,
    /// When the screen opened, or last went on by itself.
    began: u32,
    /// When a key was last used, by a finger or a program, or something still went on.
    used: u32,
    drawn: u32,
    /// When the names on the picture became others.
    named: u32,
    /// The number of the screen as programs know it, and what it said then, in short.
    revision: u32,
    /// The last of them that the person was called for.
    called_for: u32,
    /// All settings as they were kept last, in short.
    kept: u32,
    /// The same for the light of the display. Work without an end does not keep it, and what comes while it goes on, or
    /// opens a screen by itself, lights it again.
    lit: Option<u32>,
    /// When a person only tapped OK on what takes a held key.
    tapped: Option<u32>,
    /// When a program last did something.
    acted: Option<u32>,
    /// When the person stopped a program with Back. None does anything for [`REFUSED_FOR`] after that.
    refused: Option<u32>,
    said: Option<u32>,
    /// When somebody last did something that may have changed a setting, until whoever keeps them looked.
    changes: Option<u32>,
    /// Since when it is there.
    scene: Option<(Scene, u32)>,
    panel: Option<usize>,
    /// What the last OK that sent was for, until the person or something else goes on from there.
    sent: Option<Meaning>,
    /// What the lock called the person for, and when.
    called: (Call, u32),
    /// What the person said to the work that goes on.
    answered: Option<Answered>,
    said_to_work: Option<bool>,
    /// What the last touch turns on or off.
    turns: Option<(Beside, bool)>,
    /// What an area said with the last touch, until that is over.
    wish: Option<Wish>,
    said_to_opening: Option<Said>,
    /// The long names that the person read to the end. They go by again after the panel or the lock.
    names_read: NamesRead,
    pub home: A::Home,
    fingers: Fingers,
    /// What came by itself.
    guests: Guests,
    keeper: Keeper,
    /// What the screen says, and since when.
    saying: Option<(Pattern, u32)>,
    /// What is said once over it.
    once: Option<(Pattern, u32)>,
    /// What has just begun to be said.
    started: Option<Pattern>,
    /// What comes after the last work, of the same job.
    rest: Option<job::Rest>,
    /// A program has the display.
    lent: Option<Lent<A::Picture>>,
    given: Option<Given<A::Work>>,
    pending: Option<Pending<A::Work>>,
    /// What a key did whose screen is not there yet.
    awaited: Option<doer::Awaited>,
    /// What a program asked for, which waits for the same.
    asked_for: Option<doer::AskedFor>,
    askers: Askers,
    /// What the command line on the cable does, or did a moment ago.
    typed: Option<terminal::Typed>,
    /// The one that did.
    program: Program,
    locked: Option<Locked>,
    /// A mod is on its way, or did not open.
    opening: Option<Opening>,
    /// What was on as the panel opened.
    has_row: [bool; Beside::ALL.len()],
    sides: [Side<A::Work>; Beside::ALL.len()],
    /// The [`Shell::marks`] on it.
    marked: ([bool; 6], Option<Key>),
    /// Where things were on it, for the next one to go on from there.
    trail: RefCell<Trail>,
    /// As it was at the last look.
    power: Option<feel::Power>,
    pub condition: Option<Condition>,
    /// What the last work without a screen found, and its number.
    gave: Option<(u32, A::Found)>,
    /// For the program that asked for what went wrong.
    detail: KeptDetail,
    app: A,
    /// See [`Shell::wear`].
    theme: Option<Theme<'static>>,
    pub settings: Settings,
    pub favorites: Favorites,
    /// How the display gets to it from the one before.
    passing: Passing,
    /// The picture that the person sees once it is at rest, and when it was drawn.
    shown: Frame,
}

/// Something that happens in the app. The shell has one piece of code for all of them.
type Event<'a, A> = &'a mut dyn FnMut(&mut A, &mut Device<'_>) -> Change;

/// An [`Event`] of what takes what it needs with it, and so happens only once.
fn once<A>(event: impl FnOnce(&mut A, &mut Device<'_>) -> Change) -> impl FnMut(&mut A, &mut Device<'_>) -> Change {
    let mut event = Some(event);
    move |app, device| event.take().map_or(Change::Stay, |event| event(app, device))
}

impl<A: App> Shell<A> {
    pub fn new(app: A, settings: Settings) -> Self {
        Self::begun(app, settings, 0)
    }

    /// The same, by a clock that did not begin with the shell.
    pub fn begun(mut app: A, settings: Settings, now: u32) -> Self {
        let home = app.at_home();
        let mut shell = Self::closed(app, home, settings.turn, now);
        shell.settings = settings;
        shell.first_look();
        shell
    }

    /// The same where there is no room on the stack for one that is moved to its place. The app is made in there too.
    pub fn new_in(place: &mut MaybeUninit<Self>, app: impl FnOnce() -> A, settings: Settings) -> &mut Self {
        let shell = Self::make_in(place, app, settings);
        shell.first_look();
        shell
    }

    /// The app opens its first screen, and what the person has at home gets its place, before the shell is on the stack. The
    /// app is no longer there when this is over.
    #[inline(never)]
    fn make_in(place: &mut MaybeUninit<Self>, app: impl FnOnce() -> A, settings: Settings) -> &mut Self {
        let mut app = app();
        let home = app.at_home();
        Self::put_in(place, app, home, settings)
    }

    /// What this takes on the stack is free again before the shell does anything. The settings come after the rest, or they
    /// are in there twice on their way: 2.5 KB, as `cargo budget` counts it.
    #[inline(never)]
    fn put_in(place: &mut MaybeUninit<Self>, app: A, home: A::Home, settings: Settings) -> &mut Self {
        let shell = place.write(Self::closed(app, home, settings.turn, 0));
        shell.settings = settings;
        shell
    }

    /// For the pictures of the documentation and the checks that go over all of them: with a scene in it, which may be of
    /// something that sends. The person said yes to that, and nothing begins, because no key did it.
    pub fn of_scene(mut app: A, settings: Settings) -> Self {
        let home = app.at_home();
        let mut shell = Self::closed(app, home, settings.turn, 0);
        shell.settings = settings;
        shell.is_of_scene = true;
        shell.kept = shell.settings_in_short();
        shell.follow_touch(Change::Opened, true);
        shell
    }

    /// Whoever asks puts the settings in after this.
    #[inline]
    fn closed(app: A, home: A::Home, turn: Turn, now: u32) -> Self {
        Self {
            app,
            passing: Passing::new(turn),
            settings: Settings::default(),
            theme: None,
            favorites: Favorites::default(),
            home,
            condition: None,
            is_linked: false,
            has: Has::default(),
            scene: None,
            fingers: Fingers::new(),
            now,
            changed: now,
            began: now,
            used: now,
            lit: Some(now),
            tapped: None,
            named: now,
            allowed: None,
            rest: None,
            sends_with_arrows: false,
            pending: None,
            awaited: None,
            asked_for: None,
            given: None,
            askers: Askers::NONE,
            acted: None,
            typed: None,
            program: Program::default(),
            refused: None,
            revision: 0,
            said: None,
            is_delayed: false,
            panel: None,
            locked: None,
            keeper: Keeper::default(),
            opening: None,
            lent: None,
            said_to_opening: None,
            saying: None,
            once: None,
            started: None,
            is_unseen: false,
            called: (Call::Nothing, now),
            sent: None,
            names_read: NamesRead::NONE,
            shown: Frame::new(),
            drawn: now,
            trail: RefCell::default(),
            marked: ([false; 6], None),
            is_stale: true,
            has_picture: false,
            is_new: false,
            guests: Guests::default(),
            has_news: false,
            called_for: 0,
            answered: None,
            wish: None,
            said_to_work: None,
            turns: None,
            detail: KeptDetail::default(),
            sides: [const { Side::NONE }; _],
            has_row: [false; _],
            gave: None,
            card: None,
            card_news: None,
            card_moved: None,
            is_full: false,
            starts_again: false,
            changes: None,
            kept: 0,
            is_of_scene: false,
            power: None,
        }
    }

    fn first_look(&mut self) {
        self.kept = self.settings_in_short();
        self.follow(Change::Opened);
    }

    /// The device was off, or an update restarted it. Its first screen comes when the picture of the start is over, and
    /// under a passcode it is still locked: turning it off and on again opens nothing.
    pub fn start_up(&mut self, now: u32) {
        (self.now, self.used, self.lit) = (now, now, Some(now));
        self.is_unseen = true;
        self.panel = None;
        let is_locked = self.settings.was_locked || self.settings.code.is_some() && self.settings.lock.at_start;
        if is_locked || self.keeper.stays_locked() {
            self.cover(true);
            self.show_the_erasing();
        }
        self.scene = Some((Scene::Start, now));
        self.is_stale = true;
        self.cue(Cue::Start);
    }

    /// Up was down while it started: the only way to a passcode that nobody remembers. It asks before the picture of the
    /// start, and takes nothing else away. Whoever reads the keys says it, because no other key and no program gets here.
    /// It is the key that is Up as the person holds the device, `settings.turn.pressed(Key::Up)`, as every text says.
    pub fn ask_to_forget(&mut self, now: u32) {
        // To forget it opens the device, and half of it is erased. One that cannot be read is not here to be forgotten.
        if self.settings.code.is_some() && !self.keeper.is_erasing() {
            (self.now, self.scene, self.is_stale) = (now, Some((Scene::Forgot, now)), true);
            (self.saying, self.started) = (Some((ASKING, now)), Some(ASKING));
            self.fingers.guards.wait(Key::Ok, ASKED, now);
        }
    }

    fn answer_forgot(&mut self, touch: Touch, is_ok: bool) {
        // The hand that held Up did not read it yet.
        if is_ok && !self.fingers.is_down(Key::Up) {
            (self.settings.code, self.settings.tries, self.settings.was_locked) = (None, Tries::default(), false);
            self.locked = None;
        } else if !matches!(touch, Touch::Press(Key::Back) | Touch::Hold(Key::Back)) {
            return;
        }
        (self.scene, self.saying) = (Some((Scene::Start, self.now)), None);
    }

    /// The first start goes on where the person left it, and after that this is where they hear of an update. Whoever
    /// keeps the settings says it once they are back.
    pub fn welcome(&mut self) {
        let is_over = self.settings.home.start == Number::near(i32::MAX);
        // Whoever opened something already did not wait for news.
        if is_over && self.app.place() != Place::default() {
            return;
        }
        let screen = if is_over { NEWS } else { FIRST_START };
        if self.with(|app, device| app.go(&Spot::new(screen), device)).is_ok() {
            self.follow(Change::Opened);
        }
    }

    /// A mod with this name opens. Nothing goes on behind that, and Back stops it: see [`Shell::said`].
    pub fn opens(&mut self, name: Line) {
        self.quiet();
        (self.opening, self.said_to_opening) = (Some(Opening::new(name)), None);
        (self.changed, self.is_stale) = (self.now, true);
    }

    /// It is there, or whoever opened it does not want it any more.
    pub fn has_opened(&mut self) {
        if self.opening.take().is_some() {
            self.passing.goes(Change::Opened);
            if self.is_covered() {
                self.is_stale = true;
            } else {
                self.uncover();
            }
        }
    }

    /// It did not open, or broke later.
    pub fn did_not_open(&mut self, name: Line, problem: Problem) {
        if self.opening.is_none() {
            self.opens(name);
        }
        if let Some(opening) = &mut self.opening {
            opening.fails(problem);
        }
        self.passing.goes(Change::Opened);
        (self.changed, self.is_stale) = (self.now, true);
        self.say_once(Some(Signal::Failed.pattern()));
        self.settle();
    }

    /// What the person chose there, once. Anything but [`Said::Stop`] comes after [`Shell::did_not_open`].
    pub fn said(&mut self) -> Option<Said> {
        self.said_to_opening.take()
    }

    pub(crate) fn known<'a>(&'a self, room: &'a dyn Room) -> Known<'a> {
        let voice = Voice::new(self.settings.language, room);
        Known { condition: self.condition.as_ref(), card: self.card, goes: self.goes(), voice, home: &self.home }
    }

    /// Does something in the app, with what it may change of the device.
    fn with<T>(&mut self, act: impl FnOnce(&mut A, &mut Device<'_>) -> T) -> T {
        let (app, mut device) = self.apart();
        act(app, &mut device)
    }

    /// It is there once, and not in each [`Shell::with`].
    #[inline(never)]
    fn apart(&mut self) -> (&mut A, Device<'_>) {
        let (goes, card, taken) = (self.goes(), self.card, self.kept_from_program());
        let Self { app, settings, favorites, home, condition, now, wish, said_to_work, turns, detail, .. } = self;
        let (condition, now, lets) = (condition.as_ref(), *now, said_to_work);
        (app, Device { settings, favorites, home, condition, card, now, wish, lets, turns, detail, goes, taken })
    }

    /// More about why the last thing that a program asked for did not begin, or its work failed, than the code says. The link
    /// tells it to the program with the problem, so whoever joins them takes it at once, as with [`Shell::found`]. The next
    /// problem does not get it again.
    pub fn take_detail(&mut self) -> KeptDetail {
        core::mem::take(&mut self.detail)
    }

    /// Why something that is answered at once is not done, for [`Shell::take_detail`] to say more about.
    pub fn refuses(&mut self, wrong: Wrong) -> ProblemCode {
        self.with(|_, device| device.refuses(wrong))
    }

    /// Whether there is nothing left to show, so that the power can go.
    pub fn is_off(&self) -> bool {
        self.scene.is_some_and(|(scene, since)| scene == Scene::Off && self.now.wrapping_sub(since) >= CLOSING)
    }

    /// A cable keeps the chip on after the power went, and the display says what to do.
    fn is_kept_on(&self) -> bool {
        self.is_off() && self.condition.as_ref().is_some_and(|condition| condition.has_cable)
    }

    /// Whether the device is to start again, because a key came after that.
    pub const fn starts_again(&self) -> bool {
        self.starts_again
    }

    /// Whether this key, as the person sees it, is not for the screen that is there.
    fn is_for_no_screen(&mut self, key: Key) -> bool {
        match self.scene {
            Some((Scene::Start, _)) => {
                self.end_start();
                // The person did it, so their next key is for what came. It only sends nothing yet: they may have
                // tapped twice.
                if !self.is_covered() && self.screen_says() != Says::Asking {
                    self.fingers.guards.listen();
                    self.keep_from_a_second_tap(key, SETTLE);
                }
                // Nobody presses Back to look at the lock.
                return key != Key::Back || !self.is_covered();
            }
            Some((Scene::Forgot, _)) => return false,
            Some((Scene::Off, _)) => self.starts_again |= self.is_kept_on(),
            None => return !self.is_covered() && self.screen_says() == Says::Critical,
        }
        true
    }

    fn end_start(&mut self) {
        self.scene = None;
        if self.is_covered() {
            self.is_stale = true;
        } else {
            self.uncover();
        }
    }

    /// A key goes down. It is named as it is on the device, in landscape.
    #[inline(never)]
    pub fn down(&mut self, key: Key, now: u32) {
        self.now = now;
        self.check_pending();
        // Once the finger is on it, nothing goes on that a program could be seen to do, and nothing opens.
        let is_spent = key == Key::Back && (self.stop_program() || self.stop_opening());
        self.comes_before_program();
        let meant = self.fingers.touch(key, self.settings.turn, now);
        if self.press_lent(key) {
            return;
        }
        if matches!(key, Key::Ok | Key::Back) {
            // The person does not wait for what is left of the keys before.
            self.fingers.forget();
        } else if self.is_under_ok() || self.fingers.has_more() {
            // As with any tap that does not count, the next one waits.
            if self.shown.commits(meant) {
                self.fingers.guards.wait(meant, SETTLE, now);
            }
            self.light_with(meant);
            return self.fingers.keep(key, self.meanings()[meant as usize]);
        }
        self.press(key, meant, is_spent);
    }

    /// `is_spent` is whether the key already did what it is there for, so that only holding it does more.
    fn press(&mut self, key: Key, meant: Key, is_spent: bool) {
        let now = self.now;
        let is_way_out = self.fingers.keys.touch(meant);
        if self.is_for_no_screen(meant) {
            self.lit = Some(now);
            return;
        }
        // A hold is for the picture that is there as it begins.
        self.catch_up();
        // Whatever it is on, the person is back.
        self.is_delayed = false;
        self.is_unseen &= self.is_covered() || self.is_locked();
        self.saying.take_if(|(pattern, _)| *pattern == Signal::Attention.pattern());
        let is_dark = !self.is_awake();
        self.light_with(meant);
        let (before, held) = (self.shown.meaning(meant), self.shown.held());
        let holds_arrows = self.shown.holds_arrows();
        if is_dark && self.is_awake() {
            self.fingers.guards.wake(now);
        }
        if is_dark && self.only_lights(meant) {
            return;
        }
        let commits = self.shown.commits(meant);
        if is_way_out && (commits || before.is_some_and(|before| before.sends)) {
            self.fingers.guards.wait(meant, SETTLE, now);
        }
        let begins = match self.fingers.guards.begin(meant, before, commits, now) {
            Some(_) if is_spent => Some(Begins::OnlyHeld),
            // However the work came, to stop it is always safe, and what comes after it may not be.
            Some(Begins::OnlyHeld) if !self.is_covered() && self.screen_says().is_at_work() => Some(Begins::Pressed),
            begins => begins,
        };
        let begins = match meant {
            Key::Ok => self.fingers.guards.begin_held(held, begins),
            Key::Back => begins,
            _ if holds_arrows && begins == Some(Begins::Pressed) => Some(Begins::PressedOrHeld),
            _ => begins,
        };
        let touch = begins.and_then(|begins| self.fingers.keys.down(key, self.settings.turn, begins, now));
        self.take(touch);
        self.end_with_the_key();
        // This key was pressed after the one that it ended, for what that one brings. A hold is not: the person has to
        // see what it does before the key goes down.
        if touch.is_some() {
            self.draw_what_changed();
            if meant == Key::Ok
                && let Some(after) = self.shown.meaning(meant)
                && after.takes == Takes::Hold
                && Some(after) != before
            {
                self.fingers.keys.let_go();
            }
        } else {
            // What it is on its way to shows at once that it is.
            self.is_stale = true;
        }
    }

    /// Whether an arrow may only be touched by the thumb on OK. Only Back ends what a held OK sends, and only Back is
    /// the way out of what it is about to do. What it does as it comes up is another matter: there every key is the way
    /// out.
    fn is_under_ok(&self) -> bool {
        self.fingers.is_ok_on_its_way() || self.fingers.is_down(Key::Ok) && self.is_sending()
    }

    /// Whether OK sends for as long as it is down, or will as soon as that is no tap.
    fn is_sending(&self) -> bool {
        self.fingers.guards.is_resting() || !self.is_covered() && self.screen_says() == Says::SendingWhileHeld
    }

    /// Who only wants to see what goes on does not end it. Back does, at once: it is there to stop things. What cannot
    /// be taken back waits, too: see [`Guards::wake`](crate::guards::Guards::wake).
    fn only_lights(&self, key: Key) -> bool {
        let nature = self.nature();
        let sends = || self.shown.meaning(key).is_some_and(|meaning| meaning.sends);
        !self.is_covered()
            && match key {
                Key::Back => false,
                Key::Ok => nature.is_at_work() && !sends(),
                _ => nature.goes_on(),
            }
    }

    /// In a pocket keys go down by themselves, so a locked device only lights with Back, and for the rest of the
    /// passcode.
    fn light_with(&mut self, key: Key) {
        if key == Key::Back || self.is_ringing() || self.locked.as_ref().is_none_or(Locked::is_asking) {
            self.lit = Some(self.now);
            self.called = (Call::Nothing, self.now);
        }
    }

    /// A key or a letter came from a computer, whatever comes of it. No pocket types, so it lights a locked device too.
    pub fn typed(&mut self, now: u32) {
        self.now = now;
        // Who pressed Back wants to be rid of the program, and it does not keep the device on by trying again.
        if self.refused.is_none() {
            (self.used, self.lit) = (now, Some(now));
        }
    }

    /// For how long nobody used the device, and nothing went on, in milliseconds.
    pub fn unused_for(&self) -> u32 {
        self.now.wrapping_sub(self.used)
    }

    /// A key that stays down is no tap, so what it does on the picture that came begins now.
    fn begin_after_a_rest(&mut self) {
        if !self.fingers.guards.has_rested(self.now) {
            return;
        }
        self.catch_up();
        if self.is_as_it_began(Touch::Press(Key::Ok)) {
            let touch = self.fingers.keys.down(Key::Ok, self.settings.turn, Begins::Held, self.now);
            self.take(touch);
        }
    }

    #[inline(never)]
    pub fn up(&mut self, key: Key, now: u32) {
        (self.now, self.used) = (now, now);
        self.lift_lent(key);
        self.check_pending();
        let is_dark = !self.is_awake();
        self.light_with(key);
        if is_dark && self.is_awake() {
            self.fingers.guards.wake(now);
        }
        if key != Key::Ok && self.fingers.is_down(Key::Ok) && self.is_sending() {
            // What comes up while OK sends was only touched.
            self.fingers.forget();
        }
        let touch = self.fingers.lift(key, now);
        self.lets_go_of_what_opens();
        self.take(touch);
        self.end_with_the_key();
    }

    /// The next of the keys that went down before OK was up. After a tap it counts on what OK brought, unless it would
    /// do something there that the person did not see. What cannot be taken back needs a press of its own.
    fn go_on_with_the_thumb(&mut self) {
        let Some(Later { key, meaning, is_up }) = self.fingers.next() else { return };
        self.refresh();
        let meant = self.settings.turn.key(key);
        if self.meanings()[meant as usize].is_none_or(|means| Some(means) == meaning && !means.commits) {
            self.press(key, meant, false);
            if is_up {
                // An arrow only says something as it comes up when it can also be held.
                let touch = self.fingers.keys.up(key);
                self.take(touch);
                self.end_with_the_key();
            }
        }
    }

    /// Whether the key is down that sends for as long as it is. The thumb on OK touches the arrows, too, so OK and an arrow
    /// are never the same.
    fn is_its_key_down(&self) -> bool {
        if self.sends_with_arrows { self.fingers.is_arrow_down() } else { self.fingers.is_down(Key::Ok) }
    }

    /// The screen did not hear that the key is up when something came in between.
    fn end_with_the_key(&mut self) {
        if !self.is_its_key_down() && self.screen_says() == Says::SendingWhileHeld {
            let change = self.with(A::stop);
            self.follow(change);
        }
    }

    /// What sends, writes or erases only begins with a touch. A screen that is at it with nothing that does it, and nothing
    /// that waits to, would say so for ever: Back was down when it was to begin, for one.
    fn end_what_nobody_may_begin(&mut self) {
        let is_stuck = !self.is_of_scene
            && !self.is_covered()
            && !self.is_stopping()
            && self.pending.is_none()
            && self.area_says().is_at_work()
            && self.app.work().is_some_and(|work| {
                needs_permit(&work)
                    && (work.effect() != Effect::Sends || self.area_says().is_sending() && self.allowed.is_none())
                    && !self.is_going(&work)
                    && self.rest_with(&work).is_none()
            });
        if is_stuck {
            self.stop_here();
        }
    }

    /// Call it after everything else that is told here, and again after [`Shell::rests_for`], with a clock that may go
    /// round.
    #[inline(never)]
    pub fn tick(&mut self, now: u32) {
        let before = core::mem::replace(&mut self.now, now);
        self.check_pending();
        self.forget_what_came();
        self.settings.tries.tick(now);
        let was_acting = self.is_acting();
        self.acted = self.acted.filter(|since| now.wrapping_sub(*since) < ACTED);
        self.forget_typed();
        self.is_stale |= was_acting != self.is_acting();
        self.refused = self.refused.filter(|since| now.wrapping_sub(*since) < REFUSED_FOR);
        let touch = self.fingers.keys.tick(now);
        self.take(touch);
        self.end_with_the_key();
        match touch {
            // Now it is no tap any more.
            Some(Touch::Hold(Key::Ok)) => self.fingers.forget(),
            Some(_) => {}
            None => self.go_on_with_the_thumb(),
        }
        self.begin_after_a_rest();
        match self.scene {
            Some((Scene::Start, since)) if now.wrapping_sub(since) >= START => self.end_start(),
            Some(_) => (self.used, self.lit) = (now, Some(now)),
            None => {}
        }
        if self.works_locked() {
            self.go_on_locked();
        } else if self.is_in_front() {
            self.go_on();
        }
        self.go_on_lent();
        // The last screen may have ended by itself, and the one under it is on again.
        self.end_what_nobody_may_begin();
        self.receive();
        self.tell_of_card();
        self.feel_power();
        self.fingers.guards.tick(now);
        let nature = self.app.nature();
        let is_used = touch.is_some() || self.fingers.keys.is_down();
        let [is_at_work, is_awaited, stays_open] =
            [nature.is_at_work(), nature.is_awaited, nature.stays_open].map(|is| is && !self.is_covered());
        // What goes on keeps the device open. The light is for a person who looks at it.
        let listens_locked = self.works_locked() && self.listens_for_person();
        let goes_on = self.is_typed_going_on() || listens_locked;
        if is_used || is_at_work || is_awaited || stays_open || goes_on {
            self.used = now;
        }
        if (is_used || is_awaited) && self.locked.is_none() {
            self.lit = Some(now);
        }
        // The clock goes round, and no light comes back with it.
        self.lit = self.lit.filter(|_| self.is_awake());
        let is_on = |(pattern, since): &(Pattern, u32)| now.wrapping_sub(*since) < pattern.length();
        self.once.take_if(|once| !is_on(once));
        self.saying.take_if(|saying| !saying.0.lasts() && !is_on(saying));
        // What insists is felt and heard again with each round of its light.
        if let Some((pattern, since)) = &self.saying
            && pattern.insists
        {
            let round = |at: u32| at.wrapping_sub(*since) / pattern.length().max(1);
            if round(now) > round(before) {
                self.started = Some(*pattern);
            }
        }
        let Lock { after, waits_for_link, .. } = self.settings.lock;
        let after = after.milliseconds().filter(|_| !(waits_for_link && self.is_linked));
        let is_late = after.is_some_and(|after| self.unused_for() >= after);
        let after = self.settings.dolphin.angrier_after.seconds().filter(|_| !self.settings.dolphin.always_happy);
        self.home.dolphin.passes(after, self.condition.as_ref().map_or(0, |condition| condition.clock));
        if let Some(locked) = &mut self.locked {
            self.is_stale |= locked.stops_refusing(now);
            if locked.tick(&self.settings.tries, now) {
                (self.lit, self.is_stale) = (None, true);
            }
        } else if is_late {
            self.lock_by_itself();
        }
        if self.scene.is_none() && nature.off_after.is_some_and(|after| now.wrapping_sub(self.used) >= after) {
            self.turn_off();
        }
    }

    /// From here on, in the letters and with the icons of this theme, or in ours. What a key does stays the same. Where
    /// the theme lies may only change after the next call of this one.
    pub fn wear(&mut self, theme: Option<Theme<'static>>) {
        self.theme = theme;
        self.is_stale = true;
    }

    /// Whether [`Shell::show_on`] could have another one. Whoever has to wait for the display asks this before, and goes
    /// on with the keys meanwhile.
    pub fn is_due(&self) -> bool {
        self.is_new || self.is_old() || self.is_step_due()
    }

    /// Whether what is there may no longer be so.
    fn is_old(&self) -> bool {
        self.stays_for().is_none() && (self.is_stale || self.is_picture_due() || self.marks() != self.marked)
    }

    /// Shows the picture, or the next step of the way to it. Says whether the display had another one. It is the same
    /// display each time, because that way goes on from what is there.
    pub fn show_on(&mut self, display: &mut dyn Display) -> bool {
        if self.is_old() {
            self.look_again();
        }
        self.pass_on(display)
    }

    /// Whether Back is down where it stops the work, so that it is over as soon as the key is up, or was held. The work
    /// does not get to its next screen in between, and least of all to what is [`Says::Critical`]. When an event brings
    /// that, whoever has it asks here first.
    pub fn is_stopping(&self) -> bool {
        let nature = self.nature();
        !self.is_covered()
            && nature.says != Says::Critical
            && nature.goes_on()
            && self.fingers.guards.is_down(Key::Back)
    }

    /// The time that it was told last.
    pub const fn now(&self) -> u32 {
        self.now
    }

    /// What it runs. Only [`Shell::happened`] changes it from outside.
    pub fn app(&self) -> &A {
        &self.app
    }

    /// The color of the light right now.
    pub fn light(&self) -> Option<Color> {
        let is_lit = |(pattern, since): &(Pattern, u32)| pattern.is_lit(self.now.wrapping_sub(*since));
        self.says_now().filter(is_lit).map(|(pattern, _)| pattern.color)
    }

    /// Whether the light of the display is on. A key lights it and does what it says, because the picture is there
    /// without the light too. What an [`Action::commits`] does waits until there was time to see it. While something
    /// goes on, an arrow only lights it, and so does OK unless it sends.
    ///
    /// With an alarm it goes on and off, so that it is seen from across the room.
    pub fn is_lit(&self) -> bool {
        let is_off =
            |(pattern, since): (Pattern, u32)| pattern.insists && !pattern.is_lit(self.now.wrapping_sub(since));
        self.is_awake() && !self.saying.is_some_and(is_off)
    }

    fn is_awake(&self) -> bool {
        self.lit.is_some_and(|since| self.now.wrapping_sub(since) < LIT)
    }

    /// What to vibrate and to play, once, as it begins. There is nothing in silent mode, except for an alarm.
    pub fn started(&mut self) -> Option<Pattern> {
        let started = self.started.take();
        started.filter(|pattern| pattern.insists || self.settings.sound != Some(false) || self.is_ringing())
    }

    /// Whether anything may be sent right now, to a radio, a reader or a computer. [`Shell::wants`] goes by it. What a
    /// screen says is not enough: a touch of the person has to start it, and it is over as soon as anything covers that
    /// screen, something happens to it that is not about the same work, or the key that it needs is up. Back takes it
    /// away as it goes down: who sees the wrong thing being typed does not wait for the key to come up.
    pub fn may_send(&self) -> bool {
        let says = if self.is_meeting() { self.area_says() } else { self.screen_says() };
        let has_key = says != Says::SendingWhileHeld || self.is_its_key_down();
        self.allowed == Some(says) && (!self.is_covered() || self.works_locked()) && !self.is_stopping() && has_key
    }

    /// What to begin now, with what lets it. Whoever runs the work asks after every key, every tick and every event, and
    /// gets each one once. It goes on for as long as [`Shell::wants`] says so, and says what comes of it with
    /// [`Shell::tell`]. The last thing it says is [`Told::Over`], also when nobody wants it any more.
    ///
    /// `begin` gives the job its number. When it cannot begin yet, because another job still ends, it gives none, and
    /// what is to be done waits for as long as its screen says that it is done. The next work of a job that a program asked
    /// for has the number of that job, and `begin` is not asked: see [`Shell::is_unfinished`].
    ///
    /// A work that sends or changes anything only comes from a touch whose picture said so: an [`Action::sends`], a key
    /// whose arrow does the same, or an [`Action::commits`]. What is given for one touch of a remote is one command,
    /// and the next key, or an event that changes the screen, takes it back if nobody took it. What is sent while OK is
    /// down begins with one as well. A command goes out whole, also when nothing wants it any more by then: a gate does
    /// not hear half of a code, however short the tap was.
    pub fn order(&mut self, begin: impl FnOnce(&A::Work) -> Option<u32>) -> Option<Order<A::Work>> {
        if let Some(number) = self.given.as_ref().map(|given| given.number) {
            self.wants(number);
        }
        self.forget_rest();
        let next = match self.pending.take() {
            Some(pending) if pending.is_command => pending,
            // Its value may be another by now.
            Some(pending) if self.is_wanted(&pending.work) => {
                Pending { work: self.app.work().unwrap_or(pending.work), ..pending }
            }
            pending => {
                if pending.is_some() {
                    self.allowed = None;
                }
                let work = self.app.work()?;
                let rest = self.rest_with(&work);
                if needs_permit(&work) && rest.is_none() || !self.is_wanted(&work) || self.is_going(&work) {
                    return None;
                }
                let by = rest.map_or_else(|| self.asker(), |rest| Some(rest.by()))?;
                Pending { work, by, is_command: false, is_asked_for: false }
            }
        };
        let of_program = self.rest_of(&next).and_then(|rest| rest.number());
        match of_program.or_else(|| begin(&next.work)) {
            Some(number) => Some(self.give(number, next)),
            None => {
                self.pending = Some(Pending { is_asked_for: true, ..next });
                None
            }
        }
    }

    /// What this goes on with, when it is not the first work of its job.
    fn rest_of(&self, next: &Pending<A::Work>) -> Option<job::Rest> {
        self.rest_with(&next.work).filter(|rest| !next.is_command && rest.by() == next.by)
    }

    fn give(&mut self, number: u32, pending: Pending<A::Work>) -> Order<A::Work> {
        let rest = self.rest_of(&pending);
        let Pending { work, by, is_command, .. } = pending;
        debug_assert!(by == By::Person || self.refused.is_none(), "the person stopped the program that this is for");
        self.detail = KeptDetail::default();
        // What it brings may be on the screen already, from the time before.
        self.app.begins(&work);
        self.is_stale = true;
        let place = self.app.place();
        self.rest = None;
        let given = Given {
            number,
            work: work.clone(),
            place,
            by,
            is_command,
            is_by_name: rest.is_some_and(|rest| rest.number().is_some()),
            lets: rest.map_or(work.effect(), |rest| rest.lets),
            done: 0,
            is_wanted: true,
        };
        self.given = Some(given);
        let permit = needs_permit(&work).then(|| Permit::new(by, work.effect(), &self.program));
        Order { number, work, by, permit, place, beside: None }
    }

    /// What this job is to go on with, once, when its screen wants another value of the same work by now: see
    /// [`Work::becomes`]. Whoever runs it asks as often as for [`Shell::wants`], and first. The order has the same number,
    /// and a permit of its own, which is for nothing stronger than the first.
    pub fn change(&mut self, number: u32) -> Option<Order<A::Work>> {
        if self.wants_beside(number).is_some() {
            return self.change_beside(number);
        }
        if !self.wants(number) {
            return None;
        }
        let work = self.app.work()?;
        let given = self.given.as_mut().filter(|given| !given.is_command && given.work != work)?;
        given.work = work.clone();
        self.app.changes(&work);
        let permit = needs_permit(&work).then(|| Permit::new(given.by, work.effect(), &self.program));
        Some(Order { number, work, by: given.by, permit, place: given.place, beside: None })
    }

    /// Whether this job is to go on. When it is not, it ends at once, or at the end of the code that is going out. After
    /// a no there is no yes.
    pub fn wants(&mut self, number: u32) -> bool {
        if let Some(is_wanted) = self.wants_beside(number) {
            return is_wanted;
        }
        let given = self.given.as_ref().filter(|given| given.number == number);
        let is_wanted = given.is_some_and(|given| self.is_going_on(given));
        if let Some(given) = self.given.as_mut().filter(|given| given.number == number) {
            given.is_wanted = is_wanted;
        }
        is_wanted
    }

    /// Whether what [nobody wants](Self::wants) any more ends where it is, because the person said no to it. A key that was
    /// only let go leaves the code that goes out whole.
    pub fn ends_at_once(&self) -> bool {
        self.is_locked() || self.fingers.is_down(Key::Back)
    }

    /// Whether the screen that is on wants this done, and nothing keeps it from it.
    fn is_wanted(&self, work: &A::Work) -> bool {
        self.is_there(work) && (work.effect() != Effect::Sends || self.may_send())
    }

    fn is_there(&self, work: &A::Work) -> bool {
        // Back on what came over it, or on what it asks itself, is a no and does not stop it.
        let is_stopping = self.is_stopping() && self.screen_says() != Says::Asking;
        (!self.is_covered() && !self.is_behind() || self.works_locked())
            && !is_stopping
            && self.app.work().is_some_and(|now| is_same(work, &now))
    }

    /// Whether this work of the screen that is on was given, and is not over.
    fn is_going(&self, work: &A::Work) -> bool {
        let is_it = |given: &Given<_>| given.is_wanted && is_same(&given.work, work) && given.place == self.app.place();
        self.given.as_ref().is_some_and(is_it)
    }

    fn is_going_on(&self, given: &Given<A::Work>) -> bool {
        given.is_wanted && given.place == self.app.place() && self.is_wanted(&given.work)
    }

    /// What a job says. It says whether the screen took it. What comes of one that nobody wants any more goes to
    /// nothing, except for how a command ended.
    ///
    /// When a job is over and its screen still wants it, the shell stops it there, as Back would. So no screen says that
    /// something goes on when nothing does, whoever or whatever ended it.
    pub fn tell(&mut self, number: u32, told: Told<A::Found>) -> bool {
        if self.wants_beside(number).is_some() {
            return self.tell_beside(number, told).unwrap_or(false);
        }
        let Some(given) = self.given.as_mut().filter(|given| given.number == number) else { return false };
        if let Told::Progress { done, .. } = told {
            given.done = done;
        }
        let (work, place, is_command, done) = (given.work.clone(), given.place, given.is_command, given.done);
        // Once it is over, nothing says any more that it was there.
        let is_locked = self.works_locked();
        let is_wanted = self.wants(number);
        let is_heard = is_command || is_wanted;
        let is_over = matches!(told, Told::Over(_));
        if is_over {
            let given = self.given.take();
            if let Some(given) = given.filter(|_| !matches!(told, Told::Over(crate::Ending::Failed(_)))) {
                self.leaves_rest(&given);
            }
            self.answered = None;
        }
        if is_heard {
            self.go_on_in(is_locked, &mut once(|app: &mut A, device| app.heard(&work, told, device)));
            self.forget_answer();
            if is_over {
                self.tell_apart(work.effect());
            }
        } else if is_over && self.app.place() == place {
            self.go_on_with(&mut |app, device| app.stopped(&work, done, device));
        }
        self.forget_rest();
        // The mark of a key stays for its time after the command is over, and the same may have begun again since: with a
        // key, or by itself when it needs none.
        let is_mark = is_command && !self.area_says().is_at_work();
        let is_another = self.pending.is_some() || !is_heard && !needs_permit(&work);
        let is_here =
            |shell: &Self| shell.app.place() == place && shell.app.work().is_some_and(|now| is_same(&work, &now));
        if is_over && !is_mark && !is_another && is_here(self) && (is_locked || self.is_wanted(&work)) {
            self.go_on_in(is_locked, &mut A::stop);
            debug_assert!(!is_here(self), "its `stop` leaves {} there", work.name());
        }
        is_heard
    }

    /// A program stops this job, and its screen shows that. It says whether there was anything to stop: a command goes out
    /// whole, what is [`Says::Critical`] goes on to its end, and what nobody wants any more ends by itself.
    pub fn stop(&mut self, number: u32) -> bool {
        if self.wants_beside(number).is_some() {
            return self.stop_beside(number);
        }
        let nature = self.app.nature();
        let is_going = nature.says != Says::Critical
            && self.given.as_ref().is_some_and(|given| {
                given.number == number && (!given.is_command || nature.is_at_work()) && self.is_going_on(given)
            });
        let is_between = self.rest.is_some_and(|rest| rest.number() == Some(number));
        if is_going || is_between {
            self.rest = None;
            self.go_on_with(&mut A::stop);
        }
        is_going || is_between
    }

    /// Takes back what a touch began, unless it is there to stay.
    fn check_pending(&mut self) {
        let Some(pending) = self.pending.take() else { return };
        let is_there = match &pending {
            // Its key allowed it already, and its mark is still there.
            Pending { work, is_command: true, is_asked_for: true, .. } => self.is_there(work),
            Pending { work, .. } => self.is_wanted(work),
        };
        if is_there {
            self.pending = Some(pending);
        } else if !pending.is_command {
            // Back went down before it began, and after a no there is no yes.
            self.allowed = None;
        }
    }

    /// A touch that does this was followed. What it began waits for whoever runs it. `was_there` is whether the touch only
    /// left what the screen wants as it was, or brought back a screen that still has the mark of a key.
    fn begin(&mut self, does: Does, is_command: bool, was_there: bool, by: By) {
        let Some(work) = self.app.work() else { return };
        let is_allowed = match work.effect() {
            // It needs nobody's yes, and comes by itself.
            Effect::Open | Effect::Reads | Effect::Listens => false,
            Effect::Sends => does.sends && (is_command || self.allowed.is_some()),
            _ => does.commits,
        };
        debug_assert!(
            is_allowed || !needs_permit(&work) || was_there,
            "nothing on the picture says that this key does {}, so nobody ever will",
            work.name()
        );
        if is_allowed && (is_command || !self.is_going(&work)) {
            self.app.keeps();
            self.rest = None;
            self.pending = Some(Pending { work, by, is_command, is_asked_for: false });
        } else if !needs_permit(&work) {
            self.begins_before(does, by);
        }
    }

    pub fn is_locked(&self) -> bool {
        self.locked.is_some()
    }

    /// Whether a computer finds the command line on the cable. A locked device has none, unless the person chose that.
    pub fn is_open_to_the_cable(&self) -> bool {
        !self.is_locked() || self.settings.lock.usb
    }

    /// Nothing at all is over the screen.
    #[inline(never)]
    fn is_in_front(&self) -> bool {
        !self.guests.is_on() && !self.is_covered()
    }

    /// The keys answer a notice or a question.
    #[inline(never)]
    fn is_asked(&self) -> bool {
        self.guests.is_on() && !self.is_covered()
    }

    #[inline(never)]
    fn is_covered(&self) -> bool {
        let is_under = self.locked.is_some() || self.opening.is_some();
        let is_lent = self.lent.is_some() && !self.guests.is_on();
        self.panel.is_some() || is_under && !self.is_ringing() || is_lent || self.scene.is_some()
    }

    /// Whatever was going on stops first. The person finds the screen as it was then.
    pub fn lock(&mut self) {
        self.lock_with(false, true);
    }

    /// Nobody was there. A question is not answered by that: it waits, and so does what wants the person back.
    fn lock_by_itself(&mut self) {
        self.lock_with(self.area_says() == Says::Asking, self.settings.lock.asks);
    }

    /// `is_waiting` is whether the person may not have seen what is there. When it `asks`, only the passcode opens it.
    fn lock_with(&mut self, is_waiting: bool, asks: bool) {
        // What it knows stays: how many wrong passcodes there were, and since when none is taken.
        if self.is_locked() || self.scene.is_some() || self.screen_says() == Says::Critical {
            return;
        }
        let goes_on = self.may_go_on_locked() && !self.is_covered() && !self.is_stopping();
        let had_guest = self.guests.is_on();
        self.guests.lock();
        // It came behind the panel, where nothing said so.
        let is_news = self.is_unseen && self.panel.is_some();
        if goes_on {
            self.is_unseen = self.area_says() == Says::Asking;
            if had_guest && !self.guests.is_on() {
                self.follow(Change::Returned);
            }
        } else {
            self.is_unseen |= is_waiting;
            self.quiet();
        }
        self.cover(asks);
        self.darken_behind_the_cover();
        if is_news {
            self.call_back();
        }
    }

    fn cover(&mut self, asks: bool) {
        self.panel = None;
        self.answered = None;
        self.fingers.forget();
        self.locked = Some(Locked::new(self.keeper.opens(self.settings.code.filter(|_| asks))));
        self.settings.was_locked = true;
        self.changes = Some(self.now);
        self.pending = None;
        if !self.lets_programs() {
            self.take_sides_from_program();
            if self.opens_for_program() {
                self.gives_up(ProblemCode::Locked);
            }
        }
        self.takes_leave_from_what_opens();
        self.is_stale = true;
    }

    /// Something happened that no key did: a radio heard something, a computer asks to log in. Behind the panel or the
    /// lock it waits for the person, and no work starts there. The lock says that something waits, and not what.
    ///
    /// It says whether it took the event. It takes none during [`Says::Critical`], because the screen of that work is
    /// all that keeps the person from stopping it, and none while [`Shell::is_stopping`]: that key is for what is
    /// there, and what comes over it would take it away. Whoever has the event keeps it for later, or lets it go when
    /// it is old by then, such as a login.
    #[must_use = "the event may still be there to give again"]
    pub fn happened(&mut self, event: impl FnOnce(&mut A) -> Change) -> bool {
        let is_free = self.screen_says() != Says::Critical && !self.is_stopping();
        if is_free {
            self.went_on(event);
        }
        is_free
    }

    /// The same, for the work that is on the screen itself, and for nothing else: how far it is, and that it failed.
    pub fn went_on(&mut self, event: impl FnOnce(&mut A) -> Change) {
        self.go_on_with(&mut once(|app, _| event(app)));
    }

    /// What a key of the person did, by a program that takes its time to say so. The key is followed as if it was heard at
    /// once, and what they press next is for the picture that it brings.
    pub fn answered(&mut self, event: impl FnOnce(&mut A) -> Change) {
        if self.is_covered() || self.guests.is_on() {
            return self.went_on(event);
        }
        let change = self.with(|app, _| event(app));
        self.take_back(change);
        self.follow(change);
    }

    fn go_on_with(&mut self, event: Event<'_, A>) {
        self.go_on_in(self.works_locked(), event);
    }

    /// `is_locked` is whether it is of the job of a program that goes on behind the lock.
    fn go_on_in(&mut self, is_locked: bool, event: Event<'_, A>) {
        if self.is_in_front() {
            let change = self.change_by_itself(event);
            self.take_back(change);
            if change == Change::Opened {
                // Not even Back was meant for a screen that nobody saw.
                self.settle();
            }
            // The person has the time to see it, but what comes again and again does not keep the device open.
            if change != Change::Stay && !self.is_delayed {
                (self.is_delayed, self.used) = (true, self.now);
            }
            return;
        }
        let (change, is_all) = if is_locked { self.change_locked(event) } else { (self.with(event), false) };
        self.take_back(change);
        if is_all {
            return;
        }
        if self.is_asked() && !self.is_behind() {
            return self.go_on_behind(change);
        }
        if matches!(change, Change::Stay | Change::Progress) {
            return;
        }
        self.is_unseen |= self.is_locked() || change.is_new();
        self.is_stale = true;
        if self.area_says().is_at_work() {
            self.with(A::stop);
        }
        // The person sees the panel, and what came as soon as it closes. A locked device may be out of sight.
        if self.is_locked() && !self.is_ringing() {
            self.call_back();
        }
    }

    /// What a key began and nobody took is not for the screen that came. How another job goes on is no reason to lose it.
    fn take_back(&mut self, change: Change) {
        if !matches!(change, Change::Stay | Change::Progress | Change::Heard(_)) {
            self.take_back_command();
        }
    }

    /// A command is only for its moment. What a screen says to be going on waits for as long as the screen wants it.
    fn take_back_command(&mut self) {
        self.pending = self.pending.take().filter(|pending| !pending.is_command);
    }

    /// Something waits behind the lock, and the person may be away. Whatever comes after it, they are called once until
    /// they press Back, or [`ALONE`] is over, and once more when the first was only news and this one wants an answer.
    /// So nothing that comes again and again keeps a device in a pocket lit.
    fn call_back(&mut self) {
        let nature = self.app.nature();
        let pattern = nature.pattern();
        let lasting = pattern.filter(|pattern| *pattern == Signal::Attention.pattern());
        let since = self.saying.filter(|(pattern, _)| lasting == Some(*pattern)).map_or(self.now, |(_, since)| since);
        self.saying = lasting.map(|pattern| (pattern, since));
        let call = match nature.says {
            _ if !self.is_waiting() => Call::Nothing,
            Says::Asking => Call::Answer,
            _ if lasting.is_some() => Call::Answer,
            _ => Call::News,
        };
        self.call(call, pattern);
    }

    fn call(&mut self, call: Call, pattern: Option<Pattern>) {
        let lasting = pattern.filter(|_| self.saying.is_some());
        let (before, then) = self.called;
        if call == Call::Nothing || self.now.wrapping_sub(then) < ALONE && call <= before {
            return;
        }
        (self.called, self.lit) = ((call, self.now), Some(self.now));
        if lasting.is_some() {
            self.started = pattern;
        } else {
            self.say_once(pattern);
        }
    }

    fn say_once(&mut self, pattern: Option<Pattern>) {
        self.once = pattern.map(|pattern| (pattern, self.now));
        self.started = pattern.or(self.started);
    }

    /// Whether the lock says that something waits.
    fn is_waiting(&self) -> bool {
        self.is_unseen && self.area_says() != Says::Nothing || self.guests.is_waiting()
    }

    /// What OK does, and each arrow that sends or `commits`, in the order of [`Key::ALL`]. At [`HELD`] is what a held OK
    /// does, where that is something else.
    fn meanings(&self) -> [Option<Meaning>; Key::ALL.len() + 1] {
        core::array::from_fn(|at| Key::ALL.get(at).map_or(self.shown.held(), |key| self.shown.meaning(*key)))
    }

    /// The person did not do it, so no key from before may land on something else than it was meant for.
    #[inline(never)]
    fn change_by_itself(&mut self, event: Event<'_, A>) -> Change {
        self.catch_up();
        let was_stopping = self.is_stopping();
        let (before, meant, screen) = (self.screen_says().goes_on(), self.meanings(), self.shown.title());
        let change = self.with(event);
        let is_critical = self.screen_says() == Says::Critical;
        debug_assert!(!was_stopping || !is_critical, "the person is stopping it: see `Shell::is_stopping`");
        if matches!(change, Change::Opened | Change::Progress | Change::Heard(_)) {
            self.lit = Some(self.now);
        }
        let is_on_its_way = self.fingers.keys.is_on_its_way(Key::Ok) || self.fingers.keys.armed().is_some();
        if change == Change::Stay {
            // What a key is about to do is worth a look at the picture even so.
            self.is_stale |= is_on_its_way;
            self.catch_up();
            return change;
        }
        self.is_unseen |= change.is_new();
        self.follow(change);
        self.refresh();
        let means = self.meanings();
        let is_other = means != meant;
        // What cannot be taken back is not done to something that changed under the finger, whatever changed. Only what
        // the screen says to be about something else leaves it alone.
        let is_apart = matches!(change, Change::Progress | Change::Heard(_));
        let is_pending =
            self.takes() == Some(Takes::Hold) || means[HELD].is_some() || self.fingers.keys.armed().is_some();
        if is_other || !is_apart && is_pending {
            self.let_go();
        }
        if !is_apart {
            self.fingers.forget();
        }
        // On another screen every key is for something else, and when the work ends, Back comes to leave instead of
        // stopping it. On the same one only what acts on something is.
        //
        // A gate that did not move is tried again at once, also from the list that comes back after "Sent". What sends
        // or is held says all that it acts on, so it is the same one. "Sent" does not say all that the screen under it
        // did, so there it is also what the person sent just before.
        let [ok, was] = [means, meant].map(|means| means[HELD].or(means[Key::Ok as usize]));
        let ok = ok.filter(|ok| ok.needs != Needs::Nothing);
        let is_sent_again = ok == self.sent && ok.zip(was).is_some_and(|(ok, was)| ok.is_for_the_same(was));
        let is_same_ok = ok.is_some() && (ok == was || is_sent_again) && self.screen_says() != Says::Asking;
        let is_other_key =
            |key: usize| means[key] != meant[key] && !((key == Key::Ok as usize || key == HELD) && is_same_ok);
        let is_other_screen = change.is_new() && ((0..means.len()).any(is_other_key) || self.shown.title() != screen);
        if is_other_screen || self.screen_says().goes_on() != before {
            self.settle_but(is_same_ok.then_some(Key::Ok));
        } else {
            Key::ALL
                .into_iter()
                .filter(|key| is_other_key(*key as usize))
                .for_each(|key| self.fingers.guards.wait(key, SETTLE, self.now));
        }
        if !is_apart {
            self.sent = None;
        }
        change
    }

    fn follow(&mut self, change: Change) {
        self.follow_touch(change, false);
    }

    /// `starts` is whether the person did an [`Action::sends`]. What was there before does not start with it.
    fn follow_touch(&mut self, change: Change, starts: bool) {
        let change = match self.end_what_nobody_asks_for() {
            // It was behind what came over it, which is still what the person sees.
            true if self.guests.is_on() => {
                self.has_news = true;
                change
            }
            true => Change::Returned,
            false => change,
        };
        let nature = self.nature();
        let is_same = matches!(change, Change::Stay | Change::Progress | Change::Heard(_));
        // What the person allowed is this, sent in this way, and nothing that comes after it.
        let starts = starts && change != Change::Returned;
        if !self.is_meeting() {
            self.allowed =
                if starts { Some(nature.says) } else { self.allowed.filter(|says| is_same && *says == nature.says) };
            self.allowed = self.allowed.filter(|_| nature.is_sending());
        }
        if nature.is_sending() && (self.is_let() || self.is_in_what_sends()) {
            self.allowed = Some(nature.says);
        }
        // Only the person starts to send, so it does not begin by itself, or go on after what came over it.
        // What a guest says that a program sends is not of the screen under it.
        if nature.is_sending() && self.allowed.is_none() && !self.guests.is_on() {
            self.with(A::stop);
            self.is_stale = true;
        }
        if change == Change::Stay {
            return;
        }
        self.is_stale = true;
        if change == Change::Progress {
            return;
        }
        if let Change::Heard(signal) = change {
            return self.say_once(Some(signal.pattern()));
        }
        self.changed = self.now;
        // The last line of a name stays for its time, and only what comes next does without it going by.
        let read = self.shown.names_read();
        if !read.is_empty() {
            self.names_read = read;
        }
        if matches!(change, Change::Opened | Change::Returned) {
            self.began = self.now;
            self.fingers.guards.forget(self.now);
            self.passing.goes(change);
        }
        match change {
            Change::Keys => self.fingers.keys.let_go(),
            Change::Corrected => {
                self.settle();
                self.fingers.guards.expect_a_second_tap(Key::Ok, SETTLE, self.now);
            }
            _ => {}
        }
        let nature = self.nature();
        let kept = nature.keeps.map(Signal::pattern);
        let pattern = nature.pattern();
        if nature.says == Says::Asking && matches!(change, Change::Opened | Change::Returned) {
            self.settle();
            self.refresh();
            if self.takes() == Some(Takes::Press) {
                self.fingers.guards.wait(Key::Ok, ASKED, self.now);
            }
        }
        let lasting = pattern.filter(Pattern::lasts).or(kept);
        let current = self.saying.map(|(pattern, _)| pattern);
        if !matches!(change, Change::Opened | Change::Returned) {
            // On the same screen only the light of what is over goes, and that of what begins comes. The finger felt it
            // already.
            self.saying.take_if(|(pattern, _)| pattern.lasts() && lasting != Some(*pattern));
            if (nature.is_at_work() || kept.is_some()) && self.saying.is_none() {
                self.saying = lasting.map(|pattern| (pattern, self.now));
            }
            return;
        }
        // What happened once is not said again on the way back, and is not cut short by it either.
        let is_told = change == Change::Returned && lasting.is_none() && !current.is_some_and(|now| now.lasts());
        // The same work goes on, so its light does not start again.
        let is_going_on = lasting.is_some() && lasting == current;
        if !is_told && !is_going_on {
            let next = if change == Change::Returned { lasting } else { lasting.or(pattern) };
            // What it says is not said under the end of something else.
            self.once.take_if(|_| next.is_some());
            self.saying = next.map(|pattern| (pattern, self.now));
            self.started = next.or(self.started);
        }
        // What this screen says once is said over what stays on.
        if change == Change::Opened && kept.is_some() && pattern != lasting {
            self.say_once(pattern);
        }
    }

    fn take(&mut self, touch: Option<Touch>) {
        if let Some(touch) = touch {
            self.follow_key(touch);
        }
    }

    /// Whether the key does what it did as it went down.
    fn is_as_it_began(&self, touch: Touch) -> bool {
        self.fingers.guards.began_as(touch) == meaning_of(&self.shown, touch)
    }

    fn follow_key(&mut self, touch: Touch) {
        // It went down on the screen before.
        if !self.is_covered() && self.screen_says() == Says::Critical {
            self.is_stale = true;
            return;
        }
        // The picture that the person was looking at decides what OK does.
        self.catch_up();
        let does = Does::of(&self.shown, touch);
        let Does { sends, commits, .. } = does;
        let Some(key) = touch.key() else { return };
        // Ending the key before it may have brought another picture, and nothing that matters is done to that one.
        if self.shown.is_too_soon(touch) || (sends || commits) && !self.is_as_it_began(touch) {
            // As with any tap that does not count, the next one waits.
            if commits {
                self.fingers.guards.wait(key, SETTLE, self.now);
            }
            self.is_stale = true;
            return;
        }
        let began = self.fingers.guards.began_as(touch);
        match touch {
            Touch::Release(Key::Ok) => {}
            // Sending again from "Sent" is still for the screen under it.
            Touch::Press(Key::Ok) | Touch::Hold(Key::Ok) if sends => {
                self.sent = self.sent.filter(|sent| began.is_some_and(|began| sent.is_for_the_same(began))).or(began);
            }
            _ => self.sent = None,
        }
        let is_arrow = !matches!(key, Key::Ok | Key::Back);
        if sends {
            self.sends_with_arrows = is_arrow;
        }
        // Of two arrows that act together one is up, and the other goes on.
        let goes_on = is_arrow && touch == Touch::Release(key) && self.may_send() && self.sends_with_arrows;
        self.act(touch, Does { sends: sends || goes_on, ..does }, By::Person);
    }

    /// Does it, whoever asked for it.
    fn act(&mut self, touch: Touch, does: Does, by: By) {
        let Does { is_ok, commits, .. } = does;
        let is_person = by == By::Person;
        self.passing.key = touch.key();
        let is_yes = is_ok && commits && self.is_in_front() && self.screen_says() == Says::Asking;
        let turn = self.settings.turn;
        if let Touch::Press(key) | Touch::Repeat(key) = touch {
            self.trail.get_mut().press(key, self.now);
        }
        let before_key = self.before_key();
        let felt = Felt::of(&self.settings);
        (self.is_stale, self.tapped, self.turns) = (true, None, None);
        self.settings.tries.tick(self.now);
        if !matches!(touch, Touch::Release(_)) {
            self.take_back_command();
        }
        let is_tap = is_person && touch == Touch::Press(Key::Ok) && self.takes() == Some(Takes::Hold);
        // A slow press is still a press.
        let is_press = touch == Touch::Press(Key::Ok)
            || touch == Touch::Hold(Key::Ok)
                && is_ok
                && self.takes() == Some(Takes::Press)
                && self.meanings()[HELD].is_none();
        let is_guest = self.is_asked();
        let mut change = if is_guest { self.touch_guest(touch, does, by) } else { Change::Stay };
        // It is a no, and does what it always does as well. Only the lock, and a program that has the display, wait for a
        // key of their own.
        let is_done = is_guest && (touch != Touch::Hold(Key::Back) || self.is_behind());
        if is_done {
            // Nothing under it hears of this key.
        } else if matches!(self.scene, Some((Scene::Forgot, _))) {
            self.answer_forgot(touch, is_ok);
        } else if let Some(locked) = &mut self.locked {
            match locked.touch(touch, is_ok, &mut self.settings, self.has.turn_off, self.now) {
                Did::Nothing => {}
                Did::Opens => {
                    self.uncover();
                    self.settle();
                }
                Did::TurnsOff => self.turn_off(),
                Did::ChangesSound => self.settings.sound = self.settings.sound.map(|is_on| !is_on),
                Did::ErasesAll => self.begin_erasing(),
                Did::HasRead => self.has_read_the_erasing(),
            }
            self.tapped = is_tap.then_some(self.now);
        } else if let Some(selected) = self.panel {
            self.touch_panel(selected, touch, does, by);
            self.tapped = is_tap.then_some(self.now);
            if is_person && is_ok && !self.is_covered() {
                self.keep_from_a_second_tap(Key::Ok, SETTLE);
            }
        } else if touch == Touch::Hold(Key::Back) {
            self.open_panel();
        } else if self.lent.is_some() {
            // The program gets the keys before they are touches.
        } else if let Some(opening) = &mut self.opening {
            match opening.touch(touch, is_ok) {
                opening::Next::Stay => {}
                opening::Next::Moved => self.changed = self.now,
                opening::Next::Went(change) => {
                    self.changed = self.now;
                    self.passing.goes(change);
                }
                opening::Next::Over(said) => {
                    self.has_opened();
                    self.said_to_opening = Some(said);
                }
            }
        } else {
            change = self.touch_app(touch, does, by, is_tap, is_yes);
        }
        if !self.is_covered() {
            // Another press of an arrow is as often meant as not, so only another screen keeps it from counting.
            let is_other_screen = matches!(change, Change::Opened | Change::Returned);
            if is_person
                && (is_press && change.is_new()
                    || matches!(touch, Touch::Press(key) if key != Key::Back) && is_other_screen)
                && let Some(key) = touch.key()
            {
                // Whoever hits OK to end a script did not come for the screen that is there now, where it runs.
                let time = if change == Change::Returned && self.commits(key) { ASKED } else { SETTLE };
                self.keep_from_a_second_tap(key, time);
            }
        }
        if let Some((beside, is_on)) = self.turns.take() {
            self.turn(beside, is_on, does, by);
            self.is_stale = true;
        }
        if let Some(wish) = self.wish.take() {
            self.grant(wish);
            self.is_stale = true;
        }
        if let Some(pattern) = Felt::of(&self.settings).shows(felt).filter(|_| is_person) {
            self.say_once(Some(pattern));
        }
        if is_person {
            self.feel(touch, &before_key, change);
        }
        self.passing.key = None;
        self.changes = Some(self.now);
        // Going through the ways there are is not using one of them, and neither is the rest of the key that did it.
        let is_new = matches!(touch, Touch::Press(_) | Touch::Hold(_));
        if is_new && self.settings.turn == turn && turn != Turn::Portrait {
            self.settings.is_left_handed = turn == Turn::LeftHanded;
        }
    }

    /// Apart from the other ways a touch can go, whose stack would hold what only this one needs.
    #[inline(never)]
    fn touch_app(&mut self, touch: Touch, does: Does, by: By, is_tap: bool, is_yes: bool) -> Change {
        let Does { is_ok, sends, .. } = does;
        let (before, was_opening) = (self.before(), self.is_opening());
        let change = if touch == Touch::Press(Key::Back) && self.screen_says().goes_on() {
            // A no to one signal, or the end of one, is the end of a yes for all of them.
            self.answered = None;
            self.with(A::stop)
        } else {
            self.with(|app, device| app.touch(touch, is_ok, device))
        };
        debug_assert!(!is_yes || change != Change::Returned, "nothing says that the answer was heard");
        debug_assert!(change != Change::Sent || sends, "nothing on the picture says that this key sends");
        if let Some(is_yes) = self.said_to_work.take() {
            self.answer_work(is_yes, does, by);
        }
        self.awaits(by, does, touch, was_opening);
        self.asked(by, &before, change);
        self.follow_touch(change, sends);
        self.tapped = (is_tap && change == Change::Stay).then_some(self.now);
        let was_there = change == Change::Returned || self.goes_on_from(&before);
        let is_sending = self.screen_says() == Says::SendingWhileHeld;
        let is_command = sends && (change == Change::Sent || is_sending);
        self.begin(does, is_command, was_there, by);
        self.is_stale = true;
        // A new screen says what it does.
        if is_command && change != Change::Opened && !matches!(touch, Touch::Release(_)) {
            self.once = Some((COMMAND, self.now));
        }
        change
    }

    fn open_panel(&mut self) {
        self.quiet();
        self.takes_leave_from_what_opens();
        (self.changed, self.is_full) = (self.now, false);
        self.has_row = Beside::ALL.map(|beside| beside.lasts() && self.goes_on(beside));
        self.panel = Some(0);
    }

    fn grant(&mut self, wish: Wish) {
        match wish {
            Wish::Lock => self.lock(),
            Wish::LockKeys => self.lock_with(false, false),
            Wish::LockAndTurnOff => {
                self.lock();
                self.turn_off();
            }
            Wish::TurnOff => self.turn_off(),
            Wish::Panel => self.open_panel(),
        }
    }

    /// Many people tap twice. The second tap was for the picture that the first one took away, so it sends nothing from
    /// the one that came, answers and types nothing, and does not stop what the first one began.
    fn keep_from_a_second_tap(&mut self, key: Key, time: u32) {
        self.draw_what_changed();
        let meaning = self.meanings()[key as usize];
        let is_held = meaning.is_some_and(|meaning| meaning.takes == Takes::Hold);
        let matters = meaning.is_some_and(|meaning| meaning.needs != Needs::Nothing)
            || self.screen_says().is_at_work()
            || key == Key::Ok && self.shown.is_answered();
        if meaning.is_some_and(|meaning| meaning.commits) && !is_held {
            // A brush of another key does not make it another thing.
            self.fingers.guards.wait(key, time, self.now);
        } else if matters && !is_held {
            self.fingers.guards.expect_a_second_tap(key, time, self.now);
        }
    }

    /// Another screen came by itself, so no key from before may land on it.
    fn settle(&mut self) {
        self.settle_but(None);
    }

    fn settle_but(&mut self, kept: Option<Key>) {
        self.fingers.keys.let_go();
        self.fingers.guards.settle_but(kept, self.now);
    }

    /// Whether this key does what cannot be taken back.
    fn commits(&mut self, key: Key) -> bool {
        self.draw_what_changed();
        self.meanings()[key as usize].is_some_and(|meaning| meaning.commits)
    }

    fn takes(&self) -> Option<Takes> {
        self.shown.takes()
    }

    /// Nothing is sent, typed, read or asked behind the panel or the lock, and nothing changes there by itself. What
    /// came up there and was not seen yet stays, and so does a question that nobody read.
    fn quiet(&mut self) {
        if self.is_covered() {
            return;
        }
        if self.is_unseen && self.screen_says() == Says::Asking {
            self.saying = None;
            return;
        }
        for _ in 0..DEEPEST {
            // There may be work under what only says that something is done, too.
            let nature = self.nature();
            if nature.says == Says::Critical {
                return;
            }
            let change = match nature.end {
                _ if nature.goes_on() => self.with(A::stop),
                Some(_) => self.with(A::end),
                None => return,
            };
            self.follow(change);
        }
        if self.screen_says().goes_on() {
            self.with(A::home);
            self.follow(Change::Returned);
        }
    }

    /// Takes the panel or the lock away. What came up behind it starts now.
    fn uncover(&mut self) {
        // The job of a program goes on as it was, and is no news.
        let goes_on = self.works_locked() && self.area_says() != Says::Asking;
        (self.panel, self.locked) = (None, None);
        self.settings.was_locked = false;
        (self.changed, self.began) = (self.now, self.now);
        self.names_read = NamesRead::NONE;
        self.is_stale = true;
        self.fingers.guards.uncover(self.now);
        // Under the lock there may still be a program that has the display.
        if self.lent.is_none() && core::mem::take(&mut self.is_unseen) && !goes_on {
            self.settle();
            self.follow(Change::Opened);
        } else {
            self.follow(Change::Stay);
        }
    }

    /// The screen goes on by itself, when its time comes.
    fn go_on(&mut self) {
        let nature = self.nature();
        let since = |then| self.now.wrapping_sub(then);
        match nature.end {
            // Work goes on whatever the person does, unless they are about to stop it. Anything else waits for them to
            // let go of the key.
            Some(End::Screen(after))
                if since(self.began) >= after
                    && (nature.is_at_work() || !self.fingers.keys.is_down())
                    && !self.is_stopping() =>
            {
                self.began = self.now;
                self.change_by_itself(&mut A::end);
            }
            // The mark of a key stays for as long as it is down.
            Some(End::Mark(after)) if since(self.changed) >= after && !self.fingers.keys.is_down() => {
                let change = self.with(A::end);
                self.follow(change);
                // The person was reaching for a key as it was until now.
                if change == Change::Keys {
                    self.settle();
                }
            }
            _ => {}
        }
    }

    fn has_quick(&self, row: Quick) -> bool {
        match row {
            Quick::Lock | Quick::Turn => true,
            Quick::Beside(beside) => self.has_row[beside as usize],
            Quick::Sound => self.settings.sound.is_some(),
            Quick::Volume => self.has.volume,
            Quick::Light => self.has.light,
            Quick::Settings => self.app.has(SETTINGS),
            Quick::Bluetooth => self.has.bluetooth,
            Quick::Close => self.app.has_mod(),
            Quick::Off => self.has.turn_off,
        }
    }

    /// The rows of the quick panel.
    fn quick(&self) -> impl Iterator<Item = Quick> {
        Quick::ALL.iter().copied().filter(|row| self.has_quick(*row))
    }

    #[inline(never)]
    fn touch_panel(&mut self, selected: usize, touch: Touch, does: Does, by: By) {
        let is_ok = does.is_ok;
        let is_sideways = matches!(touch, Touch::Press(Key::Left | Key::Right));
        let steps = match touch {
            Touch::Press(Key::Left) | Touch::Repeat(Key::Left) => -1,
            Touch::Press(Key::Right) | Touch::Repeat(Key::Right) => 1,
            _ => 0,
        };
        (self.changed, self.is_full) = (self.now, false);
        let row = self.quick().nth(selected);
        match (touch, row) {
            (Touch::Press(Key::Back), _) => self.uncover(),
            (_, Some(Quick::Sound)) if is_ok || is_sideways => {
                self.settings.sound = self.settings.sound.map(|is_on| !is_on);
            }
            (_, Some(Quick::Lock)) if is_ok => self.lock(),
            (_, Some(Quick::Beside(beside))) if is_ok => {
                let is_on = self.goes_on(beside);
                self.turn(beside, !is_on, does, by);
            }
            (_, Some(Quick::Volume)) if steps != 0 => {
                // Whoever makes it louder wants to hear it.
                self.settings.sound = Some(true);
                self.settings.speaker.volume = self.settings.speaker.volume.step(steps);
                self.cue(Cue::Loud);
            }
            (_, Some(Quick::Light)) if steps != 0 => {
                // It is off only in the settings, so that nobody looks for the way back in the dark.
                let light = self.settings.display.light.step(steps);
                self.settings.display.light = if light.get() == 0 { light.step(1) } else { light };
            }
            (_, Some(Quick::Settings)) if is_ok => self.go_from_panel(SETTINGS, by),
            (_, Some(Quick::Bluetooth)) if is_ok || is_sideways => {
                self.settings.connection.bluetooth = !self.settings.connection.bluetooth;
            }
            (_, Some(Quick::Close)) if is_ok => {
                self.with(A::close_mod);
                self.uncover();
            }
            (_, Some(Quick::Off)) if is_ok => self.turn_off(),
            (_, Some(Quick::Turn)) if is_ok => {
                self.uncover();
                self.settings.turn = match self.settings.turn {
                    Turn::Portrait if self.settings.is_left_handed => Turn::LeftHanded,
                    Turn::Portrait => Turn::Landscape,
                    _ => Turn::Portrait,
                };
            }
            _ => self.panel = Some(leap(selected, self.quick().count(), touch)),
        }
    }

    /// What one key does is asked of the picture several times, and to draw it takes most of the time until the answer.
    fn draw_what_changed(&mut self) {
        if self.is_old() {
            self.refresh();
        }
    }

    /// Brings the picture up to date. When a key does something else on it, one on its way to what was there is over.
    fn catch_up(&mut self) {
        if self.is_stale {
            self.look_again();
        }
    }

    fn look_again(&mut self) {
        if self.refresh() {
            self.let_go();
        }
    }

    /// When a key is on its way to something, it has to be pressed again, also when that comes back before it is up.
    fn let_go(&mut self) {
        if self.fingers.keys.is_on_its_way(Key::Ok) || self.fingers.keys.armed().is_some() {
            self.fingers.keys.let_go();
        }
    }

    /// What opens at once is not worth a picture of its own, so what was there last stays for so many milliseconds.
    fn stays_for(&self) -> Option<u32> {
        let silent = self.app.loading()?.silent_for(self.now)?;
        (self.is_in_front() && self.has_picture).then_some(silent)
    }

    /// Whether OK, or the key that is down for what cannot be taken back, does something else on the new picture.
    fn refresh(&mut self) -> bool {
        if self.stays_for().is_some() {
            return false;
        }
        let drawn = self.drawn_from();
        // It is drawn again in the same place, because a second one would be 1 KB more of the stack.
        let mut frame = Frame::new();
        self.draw_moving(&mut frame);
        // A name that something brought goes by from its beginning, however long the screen has been there.
        if self.shown.names() != frame.names() {
            let late = self.name_late();
            self.named = self.now;
            // After a key that is where it was, and the same picture once more would double what others wait for.
            if self.name_late() != late {
                self.draw_moving(&mut frame);
            }
        }
        // The last line of a long name is only there now, and nobody read it yet.
        let (shown, mut is_named) = (&self.shown, false);
        if shown.names() == frame.names() {
            for key in Key::ALL.into_iter().filter(|key| frame.commits(*key) && shown.commits(*key)) {
                if frame.meaning(key).is_some() && shown.meaning(key).is_none() {
                    self.fingers.guards.wait(key, SETTLE, self.now);
                    is_named = true;
                }
            }
        }
        if is_named {
            self.draw_moving(&mut frame);
        }
        (self.drawn, self.marked, self.is_stale) = (drawn, self.marks(), false);
        let is_other = |key| self.has_picture && self.shown.meaning(key) != frame.meaning(key);
        // One that was not there yet, as while a name goes by, takes no press away. It needs a key of its own.
        let is_other_held = self.shown.held().is_some() && self.shown.held() != frame.held();
        let is_other = is_other(Key::Ok) || is_other_held || self.fingers.keys.armed().is_some_and(is_other);
        let had_one = core::mem::replace(&mut self.has_picture, true);
        let is_new = !had_one || self.shown != frame;
        // What was there is in the place of the new one now, for the way from one to the other.
        core::mem::swap(&mut self.shown, &mut frame);
        self.is_new |= is_new;
        self.passes((had_one && is_new).then_some(&mut frame));
        is_other
    }

    /// What the marks of the keys say: which of them it is too early for, and which one the finger is on. They are
    /// never late, because the person goes by them.
    fn marks(&self) -> ([bool; 6], Option<Key>) {
        (Key::ALL.map(|key| self.fingers.guards.is_too_early(key, self.now)), self.fingers.keys.armed())
    }

    /// The picture as it is now, whether it is on the display or not. Everything on it is in its place.
    pub fn draw(&self) -> Frame {
        self.draw_for(By::Person)
    }

    /// How long after the screen the name came that goes by.
    fn name_late(&self) -> u32 {
        self.now.wrapping_sub(self.changed).saturating_sub(self.now.wrapping_sub(self.named))
    }

    /// The same for the display, with what is still on its way there.
    pub(super) fn draw_moving(&self, frame: &mut Frame) {
        // Without a trail everything is in its place at once.
        let mut trail = self.trail.try_borrow_mut().ok().filter(|_| self.settings.display.motion == Motion::Full);
        self.draw_in(frame, By::Person, trail.as_deref_mut());
    }

    /// What a program would see, or the person does. Names go by for the person only, and a program does not touch
    /// anything too early: it says which screen it read.
    fn draw_for(&self, by: By) -> Frame {
        let mut frame = Frame::new();
        self.draw_in(&mut frame, by, None);
        frame
    }

    /// The same in the place of another picture.
    #[inline(never)]
    fn draw_in(&self, frame: &mut Frame, by: By, mut trail: Option<&mut Trail>) {
        frame.clear();
        let is_program = by == By::Agent;
        let (too_early, armed) = if is_program { ([false; 6], None) } else { self.marks() };
        let down_for = |key| {
            self.fingers.keys.holding(self.now).filter(|(down, _)| *down == key).map_or(0, |(_, time)| time.max(1))
        };
        // The mark only fills for what was there as the key went down.
        let held = self.shown.held();
        let is_for_held = held.is_none() || held == self.fingers.guards.began_held();
        let moment = Moment {
            now: self.now,
            age: self.now.wrapping_sub(self.changed),
            ok_down_for: if is_for_held { down_for(Key::Ok) } else { 0 },
            ok_held_for: self.fingers.keys.ok_held_for(self.now),
            name_late: self.name_late(),
            names_read: self.names_read,
            reads_all: is_program,
            too_early,
            armed,
            motion: if trail.is_some() { Motion::Full } else { Motion::Less },
            hides_hold: self
                .tapped
                .map(|tapped| self.now.wrapping_sub(tapped) / BLINK)
                .is_some_and(|part| part < 4 && part % 2 == 0),
            past: self.past(),
        };
        let marks =
            if self.is_covered() { Marks::default() } else { self.known(&Letters::new(&mut [])).marks_beside() };
        self.paint(frame, moment, marks, trail.as_deref_mut());
        // The marks are the first to go where the screen needs all of its room.
        if !marks.all().is_empty() && frame.fit() == Fit::Broken {
            frame.clear();
            self.paint(frame, moment, Marks::default(), trail);
        }
        if self.settings.display.dark {
            frame.turn_over();
        }
    }

    fn paint(&self, frame: &mut Frame, moment: Moment, marks: Marks, trail: Option<&mut Trail>) {
        let mut canvas = Canvas::new(frame, self.settings.turn, moment).in_theme(self.theme.as_ref());
        if let Some(trail) = trail {
            trail.begin(self.now, self.began, self.settings.turn);
            canvas = canvas.with_trail(trail);
        }
        let canvas = &mut canvas;
        match self.scene {
            Some((Scene::Start, since)) => system::draw_start(canvas, self.now.wrapping_sub(since)),
            scene => {
                self.see(&mut Painter { canvas, marks, is_seen_by_others: self.is_linked });
                if self.is_kept_on() {
                    return;
                }
                if let Some((Scene::Off, since)) = scene {
                    system::close(canvas, self.now.wrapping_sub(since));
                } else if self.is_acting() {
                    system::draw_acting(canvas, self.now);
                }
            }
        }
    }

    /// Shows what is on, to the display or to a program. The device says nothing while it starts. Only one of these is
    /// shown at a time, so they stay apart, or the stack would have the pieces of all of them.
    fn see(&self, eye: &mut dyn Eye) {
        if matches!(self.scene, Some((Scene::Start, _))) {
            return;
        }
        let mut letters = [0; Voice::ROOM];
        let room = Letters::new(&mut letters);
        let known = self.known(&room);
        let voice = known.voice;
        if self.is_kept_on() {
            self.show_off(eye, voice);
        } else if self.is_asked() {
            self.show_guest(eye, known);
        } else if matches!(self.scene, Some((Scene::Forgot, _))) {
            self.show_forgot(eye, voice);
        } else if let Some(locked) = &self.locked {
            let holding = self.fingers.keys.holding(self.now).filter(|(down, _)| *down == Key::Back);
            let down_for = holding.map_or(0, |(_, time)| time);
            let (settings, is_waiting, turns_off) = (&self.settings, self.is_waiting(), self.has.turn_off);
            let (behind, now) = (self.backdrop(), self.now);
            locked.show(eye, &lock::State { settings, known, is_waiting, down_for, turns_off, behind, now });
        } else if let Some(selected) = self.panel {
            self.show_panel(eye, selected, known);
        } else if let Some(lent) = &self.lent {
            self.show_lent(eye, lent, voice);
        } else if let Some(opening) = &self.opening {
            opening.show(eye, voice);
        } else {
            self.app.show(&mut Shown::to(eye, known), &self.settings, &self.favorites);
        }
    }

    #[inline(never)]
    fn show_off(&self, eye: &mut dyn Eye, voice: Voice<'_>) {
        let say = |words: Own| voice.say(words);
        let notice = Notice::new("", Picture::Icon(Icon::Power), say(own::IS_OFF), say(own::UNPLUG));
        notice.show("", "notice.off", eye);
    }

    #[inline(never)]
    fn show_forgot(&self, eye: &mut dyn Eye, voice: Voice<'_>) {
        let say = |words: Own| voice.say(words);
        let (heading, body) = (say(own::REMOVE_PASSCODE), say(own::REST_STAYS));
        let notice = Notice::new(say(own::PASSCODE), Picture::Icon(Icon::Lock), heading, body);
        let (action, back) = (Some(Action::press(say(own::REMOVE)).commits()), Some(say(own::KEEP)));
        Notice { action, back, ..notice }.show("", "start.forgot", eye);
    }

    #[inline(never)]
    fn show_panel(&self, eye: &mut dyn Eye, selected: usize, known: Known<'_>) {
        let row = |index: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(row) = self.quick().nth(index) else { return };
            known.voice.lend(|voice| self.show_quick(row, voice, show));
        };
        let list = List { count: self.quick().count(), selected, row: &row, empty: None };
        let title = known.voice.say(if self.is_full { own::GO_BACK_FIRST } else { own::QUICK });
        let marks = known.marks(&self.settings);
        let status = known.status(&self.settings, &marks);
        eye.see("", "quick", Seen::View(&View { status, ..View::new(title, Content::List(list)) }));
    }

    fn show_quick(&self, row: Quick, voice: Voice<'_>, show: &mut dyn FnMut(Row<'_>)) {
        let say = |words: Own| voice.say(words);
        // OK does nothing with it: the row for sound is for silence.
        let level = |words: Own, icon, now: i32| {
            Row::fact(say(words), "").icon(icon).detail(Detail::Level(now.clamp(0, 100) as u8))
        };
        match row {
            Quick::Lock => show(Row::of(Action::press(say(own::LOCK))).icon(Icon::Lock)),
            Quick::Beside(beside) => {
                let is_on = self.goes_on(beside);
                let action = Action::press(say(own::CHANGE));
                let action = if is_on { action } else { action.commits() };
                show(
                    Row::new(beside.words().of(self.settings.language), action)
                        .icon(beside.icon())
                        .detail(Detail::Switch(is_on)),
                );
            }
            Quick::Volume => show(level(own::VOLUME, Icon::Sound, self.settings.speaker.volume.get())),
            Quick::Light => show(level(own::LIGHT, Icon::Light, self.settings.display.light.get())),
            Quick::Settings => show(Row::of(Action::press(say(own::SETTINGS))).icon(Icon::Settings)),
            Quick::Bluetooth => {
                // Upright, the whole word has no room between its rune and the switch.
                let name = if self.settings.turn == Turn::Portrait { "Bluet." } else { say(own::BLUETOOTH) };
                show(
                    Row::new(name, Action::press(say(own::CHANGE)))
                        .icon(Icon::Bluetooth)
                        .detail(Detail::Switch(self.settings.connection.bluetooth)),
                );
            }
            Quick::Turn => show(Row::of(Action::press(say(own::TURN))).icon(Icon::Turn)),
            Quick::Sound => show(lock::sound(&self.settings, voice)),
            Quick::Close => show(Row::of(Action::press(say(own::CLOSE))).icon(Icon::Cross)),
            // The panel does not ask again, so this takes more than a press.
            Quick::Off => show(Row::of(Action::hold(say(own::TURN_OFF))).icon(Icon::Power)),
        }
    }
}

impl Does {
    fn of(shown: &Frame, touch: Touch) -> Self {
        let is_ok = shown.offers(touch);
        let is_done = is_ok || touch.key() != Some(Key::Ok);
        let commits = is_done && meaning_of(shown, touch).is_some_and(|meaning| meaning.commits);
        Self { is_ok, sends: shown.sends(touch), commits }
    }
}

/// What this touch does on the picture. OK may do two things there.
fn meaning_of(shown: &Frame, touch: Touch) -> Option<Meaning> {
    shown.held().filter(|_| touch == Touch::Hold(Key::Ok)).or(shown.meaning(touch.key()?))
}

#[cfg(test)]
mod tests;
