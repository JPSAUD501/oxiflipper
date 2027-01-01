// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{
    Action, Canvas, Content, Detail, Icon, Journey, Key, Line, List, Message, Picture, Row, Status, Text, Touch, View,
    step,
    system::{Lock, Moon, Passcode},
};
use oxiflipper_stays::Stays;

use crate::{
    area::Backdrop,
    beside::Goes,
    condition::Condition,
    settings::Settings,
    shown::{Eye, Known, Seen},
    words::{self, Language, common},
};

/// How many steps a passcode has.
const SHORTEST: usize = 4;
const LONGEST: usize = 10;
/// After this many wrong ones in a row, none is taken for a while, in milliseconds. It is twice as long each time, up
/// to four minutes, so that nobody goes through all of them in an afternoon.
const TRIES: u8 = 3;
const WAIT: u32 = 30_000;
const MOST_TIMES_LONGER: u32 = 3;
/// After so many wrong ones everything is deleted, when the person wants that.
const LAST: u8 = 10;
/// How long the lock shows which key opens it after another one was pressed, in milliseconds.
const REFUSING: u32 = 300;
/// How long the steps that were given stay without another one, in milliseconds.
const PATIENCE: u32 = 10_000;

/// The keys that open the device, in order.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
pub struct Code(Steps);

/// The steps given so far. The places after them are `None`, so two are equal only when every step is.
#[derive(Clone, Copy, PartialEq, Eq, Default, Stays)]
struct Steps([Option<Key>; LONGEST]);

impl Steps {
    fn of(keys: &[Key]) -> Self {
        let mut steps = Self::default();
        keys.iter().for_each(|key| steps.push(*key));
        steps
    }

    fn count(&self) -> usize {
        self.0.iter().flatten().count()
    }

    fn push(&mut self, key: Key) {
        if let Some(place) = self.0.iter_mut().find(|step| step.is_none()) {
            *place = Some(key);
        }
    }

    /// Takes the last one back, if there is one.
    fn pop(&mut self) -> bool {
        self.0.iter_mut().rev().find(|step| step.is_some()).and_then(Option::take).is_some()
    }
}

impl Code {
    pub const SHORTEST: usize = SHORTEST;
    pub const LONGEST: usize = LONGEST;

    /// Not with Back, which always leaves.
    pub fn new(keys: &[Key]) -> Option<Self> {
        let is_code = (SHORTEST..=LONGEST).contains(&keys.len()) && !keys.contains(&Key::Back);
        is_code.then(|| Self(Steps::of(keys)))
    }

    /// How many steps it has.
    pub fn count(&self) -> usize {
        self.0.count()
    }

    /// Whether these are its steps.
    pub fn is(&self, keys: &[Key]) -> bool {
        Self::new(keys).is_some_and(|other| other.0 == self.0)
    }
}

/// The wrong passcodes in a row, wherever one is asked for. There is one count, so that no other screen gives more tries.
///
/// A wrong one is first counted, then kept, and only then said to be wrong. So whoever pulls the battery out as soon as
/// they see it has not won a try. The shell gives out what is to be kept: see [`Shell::lock_to_keep`](crate::Shell).
#[derive(Clone, Copy, Default, Debug)]
pub struct Tries {
    wrong: u8,
    stands: Stands,
    /// When one was last said to be wrong.
    refused: Option<u32>,
    now: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Stands {
    #[default]
    Takes,
    /// One was wrong, and nobody hears that before it is kept.
    Checks,
    /// None is taken until then. `is_kept` is whether the count could be written down.
    Waits { until: u32, is_kept: bool },
}

/// What came of a whole passcode.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Answer {
    Right,
    /// It is not known yet: see [`Tries::is_checking`].
    Checking,
    /// Nobody looked at it, because none is taken now.
    NotTaken,
}

impl Tries {
    /// After a restart. Nobody knows how long the device was off: its clock may have stopped, or somebody set it back. So a
    /// wait that may still have gone on begins again, whole, and is never shorter than it was.
    pub(crate) fn brought_back(wrong: u8, now: u32) -> Self {
        let mut tries = Self { wrong, now, ..Self::default() };
        tries.stands = tries.wait_after();
        tries
    }

    pub const fn wrong(&self) -> u8 {
        self.wrong
    }

    /// Whether the last one was wrong and that is not kept yet. The screen stays as it is meanwhile, which is for a few
    /// milliseconds.
    pub fn is_checking(&self) -> bool {
        self.stands == Stands::Checks
    }

    /// Whether steps count now.
    pub fn takes(&self) -> bool {
        self.stands == Stands::Takes
    }

    /// Whether the one that is being looked at is the last that there is, when everything is deleted after ten.
    pub(crate) fn is_last(&self, erases: bool) -> bool {
        erases && self.is_checking() && self.wrong >= LAST
    }

    /// For how long no passcode is taken yet, in milliseconds.
    pub fn wait(&self) -> u32 {
        let Stands::Waits { until, .. } = self.stands else { return 0 };
        // What is over is a moment before now, which is a long time ahead on a clock that goes round.
        Some(until.wrapping_sub(self.now)).filter(|left| *left <= WAIT << MOST_TIMES_LONGER).unwrap_or(0)
    }

    /// How long ago one was said to be wrong, in milliseconds.
    pub fn refused_for(&self) -> Option<u32> {
        self.refused.map(|since| self.now.wrapping_sub(since))
    }

    /// Whether these keys are the passcode.
    pub fn give(&mut self, code: &Code, keys: &[Key]) -> Answer {
        self.compare(code, Steps::of(keys))
    }

    fn compare(&mut self, Code(steps): &Code, given: Steps) -> Answer {
        if !self.takes() {
            return Answer::NotTaken;
        }
        if given == *steps {
            *self = Self { now: self.now, ..Self::default() };
            return Answer::Right;
        }
        (self.wrong, self.stands) = (self.wrong.saturating_add(1), Stands::Checks);
        Answer::Checking
    }

    /// The count of the last wrong one was written down, or could not be. Without that a restart would take the try back,
    /// so the next one waits.
    pub(crate) fn was_counted(&mut self, is_kept: bool) {
        let until = self.now.wrapping_add(WAIT);
        self.stands = if is_kept { self.wait_after() } else { Stands::Waits { until, is_kept } };
        self.refused = Some(self.now);
    }

    /// 255 is one of those with a wait, so the count can stop there.
    fn wait_after(&self) -> Stands {
        let times = u32::from(self.wrong / TRIES);
        if times == 0 || !self.wrong.is_multiple_of(TRIES) {
            return Stands::Takes;
        }
        let wait = WAIT << (times - 1).min(MOST_TIMES_LONGER);
        Stands::Waits { until: self.now.wrapping_add(wait), is_kept: true }
    }

    /// When [`Tries::tick`] has something to do, in milliseconds.
    pub(crate) fn changes_in(&self) -> Option<u32> {
        let refused = self.refused_for().map(|since| WAIT.saturating_sub(since));
        let wait = Some(self.wait()).filter(|left| *left > 0);
        [refused, wait].iter().flatten().min().copied()
    }

    /// The clock goes round, and what is over does not come back with it.
    pub(crate) fn tick(&mut self, now: u32) {
        self.now = now;
        self.refused = self.refused.filter(|since| now.wrapping_sub(*since) < WAIT);
        if matches!(self.stands, Stands::Waits { .. }) && self.wait() == 0 {
            self.stands = Stands::Takes;
        }
    }

    /// What to say under the places of the steps, before the first one is given again.
    pub fn hint(&self, language: Language, erases: bool) -> Line {
        let say = |words: words::Both| words.of(language);
        let left = self.wait().div_ceil(1000);
        match (self.stands, self.wrong) {
            (Stands::Waits { is_kept: true, .. }, _) => {
                Line::from_format(format_args!("{} {left}\u{a0}s", say(words::WRONG_WAIT)))
            }
            (Stands::Waits { is_kept: false, .. }, _) => {
                Line::from_format(format_args!("{} {left}\u{a0}s", say(words::NOT_COUNTED)))
            }
            (Stands::Checks, _) | (Stands::Takes, 0) => Line::of(say(words::ARROWS_AND_OK)),
            (_, wrong) if erases && wrong >= LAST - 1 => Line::of(say(words::LAST_TRY)),
            (_, 1) => Line::of(say(words::ONE_WRONG)),
            (_, wrong) => match language {
                Language::English => Line::from_format(format_args!("{wrong} wrong. Try again")),
                Language::Portuguese => Line::from_format(format_args!("{wrong} erros. Tente de novo")),
            },
        }
    }
}

/// What the lock has to find again after a restart. Whoever keeps it keeps all of it together, or none of it.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct LockRecord {
    pub code: Option<Code>,
    /// Wrong ones in a row.
    pub wrong: u8,
    /// The device was locked, so it is when it starts again.
    pub is_locked: bool,
    pub erase: Erase,
}

/// Everything goes after ten wrong passcodes, when the person chose that.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Erase {
    #[default]
    No,
    /// It began. Until all is gone nothing opens the device, and a restart goes on with it.
    Going,
    /// It is over, and nobody read that yet.
    Over(Erased),
}

/// What is gone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Erased {
    All,
    /// Some of what is on the card may still be there.
    AllButCard,
    /// What the device keeps on itself, and nobody wanted more. The card is as it was.
    Settings,
}

/// The device kept something of its lock, and this firmware cannot read it: it is damaged, or of a later firmware.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Unreadable;

impl LockRecord {
    /// How many bytes it takes.
    pub const SIZE: usize = 3 + LONGEST.div_ceil(2);
    const IS_LOCKED: u8 = 1 << 7;

    /// The passcode is in there as it is, for whoever can read the flash of the chip.
    pub fn to_bytes(&self) -> [u8; Self::SIZE] {
        let mut bytes = [0; Self::SIZE];
        let erase = match self.erase {
            Erase::No => 0,
            Erase::Going => 1,
            Erase::Over(Erased::All) => 2,
            Erase::Over(Erased::AllButCard) => 3,
            Erase::Over(Erased::Settings) => 4,
        };
        bytes[0] = erase | if self.is_locked { Self::IS_LOCKED } else { 0 };
        bytes[1] = self.wrong;
        if let Some(Code(steps)) = &self.code {
            bytes[2] = steps.count() as u8;
            for (at, key) in steps.0.iter().flatten().enumerate() {
                bytes[3 + at / 2] |= (*key as u8) << (4 * (at % 2));
            }
        }
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Unreadable> {
        Self::read(bytes).ok_or(Unreadable)
    }

    fn read(bytes: &[u8]) -> Option<Self> {
        let [first, wrong, count, steps @ ..] = <&[u8; Self::SIZE]>::try_from(bytes).ok()?;
        let erase = match first & !Self::IS_LOCKED {
            0 => Erase::No,
            1 => Erase::Going,
            2 => Erase::Over(Erased::All),
            3 => Erase::Over(Erased::AllButCard),
            4 => Erase::Over(Erased::Settings),
            _ => return None,
        };
        let count = usize::from(*count);
        let code = if count == 0 {
            None
        } else {
            let mut keys = [Key::Back; LONGEST];
            for (at, key) in keys.iter_mut().enumerate().take(count) {
                *key = *Key::ALL.get(usize::from(steps[at / 2] >> (4 * (at % 2)) & 0xF))?;
            }
            Some(Code::new(keys.get(..count)?)?)
        };
        Some(Self { code, wrong: *wrong, is_locked: first & Self::IS_LOCKED != 0, erase })
    }
}

/// What the shell knows of the locked device.
pub(crate) struct State<'a> {
    pub settings: &'a Settings,
    pub known: Known<'a>,
    /// Something came that the person has not seen.
    pub is_waiting: bool,
    /// For how long Back is down.
    pub down_for: u32,
    /// Whether this device can be turned off from here.
    pub turns_off: bool,
    pub behind: Option<&'a dyn Backdrop>,
    pub now: u32,
}

/// What a touch on the lock does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Did {
    Nothing,
    Opens,
    TurnsOff,
    ChangesSound,
    /// The person wants it, because nothing else is left to open it with, or it did not go to its end.
    ErasesAll,
    /// The person read what was erased.
    HasRead,
}

/// A row of the panel on the lock. All but the first one are done without the passcode.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Quick {
    Unlock,
    Sound,
    TurnOff,
}

/// To open it is first, because that is what a held Back did before there was a passcode.
fn quick(settings: &Settings, turns_off: bool) -> impl Iterator<Item = Quick> + Clone {
    let has = [true, settings.sound.is_some(), turns_off && settings.lock.turns_off];
    [Quick::Unlock, Quick::Sound, Quick::TurnOff].into_iter().zip(has).filter_map(|(row, has)| has.then_some(row))
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Screen {
    #[default]
    Closed,
    /// The passcode is asked for, and these were given.
    Asks(Steps),
    /// Nobody can say what the passcode is.
    Lost,
    Panel(usize),
    /// Everything is being deleted, and so much is done.
    Erases(u8),
    /// It ended before all was gone.
    NotErased,
    Erased(Erased),
}

/// The device while it is locked. Only Back wakes it, so that nothing happens in a pocket. Without a passcode it has to
/// be held, because one touch is not enough to be on purpose.
pub(crate) struct Locked {
    opens: Opens,
    screen: Screen,
    /// When the last key was, or when one began to count again.
    touched: u32,
    /// When a key was pressed last that does not open it, for as long as the hint says which one does.
    tried: Option<u32>,
}

/// What opens a locked device.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Opens {
    /// Back, held.
    Back,
    Code(Code),
    /// The passcode was kept, and cannot be read: see [`Unreadable`].
    Nothing,
}

impl Opens {
    /// What Back leads to.
    fn asks(&self) -> Screen {
        match self {
            Self::Back => Screen::Closed,
            Self::Code(_) => Screen::Asks(Steps::default()),
            Self::Nothing => Screen::Lost,
        }
    }
}

impl Locked {
    pub fn new(opens: Opens) -> Self {
        Self { opens, screen: Screen::default(), touched: 0, tried: None }
    }

    pub fn touch(&mut self, touch: Touch, is_ok: bool, settings: &mut Settings, turns_off: bool, now: u32) -> Did {
        self.touched = now;
        match (self.screen, touch, &self.opens) {
            (Screen::Erases(_), ..) => {}
            (Screen::Erased(_), Touch::Press(Key::Back), _) => return Did::HasRead,
            (Screen::Erased(_), ..) if is_ok => return Did::HasRead,
            (Screen::Closed, Touch::Hold(Key::Back), Opens::Back) => return Did::Opens,
            (Screen::Closed, Touch::Press(Key::Back), opens @ (Opens::Code(_) | Opens::Nothing)) => {
                self.screen = opens.asks();
            }
            (Screen::Closed, Touch::Press(_), _) => self.tried = Some(now),
            (Screen::Closed, Touch::Hold(Key::Back), opens) => {
                let has_rows = quick(settings, turns_off).count() > 1;
                self.screen = if has_rows { Screen::Panel(0) } else { opens.asks() };
            }
            (Screen::Lost | Screen::NotErased, ..) if is_ok => return Did::ErasesAll,
            (Screen::Lost, Touch::Press(Key::Back), _) => self.screen = Screen::Closed,
            (Screen::Asks(mut given), Touch::Press(Key::Back), _) => {
                // Nothing of a passcode is taken back while it is being looked at.
                self.screen =
                    if !settings.tries.is_checking() && given.pop() { Screen::Asks(given) } else { Screen::Closed };
            }
            // A slow OK is a step like any other.
            (Screen::Asks(mut given), Touch::Press(key) | Touch::Hold(key @ Key::Ok), Opens::Code(code))
                if key != Key::Back && settings.tries.takes() =>
            {
                given.push(key);
                self.screen = Screen::Asks(given);
                if given.count() == code.count() && settings.tries.compare(code, given) == Answer::Right {
                    return Did::Opens;
                }
            }
            (Screen::Panel(_), Touch::Press(Key::Back), _) => self.screen = Screen::Closed,
            (Screen::Panel(selected), ..) => {
                let is_sideways = matches!(touch, Touch::Press(Key::Left | Key::Right));
                match quick(settings, turns_off).nth(selected) {
                    Some(Quick::Unlock) if is_ok => self.screen = self.opens.asks(),
                    Some(Quick::TurnOff) if is_ok => return Did::TurnsOff,
                    Some(Quick::Sound) if is_ok || is_sideways => return Did::ChangesSound,
                    _ => self.screen = Screen::Panel(step(selected, quick(settings, turns_off).count(), touch)),
                }
            }
            _ => {}
        }
        Did::Nothing
    }

    /// Whether every key counts, because the person is doing something on it or has something to read.
    pub fn is_asking(&self) -> bool {
        !matches!(self.screen, Screen::Closed | Screen::Erases(_))
    }

    /// Whether it only says how the device is and how to open it.
    pub fn is_closed(&self) -> bool {
        self.screen == Screen::Closed
    }

    /// The passcode that was given was wrong, so the steps begin again.
    pub fn refuses(&mut self) {
        if let Screen::Asks(_) = self.screen {
            self.screen = Screen::Asks(Steps::default());
        }
    }

    pub const fn has_panel(&self) -> bool {
        matches!(self.screen, Screen::Panel(_))
    }

    pub fn is_erasing(&self) -> bool {
        matches!(self.screen, Screen::Erases(_))
    }

    pub const fn erases(&mut self, percent: u8) {
        self.screen = Screen::Erases(if percent > 100 { 100 } else { percent });
    }

    pub const fn did_not_erase(&mut self) {
        self.screen = Screen::NotErased;
    }

    pub const fn has_erased(&mut self, what: Erased) {
        self.screen = Screen::Erased(what);
    }

    /// How long what somebody began stays, in milliseconds, once a passcode is taken.
    pub fn closes_in(&self, now: u32) -> Option<u32> {
        let is_begun = matches!(self.screen, Screen::Asks(_) | Screen::Lost | Screen::Panel(_));
        is_begun.then(|| PATIENCE.saturating_sub(now.wrapping_sub(self.touched)))
    }

    /// Whether it stops to say now that another key opens it.
    pub fn stops_refusing(&mut self, now: u32) -> bool {
        self.tried.take_if(|since| now.wrapping_sub(*since) >= REFUSING).is_some()
    }

    /// When [`Self::stops_refusing`] has something to say, in milliseconds.
    pub fn refuses_for(&self, now: u32) -> Option<u32> {
        self.tried.map(|since| REFUSING.saturating_sub(now.wrapping_sub(since)))
    }

    /// A passcode that somebody began and left is not there for the next one to end. It says so when that happens.
    pub fn tick(&mut self, tries: &Tries, now: u32) -> bool {
        if !tries.takes() {
            self.touched = now.wrapping_add(tries.wait());
            return false;
        }
        let is_left = self.closes_in(now) == Some(0);
        if is_left {
            self.screen = Screen::Closed;
        }
        is_left
    }

    #[inline(never)]
    pub fn show(&self, to: &mut dyn Eye, state: &State<'_>) {
        let settings = state.settings;
        let say = |words: words::Both| words.of(settings.language);
        match (self.screen, &self.opens) {
            (Screen::Asks(given), Opens::Code(code)) => {
                let tries = &settings.tries;
                let hint = if given.count() == 0 {
                    tries.hint(settings.language, settings.lock.erase_after_ten)
                } else {
                    Line::of(say(words::ARROWS_AND_OK))
                };
                let refused_for = tries.refused_for().filter(|_| given.count() == 0);
                let (heading, given, hint) = (say(words::PASSCODE), given.count(), hint.as_str());
                let (length, waits) = (code.count(), tries.wait());
                let passcode = Passcode { heading, length, given, last: None, refused_for, waits, hint };
                to.see("", "lock.passcode", Seen::Passcode(&passcode));
            }
            (Screen::Lost, _) => {
                let erase = Action::hold(say(words::DELETE)).commits();
                notice(to, "lock.lost", settings, (Icon::Warning, words::CODE_LOST, words::ONLY_ERASING, erase));
            }
            (Screen::Panel(selected), _) => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match quick(settings, state.turns_off).nth(at) {
                    Some(Quick::Unlock) => show(Row::of(Action::press(say(common::OPEN))).icon(Icon::Key)),
                    Some(Quick::TurnOff) => show(Row::of(Action::hold(say(words::TURN_OFF))).icon(Icon::Power)),
                    Some(Quick::Sound) => show(sound(settings)),
                    None => {}
                };
                let count = quick(settings, state.turns_off).count();
                let list = List { count, selected, row: &row, empty: None };
                let view = View::new(say(words::LOCKED), Content::List(list));
                with_status(state, true, |status| to.see("", "lock.panel", Seen::View(&View { status, ..view })));
            }
            (Screen::Erases(percent), _) => {
                let why = if settings.tries.wrong() >= LAST { words::TEN_WRONG } else { words::CODE_LOST };
                let journey = Journey { heading: say(words::ERASING), body: say(why), percent };
                to.see("", "lock.erasing", Seen::View(&View::new("", Content::Journey(journey))));
            }
            (Screen::NotErased, _) => {
                let (heading, body) = (words::NOT_ERASED, words::STAYS_LOCKED);
                let again = Action::press(say(common::TRY_AGAIN));
                notice(to, "lock.not-erased", settings, (Icon::Warning, heading, body, again));
            }
            (Screen::Erased(what), _) => {
                let (icon, heading, body) = match what {
                    Erased::All => (Icon::Trash, words::ERASED, words::IS_AS_NEW),
                    Erased::AllButCard => (Icon::Warning, words::CARD_STAYED, words::CARD_IS_READABLE),
                    Erased::Settings => (Icon::Check, words::RESET, words::CARD_IS_AS_IT_WAS),
                };
                notice(to, "lock.erased", settings, (icon, heading, body, Action::press(say(common::GOT_IT))));
            }
            _ => self.show_closed(to, state),
        }
    }

    /// Apart, for the stack.
    #[inline(never)]
    fn show_closed(&self, to: &mut dyn Eye, state: &State<'_>) {
        let (settings, shows) = (state.settings, &state.settings.lock_shows);
        let say = |words: words::Both| words.of(settings.language);
        let known = state.known.condition;
        let time = known.filter(|known| shows.time && !known.time.as_str().is_empty()).map(|known| {
            let time = known.time.as_str();
            // With the seconds it is never longer than this.
            if shows.seconds {
                Text::<16>::from_format(format_args!("{time}:{:02}", known.seconds))
            } else {
                Text::of(time)
            }
        });
        let date = known.and_then(|known| known.date).filter(|_| shows.date).map(|date| date.say(settings.language));
        let is_held = matches!(self.opens, Opens::Back);
        let (hint, down_for) = if is_held { (common::OPEN, state.down_for) } else { (words::PASSCODE, 0) };
        let draw = state.behind.map(|behind| move |canvas: &mut Canvas<'_>| behind.draw(canvas));
        let lock = Lock {
            time: time.as_ref().map_or("", Text::as_str),
            half: known.filter(|_| time.is_some()).map_or("", Condition::half),
            date: date.as_ref().map_or("", Line::as_str),
            note: if state.is_waiting { say(words::WAITING) } else { "" },
            hint: if shows.hint { say(hint) } else { "" },
            is_held,
            moon: known.and_then(|known| moon(known.clock, settings.language)).unwrap_or_default(),
            down_for,
            tried_for: self.tried.map(|since| state.now.wrapping_sub(since)),
            behind: draw.as_ref().map(|draw| draw as &dyn Fn(&mut Canvas<'_>)),
            status: None,
        };
        with_status(state, shows.line, |status| to.see("", "lock", Seen::Lock(&Lock { status, ..lock })));
    }
}

/// The moon of this moment, in seconds since 1970, by the mean length of its month. It is never a day off.
fn moon(clock: u64, language: Language) -> Option<Moon> {
    /// It was new on 6 January 2000, at 18:14 UTC.
    const NEW: u64 = 947_182_440;
    const MONTH: u64 = 2_551_443;
    let days = clock.checked_sub(NEW)? % MONTH / 86_400;
    // Nobody tells the device where it is, and most who speak Portuguese live in the south.
    Some(Moon { days: days as u8, is_south: language == Language::Portuguese })
}

/// How it stands with what is deleted, with what OK does.
fn notice(
    to: &mut dyn Eye,
    name: &'static str,
    settings: &Settings,
    what: (Icon, words::Both, words::Both, Action<'_>),
) {
    let say = |words: words::Both| words.of(settings.language);
    let (icon, heading, body, action) = what;
    let message = Message { picture: Picture::Icon(icon), heading: say(heading), body: say(body), progress: None };
    let action = Some(action);
    to.see("", name, Seen::View(&View { action, ..View::new(say(words::PASSCODE), Content::Message(message)) }));
}

/// With the line at the top, when it is wanted. What the person has to know is said in any case: a way that is open while
/// it is locked, and what goes on.
fn with_status(state: &State<'_>, is_wanted: bool, show: impl FnOnce(Option<Status<'_>>)) {
    let (settings, known) = (state.settings, &state.known);
    let has_to_know = settings.lock.usb || settings.lock.bluetooth || known.goes != Goes::default();
    let marks = known.marks_with(settings, true, state.is_waiting);
    let status = known.status(settings, &marks).filter(|_| is_wanted || has_to_know);
    // The large time is right under it.
    show(status.map(|status| Status { time: if settings.lock_shows.time { "" } else { status.time }, ..status }));
}

/// The row of silence, in the quick panel and on the lock.
pub(crate) fn sound(settings: &Settings) -> Row<'static> {
    let is_on = settings.sound.unwrap_or_default();
    Row::new(words::SOUND.of(settings.language), Action::press(common::CHANGE.of(settings.language)))
        .icon(if is_on { Icon::Sound } else { Icon::Mute })
        .detail(Detail::Switch(is_on))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RIGHT: [Key; 4] = [Key::Up, Key::Ok, Key::Down, Key::Left];

    fn give(locked: &mut Locked, settings: &mut Settings, keys: &[Key], now: u32) -> bool {
        settings.tries.tick(now);
        keys.iter().any(|key| locked.touch(Touch::Press(*key), false, settings, false, now) == Did::Opens)
    }

    #[test]
    fn a_passcode_that_was_left_has_to_begin_again_and_back_takes_one_step() {
        let (mut locked, mut settings) =
            (Locked::new(Opens::Code(Code::new(&RIGHT).expect("a passcode"))), Settings::default());
        assert!(!give(&mut locked, &mut settings, &[Key::Back, Key::Up, Key::Ok], 0));
        assert!(locked.tick(&settings.tries, PATIENCE));
        assert!(!give(&mut locked, &mut settings, &[Key::Down, Key::Left], PATIENCE));
        assert!(!give(&mut locked, &mut settings, &[Key::Back, Key::Up, Key::Down, Key::Back], PATIENCE));
        assert!(give(&mut locked, &mut settings, &[Key::Ok, Key::Down, Key::Left], PATIENCE));
    }

    #[test]
    fn what_is_kept_comes_back_as_it_was_and_no_other_bytes_do() {
        let longest = [Key::Left, Key::Ok, Key::Up, Key::Down, Key::Right, Key::Right, Key::Up, Key::Ok, Key::Ok];
        for code in [None, Code::new(&RIGHT), Code::new(&longest), Code::new(&[longest[0]; LONGEST])] {
            let over = [Erased::All, Erased::AllButCard, Erased::Settings].map(Erase::Over);
            for erase in [Erase::No, Erase::Going].into_iter().chain(over) {
                for is_locked in [false, true] {
                    let record = LockRecord { code, wrong: 7, is_locked, erase };
                    assert!(LockRecord::from_bytes(&record.to_bytes()) == Ok(record));
                }
            }
        }
        let bytes = LockRecord { code: Code::new(&RIGHT), ..LockRecord::default() }.to_bytes();
        // Something else that is erased, a passcode that is too short or too long, and a key that there is not.
        for (at, wrong) in [(0, 5), (2, 3), (2, 11), (2, 255), (3, 0xFF)] {
            let mut bytes = bytes;
            bytes[at] = wrong;
            assert!(LockRecord::from_bytes(&bytes).is_err(), "{at}: {wrong}");
        }
        assert!(LockRecord::from_bytes(&bytes[1..]).is_err());
    }
}
