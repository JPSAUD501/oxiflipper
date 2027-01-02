// SPDX-License-Identifier: GPL-3.0-only

use core::{num::NonZeroU32, ops::Range};

pub use oxiflipper_quick::Ink;
use oxiflipper_quick::{Strips, digest};

use crate::{
    action::{Action, Aside, Meaning, Needs, Takes},
    canvas::Moment,
    feel::Feel,
    keys::{Key, Touch},
    lent::Lent,
    passage::Stage,
    scene::Past,
};

/// The display as it is built, whichever way it is held.
pub const WIDTH: usize = 128;
pub const HEIGHT: usize = 64;
/// The display's controller takes strips of 8 rows, one byte per column with the top row in bit 0.
const STRIP_ROWS: usize = 8;

/// One picture for the display, kept in the layout its controller takes.
#[derive(Clone)]
pub struct Frame {
    pub(crate) said: Said,
    /// What it is drawn for, and with what.
    pub(crate) moment: Moment,
    pub(crate) lent: Option<&'static Lent>,
    /// What stays as it was drawn on a dark display: the first column and the one after the last, and the same for the
    /// rows. Empty for most.
    kept: [u8; 4],
    is_turned_over: bool,
    pub(crate) strips: Strips,
}

/// What the person sees right now. The way from one picture to the next changes it in place, so nobody has to keep a
/// picture for that. A [`Frame`] is one for whoever has no display.
pub trait Display {
    /// This is the picture from now on.
    fn take(&mut self, picture: &Frame);

    /// The dots of a column, with the top one in bit 0.
    fn column(&self, x: usize) -> u64;

    fn set_column(&mut self, x: usize, dots: u64);
}

impl Display for Frame {
    fn take(&mut self, picture: &Frame) {
        self.clone_from(picture);
    }

    fn column(&self, x: usize) -> u64 {
        column(self.strips.as_chunks().0, x)
    }

    fn set_column(&mut self, x: usize, dots: u64) {
        for (strip, dots) in self.strips.as_chunks_mut::<WIDTH>().0.iter_mut().zip(dots.to_le_bytes()) {
            strip[x] = dots;
        }
    }
}

/// A column of these strips, as a [`Display`] gives it.
pub fn column(strips: &[[u8; WIDTH]], x: usize) -> u64 {
    strips.iter().rev().fold(0, |dots, strip| dots << STRIP_ROWS | u64::from(strip[x]))
}

/// Two that look and do the same are the same picture, whenever they were drawn.
impl PartialEq for Frame {
    fn eq(&self, other: &Self) -> bool {
        let at_any_time = |frame: &Self| Said { next_in: None, past: Past::NOTHING, ..frame.said };
        self.strips == other.strips
            && self.kept == other.kept
            && self.is_turned_over == other.is_turned_over
            && at_any_time(self) == at_any_time(other)
    }
}

impl Eq for Frame {}

/// What a key does here, when it does more than go through the screen.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Act {
    state: State,
    meaning: Meaning,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    None,
    /// It is there, and nobody can tell yet what it acts on. Only how it is done is known of it.
    Waits,
    Offered,
}

impl Act {
    const NONE: Self = Self { state: State::None, meaning: Meaning::NONE };

    const fn offered(&self) -> Option<&Meaning> {
        if let State::Offered = self.state { Some(&self.meaning) } else { None }
    }

    const fn is_there(&self) -> bool {
        !matches!(self.state, State::None)
    }
}

/// The place of what a held OK does, where a press of it does something else. Back has none, so it is free.
const HELD: usize = Key::Back as usize;
const OK: usize = Key::Ok as usize;

/// All that a picture says beside its dots. What is drawn again says nothing new, so it is put back then.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Said {
    pub fit: Fit,
    /// What OK acts on is only named in part.
    pub is_name_cut: bool,
    /// Our own words have something that nobody would see, or a letter that is not here.
    pub are_words_unclear: bool,
    /// Whether what the keys act on has a name of its own, and not only our words.
    has_named_target: bool,
    /// OK answers or types here, and does not only open something.
    pub is_answered: bool,
    pub are_arrows_held: bool,
    /// How much of a long name went by, from 0 to 100, until all of it did.
    pub name_passed: Option<u8>,
    /// For each key, in the order of [`Key`], and then for a held OK.
    acts: [Act; 6],
    /// What OK acts on, in short: enough to tell one from another.
    target: u32,
    /// The names that go by when they are too long, in short.
    pub names: u32,
    /// The title, in short.
    pub title: u32,
    /// The names of which all did.
    pub names_read: NamesRead,
    pub stage: Stage,
    pub next_in: Option<u32>,
    pub past: Past,
    /// With the values that are there for OK.
    pub feel: Feel,
}

/// The names on one picture that a person read to their end, in short: a title, a row and its value.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct NamesRead([Option<NonZeroU32>; 3]);

impl NamesRead {
    pub const NONE: Self = Self([None; 3]);

    pub fn is_empty(&self) -> bool {
        *self == Self::NONE
    }

    pub(crate) fn has(&self, name: NonZeroU32) -> bool {
        self.0.contains(&Some(name))
    }

    #[inline(never)]
    pub(crate) fn add(&mut self, name: NonZeroU32) {
        if !self.has(name)
            && let Some(free) = self.0.iter_mut().find(|name| name.is_none())
        {
            *free = Some(name);
        }
    }
}

/// How much of the words on a picture can be read. The pictures of our screens are checked for it when they are drawn,
/// and on the device nothing that sends, takes a held key or cannot be taken back is offered on a broken one.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Fit {
    Whole,
    /// A name has "…" in it, or a letter that ours do not have.
    Shortened,
    /// Our own words are cut, or lie over something else, or OK needs them and two of them could look the same. No
    /// screen may do this.
    Broken,
}

impl Said {
    /// Whether the picture so far is whole enough for an action that takes a held key.
    pub fn can_offer_hold(&self) -> bool {
        self.fit < Fit::Broken && !self.is_name_cut && !self.are_words_unclear
    }

    fn is_named_for(&self, offer: &Meaning) -> bool {
        self.can_offer_hold() || offer.needs == Needs::Nothing
    }

    /// What this key does, and for OK what it does when it is held, where that is something else.
    fn act(&self, touch: Touch) -> &Act {
        let (Touch::Press(key) | Touch::Repeat(key) | Touch::Hold(key)) = touch else { return &Act::NONE };
        let is_held = touch == Touch::Hold(Key::Ok) && self.acts[HELD].is_there();
        if is_held { &self.acts[HELD] } else { self.of(key) }
    }

    fn of(&self, key: Key) -> &Act {
        if key == Key::Back { &Act::NONE } else { &self.acts[key as usize] }
    }

    pub fn pass_name(&mut self, percent: u8) {
        self.is_name_cut = true;
        // When there are more of them, OK waits for the last one.
        self.name_passed = Some(self.name_passed.map_or(percent, |other| other.min(percent)));
    }

    pub fn aim(&mut self, target: &str) {
        self.target = digest(self.target, target.as_bytes());
    }

    /// The same, for a [`Name`](crate::Name).
    pub fn aim_at_name(&mut self, name: &str) {
        self.aim(name);
        self.has_named_target = true;
    }

    /// What cannot be taken back is only done with the value that the person saw. Anything else takes whatever is there
    /// by then, so a number that never rests does not keep OK from opening a thing.
    pub fn aim_with(&mut self, value: &str) {
        self.feel.values = digest(self.feel.values, value.as_bytes());
    }

    #[inline(never)]
    fn meaning_of(&mut self, action: &Action<'_>, is_for_value: bool, repeats: bool) -> Meaning {
        let Action { label, takes, sends, commits } = *action;
        let needs = action.needs();
        // Two remotes have the same keys, and only a name says which one this is. Our own words may tick, so they do not.
        if needs == Needs::Name && !self.has_named_target {
            self.fit = Fit::Broken;
        }
        let (label, values) = (digest(0, label.as_bytes()), if is_for_value { self.feel.values } else { 0 });
        Meaning { takes, sends, commits, needs, repeats, label, target: self.target, values }
    }

    /// Makes OK do this, or a held OK beside what a press of it does. Says whether it does: what has to be known for it is
    /// not there on a picture that is not whole.
    #[inline(never)]
    pub fn offer(&mut self, action: &Action<'_>, is_held: bool) -> bool {
        let place = if is_held { HELD } else { OK };
        let before = self.acts[place];
        if !self.can_offer_hold() && (is_held || action.is_guarded()) {
            if is_held || before.state != State::Offered {
                let meaning = Meaning { takes: action.takes, commits: action.commits, ..Meaning::NONE };
                self.acts[place] = Act { state: State::Waits, meaning };
            }
            // A name goes by and says so. When our own words keep OK from its action, nothing would.
            if self.are_words_unclear {
                self.fit = Fit::Broken;
            }
            return false;
        }
        let meaning = self.meaning_of(action, action.is_guarded(), false);
        // A press does one thing. In portrait both the row and the foot say it, and it has to be the same. Two uses of one
        // key are only told apart when the first one is a press.
        let is_other = before.offered().is_some_and(|before| *before != meaning);
        let (is_mixed, press) = if is_held {
            (!action.is_held(), self.acts[OK].offered().map(|press| press.takes))
        } else {
            (false, self.acts[HELD].is_there().then_some(action.takes))
        };
        if is_other || is_mixed || press.is_some_and(|takes| takes != Takes::Press) {
            self.fit = Fit::Broken;
        }
        self.acts[place] = Act { state: State::Offered, meaning };
        true
    }

    #[inline(never)]
    pub fn add_arrow(&mut self, key: Key, Aside { action, is_for_value, repeats }: &Aside<'_>) {
        // Where OK has to be held, an arrow does nothing.
        let meaning = self.meaning_of(action, *is_for_value, *repeats);
        self.acts[key as usize] = Act { state: State::Offered, meaning };
    }
}

impl Frame {
    pub const fn new() -> Self {
        Self {
            said: Said {
                fit: Fit::Whole,
                is_name_cut: false,
                are_words_unclear: false,
                has_named_target: false,
                is_answered: false,
                are_arrows_held: false,
                name_passed: None,
                acts: [Act::NONE; 6],
                target: 0,
                names: 0,
                title: 0,
                names_read: NamesRead::NONE,
                stage: Stage::NONE,
                next_in: None,
                past: Past::NOTHING,
                feel: Feel { at: None, switch: None, typed: None, values: 0 },
            },
            moment: Moment::NONE,
            lent: None,
            kept: [0; 4],
            is_turned_over: false,
            strips: [0; _],
        }
    }

    /// A new one in its place. As a constant it would be 1 KB of the flash, and one that is made by whoever draws could be
    /// 1 KB of the stack while that goes on.
    #[inline(never)]
    pub fn clear(&mut self) {
        *self = Self::new();
    }

    /// Dark becomes clear and clear becomes dark, but for what [`Canvas::keep`](crate::Canvas::keep) said stays. It is the
    /// last thing that is done to a picture, so nothing that is drawn on it ever knows of a dark display.
    pub fn turn_over(&mut self) {
        let [left, right, top, bottom] = self.kept.map(usize::from);
        self.fill(0..WIDTH, 0..HEIGHT, Ink::Flip);
        self.fill(left..right, top..bottom, Ink::Flip);
        self.is_turned_over = !self.is_turned_over;
    }

    /// Whether it is as a dark display has it. What leads from one picture to the next has to look like both.
    pub(crate) const fn is_turned_over(&self) -> bool {
        self.is_turned_over
    }

    /// What stays, in four bytes, for a picture that is drawn in one place and shown in another.
    pub const fn kept(&self) -> [u8; 4] {
        self.kept
    }

    /// With what stays already, so that one rectangle has both. Nobody has two pictures far apart on one display.
    pub(crate) fn keep(&mut self, columns: Range<usize>, rows: Range<usize>) {
        let [left, right, top, bottom] = self.kept;
        let is_first = self.kept == [0; 4];
        let more = |[start, end]: [u8; 2], more: Range<usize>, most: usize| {
            let (from, to) = (more.start.min(most) as u8, more.end.min(most) as u8);
            if is_first { [from, to] } else { [start.min(from), end.max(to)] }
        };
        let ([left, right], [top, bottom]) = (more([left, right], columns, WIDTH), more([top, bottom], rows, HEIGHT));
        self.kept = [left, right, top, bottom];
    }

    /// When something on it looks different again, in milliseconds. Without one, nothing moves until something happens.
    /// What a [`Trail`](crate::Trail) has on its way is not counted here.
    pub const fn next_in(&self) -> Option<u32> {
        self.said.next_in
    }

    /// What it showed, for the next [`Moment`](crate::Moment).
    pub const fn past(&self) -> Past {
        self.said.past
    }

    /// How something ended is seen from its beginning once the picture is there, which takes so long: see
    /// [`Passage`](crate::Passage).
    pub const fn wait_with_end(&mut self, now: u32, time: u32) {
        self.said.past.wait(now, time);
    }

    /// Where the keys are on it.
    pub const fn feel(&self) -> Feel {
        self.said.feel
    }

    pub fn fit(&self) -> Fit {
        // A name goes by and says so. When our own words keep OK from its action, nothing would.
        let needs_words = |act: &Act| act.state == State::Waits || act.meaning.needs != Needs::Nothing;
        let is_needed = self.said.acts[HELD].is_there() || self.said.acts.iter().any(needs_words);
        if self.said.are_words_unclear && is_needed { Fit::Broken } else { self.said.fit }
    }

    /// Whether this touch does what the picture says OK does. The picture that is on the display is the one to ask, so
    /// that nothing happens that the person was not told. What sends, commits or takes a held key also needs our words,
    /// and the name of what it acts on, to be whole. That is known when the whole picture is drawn, and not before.
    pub fn offers(&self, touch: Touch) -> bool {
        // A slow press is still a press.
        let is_for = |offer: &Meaning| match touch {
            Touch::Hold(Key::Ok) => true,
            Touch::Press(Key::Ok) => offer.takes == Takes::Press,
            _ => false,
        };
        self.said.act(touch).offered().is_some_and(|offer| is_for(offer) && self.said.is_named_for(offer))
    }

    /// Whether this touch makes the device act on something else: with OK, or with a key whose arrow does it at once,
    /// as on a remote. Neither does before the person can tell what it acts on.
    pub fn sends(&self, touch: Touch) -> bool {
        let is_there = match touch {
            Touch::Press(Key::Ok) | Touch::Hold(Key::Ok) | Touch::Repeat(Key::Ok) => self.offers(touch),
            _ => !self.is_too_soon(touch),
        };
        is_there && self.said.act(touch).offered().is_some_and(|act| act.sends)
    }

    /// Whether this is for a key that would act on something, and cannot yet, or not again before it went up. A screen
    /// never hears of it, so it cannot answer as if it had.
    pub fn is_too_soon(&self, touch: Touch) -> bool {
        let Act { state, meaning } = self.said.act(touch);
        let waits = match state {
            State::None => return false,
            State::Waits => true,
            State::Offered => !self.said.is_named_for(meaning),
        };
        match touch {
            // A press on what takes a held key only shows how it is done.
            Touch::Press(Key::Ok) => waits && meaning.takes != Takes::Hold,
            // A slow press is still a press.
            Touch::Hold(Key::Ok) => waits,
            Touch::Repeat(Key::Ok) => false,
            _ => {
                let is_held = matches!(touch, Touch::Hold(_));
                let is_for_it = is_held == (meaning.takes == Takes::Down) && meaning.takes != Takes::Hold;
                !self.said.can_offer_hold() || !is_for_it || matches!(touch, Touch::Repeat(_)) && !meaning.repeats
            }
        }
    }

    /// What a held OK does here, where a press does something else. [`Self::meaning`] is what the press does.
    pub fn held(&self) -> Option<Meaning> {
        self.said.acts[HELD].offered().copied()
    }

    /// What OK does here, or an arrow that acts on something, when it can. On two pictures it is the same when it does
    /// the same to the same thing.
    pub fn meaning(&self, key: Key) -> Option<Meaning> {
        self.said.of(key).offered().filter(|_| key == Key::Ok || self.said.can_offer_hold()).copied()
    }

    /// Whether this key does what cannot be taken back, or will as soon as the person can tell to what.
    pub fn commits(&self, key: Key) -> bool {
        self.said.of(key).meaning.commits
    }

    /// What the person does with OK here, if it does anything.
    pub fn takes(&self) -> Option<Takes> {
        self.said.acts[OK].offered().map(|offer| offer.takes)
    }

    /// The names that were there whole, or went by to their end. Give them to the next [`Moment`](crate::Moment), and
    /// nobody waits for the same one twice.
    pub const fn names_read(&self) -> NamesRead {
        self.said.names_read
    }

    /// Whether OK answers a question or types a letter here. Neither is for a key that was meant for the screen before.
    pub const fn is_answered(&self) -> bool {
        self.said.is_answered
    }

    /// Whether an arrow has a second use here when it is held. Then it answers as it comes up, or once it was down for
    /// [`HOLD`](crate::HOLD): see [`Begins::PressedOrHeld`](crate::Begins::PressedOrHeld).
    pub const fn holds_arrows(&self) -> bool {
        self.said.are_arrows_held
    }

    /// Which screen this is, by its title. Two of them may offer the same on OK.
    pub const fn title(&self) -> u32 {
        self.said.title
    }

    /// The names on it that go by when they are too long, in short. When something brings another one, it goes by from
    /// its beginning: see [`Moment::name_late`](crate::Moment::name_late).
    pub const fn names(&self) -> u32 {
        self.said.names
    }

    /// The strips from top to bottom.
    pub fn strips(&self) -> impl Iterator<Item = &[u8; WIDTH]> {
        self.strips.as_chunks().0.iter()
    }

    pub(crate) const fn stage(&self) -> &Stage {
        &self.said.stage
    }

    pub fn is_dark(&self, x: usize, y: usize) -> bool {
        x < WIDTH && y < HEIGHT && self.strips[y / STRIP_ROWS * WIDTH + x] >> (y % STRIP_ROWS) & 1 != 0
    }

    pub(crate) fn dot(&mut self, x: usize, y: usize, ink: Ink) {
        if let Some(byte) = self.strips.get_mut(y / STRIP_ROWS * WIDTH + x) {
            let bit = 1 << (y % STRIP_ROWS);
            match ink {
                Ink::Dark => *byte |= bit,
                Ink::Clear => *byte &= !bit,
                Ink::Flip => *byte ^= bit,
            }
        }
    }

    pub(crate) fn fill(&mut self, columns: Range<usize>, rows: Range<usize>, ink: Ink) {
        oxiflipper_quick::fill(&mut self.strips, columns, rows, ink);
    }
}

impl Default for Frame {
    fn default() -> Self {
        Self::new()
    }
}
