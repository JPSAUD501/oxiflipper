// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{
    Key, Line, Mark, Touch,
    system::{Lock, Passcode},
};

use crate::{
    shown::{Eye, Seen, only},
    words::{self, Language},
};

/// How many steps a passcode has.
const SHORTEST: usize = 4;
const LONGEST: usize = 10;
/// After this many wrong ones in a row, none is taken for a while, in milliseconds. It is twice as long each time, up
/// to four minutes, so that nobody goes through all of them in an afternoon.
const TRIES: u32 = 3;
const WAIT: u32 = 30_000;
const MOST_TIMES_LONGER: u32 = 3;
/// How long the steps that were given stay without another one, in milliseconds.
const PATIENCE: u32 = 10_000;

/// The keys that open the device, in order.
#[derive(Clone, Copy)]
pub struct Code(Steps);

/// The steps given so far. The places after them are `None`, so two are equal only when every step is.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct Steps([Option<Key>; LONGEST]);

impl Steps {
    fn count(&self) -> usize {
        self.0.iter().flatten().count()
    }

    fn push(&mut self, key: Key) {
        if let Some(place) = self.0.iter_mut().find(|step| step.is_none()) {
            *place = Some(key);
        }
    }
}

impl Code {
    pub const SHORTEST: usize = SHORTEST;
    pub const LONGEST: usize = LONGEST;

    /// Not with Back, which always leaves.
    pub fn new(keys: &[Key]) -> Option<Self> {
        let mut steps = Steps::default();
        keys.iter().for_each(|key| steps.push(*key));
        let is_code = (SHORTEST..=LONGEST).contains(&keys.len()) && !keys.contains(&Key::Back);
        is_code.then_some(Self(steps))
    }

    /// How many steps it has.
    pub fn count(&self) -> usize {
        self.0.count()
    }

    /// Whether these are its steps.
    pub fn is(&self, keys: &[Key]) -> bool {
        Self::new(keys).is_some_and(|other| other.0 == self.0)
    }

    /// For how long none is taken after so many wrong ones in a row, in milliseconds.
    pub const fn wait_after(wrong: u32) -> u32 {
        if wrong == 0 || !wrong.is_multiple_of(TRIES) {
            return 0;
        }
        let longer = wrong / TRIES - 1;
        WAIT << if longer < MOST_TIMES_LONGER { longer } else { MOST_TIMES_LONGER }
    }
}

/// What the device knows while it is locked.
pub(crate) struct State<'a> {
    pub time: &'a str,
    /// Something came that the person has not seen.
    pub is_waiting: bool,
    /// For how long Back is down.
    pub down_for: u32,
    pub marks: &'a [Mark],
}

/// The device while it is locked. Only Back wakes it, so that nothing happens in a pocket. Without a passcode it has to
/// be held, because one touch is not enough to be on purpose.
#[derive(Default)]
pub(crate) struct Locked {
    /// What opens it, when it asks for something.
    code: Option<Code>,
    /// What was given, once the passcode is asked for.
    given: Option<Steps>,
    /// When the last key was.
    touched: u32,
    wrong: u32,
    /// When the last wrong one was.
    refused: Option<u32>,
    /// Since when none is taken.
    waiting: Option<u32>,
}

impl Locked {
    pub fn new(code: Option<Code>) -> Self {
        Self { code, ..Self::default() }
    }

    /// Whether this touch opens the device.
    pub fn touch(&mut self, touch: Touch, now: u32) -> bool {
        let is_waiting = self.wait(now) > 0;
        self.touched = now;
        match (touch, &mut self.given, &self.code) {
            (Touch::Hold(Key::Back), None, None) => return true,
            (Touch::Press(Key::Back) | Touch::Hold(Key::Back), None, Some(_)) => self.given = Some(Steps::default()),
            (Touch::Press(Key::Back), Some(_), _) => self.given = None,
            // A slow OK is a step like any other.
            (Touch::Press(key) | Touch::Hold(key @ Key::Ok), Some(given), Some(Code(steps))) if !is_waiting => {
                given.push(key);
                if given == steps {
                    return true;
                }
                if given.count() == steps.count() {
                    *given = Steps::default();
                    self.wrong += 1;
                    self.refused = Some(now);
                    self.waiting = self.wrong.is_multiple_of(TRIES).then_some(now);
                }
            }
            _ => {}
        }
        false
    }

    /// Whether the person is giving the passcode.
    pub const fn is_asking(&self) -> bool {
        self.given.is_some()
    }

    /// A passcode that somebody began and left is not there for the next one to end.
    pub fn tick(&mut self, now: u32) {
        // The clock goes round, and what is over does not come back with it.
        self.waiting = self.waiting.filter(|_| self.wait(now) > 0);
        if self.waiting.is_none() && now.wrapping_sub(self.touched) >= PATIENCE {
            self.given = None;
        }
    }

    /// For how long no passcode is taken yet, in milliseconds.
    fn wait(&self, now: u32) -> u32 {
        let wait = WAIT << (self.wrong / TRIES).saturating_sub(1).min(MOST_TIMES_LONGER);
        self.waiting.map_or(0, |since| wait.saturating_sub(now.wrapping_sub(since)))
    }

    pub fn show(&self, to: &mut dyn Eye, language: Language, state: &State<'_>, now: u32) {
        let say = |words: words::Both| words.of(language);
        let (Some(given), Some(Code(steps))) = (self.given, &self.code) else {
            let (hint, down_for) =
                if self.code.is_some() { (words::PRESS_BACK, 0) } else { (words::HOLD_BACK, state.down_for) };
            let note = if state.is_waiting { say(words::WAITING) } else { "" };
            let status = (!state.marks.is_empty()).then(|| only(state.marks));
            let lock = Lock { time: state.time, note, hint: say(hint), status, down_for, ..Lock::default() };
            return to.see("", "lock", Seen::Lock(&lock));
        };
        let wait;
        let hint = match self.wait(now) {
            0 if self.wrong > 0 && given.count() == 0 => say(words::WRONG),
            0 => say(words::ARROWS_AND_OK),
            left => {
                wait = Line::from_format(format_args!("{} {} s", say(words::WRONG_WAIT), left.div_ceil(1000)));
                wait.as_str()
            }
        };
        let refused_for = self.refused.filter(|_| given.count() == 0).map(|since| now.wrapping_sub(since));
        let heading = say(words::PASSCODE);
        let passcode = Passcode { heading, length: steps.count(), given: given.count(), refused_for, hint };
        to.see("", "lock.passcode", Seen::Passcode(&passcode));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrong_passcodes_make_the_person_wait_and_the_right_one_opens() {
        let right = [Key::Up, Key::Ok, Key::Down, Key::Left];
        let mut locked = Locked::new(Code::new(&right));
        let mut give = |keys: &[Key], now| keys.iter().any(|key| locked.touch(Touch::Press(*key), now));
        assert!(!give(&right, 0), "nobody asked for it yet");
        assert!(!give(&[Key::Back], 0));
        for _ in 0..TRIES {
            assert!(!give(&[Key::Up; 4], 0));
        }
        assert!(!give(&right, WAIT - 1));
        for _ in 0..TRIES {
            assert!(!give(&[Key::Up; 4], WAIT));
        }
        assert!(!give(&right, 3 * WAIT - 1));
        assert!(give(&right, 3 * WAIT));
    }

    #[test]
    fn a_passcode_that_was_left_has_to_begin_again() {
        let mut locked = Locked::new(Code::new(&[Key::Up, Key::Ok, Key::Down, Key::Left]));
        for key in [Key::Back, Key::Up, Key::Ok] {
            locked.touch(Touch::Press(key), 0);
        }
        locked.tick(PATIENCE);
        assert!(![Key::Down, Key::Left].iter().any(|key| locked.touch(Touch::Press(*key), PATIENCE)));
    }
}
