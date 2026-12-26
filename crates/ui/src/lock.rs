// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{
    Action, Content, Detail, Icon, Journey, Key, Line, List, Row, Status, Touch, View, step,
    system::{Lock, Passcode},
};
use oxiflipper_stays::Stays;

use crate::{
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
const TRIES: u32 = 3;
const WAIT: u32 = 30_000;
const MOST_TIMES_LONGER: u32 = 3;
/// After so many wrong ones everything is deleted, when the person wants that.
const LAST: u32 = 10;
/// How long the steps that were given stay without another one, in milliseconds.
const PATIENCE: u32 = 10_000;

/// The keys that open the device, in order.
#[derive(Clone, Copy, Stays)]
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

/// The wrong passcodes in a row, wherever one is asked for. Whoever keeps the passcode keeps this with it, so that turning
/// the device off and on does not begin again.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Tries {
    wrong: u32,
    /// Until when none is taken.
    until: Option<u32>,
}

impl Tries {
    /// As it was kept: how many there were, and for how many milliseconds none is taken yet.
    pub const fn kept(wrong: u32, left: u32, now: u32) -> Self {
        Self { wrong, until: if left == 0 { None } else { Some(now.wrapping_add(left)) } }
    }

    pub const fn wrong(&self) -> u32 {
        self.wrong
    }

    /// For how long no passcode is taken yet, in milliseconds.
    pub fn wait(&self, now: u32) -> u32 {
        // What is over is a moment before now, which is a long time ahead on a clock that goes round.
        let longest = WAIT << MOST_TIMES_LONGER;
        self.until.map(|until| until.wrapping_sub(now)).filter(|left| *left <= longest).unwrap_or(0)
    }

    /// Whether these keys are the passcode. Nothing counts while none is taken.
    pub fn give(&mut self, code: &Code, keys: &[Key], now: u32) -> bool {
        self.wait(now) == 0 && self.compare(code, Steps::of(keys), now)
    }

    fn compare(&mut self, Code(steps): &Code, given: Steps, now: u32) -> bool {
        if given == *steps {
            *self = Self::default();
            return true;
        }
        self.wrong += 1;
        let times = (self.wrong / TRIES).saturating_sub(1).min(MOST_TIMES_LONGER);
        self.until = self.wrong.is_multiple_of(TRIES).then(|| now.wrapping_add(WAIT << times));
        false
    }

    /// The clock goes round, and what is over does not come back with it.
    fn tick(&mut self, now: u32) {
        self.until = self.until.filter(|_| self.wait(now) > 0);
    }

    /// What to say under the places of the steps, before the first one is given again.
    pub fn hint(&self, language: Language, erases: bool, now: u32) -> Line {
        let say = |words: words::Both| words.of(language);
        match (self.wait(now).div_ceil(1000), self.wrong) {
            (0, 0) => Line::of(say(words::ARROWS_AND_OK)),
            (0, wrong) if erases && wrong + 1 == LAST => Line::of(say(words::LAST_TRY)),
            (0, 1) => Line::of(say(words::ONE_WRONG)),
            (0, wrong) => match language {
                Language::English => Line::from_format(format_args!("{wrong} wrong. Try again")),
                Language::Portuguese => Line::from_format(format_args!("{wrong} erros. Tente de novo")),
            },
            (left, _) => Line::from_format(format_args!("{} {left} s", say(words::WRONG_WAIT))),
        }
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
}

/// What a touch on the lock does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Did {
    Nothing,
    Opens,
    TurnsOff,
    ChangesSound,
}

/// A row of what can be done without the passcode.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Quick {
    TurnOff,
    Sound,
}

fn quick(settings: &Settings, turns_off: bool) -> impl Iterator<Item = Quick> + Clone {
    let has = [turns_off && settings.lock.turns_off, settings.sound.is_some()];
    [Quick::TurnOff, Quick::Sound].into_iter().zip(has).filter_map(|(row, has)| has.then_some(row))
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Screen {
    #[default]
    Closed,
    /// The passcode is asked for, and these were given.
    Asks(Steps),
    Panel(usize),
    /// Everything is being deleted, and so much is done.
    Erases(u8),
}

/// The device while it is locked. Only Back wakes it, so that nothing happens in a pocket. Without a passcode it has to
/// be held, because one touch is not enough to be on purpose.
#[derive(Default)]
pub(crate) struct Locked {
    /// What opens it, when it asks for something.
    code: Option<Code>,
    screen: Screen,
    /// When the last key was.
    touched: u32,
    /// When the last wrong one was.
    refused: Option<u32>,
    /// When a key was down last that does not open it.
    tried: Option<u32>,
}

impl Locked {
    pub fn new(code: Option<Code>) -> Self {
        Self { code, ..Self::default() }
    }

    pub fn touch(&mut self, touch: Touch, is_ok: bool, settings: &mut Settings, turns_off: bool, now: u32) -> Did {
        self.touched = now;
        match (self.screen, touch, &self.code) {
            (Screen::Erases(_), ..) => {}
            (Screen::Closed, Touch::Hold(Key::Back), None) => return Did::Opens,
            (Screen::Closed, Touch::Press(_), None) => self.tried = Some(now),
            (Screen::Closed, Touch::Press(key), Some(_)) if key != Key::Back => self.tried = Some(now),
            (Screen::Closed, Touch::Press(Key::Back), Some(_)) => self.screen = Screen::Asks(Steps::default()),
            (Screen::Closed, Touch::Hold(Key::Back), Some(_)) => {
                let has_rows = quick(settings, turns_off).next().is_some();
                self.screen = if has_rows { Screen::Panel(0) } else { Screen::Asks(Steps::default()) };
            }
            (Screen::Asks(mut given), Touch::Press(Key::Back), _) => {
                self.screen = if given.pop() { Screen::Asks(given) } else { Screen::Closed };
            }
            // A slow OK is a step like any other.
            (Screen::Asks(mut given), Touch::Press(key) | Touch::Hold(key @ Key::Ok), Some(code))
                if key != Key::Back && settings.tries.wait(now) == 0 =>
            {
                given.push(key);
                self.screen = Screen::Asks(given);
                if given.count() == code.count() {
                    if settings.tries.compare(code, given, now) {
                        return Did::Opens;
                    }
                    self.refused = Some(now);
                    let is_over = settings.lock.erase_after_ten && settings.tries.wrong >= LAST;
                    self.screen = if is_over { Screen::Erases(0) } else { Screen::Asks(Steps::default()) };
                }
            }
            (Screen::Panel(_), Touch::Press(Key::Back), _) => self.screen = Screen::Closed,
            (Screen::Panel(selected), ..) => {
                let is_sideways = matches!(touch, Touch::Press(Key::Left | Key::Right));
                match quick(settings, turns_off).nth(selected) {
                    Some(Quick::TurnOff) if is_ok => return Did::TurnsOff,
                    Some(Quick::Sound) if is_ok || is_sideways => return Did::ChangesSound,
                    _ => self.screen = Screen::Panel(step(selected, quick(settings, turns_off).count(), touch)),
                }
            }
            _ => {}
        }
        Did::Nothing
    }

    /// Whether the person is doing something on it, so that every key counts.
    pub fn is_asking(&self) -> bool {
        matches!(self.screen, Screen::Asks(_) | Screen::Panel(_))
    }

    pub const fn has_panel(&self) -> bool {
        matches!(self.screen, Screen::Panel(_))
    }

    pub fn is_erasing(&self) -> bool {
        matches!(self.screen, Screen::Erases(_))
    }

    pub fn has_erased(&mut self, percent: u8) {
        if self.is_erasing() {
            self.screen = Screen::Erases(percent.min(100));
        }
    }

    /// A passcode that somebody began and left is not there for the next one to end. It says so when that happens.
    pub fn tick(&mut self, tries: &mut Tries, now: u32) -> bool {
        tries.tick(now);
        let is_left = self.is_asking() && tries.until.is_none() && now.wrapping_sub(self.touched) >= PATIENCE;
        if is_left {
            self.screen = Screen::Closed;
        }
        is_left
    }

    pub fn show(&self, to: &mut dyn Eye, state: &State<'_>, now: u32) {
        let settings = state.settings;
        let say = |words: words::Both| words.of(settings.language);
        match (self.screen, &self.code) {
            (Screen::Asks(given), Some(code)) => {
                let erases = settings.lock.erase_after_ten;
                let is_new = given.count() == 0;
                let hint = if is_new || settings.tries.wait(now) > 0 {
                    settings.tries.hint(settings.language, erases, now)
                } else {
                    Line::of(say(words::ARROWS_AND_OK))
                };
                let refused_for = self.refused.filter(|_| is_new).map(|since| now.wrapping_sub(since));
                let (heading, given, hint) = (say(words::PASSCODE), given.count(), hint.as_str());
                let waits = settings.tries.wait(now);
                let passcode = Passcode { heading, length: code.count(), given, refused_for, waits, hint };
                to.see("", "lock.passcode", Seen::Passcode(&passcode));
            }
            (Screen::Panel(selected), _) => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match quick(settings, state.turns_off).nth(at) {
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
                let journey = Journey { heading: say(words::ERASING), body: say(words::TEN_WRONG), percent };
                to.see("", "lock.erasing", Seen::View(&View::new("", Content::Journey(journey))));
            }
            _ => self.show_closed(to, state, now),
        }
    }

    fn show_closed(&self, to: &mut dyn Eye, state: &State<'_>, now: u32) {
        let (settings, shows) = (state.settings, &state.settings.lock_shows);
        let say = |words: words::Both| words.of(settings.language);
        let known = state.known.condition;
        let time = known.filter(|known| shows.time && !known.time.as_str().is_empty()).map(|known| {
            let time = known.time.as_str();
            if shows.seconds { Line::from_format(format_args!("{time}:{:02}", known.seconds)) } else { Line::of(time) }
        });
        let date = known.and_then(|known| known.date).filter(|_| shows.date).map(|date| date.say(settings.language));
        let (hint, down_for) =
            if self.code.is_some() { (words::PRESS_BACK, 0) } else { (words::HOLD_BACK, state.down_for) };
        let lock = Lock {
            time: time.as_ref().map_or("", Line::as_str),
            half: known.filter(|_| time.is_some()).map_or("", Condition::half),
            date: date.as_ref().map_or("", Line::as_str),
            note: if state.is_waiting { say(words::WAITING) } else { "" },
            hint: if shows.hint { say(hint) } else { "" },
            down_for,
            tried_for: self.tried.map(|since| now.wrapping_sub(since)),
            ..Lock::default()
        };
        with_status(state, shows.line, |status| to.see("", "lock", Seen::Lock(&Lock { status, ..lock })));
    }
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
        keys.iter().any(|key| locked.touch(Touch::Press(*key), false, settings, false, now) == Did::Opens)
    }

    #[test]
    fn wrong_passcodes_make_the_person_wait_and_the_right_one_opens() {
        let (mut locked, mut settings) = (Locked::new(Code::new(&RIGHT)), Settings::default());
        let mut give = |keys: &[Key], now| give(&mut locked, &mut settings, keys, now);
        assert!(!give(&RIGHT, 0), "nobody asked for it yet");
        assert!(!give(&[Key::Back], 0));
        for _ in 0..TRIES {
            assert!(!give(&[Key::Up; 4], 0));
        }
        assert!(!give(&RIGHT, WAIT - 1));
        for _ in 0..TRIES {
            assert!(!give(&[Key::Up; 4], WAIT));
        }
        assert!(!give(&RIGHT, 3 * WAIT - 1));
        assert!(give(&RIGHT, 3 * WAIT));
    }

    #[test]
    fn a_passcode_that_was_left_has_to_begin_again_and_back_takes_one_step() {
        let (mut locked, mut settings) = (Locked::new(Code::new(&RIGHT)), Settings::default());
        assert!(!give(&mut locked, &mut settings, &[Key::Back, Key::Up, Key::Ok], 0));
        assert!(locked.tick(&mut settings.tries, PATIENCE));
        assert!(!give(&mut locked, &mut settings, &[Key::Down, Key::Left], PATIENCE));
        assert!(!give(&mut locked, &mut settings, &[Key::Back, Key::Up, Key::Down, Key::Back], PATIENCE));
        assert!(give(&mut locked, &mut settings, &[Key::Ok, Key::Down, Key::Left], PATIENCE));
    }

    #[test]
    fn the_tenth_wrong_one_deletes_only_when_the_person_wants_that() {
        for erases in [false, true] {
            let (mut locked, mut settings) = (Locked::new(Code::new(&RIGHT)), Settings::default());
            settings.lock.erase_after_ten = erases;
            settings.tries = Tries::kept(LAST - 1, 0, 0);
            assert!(!give(&mut locked, &mut settings, &[Key::Back, Key::Up, Key::Up, Key::Up, Key::Up], 0));
            assert_eq!(locked.is_erasing(), erases);
        }
    }
}
