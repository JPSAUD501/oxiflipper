// SPDX-License-Identifier: GPL-3.0-only

//! Shows the codes that a login asks for after the password, and types them on a computer. Its file is the one of
//! Momentum's Authenticator, locked in the same way, so the accounts of a person open here and there.
//!
//! The lines of a terminal come in through [`Authenticator::command`].

#![no_std]
#![forbid(unsafe_code)]

mod draw;
mod editor;
mod faces;
mod hash;
mod icon;
mod options;
mod scenes;
mod uri;
mod words;

pub mod codes;
pub mod command;
pub mod config;
pub mod keys;
pub mod lock;
pub mod typing;

use oxiflipper_design::{
    Action, Canvas, Content, Detail, Icon, Key, List, Message, Name, Picture, Progress, Question, Row, Signal, Touch,
    View, step,
};
use oxiflipper_kit::{
    About, Answer, App, Ask, Both, Change, End, Fault, Group, Language, License, NoKey, NoRandom, Note, Origin,
    OtherKey, Part, Pitch, Rgb, Right, Rights, Scene, Stroke, Through, Trouble, With,
};
use oxiflipper_qr::Code as Qr;
use zeroize::Zeroizing;

use codes::Code;
use command::Session;
use config::{Account, Backup, Book, Counts, Job, New, Plan, Settings};
use draw::{Arrows, Home, Under};
use editor::{Asked, Draft};
use keys::Slot;
use lock::{Arrow, Lock, Pin, Scheme};
use typing::strokes;
use words::{Told, WORDS, Words};

/// After this long without a key the PIN is asked for again.
const LOCKS_AFTER: u32 = 60_000;

pub struct Authenticator {
    /// The number of this chip.
    id: [u8; 8],
    /// None is that there is no file yet, or that it does not open.
    book: Option<Book>,
    /// None is that the secrets are closed.
    lock: Option<Lock>,
    /// As the person wants them. What is new in them is saved as they leave the settings.
    settings: Settings,
    index: usize,
    shown: Shown,
    screen: Screen,
    /// Where the person was when the PIN was asked for again.
    behind: Option<Screen>,
    typed: Pin,
    /// The new PIN as it was given first.
    first: Pin,
    is_wrong: bool,
    draft: Draft,
    asked: Option<Asked>,
    /// Where the account goes when its menu closes.
    place: usize,
    work: Option<Work>,
    /// A code is on its way to a computer.
    is_typing: bool,
    qr: Option<Qr>,
    session: Option<Session>,
    last_key: u32,
    wakes: Option<u32>,
}

/// The account on the screen.
#[derive(Default)]
struct Shown {
    account: Account,
    /// Its secret is opened for each code, and not kept.
    code: Option<Code>,
    counter: u64,
    left: u8,
}

/// A change of the file that goes on.
struct Work {
    job: Job,
    after: After,
    /// Where the person is when it is stopped or does not work.
    way_back: Way,
}

enum After {
    /// The accounts are open with this lock.
    Open(Lock, Option<Done>),
    Show(usize),
    /// The person is still in the menu of the account that moved.
    Menu(usize, usize),
    Deleted,
}

/// Where Back goes from something that did not work.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    Close,
    Home,
    Editor,
    Settings,
}

#[derive(Clone, Copy)]
enum Screen {
    /// The first time: whether there is a PIN.
    Welcome(usize),
    Pin(Purpose),
    Home,
    Menu(usize),
    More(usize),
    Editor(usize),
    Settings(usize),
    Face,
    Sure(Doubt, usize),
    /// Before the code itself, which gives the secret away.
    Warning,
    Qr,
    Working,
    Done(Done),
    Problem(Wrong, Way),
    /// Somebody works with commands.
    Session,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Purpose {
    Open,
    New,
    Again,
}

#[derive(Clone, Copy)]
enum Doubt {
    Delete,
    Leave,
    RemovePin,
    Export,
}

/// What a person is told once it is done.
#[derive(Clone, Copy)]
enum Done {
    Deleted,
    /// The file from before is still there.
    Renewed,
    PinChanged,
    PinRemoved,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Wrong {
    File(Fault),
    Key(NoKey),
    OtherKey(OtherKey),
    NoRandom(NoRandom),
    /// Its secrets were locked by another device, or this one lost its key.
    OtherDevice,
    /// They were locked with a key that no app gets here.
    OldKey,
    LongSecret,
    BadSecret,
    NoComputer,
    LongCode,
}

impl From<config::Problem> for Wrong {
    fn from(problem: config::Problem) -> Self {
        match problem {
            config::Problem::File(fault) => Self::File(fault),
            config::Problem::Key(none) => Self::Key(none),
            config::Problem::LongSecret => Self::LongSecret,
        }
    }
}

impl From<Fault> for Wrong {
    fn from(fault: Fault) -> Self {
        Self::File(fault)
    }
}

impl From<Trouble> for Wrong {
    fn from(trouble: Trouble) -> Self {
        Self::File(trouble.into())
    }
}

impl From<NoKey> for Wrong {
    fn from(none: NoKey) -> Self {
        Self::Key(none)
    }
}

impl From<OtherKey> for Wrong {
    fn from(other: OtherKey) -> Self {
        Self::OtherKey(other)
    }
}

impl From<NoRandom> for Wrong {
    fn from(none: NoRandom) -> Self {
        Self::NoRandom(none)
    }
}

impl Wrong {
    fn show(self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let (icon, (heading, body)) = match self {
            Self::File(fault) => return show(&View::new(words.title, Content::Message(fault.message(language)))),
            Self::NoRandom(none) => return show(&View::new(words.title, Content::Message(none.message(language)))),
            Self::Key(none) => return show(&View::new(words.title, Content::Message(none.message(language)))),
            Self::OtherKey(other) => return show(&View::new(words.title, Content::Message(other.message(language)))),
            Self::OtherDevice => (Icon::Lock, words.other_device),
            Self::OldKey => (Icon::Lock, words.old_key),
            Self::LongSecret => (Icon::Warning, words.long_secret),
            Self::BadSecret => (Icon::Warning, words.bad_secret),
            Self::NoComputer => (Icon::Warning, words.no_computer),
            Self::LongCode => (Icon::Warning, words.qr_too_long),
        };
        show(&View::new(words.title, message(Picture::Icon(icon), (heading, body))));
    }
}

const fn message<'a>(picture: Picture<'a>, (heading, body): (&'a str, &'a str)) -> Content<'a> {
    Content::Message(Message { picture, heading, body, progress: None })
}

/// What can be done with an account.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Deed {
    Cable,
    Bluetooth,
    Next,
    Edit,
    Place,
    Qr,
    Delete,
}

/// What is under the codes.
#[derive(Clone, Copy)]
enum More {
    /// What else can be done with one that has no secret to use, where OK adds it.
    Account,
    New,
    Settings,
    Lock,
}

/// The rows of a list that are there now, and how many. What is not there takes no place.
fn row_at<T: Copy>(rows: &[(T, bool)], at: usize) -> Option<T> {
    rows.iter().filter(|(_, is_there)| *is_there).nth(at).map(|(row, _)| *row)
}

fn count_rows<T>(rows: &[(T, bool)]) -> usize {
    rows.iter().filter(|(_, is_there)| *is_there).count()
}

/// Where Left and Right go among this many, round at the ends.
fn aside(at: usize, count: usize, touch: Touch, is_ok: bool) -> Option<usize> {
    match touch {
        Touch::Press(Key::Left) | Touch::Repeat(Key::Left) => Some((at + count - 1) % count.max(1)),
        Touch::Press(Key::Right) | Touch::Repeat(Key::Right) => Some((at + 1) % count.max(1)),
        _ if is_ok => Some((at + 1) % count.max(1)),
        _ => None,
    }
}

impl Authenticator {
    fn count(&self) -> usize {
        self.book.as_ref().map_or(0, |book| book.count)
    }

    /// The name, or our words for an account that has none.
    fn name<'a>(&'a self, words: &'a Words) -> &'a str {
        match self.shown.account.name.as_str() {
            "" => words.no_name,
            name => name,
        }
    }

    fn deeds(&self) -> [(Deed, bool); 7] {
        let has_code = self.shown.code.is_some();
        [
            (Deed::Cable, has_code && self.settings.usb),
            (Deed::Bluetooth, has_code && self.settings.bluetooth),
            (Deed::Next, has_code && self.shown.account.counts == Counts::Uses),
            (Deed::Edit, true),
            (Deed::Place, self.count() > 1),
            (Deed::Qr, has_code),
            (Deed::Delete, true),
        ]
    }

    fn more(&self) -> [(More, bool); 4] {
        let lacks_secret = self.count() > 0 && self.shown.code.is_none();
        [(More::Account, lacks_secret), (More::New, true), (More::Settings, true), (More::Lock, self.settings.has_pin)]
    }

    fn go(&mut self, screen: Screen) -> Change {
        self.screen = screen;
        Change::Opened
    }

    /// Ends what was tried with its screen, or with the one that says why it did not work.
    fn settle(&mut self, tried: Result<Change, Wrong>, way_back: Way) -> Change {
        tried.unwrap_or_else(|wrong| self.fail(wrong, way_back))
    }

    fn fail(&mut self, wrong: Wrong, way_back: Way) -> Change {
        if let Some(session) = &mut self.session {
            session.failed = Some(wrong);
            self.screen = Screen::Session;
            return Change::Moved;
        }
        self.go(Screen::Problem(wrong, way_back))
    }

    // From the file to the first code.

    fn begin(&mut self, with: &mut With<'_>) -> Change {
        let begun = self.look(with);
        self.settle(begun, Way::Close)
    }

    fn look(&mut self, with: &mut With<'_>) -> Result<Change, Wrong> {
        self.id = keys::number_of_chip(with.device).ok_or(Trouble::NotAllowed)?;
        // A device that gives no key says so before anything else is asked.
        Slot::OWN.has_key(with.device)?;
        self.book = Book::open(with.files)?;
        let settings = self.book.as_ref().map(|book| book.settings.clone()).unwrap_or_default();
        self.settings = settings;
        let Settings { slot, own, mark, salt, has_pin, .. } = self.settings;
        if mark.is_none() {
            return Ok(self.go(Screen::Welcome(0)));
        }
        if salt.is_none() || !slot.has_key(with.device)? {
            return Err(if slot.is_of_factory() { Wrong::OldKey } else { Wrong::OtherDevice });
        }
        if let (Slot::OWN, Some(mark)) = (slot, own) {
            // No PIN opens it then, so none is asked for.
            mark.check(&Zeroizing::new(with.device.own_key()?))?;
        }
        if has_pin {
            self.typed = Pin::default();
            return Ok(self.go(Screen::Pin(Purpose::Open)));
        }
        self.unlock(Pin::default(), with)
    }

    fn unlock(&mut self, pin: Pin, with: &mut With<'_>) -> Result<Change, Wrong> {
        let Settings { scheme, slot, salt: Some(salt), mark: Some(mark), .. } = self.settings else {
            return Err(Wrong::OtherDevice);
        };
        let lock = Lock::new(scheme, slot, self.id, &pin, &salt);
        if !lock.fits(with.device, &mark)? {
            if !self.settings.has_pin {
                return Err(Wrong::OtherDevice);
            }
            (self.typed, self.is_wrong) = (Pin::default(), true);
            return Ok(Change::Says(Signal::Failed));
        }
        self.is_wrong = false;
        let Some(book) = &self.book else { return Err(Wrong::OtherDevice) };
        if book.is_current() {
            self.lock = Some(lock);
            self.typed = Pin::default();
            return self.come_back(with);
        }
        if scheme < Scheme::Third {
            self.lock = Some(lock);
            return self.change_lock(pin, Way::Close, with);
        }
        let backup = if book.version < config::VERSION { Some(self.backup(with)?) } else { None };
        self.typed = Pin::default();
        let (plan, settings) = (Plan::lock(book, backup), self.settings.clone());
        let after = After::Open(lock.clone(), backup.map(|_| Done::Renewed));
        Ok(self.run(plan, &New::Locks(&settings, &lock, &lock), after, Way::Close))
    }

    /// To the screen from before the PIN, or to the first code.
    fn come_back(&mut self, with: &mut With<'_>) -> Result<Change, Wrong> {
        self.load(with)?;
        self.screen = self.behind.take().unwrap_or(Screen::Home);
        Ok(Change::Opened)
    }

    fn backup(&self, with: &mut With<'_>) -> Result<Backup, Wrong> {
        Ok(Backup::new(with.files, with.clock.time.date())?)
    }

    /// Gives all secrets a new lock, with this PIN or without one.
    fn lock_anew(
        &mut self,
        pin: Pin,
        backup: Option<Backup>,
        done: Option<Done>,
        way_back: Way,
        with: &mut With<'_>,
    ) -> Result<Change, Wrong> {
        let slot = self.slot(with)?;
        let mut salt = [0; keys::BLOCK];
        with.device.random_bytes(&mut salt)?;
        let new = Lock::new(Scheme::Third, slot, self.id, &pin, &salt);
        let mark = new.mark(with.device)?;
        let settings = Settings {
            scheme: Scheme::Third,
            slot,
            own: slot.mark(with.device)?,
            salt: Some(salt),
            mark: Some(mark),
            has_pin: !pin.is_empty(),
            ..self.settings.clone()
        };
        (self.typed, self.first) = (Pin::default(), Pin::default());
        // With no lock from before no secret is locked, only written.
        let old = self.lock.clone().unwrap_or_else(|| new.clone());
        let plan = self.book.as_ref().map_or(Plan::FIRST, |book| Plan::lock(book, backup));
        Ok(self.run(plan, &New::Locks(&settings, &old, &new), After::Open(new.clone(), done), way_back))
    }

    /// The key for new secrets. With the one that Momentum's app made in this device they open there too.
    fn slot(&self, with: &mut With<'_>) -> Result<Slot, Wrong> {
        for slot in [self.settings.slot, Slot::USUAL] {
            if slot.has_key(with.device)? {
                return Ok(slot);
            }
        }
        Ok(Slot::OWN)
    }

    /// The secrets get a new lock because the old one is of an older version, or for a new PIN or none. The file from
    /// before stays beside the new one.
    fn change_lock(&mut self, pin: Pin, way_back: Way, with: &mut With<'_>) -> Result<Change, Wrong> {
        let done = match way_back {
            _ if self.lock.is_none() => return self.lock_anew(pin, None, None, way_back, with),
            Way::Close => Done::Renewed,
            _ if pin.is_empty() => Done::PinRemoved,
            _ => Done::PinChanged,
        };
        let backup = self.backup(with)?;
        self.lock_anew(pin, Some(backup), Some(done), way_back, with)
    }

    // The file.

    /// The one place that makes a job: it is a kilobyte, and is not on the stack for anything else.
    #[inline(never)]
    fn run(&mut self, plan: Plan, new: &New<'_>, after: After, way_back: Way) -> Change {
        let settings = self.book.as_ref().map_or(&self.settings, |book| &book.settings);
        self.work = Some(Work { job: Job::new(plan, new, settings), after, way_back });
        self.go(Screen::Working)
    }

    fn work(&mut self, with: &mut With<'_>) -> Change {
        let Some(work) = &mut self.work else { return Change::Stay };
        match work.job.step(with.files, with.device) {
            Ok(false) => Change::Progress,
            Ok(true) => {
                let Some(Work { job, after, .. }) = self.work.take() else { return Change::Stay };
                let finished = self.finish(after, &job, with);
                self.settle(finished, Way::Close)
            }
            Err(problem) => {
                work.job.cancel(with.files);
                let way_back = work.way_back;
                self.work = None;
                self.fail(problem.into(), way_back)
            }
        }
    }

    fn finish(&mut self, after: After, job: &Job, with: &mut With<'_>) -> Result<Change, Wrong> {
        self.book = Book::open(with.files)?;
        if let Some(book) = &self.book {
            self.settings = book.settings.clone();
        }
        if let Some(session) = &mut self.session {
            session.backup = job.backup();
        }
        let (index, screen) = match after {
            After::Open(lock, done) => {
                (self.lock, self.behind) = (Some(lock), None);
                (self.index, done.map_or(Screen::Home, Screen::Done))
            }
            After::Show(index) => (index, Screen::Home),
            After::Menu(index, selected) => (index, Screen::Menu(selected)),
            After::Deleted => (self.index, Screen::Done(Done::Deleted)),
        };
        self.index = index.min(self.count().saturating_sub(1));
        self.place = self.index;
        self.load(with)?;
        self.screen = if self.session.is_some() { Screen::Session } else { screen };
        Ok(Change::Opened)
    }

    /// Brings the account in this place on the screen.
    fn load(&mut self, with: &mut With<'_>) -> Result<(), Wrong> {
        if self.look_up(with)? {
            self.refresh(with)?;
        }
        Ok(())
    }

    #[inline(never)] // An account is not on the stack while its code is made.
    fn look_up(&mut self, with: &mut With<'_>) -> Result<bool, Wrong> {
        self.shown = Shown::default();
        let Some(book) = self.book.as_ref().filter(|book| book.count > 0) else { return Ok(false) };
        self.shown.account = book.account(with.files, self.index)?;
        Ok(true)
    }

    /// Says whether there is a new code.
    fn refresh(&mut self, with: &mut With<'_>) -> Result<bool, Wrong> {
        let Self { shown, lock: Some(lock), .. } = self else { return Ok(false) };
        let account = &shown.account;
        let counter = match account.counts {
            Counts::Uses => account.counter,
            Counts::Time => {
                let time = with.clock.time.seconds();
                let since = (i64::from(time) - self.settings.zone.seconds()).rem_euclid(account.seconds.max(1).into());
                shown.left = account.seconds - since as u8;
                self.settings.zone.counter(time, account.seconds)
            }
        };
        if shown.code.is_some() && shown.counter == counter {
            return Ok(false);
        }
        let secret = account.secret.open(lock, with.device)?;
        shown.code = secret.map(|secret| account.algorithm.code(&secret, counter, account.digits));
        shown.counter = counter;
        Ok(shown.code.is_some())
    }

    fn go_home(&mut self, with: &mut With<'_>) -> Change {
        (self.screen, self.place) = (Screen::Home, self.index);
        // Time went by on the other screen.
        match self.refresh(with) {
            Ok(_) => Change::Returned,
            Err(wrong) => self.fail(wrong, Way::Close),
        }
    }

    fn close_accounts(&mut self) {
        (self.lock, self.shown.code, self.qr) = (None, None, None);
        (self.typed, self.is_wrong) = (Pin::default(), false);
        self.screen = Screen::Pin(Purpose::Open);
    }

    // The keys.

    fn touch_home(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Result<Change, Wrong> {
        let count = self.count();
        if count == 0 {
            return Ok(match touch {
                _ if is_ok => self.new_account(),
                Touch::Press(Key::Down) => self.go(Screen::More(0)),
                _ => Change::Stay,
            });
        }
        // On a drawing it is the drawing that says what OK does.
        match touch {
            Touch::Press(Key::Ok) if self.shown.code.is_none() => {
                self.draft = Draft::of(self.index, &self.shown.account);
                Ok(self.go(Screen::Editor(Draft::SECRET)))
            }
            Touch::Press(Key::Ok) => {
                self.place = self.index;
                Ok(self.go(Screen::Menu(0)))
            }
            Touch::Press(Key::Down) => Ok(self.go(Screen::More(0))),
            _ => match aside(self.index, count, touch, false) {
                Some(index) if index != self.index => {
                    (self.index, self.place) = (index, index);
                    self.load(with)?;
                    Ok(Change::Moved)
                }
                _ => Ok(Change::Stay),
            },
        }
    }

    fn touch_menu(&mut self, selected: usize, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Result<Change, Wrong> {
        let deeds = self.deeds();
        match row_at(&deeds, selected) {
            Some(Deed::Place) => {
                if let Some(place) = aside(self.place, self.count(), touch, is_ok) {
                    self.place = place;
                    return Ok(Change::Moved);
                }
            }
            Some(deed) if is_ok => return self.act(deed, with),
            _ => {}
        }
        let next = step(selected, count_rows(&deeds), touch);
        self.screen = Screen::Menu(next);
        if self.place != self.index && next != selected {
            return self.shift(After::Menu(self.place, next), with);
        }
        Ok(Change::Moved)
    }

    fn act(&mut self, deed: Deed, with: &mut With<'_>) -> Result<Change, Wrong> {
        match deed {
            Deed::Cable => Ok(self.type_code(Through::Cable, with)),
            Deed::Bluetooth => Ok(self.type_code(Through::Bluetooth, with)),
            Deed::Next => self.count_on(with),
            Deed::Edit => {
                self.draft = Draft::of(self.index, &self.shown.account);
                Ok(self.go(Screen::Editor(0)))
            }
            Deed::Qr => Ok(self.go(Screen::Warning)),
            Deed::Delete => Ok(self.go(Screen::Sure(Doubt::Delete, 0))),
            Deed::Place => Ok(Change::Stay),
        }
    }

    /// The next code of an account that counts its uses.
    #[inline(never)]
    fn count_on(&mut self, with: &mut With<'_>) -> Result<Change, Wrong> {
        let Some(book) = &self.book else { return Ok(Change::Stay) };
        let mut account = self.shown.account.clone();
        account.counter = account.counter.wrapping_add(1);
        let plan = Plan::replace(with.files, book, self.index)?;
        Ok(self.run(plan, &New::Account(&account), After::Show(self.index), Way::Home))
    }

    fn shift(&mut self, after: After, with: &mut With<'_>) -> Result<Change, Wrong> {
        let Some(book) = &self.book else { return Ok(Change::Stay) };
        let plan = Plan::shift(with.files, book, self.index, self.place)?;
        Ok(self.run(plan, &New::Nothing, after, Way::Home))
    }

    fn delete(&mut self, index: usize, with: &mut With<'_>) -> Result<Change, Wrong> {
        let Some(book) = &self.book else { return Ok(Change::Stay) };
        let plan = Plan::delete(with.files, book, index)?;
        Ok(self.run(plan, &New::Nothing, After::Deleted, Way::Home))
    }

    fn give_strokes(&self, give: &mut dyn FnMut(Stroke)) {
        if let Some(code) = self.shown.code {
            strokes(code, self.settings.layout, self.shown.account.ends, self.settings.delay, give);
        }
    }

    fn type_code(&mut self, through: Through, with: &With<'_>) -> Change {
        self.is_typing = true;
        let mut count = 0;
        self.give_strokes(&mut |_| count += 1);
        Change::Ask(Ask::Type { title: WORDS.of(with.language).type_it, through, count })
    }

    /// The computer has the code, or it does not.
    fn end_typing(&mut self, end: End, with: &mut With<'_>) -> Change {
        self.is_typing = false;
        match end {
            End::Whole | End::Stopped => self.go_home(with),
            End::Lost => self.fail(Wrong::NoComputer, Way::Home),
            End::NotAllowed => self.fail(Trouble::NotAllowed.into(), Way::Home),
        }
    }

    #[inline(never)]
    fn show_qr(&mut self, with: &mut With<'_>) -> Result<Change, Wrong> {
        let Some(lock) = &self.lock else { return Ok(Change::Stay) };
        let account = &self.shown.account;
        let secret = account.secret.open(lock, with.device)?;
        self.qr = Some(secret.and_then(|secret| uri::code(account, &secret)).ok_or(Wrong::LongCode)?);
        Ok(self.go(Screen::Qr))
    }

    fn new_account(&mut self) -> Change {
        self.draft = Draft::default();
        self.go(Screen::Editor(0))
    }

    fn touch_more(&mut self, selected: usize, touch: Touch, is_ok: bool) -> Change {
        let rows = self.more();
        match row_at(&rows, selected) {
            Some(More::Account) if is_ok => {
                self.place = self.index;
                self.go(Screen::Menu(0))
            }
            Some(More::New) if is_ok => self.new_account(),
            Some(More::Settings) if is_ok => self.go(Screen::Settings(0)),
            Some(More::Lock) if is_ok => {
                self.close_accounts();
                Change::Opened
            }
            _ => {
                self.screen = Screen::More(step(selected, count_rows(&rows), touch));
                Change::Moved
            }
        }
    }

    fn touch_pin(&mut self, purpose: Purpose, touch: Touch, with: &mut With<'_>) -> Result<Change, Wrong> {
        let Touch::Press(key) = touch else { return Ok(Change::Stay) };
        let arrow = match key {
            Key::Up => Arrow::Up,
            Key::Down => Arrow::Down,
            Key::Left => Arrow::Left,
            Key::Right => Arrow::Right,
            _ if key == Key::Ok && !self.typed.is_empty() => return self.take_pin(purpose, with),
            _ => return Ok(Change::Stay),
        };
        self.is_wrong = false;
        Ok(if self.typed.push(arrow) { Change::Moved } else { Change::Stay })
    }

    fn take_pin(&mut self, purpose: Purpose, with: &mut With<'_>) -> Result<Change, Wrong> {
        let pin = core::mem::take(&mut self.typed);
        match purpose {
            Purpose::Open => self.unlock(pin, with),
            Purpose::New => {
                self.first = pin;
                Ok(self.go(Screen::Pin(Purpose::Again)))
            }
            Purpose::Again if pin.is_same(&self.first) => self.change_lock(pin, self.way_from_pin(), with),
            Purpose::Again => {
                (self.is_wrong, self.screen) = (true, Screen::Pin(Purpose::New));
                Ok(Change::Says(Signal::Failed))
            }
        }
    }

    /// The first one is chosen before there are any settings to go back to.
    fn way_from_pin(&self) -> Way {
        if self.lock.is_none() { Way::Close } else { Way::Settings }
    }

    fn ask_new_pin(&mut self) -> Change {
        (self.typed, self.is_wrong) = (Pin::default(), false);
        self.go(Screen::Pin(Purpose::New))
    }

    fn touch_sure(&mut self, doubt: Doubt, selected: usize, is_ok: bool, touch: Touch, with: &mut With<'_>) -> Change {
        if !is_ok {
            self.screen = Screen::Sure(doubt, step(selected, 2, touch));
            return Change::Moved;
        }
        let is_yes = selected == 1;
        let (tried, way_back) = match (doubt, is_yes) {
            (Doubt::Delete, true) => (self.delete(self.index, with), Way::Home),
            (Doubt::RemovePin, true) => (self.change_lock(Pin::default(), Way::Settings, with), Way::Settings),
            (Doubt::Leave, true) => {
                self.draft = Draft::default();
                return self.go_home(with);
            }
            (Doubt::Export, _) => {
                if let Some(session) = &mut self.session {
                    session.answer = Some(is_yes);
                }
                return self.go(Screen::Session);
            }
            (_, false) => {
                self.screen = self.before(doubt);
                return Change::Returned;
            }
        };
        self.settle(tried, way_back)
    }

    fn before(&self, doubt: Doubt) -> Screen {
        match doubt {
            Doubt::Delete => Screen::Menu(count_rows(&self.deeds()) - 1),
            Doubt::Leave => Screen::Editor(0),
            Doubt::RemovePin => Screen::Settings(0),
            Doubt::Export => Screen::Session,
        }
    }

    fn return_to(&mut self, way: Way, with: &mut With<'_>) -> Option<Change> {
        match way {
            Way::Close => return None,
            Way::Home => return Some(self.go_home(with)),
            Way::Editor => self.screen = Screen::Editor(0),
            Way::Settings => self.screen = Screen::Settings(0),
        }
        Some(Change::Returned)
    }

    /// Whoever gave the command hears it.
    fn stop_session(&mut self) {
        if let Some(session) = &mut self.session {
            session.is_stopped = true;
        }
    }

    fn tick(&mut self, with: &mut With<'_>) -> Change {
        match self.refresh(with) {
            Ok(false) => Change::Stay,
            Ok(true) => {
                with.device.blink(Rgb::GREEN, 50);
                if self.settings.sound {
                    with.sound.play(&[Note::new(Pitch::key(72), 50)]);
                }
                if self.settings.vibration { Change::Felt } else { Change::Moved }
            }
            Err(wrong) => self.fail(wrong, Way::Close),
        }
    }

    /// When the accounts close by themselves. While the person types, or something is done, they do not.
    fn locks_at(&self) -> Option<u32> {
        let is_busy = self.asked.is_some() || self.is_typing || self.work.is_some() || self.session.is_some();
        (self.settings.has_pin && self.lock.is_some() && !is_busy).then(|| self.last_key.wrapping_add(LOCKS_AFTER))
    }

    /// What everything ends with: when there is something to do again.
    fn plan(&mut self, with: &With<'_>) {
        let ticks = matches!(self.screen, Screen::Home)
            && self.shown.code.is_some()
            && self.shown.account.counts == Counts::Time;
        let ticks = ticks.then(|| with.now.wrapping_add(with.clock.until_next(1)));
        self.wakes = if self.work.is_some() {
            Some(with.now)
        } else {
            let left = |then: &u32| then.wrapping_sub(with.now) as i32;
            [ticks, self.locks_at()].into_iter().flatten().min_by_key(left)
        };
    }

    // The pictures.

    fn show_home(&self, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let count = self.count();
        if count == 0 {
            let view = View::new(words.title, message(Picture::Dolphin, words.none_yet));
            return show(&View { action: Some(Action::press(words.add)), more: Some(words.more), ..view });
        }
        let account = &self.shown.account;
        let name = self.name(words);
        let home = Home {
            name,
            place: (self.index, count),
            code: self.shown.code.as_ref().map(Code::as_str).ok_or(words.no_secret),
            face: self.settings.face,
            groups: self.settings.groups,
            under: match account.counts {
                Counts::Time => Under::Time { left: self.shown.left, of: account.seconds, unit: words.left },
                Counts::Uses => Under::Count { word: words.uses, counter: self.shown.counter },
            },
            action: if self.shown.code.is_some() { words.use_it } else { words.add_secret },
            more: words.more,
        };
        show(&View::new(Name(name), Content::Drawing(&|canvas: &mut Canvas<'_>| home.draw(canvas))));
    }

    fn show_menu(&self, selected: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let deeds = self.deeds();
        let place = oxiflipper_design::Line::from_format(format_args!("{}/{}", self.place + 1, self.count()));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(deed) = row_at(&deeds, at) else { return };
            show(match deed {
                Deed::Cable => Row::new(words.cable, Action::press(words.type_it).sends()).icon(Icon::Usb),
                Deed::Bluetooth => Row::new("Bluetooth", Action::press(words.type_it).sends()).icon(Icon::Bluetooth),
                Deed::Next => Row::new(words.next_code, Action::press(words.get).commits()).icon(Icon::Plus),
                Deed::Edit => Row::of(Action::press(words.edit)).icon(Icon::Pencil),
                Deed::Place => Row::new(words.place, Action::press(words.change))
                    .icon(Icon::Move)
                    .detail(Detail::Choice(place.as_str().into())),
                Deed::Qr => Row::of(Action::press(words.show_qr)).icon(Icon::Eye),
                Deed::Delete => Row::of(Action::press(words.delete)).icon(Icon::Trash),
            });
        };
        let list = List { count: count_rows(&deeds), selected, row: &row, empty: None };
        show(&View::new(Name(self.name(words)), Content::Menu(list)));
    }

    fn show_more(&self, selected: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let rows = self.more();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(more) = row_at(&rows, at) else { return };
            // With an icon the longest of them would be cut on a device that is held upright.
            show(match more {
                More::Account => Row::new(words.this_account, Action::press(words.open)),
                More::New => Row::new(words.new_account, Action::press(words.add)),
                More::Settings => Row::new(words.settings, Action::press(words.open)),
                More::Lock => Row::of(Action::press(words.lock_now)),
            });
        };
        let list = List { count: count_rows(&rows), selected, row: &row, empty: None };
        show(&View::new(words.title, Content::List(list)));
    }

    fn show_pin(&self, purpose: Purpose, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let (heading, action) = match purpose {
            Purpose::Open => (words.your_pin, words.open),
            Purpose::New => (words.new_pin, words.done),
            Purpose::Again => (words.pin_again, words.done),
        };
        let hint = match (self.is_wrong, purpose) {
            (true, Purpose::Open) => words.wrong_pin,
            (true, _) => words.other_pin,
            _ => words.press_arrows,
        };
        let arrows = Arrows { heading, given: self.typed.count(), hint, action };
        show(&View::new(heading, Content::Drawing(&|canvas: &mut Canvas<'_>| arrows.draw(canvas))));
    }

    fn show_sure(&self, doubt: Doubt, selected: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let (title, icon, thing, answers) = match doubt {
            Doubt::Delete => (words.delete_it, Icon::Trash, self.name(words), [words.keep, words.delete]),
            Doubt::Leave => (
                words.leave_it,
                Icon::Pencil,
                self.draft.name().unwrap_or(words.new_account),
                [words.go_on, words.leave],
            ),
            Doubt::RemovePin => (words.remove_it, Icon::Lock, words.all_accounts, [words.keep, words.remove]),
            Doubt::Export => (words.export_it, Icon::Warning, words.all_accounts, [words.no, words.yes]),
        };
        let answers = answers.map(Action::press);
        let question = Question { icon, thing: Name(thing), words: "", by: "", answers: &answers, selected };
        show(&View::new(title, Content::Question(question)));
    }

    fn show_work(&self, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let Some(Work { job, after: After::Open(..), .. }) = &self.work else {
            return show(&View::new(words.title, Content::Loading(words.saving)));
        };
        let (heading, body) = words.locking;
        let progress = Some(Progress::Known(job.percent()));
        let message = Message { picture: Picture::Icon(Icon::Lock), heading, body, progress };
        show(&View { back: Some(words.stops), ..View::new(words.title, Content::Message(message)) });
    }

    fn show_done(done: Done, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let told: Told = match done {
            Done::Deleted => (words.deleted, ""),
            Done::Renewed => (words.renewed, words.old_file),
            Done::PinChanged => (words.pin_changed, words.old_file),
            Done::PinRemoved => (words.pin_removed, words.old_file),
        };
        show(&View::new(words.title, message(Picture::Icon(Icon::Check), told)));
    }
}

impl App for Authenticator {
    const ABOUT: About = About {
        id: "totp",
        name: Both { english: "Authenticator", portuguese: "Autenticador" },
        purpose: Both {
            english: "Shows the code that a login asks for after the password, and types it",
            portuguese: "Mostra o código que um login pede depois da senha, e o digita",
        },
        group: Group::Tools,
        folder: "totp",
        old_folder: Some("authenticator"),
        origin: Origin::Follows {
            source: "https://github.com/akopachov/flipper-zero_authenticator",
            authors: "Alexander Kopachov",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    /// The lock of the secrets has the number of the chip in it.
    const RIGHTS: Rights = Rights::NONE.with(Right::Keyboard).with(Right::Identity);

    const UNUSED: &'static [Part] = &[Part::Usb, Part::Bluetooth];

    const SCENES: &'static [Scene] = scenes::SCENES;

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        Self {
            id: [0; 8],
            book: None,
            lock: None,
            settings: Settings::default(),
            index: 0,
            shown: Shown::default(),
            screen: Screen::Home,
            behind: None,
            typed: Pin::default(),
            first: Pin::default(),
            is_wrong: false,
            draft: Draft::default(),
            asked: None,
            place: 0,
            work: None,
            is_typing: false,
            qr: None,
            session: None,
            last_key: with.now,
            wakes: None,
        }
    }

    fn opened(&mut self, _file: Option<&str>, with: &mut With<'_>) {
        self.begin(with);
        self.plan(with);
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match self.screen {
            Screen::Welcome(selected) => {
                let answers = [words.no_pin, words.pin].map(Action::press);
                let question = Question {
                    icon: Icon::Lock,
                    thing: Name(words.all_accounts),
                    words: "",
                    by: "",
                    answers: &answers,
                    selected,
                };
                show(&View::new(words.protect, Content::Question(question)));
            }
            Screen::Pin(purpose) => self.show_pin(purpose, words, show),
            Screen::Home => self.show_home(words, show),
            Screen::Menu(selected) => self.show_menu(selected, words, show),
            Screen::More(selected) => self.show_more(selected, words, show),
            Screen::Editor(selected) => self.draft.show(selected, words, show),
            Screen::Settings(selected) => self.show_settings(selected, language, show),
            Screen::Face => {
                let Settings { face, groups, .. } = self.settings;
                let picture = |canvas: &mut Canvas<'_>| draw::draw_face(canvas, words.face, face, groups);
                show(&View::new(words.face, Content::Drawing(&picture)));
            }
            Screen::Sure(doubt, selected) => self.show_sure(doubt, selected, words, show),
            Screen::Warning => {
                let view = View::new(Name(self.name(words)), message(Picture::Icon(Icon::Eye), words.qr));
                show(&View { action: Some(Action::press(words.show).commits()), ..view });
            }
            Screen::Qr => {
                let picture = |canvas: &mut Canvas<'_>| {
                    if let Some(code) = &self.qr {
                        code.draw(canvas);
                    }
                };
                let note = Some("".into());
                show(&View { note, ..View::new(Name(self.name(words)), Content::Drawing(&picture)) });
            }
            Screen::Working => self.show_work(words, show),
            Screen::Done(done) => Self::show_done(done, words, show),
            Screen::Problem(wrong, _) => wrong.show(language, show),
            Screen::Session => {
                let view = View::new(words.title, message(Picture::Icon(Icon::Usb), words.in_use));
                show(&View { back: Some(words.stops), ..view });
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        self.last_key = with.now;
        let change = match self.screen {
            Screen::Welcome(1) if is_ok => self.ask_new_pin(),
            Screen::Welcome(_) if is_ok => {
                let locked = self.lock_anew(Pin::default(), None, None, Way::Close, with);
                self.settle(locked, Way::Close)
            }
            Screen::Welcome(selected) => {
                self.screen = Screen::Welcome(step(selected, 2, touch));
                Change::Moved
            }
            Screen::Pin(purpose) => {
                let tried = self.touch_pin(purpose, touch, with);
                self.settle(tried, if purpose == Purpose::Open { Way::Close } else { self.way_from_pin() })
            }
            Screen::Home => {
                let tried = self.touch_home(touch, is_ok, with);
                self.settle(tried, Way::Close)
            }
            Screen::Menu(selected) => {
                let tried = self.touch_menu(selected, touch, is_ok, with);
                self.settle(tried, Way::Home)
            }
            Screen::More(selected) => self.touch_more(selected, touch, is_ok),
            Screen::Editor(selected) => {
                let tried = self.touch_editor(selected, touch, is_ok, with);
                self.settle(tried, Way::Editor)
            }
            Screen::Settings(selected) => self.touch_settings(selected, touch, is_ok),
            Screen::Face => match aside(self.settings.face.into(), faces::COUNT.into(), touch, false) {
                Some(face) => {
                    self.settings.face = face as u8;
                    Change::Moved
                }
                None if touch == Touch::Press(Key::Ok) => {
                    self.screen = Screen::Settings(options::FACE);
                    Change::Returned
                }
                None => Change::Stay,
            },
            Screen::Sure(doubt, selected) => self.touch_sure(doubt, selected, is_ok, touch, with),
            Screen::Warning if is_ok => {
                let tried = self.show_qr(with);
                self.settle(tried, Way::Home)
            }
            Screen::Done(_) if matches!(touch, Touch::Press(_)) => self.go_home(with),
            Screen::Warning
            | Screen::Qr
            | Screen::Working
            | Screen::Done(_)
            | Screen::Problem(..)
            | Screen::Session => Change::Stay,
        };
        self.plan(with);
        change
    }

    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        self.last_key = with.now;
        let change = match self.screen {
            Screen::Welcome(_) | Screen::Home => return None,
            Screen::Pin(_) if self.typed.pop() => Change::Moved,
            Screen::Pin(Purpose::Open) => return None,
            Screen::Pin(Purpose::Again) => {
                self.screen = Screen::Pin(Purpose::New);
                Change::Returned
            }
            Screen::Pin(Purpose::New) => {
                self.screen = if self.lock.is_none() { Screen::Welcome(1) } else { Screen::Settings(0) };
                Change::Returned
            }
            Screen::Menu(_) if self.place != self.index => {
                let shifted = self.shift(After::Show(self.place), with);
                self.settle(shifted, Way::Home)
            }
            Screen::Editor(_) if self.draft.has_changed => self.go(Screen::Sure(Doubt::Leave, 0)),
            Screen::Settings(_) => self.save_settings(with),
            Screen::Face => {
                self.screen = Screen::Settings(options::FACE);
                Change::Returned
            }
            Screen::Sure(Doubt::Export, _) | Screen::Session => {
                self.stop_session();
                self.go_home(with)
            }
            Screen::Sure(doubt, _) => {
                self.screen = self.before(doubt);
                Change::Returned
            }
            Screen::Working => {
                let way_back = self.work.as_ref().map_or(Way::Home, |work| {
                    work.job.cancel(with.files);
                    work.way_back
                });
                self.work = None;
                self.stop_session();
                self.place = self.index;
                self.return_to(way_back, with)?
            }
            Screen::Problem(_, way) => self.return_to(way, with)?,
            Screen::Menu(_) | Screen::More(_) | Screen::Editor(_) | Screen::Warning | Screen::Qr | Screen::Done(_) => {
                self.qr = None;
                self.go_home(with)
            }
        };
        self.plan(with);
        Some(change)
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        self.last_key = with.now;
        let change = if let Answer::Typed(typed) = answer {
            self.end_typing(typed.end, with)
        } else {
            if let Some(asked) = self.asked.take() {
                self.draft.take(asked, answer);
            }
            Change::Returned
        };
        self.plan(with);
        change
    }

    fn strokes(&mut self, from: u32, into: &mut [Stroke], with: &mut With<'_>) -> usize {
        if from == 0 {
            // Time went by while it waited for the computer, so this is the code of now. What went wrong is told after it.
            if self.refresh(with).is_err() {
                return 0;
            }
            if self.settings.sound {
                with.sound.play(&[74, 64, 53].map(|key| Note::new(Pitch::key(key), 50)));
            }
        }
        let (mut at, mut count) = (0, 0);
        self.give_strokes(&mut |stroke| {
            if at >= from
                && let Some(place) = into.get_mut(count)
            {
                (*place, count) = (stroke, count + 1);
            }
            at += 1;
        });
        count
    }

    fn wakes(&self) -> Option<u32> {
        self.wakes
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        let is_late = self.locks_at().is_some_and(|then| then.wrapping_sub(with.now) as i32 <= 0);
        let change = if self.work.is_some() {
            self.work(with)
        } else if is_late {
            // The QR code is gone with the lock, so it is asked for again.
            self.behind = Some(if matches!(self.screen, Screen::Qr) { Screen::Warning } else { self.screen });
            self.close_accounts();
            Change::Opened
        } else if matches!(self.screen, Screen::Home) {
            self.tick(with)
        } else {
            Change::Stay
        };
        self.plan(with);
        change
    }

    fn clock_set(&mut self, with: &mut With<'_>) -> Change {
        let change = if matches!(self.screen, Screen::Home) { self.tick(with) } else { Change::Stay };
        self.plan(with);
        change
    }

    fn leave(&mut self, with: &mut With<'_>) {
        if let Some(Work { job, after: After::Open(..), .. }) = &self.work {
            // Whoever closes the app does not wait for a new lock, and the old one is still good.
            return job.cancel(with.files);
        }
        let is_new = |book: &Book| book.settings != self.settings;
        if self.work.is_none() && self.book.as_ref().is_some_and(is_new) {
            self.save_settings(with);
        }
        if self.work.is_none() && self.lock.is_some() && self.place != self.index {
            let _ = self.shift(After::Show(self.place), with);
        }
        let Some(Work { job, .. }) = &mut self.work else { return };
        while let Ok(false) = job.step(with.files, with.device) {}
    }

    /// Whoever reads the QR code needs the light, for as long as it takes.
    fn keeps_light(&self) -> bool {
        matches!(self.screen, Screen::Qr)
    }
}
