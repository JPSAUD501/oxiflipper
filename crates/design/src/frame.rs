// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    action::{Action, Meaning, Sends},
    keys::{Key, Touch},
};

/// The display as it is built, whichever way it is held.
pub const WIDTH: usize = 128;
pub const HEIGHT: usize = 64;
/// The display's controller takes strips of 8 rows, one byte per column with the top row in bit 0.
const STRIP_ROWS: usize = 8;

/// One picture for the display, kept in the layout its controller takes.
#[derive(Clone, PartialEq, Eq)]
pub struct Frame {
    strips: [u8; WIDTH * HEIGHT / STRIP_ROWS],
    fit: Fit,
    offer: Option<Meaning>,
    /// Something is there for OK, and nobody can tell yet what it acts on. It is whether it takes a held key.
    waiting: Option<bool>,
    /// What each arrow sends at once, for the keys that do.
    arrows: [Option<Meaning>; 4],
    /// What OK acts on, in short: enough to tell one from another.
    target: u32,
    /// The values that are there for it, in short.
    values: u32,
    /// The names that go by when they are too long, in short.
    names: u32,
    /// What OK acts on is only named in part.
    is_name_cut: bool,
    /// Our own words have something that nobody would see, or a letter that is not here.
    are_words_unclear: bool,
    /// Whether what the keys act on has a name of its own, and not only our words.
    has_named_target: bool,
    /// How much of a long name went by, from 0 to 100, until all of it did.
    name_passed: Option<u8>,
    /// The names of which all did.
    names_read: NamesRead,
    /// The title, in short.
    title: u32,
}

/// The names on one picture that a person read to their end, in short: a title, a row and its value.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct NamesRead([Option<u32>; 3]);

impl NamesRead {
    pub const NONE: Self = Self([None; 3]);

    pub fn is_empty(&self) -> bool {
        *self == Self::NONE
    }

    pub(crate) fn has(&self, name: u32) -> bool {
        self.0.contains(&Some(name))
    }

    fn add(&mut self, name: u32) {
        if !self.has(name)
            && let Some(free) = self.0.iter_mut().find(|name| name.is_none())
        {
            *free = Some(name);
        }
    }
}

/// How much of the words on a picture can be read. The pictures of our screens are checked for it when they are drawn,
/// and on the device nothing that takes a held key is offered on a broken one.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Fit {
    Whole,
    /// A name has "…" in it, or a letter that ours do not have.
    Shortened,
    /// Our own words are cut, or lie over something else, or OK needs them and two of them could look the same. No screen
    /// may do this.
    Broken,
}

impl Frame {
    pub const fn new() -> Self {
        Self {
            strips: [0; _],
            fit: Fit::Whole,
            offer: None,
            waiting: None,
            arrows: [None; 4],
            target: 0,
            values: 0,
            names: 0,
            is_name_cut: false,
            are_words_unclear: false,
            has_named_target: false,
            name_passed: None,
            names_read: NamesRead::NONE,
            title: 0,
        }
    }

    pub fn fit(&self) -> Fit {
        // A name goes by and says so. When our own words keep OK from its action, nothing would.
        let needs_words = self.waiting.is_some() || self.offer.is_some_and(|offer| offer.held || offer.sends);
        if self.are_words_unclear && needs_words { Fit::Broken } else { self.fit }
    }

    /// Whether this touch does what the picture says OK does. The picture that is on the display is the one to ask, so
    /// that nothing happens that the person was not told. What takes a held key cannot be taken back, so it also needs our
    /// words, and the name of what it acts on, to be whole. That is known when the whole picture is drawn, and not before.
    pub fn offers(&self, touch: Touch) -> bool {
        self.offer.is_some_and(|offer| match touch {
            Touch::Hold(Key::Ok) => self.is_named_for(offer),
            // A slow press is still a press.
            Touch::Press(Key::Ok) => !offer.held && self.is_named_for(offer),
            _ => false,
        })
    }

    fn is_named_for(&self, offer: Meaning) -> bool {
        self.can_offer_hold() || !(offer.held || offer.sends)
    }

    /// Whether this touch makes the device act on something else: with OK, or with a key whose arrow does it at once, as on a
    /// remote. Neither does before the person can tell what it acts on.
    pub fn sends(&self, touch: Touch) -> bool {
        match touch {
            Touch::Press(Key::Ok) | Touch::Hold(Key::Ok) => {
                self.offers(touch) && self.offer.is_some_and(|offer| offer.sends)
            }
            Touch::Press(key) | Touch::Repeat(key) => {
                let is_again = matches!(touch, Touch::Repeat(_));
                self.can_offer_hold() && self.arrow(key).is_some_and(|arrow| arrow.repeats || !is_again)
            }
            _ => false,
        }
    }

    /// Whether this is for a key that would send, and cannot yet, or not again before it went up. A screen never hears of
    /// it, so it cannot answer as if it had sent.
    pub fn is_too_soon(&self, touch: Touch) -> bool {
        let held = self.offer.map_or(self.waiting, |offer| (!self.is_named_for(offer)).then_some(offer.held));
        match touch {
            // A press on what takes a held key only shows how it is done.
            Touch::Press(Key::Ok) => held == Some(false),
            // A slow press is still a press.
            Touch::Hold(Key::Ok) => held.is_some(),
            Touch::Press(key) | Touch::Repeat(key) => self.arrow(key).is_some() && !self.sends(touch),
            _ => false,
        }
    }

    pub(crate) const fn wait_for(&mut self, action: &Action<'_>) {
        self.waiting = Some(action.held);
    }

    fn arrow(&self, key: Key) -> Option<Meaning> {
        self.arrows.get(key as usize).copied().flatten()
    }

    pub(crate) fn add_arrow(&mut self, key: Key, Sends { words, repeats }: Sends<'_>) {
        // Two remotes have the same keys, and only a name says which one this is. Our own words may tick, so they do not.
        if !self.has_named_target {
            self.worsen(Fit::Broken);
        }
        // It goes on from whatever value is there.
        let meaning =
            Meaning { held: false, sends: true, repeats, label: digest(0, words), target: self.target, values: 0 };
        if let Some(arrow) = self.arrows.get_mut(key as usize) {
            *arrow = Some(meaning);
        }
    }

    /// What OK does here, or an arrow that sends, when it can. On two pictures it is the same when it does the same to the same thing.
    pub fn meaning(&self, key: Key) -> Option<Meaning> {
        if key == Key::Ok { self.offer } else { self.arrow(key).filter(|_| self.can_offer_hold()) }
    }

    /// Whether OK has to be held here.
    pub fn takes_a_hold(&self) -> bool {
        self.offer.is_some_and(|offer| offer.held)
    }

    pub(crate) fn can_offer_hold(&self) -> bool {
        self.fit < Fit::Broken && !self.is_name_cut && !self.are_words_unclear
    }

    pub(crate) const fn cut_name(&mut self) {
        self.is_name_cut = true;
    }

    pub(crate) const fn blur_words(&mut self) {
        self.are_words_unclear = true;
    }

    pub(crate) fn pass_name(&mut self, percent: u8) {
        self.is_name_cut = true;
        // When there are more of them, OK waits for the last one.
        self.name_passed = Some(self.name_passed.map_or(percent, |other| other.min(percent)));
    }

    pub(crate) const fn name_passed(&self) -> Option<u8> {
        self.name_passed
    }

    /// The names that were there whole, or went by to their end. Give them to the next [`Moment`](crate::Moment), and
    /// nobody waits for the same one twice.
    pub const fn names_read(&self) -> NamesRead {
        self.names_read
    }

    /// Which screen this is, by its title. Two of them may offer the same on OK.
    pub const fn title(&self) -> u32 {
        self.title
    }

    pub(crate) fn name_screen(&mut self, title: &str) {
        self.title = digest(0, title);
    }

    /// The names on it that go by when they are too long, in short. When something brings another one, it goes by from its
    /// beginning: see [`Moment::name_late`](crate::Moment::name_late).
    pub const fn names(&self) -> u32 {
        self.names
    }

    pub(crate) fn add_name(&mut self, name: &str) {
        self.names = digest(self.names, name);
    }

    pub(crate) fn finish_name(&mut self, name: u32) {
        self.names_read.add(name);
    }

    pub(crate) fn aim(&mut self, target: &str) {
        self.target = digest(self.target, target);
    }

    /// The same, for a [`Name`](crate::Name).
    pub(crate) fn aim_at_name(&mut self, name: &str) {
        self.aim(name);
        self.has_named_target = true;
    }

    /// What cannot be taken back is only done with the value that the person saw. Anything else takes whatever is there by
    /// then, so a number that never rests does not keep OK from opening a thing.
    pub(crate) fn aim_with(&mut self, value: &str) {
        self.values = digest(self.values, value);
    }

    pub(crate) fn offer(&mut self, action: &Action<'_>) {
        let Action { label, held, sends } = *action;
        let values = if action.needs_name() { self.values } else { 0 };
        let offer = Meaning { held, sends, repeats: false, label: digest(0, label), target: self.target, values };
        // OK does one thing. In portrait both the row and the foot say it, and it has to be the same.
        if self.offer.is_some_and(|before| before != offer) {
            self.worsen(Fit::Broken);
        }
        self.offer = Some(offer);
    }

    pub(crate) fn worsen(&mut self, fit: Fit) {
        self.fit = self.fit.max(fit);
    }

    /// The strips from top to bottom.
    pub fn strips(&self) -> impl Iterator<Item = &[u8; WIDTH]> {
        self.strips.as_chunks().0.iter()
    }

    pub fn is_dark(&self, x: usize, y: usize) -> bool {
        x < WIDTH && y < HEIGHT && self.strips[y / STRIP_ROWS * WIDTH + x] & 1 << (y % STRIP_ROWS) != 0
    }

    pub(crate) fn dot(&mut self, x: usize, y: usize, ink: Ink) {
        let Some(byte) = self.strips.get_mut(y / STRIP_ROWS * WIDTH + x) else { return };
        let bit = 1 << (y % STRIP_ROWS);
        match ink {
            Ink::Dark => *byte |= bit,
            Ink::Clear => *byte &= !bit,
            Ink::Flip => *byte ^= bit,
        }
    }
}

/// A number that is almost never the same for two texts (FNV-1a).
pub(crate) fn digest(before: u32, text: &str) -> u32 {
    text.bytes().fold(before ^ 0x811c_9dc5, |sum, byte| (sum ^ u32::from(byte)).wrapping_mul(0x0100_0193))
}

impl Default for Frame {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    Dark,
    Clear,
    /// Dark becomes clear and clear becomes dark.
    Flip,
}
