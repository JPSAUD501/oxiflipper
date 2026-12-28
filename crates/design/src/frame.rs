// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

use crate::{
    action::{Action, Aside, Meaning, Needs, Takes},
    feel::Feel,
    keys::{Key, Touch},
    passage::Stage,
    scene::Past,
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
    /// Something is there for OK, and nobody can tell yet what it acts on.
    waiting: Option<Waiting>,
    /// What OK does when it is held, where a press of it does something else.
    held: Held,
    /// What each arrow does at once, for the keys that do more than go through the screen.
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
    /// OK answers or types here, and does not only open something.
    is_answered: bool,
    are_arrows_held: bool,
    stage: Stage,
    time: Time,
    feel: Feel,
    /// What stays as it was drawn on a dark display.
    kept: Kept,
    is_turned_over: bool,
}

/// The part of a picture that [`Frame::turn_over`] leaves as it is, as the display is built. Empty for most.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct Kept {
    /// The first one, and the one after the last. The same goes for the rows.
    columns: [u8; 2],
    rows: [u8; 2],
}

/// What a picture says of the time. Two that look and do the same are the same picture, whenever they were drawn.
#[derive(Clone, Copy)]
struct Time {
    next_in: Option<u32>,
    past: Past,
}

impl PartialEq for Time {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Time {}

/// What OK will do, as far as it matters before the person can tell what it acts on.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Waiting {
    takes: Takes,
    commits: bool,
}

/// The second use of OK, on a picture that has one.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Held {
    None,
    /// It is there, and nobody can tell yet what it acts on.
    Waits,
    Offered(Meaning),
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

/// All that a picture says beside its dots.
pub(crate) struct Said {
    fit: Fit,
    offer: Option<Meaning>,
    waiting: Option<Waiting>,
    held: Held,
    arrows: [Option<Meaning>; 4],
    /// Its target, values, names and title.
    digests: [u32; 4],
    /// Whether its name is cut, its words are unclear, its target has a name, OK answers, and the arrows are held.
    marks: [bool; 5],
    name_passed: Option<u8>,
    names_read: NamesRead,
    feel: Feel,
    stage: Stage,
    time: Time,
}

impl Frame {
    pub const fn new() -> Self {
        Self {
            strips: [0; _],
            fit: Fit::Whole,
            offer: None,
            waiting: None,
            held: Held::None,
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
            is_answered: false,
            are_arrows_held: false,
            stage: Stage::NONE,
            time: Time { next_in: None, past: Past::NOTHING },
            feel: Feel { at: None, switch: None, typed: None, values: 0 },
            kept: Kept { columns: [0; 2], rows: [0; 2] },
            is_turned_over: false,
        }
    }

    /// Dark becomes clear and clear becomes dark, but for what [`Canvas::keep`](crate::Canvas::keep) said stays. It is the
    /// last thing that is done to a picture, so nothing that is drawn on it ever knows of a dark display.
    pub fn turn_over(&mut self) {
        self.strips.iter_mut().for_each(|byte| *byte = !*byte);
        let Kept { columns, rows } = self.kept;
        let [columns, rows] = [columns, rows].map(|[start, end]| start.into()..end.into());
        self.fill(columns, rows, Ink::Flip);
        self.is_turned_over = !self.is_turned_over;
    }

    /// Whether it is as a dark display has it. What leads from one picture to the next has to look like both.
    pub(crate) const fn is_turned_over(&self) -> bool {
        self.is_turned_over
    }

    /// What stays, in four bytes, for a picture that is drawn in one place and shown in another.
    pub const fn kept(&self) -> [u8; 4] {
        let Kept { columns: [left, right], rows: [top, bottom] } = self.kept;
        [left, right, top, bottom]
    }

    /// With what stays already, so that one rectangle has both. Nobody has two pictures far apart on one display.
    pub(crate) fn keep(&mut self, columns: Range<usize>, rows: Range<usize>) {
        let is_first = self.kept == Kept::default();
        let more = |[start, end]: [u8; 2], more: Range<usize>, most: usize| {
            let (from, to) = (more.start.min(most) as u8, more.end.min(most) as u8);
            if is_first { [from, to] } else { [start.min(from), end.max(to)] }
        };
        self.kept = Kept { columns: more(self.kept.columns, columns, WIDTH), rows: more(self.kept.rows, rows, HEIGHT) };
    }

    /// When something on it looks different again, in milliseconds. Without one, nothing moves until something happens.
    /// What a [`Trail`](crate::Trail) has on its way is not counted here.
    pub const fn next_in(&self) -> Option<u32> {
        self.time.next_in
    }

    pub(crate) fn moves(&mut self, every: u32) {
        self.time.next_in = Some(self.time.next_in.map_or(every, |next| next.min(every)));
    }

    /// What it showed, for the next [`Moment`](crate::Moment).
    pub const fn past(&self) -> Past {
        self.time.past
    }

    /// How something ended is seen from its beginning once the picture is there, which takes so long: see
    /// [`Passage`](crate::Passage).
    pub const fn wait_with_end(&mut self, now: u32, time: u32) {
        self.time.past.wait(now, time);
    }

    pub(crate) const fn pass_on(&mut self, past: Past) {
        self.time.past = past;
    }

    /// Where the keys are on it.
    pub const fn feel(&self) -> Feel {
        Feel { values: self.values, ..self.feel }
    }

    pub(crate) const fn feels(&mut self) -> &mut Feel {
        &mut self.feel
    }

    pub fn fit(&self) -> Fit {
        // A name goes by and says so. When our own words keep OK from its action, nothing would.
        let needs_words = self.waiting.is_some()
            || self.held != Held::None
            || self
                .offer
                .into_iter()
                .chain(self.arrows.into_iter().flatten())
                .any(|meaning| meaning.needs != Needs::Nothing);
        if self.are_words_unclear && needs_words { Fit::Broken } else { self.fit }
    }

    /// Whether this touch does what the picture says OK does. The picture that is on the display is the one to ask, so
    /// that nothing happens that the person was not told. What sends, commits or takes a held key also needs our words,
    /// and the name of what it acts on, to be whole. That is known when the whole picture is drawn, and not before.
    pub fn offers(&self, touch: Touch) -> bool {
        if touch == Touch::Hold(Key::Ok) && self.held != Held::None {
            return self.held().is_some_and(|held| self.is_named_for(held));
        }
        self.offer.is_some_and(|offer| match touch {
            // A slow press is still a press.
            Touch::Hold(Key::Ok) => self.is_named_for(offer),
            Touch::Press(Key::Ok) => offer.takes == Takes::Press && self.is_named_for(offer),
            _ => false,
        })
    }

    fn is_named_for(&self, offer: Meaning) -> bool {
        self.can_offer_hold() || offer.needs == Needs::Nothing
    }

    /// Whether this touch makes the device act on something else: with OK, or with a key whose arrow does it at once,
    /// as on a remote. Neither does before the person can tell what it acts on.
    pub fn sends(&self, touch: Touch) -> bool {
        match touch {
            Touch::Hold(Key::Ok) if self.held != Held::None => {
                self.offers(touch) && self.held().is_some_and(|held| held.sends)
            }
            Touch::Press(Key::Ok) | Touch::Hold(Key::Ok) => {
                self.offers(touch) && self.offer.is_some_and(|offer| offer.sends)
            }
            Touch::Press(key) | Touch::Repeat(key) | Touch::Hold(key) => {
                self.arrow(key).is_some_and(|arrow| arrow.sends) && !self.is_too_soon(touch)
            }
            _ => false,
        }
    }

    /// Whether this is for a key that would act on something, and cannot yet, or not again before it went up. A screen
    /// never hears of it, so it cannot answer as if it had.
    pub fn is_too_soon(&self, touch: Touch) -> bool {
        let waiting = match self.offer {
            Some(offer) => (!self.is_named_for(offer)).then_some(offer.takes),
            None => self.waiting.map(|waiting| waiting.takes),
        };
        match touch {
            // A press on what takes a held key only shows how it is done.
            Touch::Press(Key::Ok) => waiting.is_some_and(|takes| takes != Takes::Hold),
            Touch::Hold(Key::Ok) if self.held != Held::None => !self.offers(touch),
            // A slow press is still a press.
            Touch::Hold(Key::Ok) => waiting.is_some(),
            Touch::Press(key) | Touch::Repeat(key) | Touch::Hold(key) => {
                let is_again = matches!(touch, Touch::Repeat(_));
                let is_held = matches!(touch, Touch::Hold(_));
                self.arrow(key).is_some_and(|arrow| {
                    let is_for_it = is_held == (arrow.takes == Takes::Down) && arrow.takes != Takes::Hold;
                    !self.can_offer_hold() || !is_for_it || is_again && !arrow.repeats
                })
            }
            _ => false,
        }
    }

    /// What a held OK does here, where a press does something else. [`Self::meaning`] is what the press does.
    pub const fn held(&self) -> Option<Meaning> {
        if let Held::Offered(held) = self.held { Some(held) } else { None }
    }

    /// The second use of OK waits until the person can tell what it acts on.
    pub(crate) const fn wait_for_held(&mut self) {
        self.held = Held::Waits;
    }

    /// Two uses of one key are only told apart when the first one is a press.
    pub(crate) fn offer_held(&mut self, action: &Action<'_>) {
        let held = self.meaning_of(action);
        let is_other = matches!(self.held, Held::Offered(before) if before != held);
        if is_other || !action.is_held() || self.offer.is_some_and(|offer| offer.takes != Takes::Press) {
            self.worsen(Fit::Broken);
        }
        self.held = Held::Offered(held);
    }

    pub(crate) const fn wait_for(&mut self, action: &Action<'_>) {
        self.waiting = Some(Waiting { takes: action.takes, commits: action.commits });
    }

    fn arrow(&self, key: Key) -> Option<Meaning> {
        self.arrows.get(key as usize).copied().flatten()
    }

    /// Two remotes have the same keys, and only a name says which one this is. Our own words may tick, so they do not.
    fn need(&mut self, needs: Needs) {
        if needs == Needs::Name && !self.has_named_target {
            self.worsen(Fit::Broken);
        }
    }

    pub(crate) fn add_arrow(&mut self, key: Key, Aside { action, is_for_value, repeats }: Aside<'_>) {
        self.need(action.needs());
        let meaning = Meaning {
            // Where OK has to be held, an arrow does nothing.
            takes: action.takes,
            sends: action.sends,
            commits: action.commits,
            needs: action.needs(),
            repeats,
            label: digest(0, action.label),
            target: self.target,
            values: if is_for_value { self.values } else { 0 },
        };
        if let Some(arrow) = self.arrows.get_mut(key as usize) {
            *arrow = Some(meaning);
        }
    }

    /// What OK does here, or an arrow that acts on something, when it can. On two pictures it is the same when it does
    /// the same to the same thing.
    pub fn meaning(&self, key: Key) -> Option<Meaning> {
        if key == Key::Ok { self.offer } else { self.arrow(key).filter(|_| self.can_offer_hold()) }
    }

    /// Whether this key does what cannot be taken back, or will as soon as the person can tell to what.
    pub fn commits(&self, key: Key) -> bool {
        if key != Key::Ok {
            return self.arrow(key).is_some_and(|arrow| arrow.commits);
        }
        self.offer.map(|offer| offer.commits).or(self.waiting.map(|waiting| waiting.commits)).unwrap_or(false)
    }

    /// What the person does with OK here, if it does anything.
    pub fn takes(&self) -> Option<Takes> {
        self.offer.map(|offer| offer.takes)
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

    /// Whether OK answers a question or types a letter here. Neither is for a key that was meant for the screen before.
    pub const fn is_answered(&self) -> bool {
        self.is_answered
    }

    pub(crate) const fn answer(&mut self) {
        self.is_answered = true;
    }

    /// Whether an arrow has a second use here when it is held. Then it answers as it comes up, or once it was down for
    /// [`HOLD`](crate::HOLD): see [`Begins::PressedOrHeld`](crate::Begins::PressedOrHeld).
    pub const fn holds_arrows(&self) -> bool {
        self.are_arrows_held
    }

    pub(crate) const fn hold_arrows(&mut self) {
        self.are_arrows_held = true;
    }

    /// Which screen this is, by its title. Two of them may offer the same on OK.
    pub const fn title(&self) -> u32 {
        self.title
    }

    pub(crate) fn name_screen(&mut self, title: &str) {
        self.title = digest(0, title);
    }

    /// The names on it that go by when they are too long, in short. When something brings another one, it goes by from
    /// its beginning: see [`Moment::name_late`](crate::Moment::name_late).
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

    /// What cannot be taken back is only done with the value that the person saw. Anything else takes whatever is there
    /// by then, so a number that never rests does not keep OK from opening a thing.
    pub(crate) fn aim_with(&mut self, value: &str) {
        self.values = digest(self.values, value);
    }

    pub(crate) fn offer(&mut self, action: &Action<'_>) {
        let offer = self.meaning_of(action);
        // A press does one thing. In portrait both the row and the foot say it, and it has to be the same.
        if self.offer.is_some_and(|before| before != offer) || self.held != Held::None && offer.takes != Takes::Press {
            self.worsen(Fit::Broken);
        }
        self.offer = Some(offer);
    }

    fn meaning_of(&mut self, action: &Action<'_>) -> Meaning {
        let Action { label, takes, sends, commits } = *action;
        let needs = action.needs();
        self.need(needs);
        let (label, values) = (digest(0, label), if needs == Needs::Nothing { 0 } else { self.values });
        Meaning { takes, sends, commits, needs, repeats: false, label, target: self.target, values }
    }

    pub(crate) fn worsen(&mut self, fit: Fit) {
        self.fit = self.fit.max(fit);
    }

    /// To be given back to [`Self::say`], when something is drawn again and says nothing new.
    pub(crate) const fn said(&self) -> Said {
        // Without "..", so that nothing new is forgotten here.
        let Self {
            strips: _,
            fit,
            offer,
            waiting,
            held,
            arrows,
            target,
            values,
            names,
            is_name_cut,
            are_words_unclear,
            has_named_target,
            name_passed,
            names_read,
            title,
            is_answered,
            are_arrows_held,
            feel,
            stage,
            time,
            // They are where it was drawn, and not what it says.
            kept: _,
            is_turned_over: _,
        } = *self;
        let marks = [is_name_cut, are_words_unclear, has_named_target, is_answered, are_arrows_held];
        let digests = [target, values, names, title];
        Said { fit, offer, waiting, held, arrows, digests, marks, name_passed, names_read, feel, stage, time }
    }

    pub(crate) const fn say(&mut self, said: Said) {
        let Said { fit, offer, waiting, held, arrows, digests, marks, name_passed, names_read, feel, stage, time } =
            said;
        (self.fit, self.offer, self.waiting) = (fit, offer, waiting);
        (self.held, self.arrows) = (held, arrows);
        [self.target, self.values, self.names, self.title] = digests;
        [self.is_name_cut, self.are_words_unclear, self.has_named_target, self.is_answered, self.are_arrows_held] =
            marks;
        (self.name_passed, self.names_read) = (name_passed, names_read);
        (self.feel, self.stage, self.time) = (feel, stage, time);
    }

    /// The strips from top to bottom.
    pub fn strips(&self) -> impl Iterator<Item = &[u8; WIDTH]> {
        self.strips.as_chunks().0.iter()
    }

    pub(crate) const fn copy(&mut self, strips: &[u8; WIDTH * HEIGHT / STRIP_ROWS]) {
        self.strips = *strips;
    }

    /// All rows of a column, with the top one in bit 0.
    pub(crate) fn column(&self, x: usize) -> u64 {
        let strips = self.strips.as_chunks::<WIDTH>().0;
        u64::from_le_bytes(core::array::from_fn(|strip| strips[strip][x]))
    }

    pub(crate) fn set_column(&mut self, x: usize, rows: u64) {
        let strips = self.strips.as_chunks_mut::<WIDTH>().0;
        for (strip, rows) in strips.iter_mut().zip(rows.to_le_bytes()) {
            strip[x] = rows;
        }
    }

    pub(crate) const fn stage(&self) -> &Stage {
        &self.stage
    }

    pub(crate) const fn stage_mut(&mut self) -> &mut Stage {
        &mut self.stage
    }

    #[inline(always)]
    pub fn is_dark(&self, x: usize, y: usize) -> bool {
        x < WIDTH && y < HEIGHT && self.strips[y / STRIP_ROWS * WIDTH + x] & 1 << (y % STRIP_ROWS) != 0
    }

    #[inline(always)]
    pub(crate) fn dot(&mut self, x: usize, y: usize, ink: Ink) {
        if let Some(byte) = self.strips.get_mut(y / STRIP_ROWS * WIDTH + x) {
            ink.put(byte, 1 << (y % STRIP_ROWS));
        }
    }

    /// Puts dots of one column here, from this row on, with the first one in the lowest bit. Says whether each of them
    /// changed something.
    #[inline(always)]
    pub(crate) fn dots_down(&mut self, x: usize, y: usize, dots: u16, ink: Ink) -> bool {
        let (mut at, mut dots) = (y / STRIP_ROWS * WIDTH + x, u32::from(dots) << (y % STRIP_ROWS));
        let mut is_new = true;
        while dots != 0 {
            if let Some(byte) = self.strips.get_mut(at) {
                is_new &= ink.put(byte, dots as u8);
            }
            (at, dots) = (at + WIDTH, dots >> STRIP_ROWS);
        }
        is_new
    }

    /// The same for dots of one row, from this column on.
    #[inline(always)]
    pub(crate) fn dots_across(&mut self, x: usize, y: usize, dots: u16, ink: Ink) -> bool {
        let (from, bit) = (y / STRIP_ROWS * WIDTH + x, 1 << (y % STRIP_ROWS));
        let (mut dots, mut is_new) = (u32::from(dots), true);
        while dots != 0 {
            if let Some(byte) = self.strips.get_mut(from + dots.trailing_zeros() as usize) {
                is_new &= ink.put(byte, bit);
            }
            dots &= dots - 1;
        }
        is_new
    }

    pub(crate) fn fill(&mut self, columns: Range<usize>, rows: Range<usize>, ink: Ink) {
        let strips = self.strips.as_chunks_mut::<WIDTH>().0.iter_mut().zip((0..).step_by(STRIP_ROWS));
        for (strip, top) in strips.take(rows.end.div_ceil(STRIP_ROWS)).skip(rows.start / STRIP_ROWS) {
            let below = |row: usize| 0xff_u8.checked_shl(row.saturating_sub(top) as u32).unwrap_or(0);
            let bits = below(rows.start) & !below(rows.end);
            if bits != 0
                && let Some(bytes) = strip.get_mut(columns.clone())
            {
                match ink {
                    Ink::Dark => bytes.iter_mut().for_each(|byte| *byte |= bits),
                    Ink::Clear => bytes.iter_mut().for_each(|byte| *byte &= !bits),
                    Ink::Flip => bytes.iter_mut().for_each(|byte| *byte ^= bits),
                }
            }
        }
    }
}

/// A number that is almost never the same for two texts (FNV-1a). Four bytes go in one step, because a picture has this of
/// each name in it, however long that is.
pub(crate) fn digest(before: u32, text: &str) -> u32 {
    let add = |sum: u32, byte: &u8| (sum ^ u32::from(*byte)).wrapping_mul(0x0100_0193);
    let (fours, rest) = text.as_bytes().as_chunks();
    let whole = fours.iter().fold(before ^ 0x811c_9dc5, |sum, [a, b, c, d]| add(add(add(add(sum, a), b), c), d));
    rest.iter().fold(whole, add)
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

impl Ink {
    /// Says whether each of these bits is another one now.
    #[inline(always)]
    const fn put(self, byte: &mut u8, bits: u8) -> bool {
        let before = *byte;
        match self {
            Self::Dark => *byte |= bits,
            Self::Clear => *byte &= !bits,
            Self::Flip => *byte ^= bits,
        }
        *byte ^ before == bits
    }
}
