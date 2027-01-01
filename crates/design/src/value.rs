// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;
use oxiflipper_quick::{Cut, cut_exactly, past_spaces};
use oxiflipper_stays::Stays;

use crate::{
    Text,
    action::{Aside, ROW},
    canvas::{Area, Canvas},
    frame::{Fit, Ink},
    glide::{Part as Moves, SLIDES},
    keys::{Key, Touch},
    letters::{
        Align, ExactLine, LINE, Label, Weight, count_lines, cut_words, exact_width_within, exactly, only_letters,
        shortened, splits_word, whole_weight,
    },
    line::{Line, cut},
    list::scroll_bar,
    numerals::{NUMERAL_HEIGHT, Numerals, Size, numerals_width},
};

/// A name and what is known about it.
#[derive(Clone, Copy)]
pub struct Fact<'a> {
    pub name: &'a str,
    pub value: &'a str,
    /// Left and Right change it.
    pub sideways: bool,
}

impl<'a> Fact<'a> {
    pub const fn new(name: &'a str, value: &'a str) -> Self {
        Self { name, value, sideways: false }
    }
}

/// One number the screen is about, and Up and Down change it.
#[derive(Clone, Copy)]
pub struct Value<'a> {
    pub number: &'a str,
    pub facts: &'a [Fact<'a>],
    /// What became of the last change: "Sent". It is under the number in portrait.
    pub state: &'a str,
    /// What the number is of was turned off, so this is only what it was at. It is drawn hollow.
    pub is_off: bool,
    /// Each change is sent as it is made, as with an [`Action::sends`](crate::Action::sends).
    pub sends: bool,
    /// The key that was just used, as on a [`Pad`](crate::Pad). At its end the number stays the same, and this still
    /// shows.
    pub pressed: Option<Key>,
}

/// "On in 1 h" is not "Off in 1 h".
fn aim_with_facts(canvas: &mut Canvas<'_>, facts: &[Fact<'_>]) {
    for fact in facts {
        canvas.aim_with_words(fact.name);
        canvas.aim_with(fact.value);
    }
}

/// What the arrows over and under a number take, with their air.
const ARROWS: i32 = 14;
/// How tall a number is with them.
const LEAST: i32 = NUMERAL_HEIGHT + ARROWS;

impl Value<'_> {
    /// What it needs in portrait, when it is this wide. In landscape the title has one line.
    pub(crate) fn least_height(&self, width: i32) -> i32 {
        LEAST + self.state_height(width) + self.facts_height(width - 4)
    }

    fn state_height(&self, width: i32) -> i32 {
        count_lines(self.state, width, Weight::Regular) * LINE + 1
    }

    fn facts_height(&self, width: i32) -> i32 {
        self.facts.iter().map(|fact| fact.height_as(Packing::Airy, width)).sum()
    }

    /// `is_beside` is whether the state goes with the facts in landscape, because the foot has no room for it.
    #[inline(never)]
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>, is_beside: bool) {
        self.draw_parts(canvas, is_beside);
        // Left and Right cannot change two things at once.
        if self.facts.iter().filter(|fact| fact.sideways).count() > 1 {
            canvas.worsen(Fit::Broken);
        }
        // An arrow does the same whatever the number is by now, and OK may send it.
        canvas.aim_with(self.number);
        aim_with_facts(canvas, self.facts);
    }

    /// What Up or Down does, to be told apart from the same key for another number of the same thing: a temperature is
    /// not a time. The number itself may change while the key is down, and what comes with it stays.
    fn step(&self, sign: &str) -> Line {
        let mut step = Line::from_format(format_args!("{sign}"));
        let is_of_number = |letter: &char| letter.is_ascii_digit() || matches!(letter, '-' | '−' | '+' | '.' | ',');
        let unit = only_letters(self.number).filter(|letter| !is_of_number(letter));
        let names = self.facts.iter().flat_map(|fact| core::iter::once('\n').chain(fact.name.chars()));
        for letter in unit.chain(names) {
            if step.room() == 0 {
                break;
            }
            step.push(letter);
        }
        step
    }

    fn draw_parts(&self, canvas: &mut Canvas<'_>, is_beside: bool) {
        let is_used = |key| self.pressed == Some(key);
        let number = Numerals::of(self.number);
        let mut area = canvas.area();
        let portrait = canvas.is_portrait();
        let state_height = self.state_height(if portrait { area.width } else { area.width - 51 });
        let height_in = |width| self.facts_height(width);
        let (place, size) = if portrait {
            // The facts need their place more than the number needs air.
            let room = area.height - state_height - height_in(area.width - 4);
            let size = Size::on_a_line(&number, area.width - 4, room - ARROWS);
            (area.take_top(room.clamp(LEAST, size.of(&number).1 + ARROWS + 4)), size)
        } else {
            (area.take_left(48), Size::Plain)
        };
        let (width, times) = (place.width, size.times());
        let place = place.center(times * number.width(), times * NUMERAL_HEIGHT);
        if self.is_off {
            canvas.outline_number(&number, size, place.x, place.y);
        } else {
            canvas.roll_number(&number, size, Area { x: 0, width, ..place });
        }
        // It blinks once with the change that it sends.
        if self.sends && self.pressed.is_some() {
            canvas.select(Area::new(place.x - 3, place.y - 1, place.width + 6, place.height + 2));
        }
        // The arrows go over the digits and leave out the unit.
        let middle = place.x + times * numerals_width(self.number.trim_end_matches('°')) / 2;
        let (more, less) = (self.step("+"), self.step("−"));
        let [more, less] = [&more, &less].map(|step| Aside::sends(step.as_str(), true));
        canvas.draw_arrow(Key::Up, middle - 2, place.y - 6, self.sends.then_some(more));
        canvas.draw_arrow(Key::Down, middle - 2, place.bottom() + 3, self.sends.then_some(less));
        for (key, y) in [(Key::Up, place.y - 7), (Key::Down, place.bottom() + 2)] {
            if is_used(key) {
                canvas.select(Area::new(middle - 4, y, 9, 5));
            }
        }

        if portrait {
            // A second line of it does not move what is under it, while there is room.
            let kept = state_height.max(2 * LINE + 1).min(area.height - height_in(area.width - 4)).max(state_height);
            let state = area.take_top(kept);
            canvas.write_lines(self.state, state, Align::Center, Weight::Regular);
            const STACKED: i32 = 2 * LINE + 3;
            if self.facts.len() as i32 * STACKED <= area.height {
                let middle = area.x + area.width / 2;
                for fact in self.facts {
                    let place = area.take_top(STACKED);
                    canvas.write(fact.name, middle, place.y + 2, Align::Center, Weight::Regular);
                    let weight = fact.weight(place.width);
                    let (most, wide) = (place.width - 12, weight.width(fact.value));
                    let right = middle + wide.min(most) / 2;
                    fact.value(canvas, most + 6, right, place.y + 2 + LINE, weight, self);
                }
                return;
            }
        }
        area = area.inset(if portrait { 2 } else { 0 }, 0);
        if !portrait {
            area.take_left(3);
        }
        // With what the values are by now they may take more than there is. They give way, and the keys never go.
        let height_as =
            |packing: Packing| self.facts.iter().map(|fact| fact.height_as(packing, area.width)).sum::<i32>();
        let state = if portrait || !is_beside || self.state.is_empty() { 0 } else { state_height };
        let packing = Packing::ALL.into_iter().find(|packing| height_as(*packing) + state <= area.height);
        let packing = packing.unwrap_or(Packing::Least);
        area.take_top((area.height - height_as(packing) - state).max(0) / 2);
        for fact in self.facts {
            let place = area.take_top(fact.height_as(packing, area.width));
            let air = i32::from(packing == Packing::Airy);
            canvas.write(fact.name, place.x, place.y + 1 + air, Align::Left, Weight::Regular);
            let is_beside = place.height <= ROW;
            let room = place.width - if is_beside { Weight::Regular.width(fact.name) + 4 } else { 0 };
            let weight = if packing < Packing::Tight { fact.weight(room) } else { Weight::Regular };
            // The values are in line, whether they have an arrow or not. One that is too wide for that has none.
            let arrow = if fact.sideways || weight.width_within(fact.value, room - 9).is_some() { 9 } else { 0 };
            fact.value(canvas, room - arrow, place.right() - arrow, place.bottom() + 2 - ROW, weight, self);
        }
        if state > 0 {
            if area.height < state {
                canvas.worsen(Fit::Broken);
            }
            area.take_top((area.height - state).clamp(1, 3));
            canvas.write_lines(self.state, area, Align::Left, Weight::Regular);
        }
    }
}

/// How the facts beside a number give way when there is little room, each one more than the one before.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Packing {
    /// A value under its name when it does not fit after it, and air between two facts.
    Airy,
    /// Without the air.
    Close,
    /// In regular letters, and in line only where there is room for it.
    Tight,
    /// Every value after its name, with its middle cut, but not the one that Left and Right change.
    Short,
    /// That one as well.
    Least,
}

impl Packing {
    const ALL: [Self; 5] = [Self::Airy, Self::Close, Self::Tight, Self::Short, Self::Least];
}

impl Fact<'_> {
    /// In a place this wide, beside a large number: its value has a line of its own when it does not fit after the
    /// name.
    fn height_as(&self, packing: Packing, width: i32) -> i32 {
        let (weight, arrows) = match packing {
            Packing::Airy | Packing::Close => (Weight::Bold, if self.sideways { 18 } else { 9 }),
            Packing::Tight | Packing::Short | Packing::Least => (Weight::Regular, if self.sideways { 15 } else { 0 }),
        };
        let is_cut = packing == Packing::Least || packing == Packing::Short && !self.sideways;
        let room = width - 4 - arrows;
        let fits_after = |name| weight.width_within(self.value, room - name).is_some();
        let is_beside = is_cut || Weight::Regular.width_within(self.name, room).is_some_and(fits_after);
        let lines = if is_beside { LINE } else { 2 * LINE };
        lines + i32::from(packing == Packing::Airy)
    }

    /// Bold, unless it does not fit like that, with its arrows, on a line this wide.
    fn weight(&self, width: i32) -> Weight {
        let arrows = if self.sideways { 15 } else { 0 };
        let has_room = Weight::Bold.width_within(self.value, width - arrows).is_some();
        if has_room { Weight::Bold } else { Weight::Regular }
    }

    /// Its value up to `right`, with the arrows that change it around. It has this much room on the left of that.
    fn value(&self, canvas: &mut Canvas<'_>, room: i32, right: i32, y: i32, weight: Weight, of: &Value<'_>) {
        let room = room - if self.sideways { 6 } else { 0 };
        let width = if let Some(width) = weight.width_within(self.value, room) {
            canvas.write(self.value, right, y, Align::Right, weight);
            if self.sideways {
                let window = Area::new(right - width - 2, y - 1, width + 3, LINE);
                canvas.slide_choice(self.value, window, &|canvas, text, aside| {
                    canvas.write(text, right + aside, y, Align::Right, weight);
                });
            }
            width
        } else {
            let short = shortened(self.value, room, weight);
            canvas.write(short.as_str(), right, y, Align::Right, weight);
            canvas.worsen(Fit::Shortened);
            weight.width(short.as_str())
        };
        let sends = of.sends.then_some(Aside::sends(self.name, false));
        if self.sideways {
            for (key, x) in [(Key::Left, right - width - 6), (Key::Right, right + 3)] {
                canvas.draw_arrow(key, x, y + 1, sends);
                if of.pressed == Some(key) {
                    canvas.select(Area::new(x - 1, y, 5, 7));
                }
            }
        }
    }
}

/// A number typed digit by digit: a frequency, a time, a temperature. Left and Right go to a place, and Up and Down
/// change what is there.
#[derive(Clone, Stays)]
pub struct Dial {
    text: Line,
    /// What comes after the digits.
    words: Option<[Text<4>; 2]>,
    word: usize,
    /// The place in the text that changes, or its end for the words.
    at: usize,
}

impl Dial {
    /// Anything in the text that is not a digit stays as it is, but for a "+" or a "-" at its start: that is a place
    /// too, and Up and Down go from one to the other. So a number that is never under zero comes without one.
    pub fn new(text: &str) -> Self {
        let text = Line::of(text);
        let dial = Self { text, words: None, word: 0, at: 0 };
        let at = dial.places().find(|at| dial.is_digit(*at)).unwrap_or(0);
        Self { at, ..dial }
    }

    /// One of these comes after the digits, as the last place: "AM" or "PM".
    pub fn with_words(self, words: &[&str; 2], selected: usize) -> Self {
        Self { words: Some(words.map(Text::of)), word: selected.min(1), ..self }
    }

    /// With the arrows at this place, for a dial that is somewhere else: see [`Self::at`]. None when nothing changes there.
    pub fn on(self, at: usize) -> Option<Self> {
        let is_place = at == self.at || self.places().any(|place| place == at);
        is_place.then_some(Self { at, ..self })
    }

    /// The digits, with their sign.
    pub fn text(&self) -> &str {
        self.text.as_str()
    }

    /// The place that Up and Down change: a letter of the text, or its end for the words.
    pub const fn at(&self) -> usize {
        self.at
    }

    /// Which of the words is there. It is 0 when there are none.
    pub const fn selected(&self) -> usize {
        self.word
    }

    /// All that can be there.
    pub fn words(&self) -> Option<[&str; 2]> {
        self.words.as_ref().map(|words| words.each_ref().map(Text::as_str))
    }

    pub fn word(&self) -> &str {
        self.words.as_ref().map_or("", |words| words[self.word].as_str())
    }

    fn is_digit(&self, at: usize) -> bool {
        self.text.as_bytes().get(at).is_some_and(u8::is_ascii_digit)
    }

    const fn has_words(&self) -> bool {
        self.words.is_some()
    }

    fn has_sign(&self) -> bool {
        self.text.as_bytes().first().is_some_and(|sign| matches!(sign, b'+' | b'-'))
    }

    /// The places that change, from left to right.
    fn places(&self) -> impl DoubleEndedIterator<Item = usize> + '_ {
        let end = self.text.as_bytes().len();
        (0..=end).filter(move |at| match *at {
            0 if self.has_sign() => true,
            at if at == end => self.has_words(),
            at => self.is_digit(at),
        })
    }

    pub fn press(&mut self, key: Key) {
        match key {
            Key::Left | Key::Right => {
                let next = match key {
                    Key::Left => self.places().rev().find(|at| *at < self.at),
                    _ => self.places().find(|at| *at > self.at),
                };
                self.at = next.unwrap_or(self.at);
            }
            Key::Up | Key::Down if self.at == self.text().len() => {
                self.word = usize::from(self.has_words() && self.word == 0);
            }
            Key::Up | Key::Down => {
                let next = match self.text().as_bytes().get(self.at) {
                    Some(digit @ b'0'..=b'9') => (digit - b'0' + if key == Key::Up { 1 } else { 9 }) % 10 + b'0',
                    Some(b'+') => b'-',
                    Some(b'-') => b'+',
                    _ => return,
                };
                self.text.replace_ascii(self.at, next);
            }
            Key::Ok | Key::Back => {}
        }
    }

    /// Types a letter that came some other way than by a key: from a computer, or from a program that acts for the
    /// person. A digit goes where the arrows are and on to the next place, and a sign goes to its own. Says whether
    /// there was a place for it.
    pub fn put(&mut self, letter: char) -> bool {
        let at = match letter {
            '0'..='9' if self.is_digit(self.at) => self.at,
            // Past the sign, which has a place of its own.
            '0'..='9' if self.at == 0 && self.is_digit(1) => 1,
            '+' | '-' if self.has_sign() => 0,
            _ => return false,
        };
        self.text.replace_ascii(at, letter as u8);
        self.at = at;
        self.press(Key::Right);
        true
    }

    fn draw(&self, canvas: &mut Canvas<'_>, unit: &str, note: &str) {
        let (text, mut area) = (self.text(), canvas.area());
        let (unit, weight) = if self.has_words() { (self.word(), Weight::Bold) } else { (unit, Weight::Regular) };
        // The words keep their place as they change.
        let wide =
            self.words.iter().flatten().map(|word| weight.width(word.as_str())).max().unwrap_or(weight.width(unit));
        let digits = Digits::for_room(text, area.width - 2, canvas.is_portrait());
        let (place, beside) = if canvas.is_portrait() {
            let place = area.take_top(64).center(digits.width(text), digits.height());
            let beside = Area { y: place.bottom() + 12, ..canvas.area().center(wide, LINE) };
            area.take_top(if unit.is_empty() { 0 } else { (beside.bottom() + 4 - area.y).max(0) });
            canvas.write_lines(note, area.inset(2, 0), Align::Center, Weight::Regular);
            (place, beside)
        } else {
            // The note is at the foot, where the action would be, so the number stays where it is.
            let whole = area.center(digits.width(text) + wide + 5, digits.height());
            let place = Area { width: digits.width(text), ..whole };
            (place, Area::new(whole.right() - wide, whole.bottom() - 7, wide, LINE))
        };
        canvas.write(unit, beside.x + (wide - weight.width(unit)) / 2, beside.y, Align::Left, weight);
        // The arrows go over one of them.
        digits.write(&mut canvas.plain(), text, place);
        let (middle, top, bottom) = if self.at == text.len() {
            (beside.x + wide / 2, beside.y, beside.y + 7)
        } else {
            // A text with no digit has no place that changes, and may start with any letter.
            let part = |from| digits.width(text.get(from..=self.at).unwrap_or(""));
            (place.x + part(0) - part(self.at) + part(self.at) / 2, place.y, place.bottom())
        };
        // They go from digit to digit.
        let middle = canvas.glide(Moves::Left, middle, SLIDES);
        canvas.draw_arrow(Key::Up, middle - 2, top - 6, None);
        canvas.draw_arrow(Key::Down, middle - 2, bottom + 3, None);
    }
}

/// How the digits of a [`Dial`] are written: large, unless there are more of them than fit.
#[derive(Clone, Copy)]
enum Digits {
    /// Upright a short number has as much of the display as it can.
    Huge,
    Large,
    Small(Weight),
}

impl Digits {
    fn for_room(text: &str, room: i32, portrait: bool) -> Self {
        let all = [Self::Huge, Self::Large, Self::Small(Weight::Bold)];
        all.into_iter()
            .skip(usize::from(!portrait))
            .find(|digits| digits.width(text) <= room)
            .unwrap_or(Self::Small(Weight::Regular))
    }

    fn width(self, text: &str) -> i32 {
        match self {
            Self::Huge => 2 * numerals_width(text),
            Self::Large => numerals_width(text),
            Self::Small(weight) => weight.width(text),
        }
    }

    const fn height(self) -> i32 {
        match self {
            Self::Huge => 2 * NUMERAL_HEIGHT,
            Self::Large => NUMERAL_HEIGHT,
            Self::Small(_) => 7,
        }
    }

    fn write(self, canvas: &mut Canvas<'_>, text: &str, place: Area) {
        match self {
            Self::Huge => canvas.roll_number(&Numerals::of(text), Size::Double, place),
            Self::Large => canvas.roll_number(&Numerals::of(text), Size::Plain, place),
            Self::Small(weight) => canvas.write(text, place.x, place.y, Align::Left, weight),
        }
    }
}

/// A [`Dial`] on a screen.
#[derive(Clone, Copy)]
pub struct Dialing<'a> {
    pub dial: &'a Dial,
    /// Nothing where the dial has words of its own, which take its place.
    pub unit: &'a str,
    /// What may be typed, "0 to 100", or why this number cannot be used. The screen offers no action until it can.
    pub note: &'a str,
}

impl Dialing<'_> {
    #[inline(never)]
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>) {
        if !self.unit.is_empty() && self.dial.has_words() {
            canvas.worsen(Fit::Broken);
        }
        self.dial.draw(canvas, self.unit, self.note);
        // OK is for this number, and not for another one that came as the key went down.
        [self.dial.text(), self.dial.word(), self.unit].into_iter().for_each(|text| canvas.aim_with_words(text));
    }
}

/// Which of several texts, and how far into it. A text that changes does not move the ones after it.
pub(crate) type Place = (usize, usize);

/// What is laid out in lines, of which only a few are in sight. It keeps none of them: each one says where the next one
/// starts.
pub(crate) trait Lines {
    /// Where the first one starts, if there is any.
    fn first(&self) -> Option<Place>;

    /// How tall the line is that starts here, and where the next one starts, which is a place further on.
    fn after(&self, at: Place) -> (i32, Option<Place>);
}

/// How far into a text the person is. It is a place in the text and not a number of lines, because the lines are others
/// when the device is turned.
#[derive(Clone, Default, Debug, Stays)]
pub struct Scroll {
    /// Where the first line in sight starts.
    at: Cell<Place>,
    /// The lines to go over in the next picture, which knows where they are.
    steps: Cell<i32>,
    /// The same in pages. Only the picture knows how many lines a page has.
    pages: Cell<i32>,
    /// Whoever comes to the end stays there, whatever comes after it.
    follows: Cell<bool>,
}

/// All that a [`Scroll`] knows, for one that is somewhere else.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Reached {
    pub at: (usize, usize),
    /// What the next picture still has to go over.
    pub steps: i32,
    pub pages: i32,
    /// Whether whoever comes to the end stays there.
    pub follows: bool,
}

/// The end of a text, wherever that is by now.
const END: Place = (usize::MAX, usize::MAX);

impl Scroll {
    pub const fn reached(&self) -> Reached {
        Reached { at: self.at.get(), steps: self.steps.get(), pages: self.pages.get(), follows: self.follows.get() }
    }

    pub fn reach(&self, Reached { at, steps, pages, follows }: Reached) {
        self.at.set(at);
        self.steps.set(steps);
        self.pages.set(pages);
        self.follows.set(follows);
    }

    /// This many lines under the start.
    pub const fn down(lines: i32) -> Self {
        Self { steps: Cell::new(lines), ..Self::from((0, 0)) }
    }

    /// The line with this byte of a [`Page`](crate::Page).
    pub const fn at(byte: usize) -> Self {
        Self::from((1, byte))
    }

    /// The end of a [`Page`](crate::Page) that grows. It goes on with what comes, until the person goes up, and again
    /// once they are back at the end.
    pub const fn end() -> Self {
        Self { follows: Cell::new(true), ..Self::from(END) }
    }

    const fn from(at: Place) -> Self {
        Self { at: Cell::new(at), steps: Cell::new(0), pages: Cell::new(0), follows: Cell::new(false) }
    }

    /// Where in the whole of a [`Page`](crate::Page) the first line in sight starts, in bytes. What the device keeps
    /// of a file has to be around it. At an end that grows it is more than there is.
    pub const fn place(&self) -> usize {
        let (of, start) = self.at.get();
        if of == 0 { 0 } else { start }
    }

    /// Whether what comes next is in sight.
    pub fn is_at_end(&self) -> bool {
        self.at.get() == END
    }

    /// Up and Down go line by line, and Left and Right page by page. A page ends with the line that the next one begins
    /// with, so nobody goes over a line that was not there.
    pub fn touch(&self, touch: Touch) {
        let (Touch::Press(key) | Touch::Repeat(key)) = touch else { return };
        let (count, by) = match key {
            Key::Up => (&self.steps, -1),
            Key::Down => (&self.steps, 1),
            Key::Left => (&self.pages, -1),
            Key::Right => (&self.pages, 1),
            Key::Ok | Key::Back => return,
        };
        count.set(count.get().saturating_add(by));
    }

    /// Which lines are in sight on all of the canvas. Only the person changes the place: what one way to hold the device
    /// cannot show is there again in the other. `has_end` says whether the last of these lines is the last of all.
    pub(crate) fn sight(&self, lines: &impl Lines, canvas: &mut Canvas<'_>, has_end: bool) -> Sight {
        let height = canvas.height();
        let (laid, line) = Laid::out(lines, self.at.get());
        let end = laid.end;
        // The first one from which on all fit.
        let furthest = laid.around(|spot| end.top - spot.top <= height).1;
        let line = line.or_before(furthest);
        let (steps, pages) = (self.steps.take(), self.pages.take());
        let from = line.index.saturating_add_signed(steps as isize).min(furthest.index);
        let mut first = if from == line.index { line } else { laid.around(|spot| spot.index >= from).1 };
        for _ in 0..pages.unsigned_abs() {
            let next = laid.page(first, height, pages.signum()).or_before(furthest);
            if next.index == first.index {
                break;
            }
            first = next;
        }
        if first.index != line.index && first.index < end.index {
            let is_end = first.index == furthest.index && self.follows.get() && has_end;
            self.at.set(if is_end { END } else { first.start });
        }
        let from = (end.index > 0).then_some(first.start);
        let top_of = |place| Some(laid.around(|spot| spot.start >= place).1).filter(|spot| spot.start == place);
        let passes = from.and_then(|from| {
            let left = canvas.scroll_text(from, &|place| top_of(place).map(|spot| spot.top));
            let upper = laid.around(|spot| spot.bottom() > first.top - left).1;
            (left != 0).then_some(Passes { from: upper.start, y: upper.top - first.top + left, left })
        });
        Sight { first: first.index, from, furthest: furthest.index, count: end.index, passes }
    }

    /// The same for lines of this many bytes each, of which there may be more than anyone can count one by one.
    pub(crate) fn first_of(&self, count: usize, bytes: usize, shown: usize) -> usize {
        let furthest = count.saturating_sub(shown);
        let line = (self.place() / bytes).min(furthest);
        let page = shown.saturating_sub(1).max(1) as i32;
        let steps = self.steps.take().saturating_add(self.pages.take().saturating_mul(page));
        let next = line.saturating_add_signed(steps as isize).min(furthest);
        if next != line {
            self.at.set(if next == furthest && self.follows.get() { END } else { (1, next * bytes) });
        }
        next
    }
}

/// A line among all of them.
#[derive(Clone, Copy, Default)]
struct Spot {
    index: usize,
    start: Place,
    /// How far down it is, and how tall.
    top: i32,
    tall: i32,
}

/// What a [`Scroll`] shows, in lines.
pub(crate) struct Sight {
    pub first: usize,
    /// Where that one starts. An empty text has none.
    pub from: Option<Place>,
    /// The first line when the last one is in sight.
    pub furthest: usize,
    pub count: usize,
    pub passes: Option<Passes>,
}

/// Lines that are still on their way to where they are at rest.
pub(crate) struct Passes {
    /// The upper one in sight, and where it is.
    from: Place,
    y: i32,
    /// How far all of them still have to go up.
    pub left: i32,
}

impl Passes {
    /// Every line that is in sight in this height, and where it is.
    pub fn lines(self, lines: &impl Lines, height: i32) -> impl Iterator<Item = (Place, i32)> {
        let start = Some((self.from, self.y)).filter(|(_, y)| *y < height);
        core::iter::successors(start, move |(at, y)| {
            let (tall, next) = lines.after(*at);
            Some((next?, y + tall)).filter(|(_, y)| *y < height)
        })
    }
}

impl Spot {
    const fn bottom(self) -> i32 {
        self.top + self.tall
    }

    const fn or_before(self, other: Self) -> Self {
        if self.index < other.index { self } else { other }
    }
}

/// How many places a [`Laid`] keeps.
const KNOWN: usize = 32;

/// Lines that were gone through once, from the first to the last. That is most of what a picture of a long text costs, so
/// it is done one time for each picture. It keeps where some of them start, and whoever looks for another one goes on
/// from there.
struct Laid<'a, L> {
    lines: &'a L,
    /// One of every so many, from the first one on.
    known: [Spot; KNOWN],
    every: usize,
    /// What comes after the last line.
    end: Spot,
}

impl<'a, L: Lines> Laid<'a, L> {
    /// Also gives the line that this place is in.
    fn out(lines: &'a L, at: Place) -> (Self, Spot) {
        let (mut known, mut every) = ([Spot::default(); KNOWN], 1);
        let (mut line, mut end) = (Spot::default(), Spot::default());
        let mut next = lines.first();
        while let Some(start) = next {
            let (tall, after) = lines.after(start);
            (end.start, end.tall) = (start, tall);
            if end.index == 0 || start <= at {
                line = end;
            }
            if end.index & (every - 1) == 0 {
                if end.index == KNOWN * every {
                    every *= 2;
                    (0..KNOWN / 2).for_each(|place| known[place] = known[2 * place]);
                }
                known[end.index / every] = end;
            }
            (end.index, end.top) = (end.index + 1, end.bottom());
            next = after;
        }
        (Self { lines, known, every, end }, line)
    }

    /// The last line that is not past something, and the first one that is. When there is none of the one kind it is the
    /// first line of all, and of the other it is the end.
    fn around(&self, is_past: impl Fn(&Spot) -> bool) -> (Spot, Spot) {
        let known = &self.known[..self.end.index.div_ceil(self.every)];
        let near = known.partition_point(|spot| !is_past(spot)).saturating_sub(1);
        let mut before = known.get(near).copied().unwrap_or_default();
        let mut spot = before;
        while spot.index < self.end.index {
            let (tall, next) = self.lines.after(spot.start);
            spot.tall = tall;
            if is_past(&spot) {
                return (before, spot);
            }
            before = spot;
            let Some(start) = next else { break };
            spot = Spot { index: spot.index + 1, start, top: spot.bottom(), tall };
        }
        (before, self.end)
    }

    /// The first line of the page after the one that starts with this line, or of the one before it. They share a line,
    /// when more than one fits.
    fn page(&self, from: Spot, height: i32, way: i32) -> Spot {
        if way > 0 {
            self.around(|spot| spot.index > from.index + 1 && spot.bottom() > from.top + height).0
        } else {
            self.around(|spot| spot.index + 1 >= from.index || spot.top + height >= from.bottom()).1
        }
    }
}

/// Everything known about a thing: see [`Scroll::touch`].
#[derive(Clone, Copy)]
pub struct Details<'a> {
    /// The names are ours, and a value can come from anywhere. Where OK does something that takes the name of a thing,
    /// every letter and space of a value is told apart, as in a [`Page`] that OK runs.
    pub facts: &'a [Fact<'a>],
    pub scroll: &'a Scroll,
}

/// What [`Details`] has to say, in lines. Each name and each value is a text of its own, so a line starts at twice the
/// place of its fact, and one more in a value.
struct Known<'a> {
    facts: &'a [Fact<'a>],
    width: i32,
    is_exact: bool,
    portrait: bool,
    /// Of the value that was asked for last, because its lines come one after the other.
    weight: Cell<Option<(usize, Weight)>>,
}

impl Lines for Known<'_> {
    fn first(&self) -> Option<Place> {
        (!self.facts.is_empty()).then_some((0, 0))
    }

    #[inline]
    fn after(&self, (of, start): Place) -> (i32, Option<Place>) {
        let next = of / 2 + 1;
        let following = || (next < self.facts.len()).then_some((2 * next, 0));
        let Some(fact) = self.facts.get(of / 2) else { return (LINE, None) };
        if of.is_multiple_of(2) {
            let tall = ROW + self.air(start);
            // One that goes on has no room for a value.
            if start == 0 && Details::beside(fact, self.width, self.is_exact).is_some() {
                return (tall, following());
            }
            let next = self.cut_name(fact, start).next;
            if next < fact.name.len() {
                return (tall, Some((of, next)));
            }
            let first = if self.is_exact { 0 } else { past_spaces(fact.value, 0) };
            let has_lines = self.is_exact || first < fact.value.len();
            return (tall, if has_lines { Some((of + 1, first)) } else { following() });
        }
        let next = self.cut(of / 2, fact, start).next;
        (LINE, if next < fact.value.len() { Some((of, next)) } else { following() })
    }
}

impl Known<'_> {
    /// What says that a value belongs to the name over it. The width is what is short upright, and there it is the air
    /// over the first line of the name. In landscape it is where the value starts.
    const fn air(&self, start: usize) -> i32 {
        if self.portrait && start == 0 { 2 } else { 0 }
    }

    const fn start(&self) -> i32 {
        if self.portrait { 2 } else { 6 }
    }

    const fn room(&self) -> i32 {
        self.width - self.start() - 2
    }

    fn weight(&self, index: usize, fact: &Fact<'_>) -> Weight {
        if let Some((_, weight)) = self.weight.get().filter(|(of, _)| *of == index) {
            return weight;
        }
        let weight = whole_weight(fact.value, self.room());
        self.weight.set(Some((index, weight)));
        weight
    }

    /// A line of a name that has its value under it.
    #[inline]
    fn cut_name(&self, fact: &Fact<'_>, start: usize) -> Cut {
        cut_words(fact.name, start, self.width - 4, Weight::Regular)
    }

    #[inline]
    fn cut(&self, index: usize, fact: &Fact<'_>, start: usize) -> Cut {
        let weight = self.weight(index, fact);
        if self.is_exact {
            // No line starts further in, because each has a mark of its own.
            cut_exactly(fact.value, start, &exactly(weight, self.room(), 0, false))
        } else {
            cut_words(fact.value, start, self.room(), weight)
        }
    }

    fn draw(&self, canvas: &mut Canvas<'_>, (of, start): Place, y: i32) {
        let Some(fact) = self.facts.get(of / 2) else { return };
        if of.is_multiple_of(2) {
            return self.draw_name(canvas, fact, start, y + self.air(start));
        }
        let end = self.cut(of / 2, fact, start);
        let weight = self.weight(of / 2, fact);
        if self.is_exact {
            canvas.write_exactly(&ExactLine::cut(fact.value, start, end), self.start(), y + 1, weight);
        } else {
            // Its lines are one text.
            canvas.write_ours(
                cut(fact.value, start..end.end).trim_ascii_end(),
                self.start(),
                y + 1,
                Align::Left,
                weight,
            );
        }
    }

    fn draw_name(&self, canvas: &mut Canvas<'_>, fact: &Fact<'_>, start: usize, y: i32) {
        let value = if start == 0 { Details::beside(fact, self.width, self.is_exact) } else { None };
        let name = if value.is_some() { fact.name } else { cut(fact.name, start..self.cut_name(fact, start).end) };
        let line = Area::new(2, y + 1, self.width - 4 - value.map_or(0, |value| value + 4), LINE);
        canvas.write_lines(name.trim_ascii_end(), line, Align::Left, Weight::Regular);
        let Some(value) = value else { return };
        if self.is_exact {
            canvas.write_exactly(&ExactLine::of(fact.value), self.width - 2 - value, y + 2, Weight::Bold);
        } else {
            canvas.write(fact.value, self.width - 2, y + 2, Align::Right, Weight::Bold);
        }
    }
}

impl<'a> Details<'a> {
    /// A value goes beside its name if both fit, and under it if not. This is how wide it is there.
    fn beside(fact: &Fact<'_>, width: i32, is_exact: bool) -> Option<i32> {
        let room = width - 12 - Weight::Regular.width_within(fact.name, width - 12)?;
        if is_exact {
            exact_width_within(fact.value, room, Weight::Bold)
        } else {
            Weight::Bold.width_within(fact.value, room)
        }
    }

    #[inline(never)]
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>, is_exact: bool) {
        let (width, height) = (canvas.width() - 3, canvas.height());
        let lines =
            Known { facts: self.facts, width, is_exact, portrait: canvas.is_portrait(), weight: Cell::new(None) };
        let Sight { first, from, furthest, count, passes } = self.scroll.sight(&lines, canvas, true);
        // OK is about all of it, and not only what is in sight.
        aim_with_facts(canvas, self.facts);
        for fact in self.facts {
            if is_exact {
                canvas.need_words(fact.name);
            }
            // Wherever the person is in it, so that whoever makes the screen sees it at once.
            if splits_word(fact.name, width - 4, Weight::Regular) {
                canvas.worsen(Fit::Broken);
            }
        }

        let (mut y, mut next) = (0, from);
        while let Some(at) = next {
            let (tall, after) = lines.after(at);
            if y + tall > height {
                break;
            }
            lines.draw(canvas, at, y);
            (y, next) = (y + tall, after);
        }
        if let Some(passes) = passes {
            canvas.again(Area { width, ..canvas.area() }, |canvas| {
                passes.lines(&lines, height).for_each(|(at, y)| lines.draw(canvas, at, y));
            });
        }
        if furthest > 0 {
            let bar = canvas.area().take_right(3);
            scroll_bar(&mut canvas.part(bar), first as i32, (count - furthest) as i32, count as i32);
        }
    }
}

/// A number and how strong what is behind it has been, the newest on the right.
#[derive(Clone, Copy)]
pub struct Graph<'a> {
    pub number: &'a str,
    pub unit: &'a str,
    /// From 0 to 100.
    pub samples: &'a [u8],
    /// Above this, something is there.
    pub threshold: u8,
    /// Where nothing is recorded, how long ago something came matters to nobody, and there are none.
    pub marks: Option<Marks>,
}

/// Marks of time under a [`Graph`], such as one for each second. They go with what they are under.
#[derive(Clone, Copy)]
pub struct Marks {
    /// How many samples there are from one to the next.
    pub every: usize,
    /// How many samples came since the newest one.
    pub since: usize,
}

impl Graph<'_> {
    /// `note` is the news about what is recorded. Its place stays when there is none, so nothing jumps.
    #[inline(never)]
    pub(crate) fn draw(&self, note: Option<Label<'_>>, canvas: &mut Canvas<'_>) {
        let mut area = canvas.area();
        let portrait = canvas.is_portrait();
        // Upright there is room for two lines of it over the plot.
        let mut news = note.filter(|_| !portrait).map(|_| area.take_bottom(LINE).inset(2, 0));
        let number = if portrait { area.take_top(50) } else { area.take_left(62) };
        // A large one keeps clear of the title.
        let air = if portrait { 0 } else { 4 };
        let digits = Numerals::of(self.number);
        let size = Size::on_a_line(&digits, number.width - 2, number.height - 2 - LINE - air);
        let tall = size.of(&digits).1;
        let place = number.center(number.width, tall + 2 + LINE);
        // Under a small one the plot is taller.
        let place = if portrait { Area { y: number.y + 5, ..place } } else { place };
        if portrait {
            area = Area { y: place.bottom() + 2, height: area.bottom() - place.bottom() - 2, ..area };
            news = note.map(|_| area.take_top(2 * LINE));
        }
        if let (Some(note), Some(news)) = (note, news) {
            let align = if portrait { Align::Center } else { Align::Left };
            canvas.write_lines(note, news, align, Weight::Regular);
        }
        canvas.part(place).write_number(&digits, size, number.width, 0);
        canvas.write(self.unit, place.x + place.width / 2, place.bottom() - LINE + 1, Align::Center, Weight::Regular);

        let mut plot = area.inset(3, 3);
        let marks = self.marks.filter(|marks| marks.every > 0);
        // What came goes in from the right, and takes all of it along, with one more at the far end.
        let aside = canvas.move_graph(self.samples, marks.map(|marks| (marks.since, marks.every)));
        let columns = plot.width / 3 + (aside + 2) / 3;
        let canvas = &mut canvas.part(plot);
        plot = canvas.area();
        if let Some(Marks { every, since }) = marks {
            let under = plot.take_bottom(3);
            for column in (since as i32..columns).step_by(every) {
                canvas.fill(Area::new(plot.right() - 2 - 3 * column + aside, under.bottom() - 2, 2, 2), Ink::Dark);
            }
        }
        let height = |sample: u8| plot.height * i32::from(sample.min(100)) / 100;
        for (sample, column) in self.samples.iter().rev().zip(0..columns) {
            let tall = height(*sample).max(1);
            canvas.fill(Area::new(plot.right() - 2 - 3 * column + aside, plot.bottom() - tall, 2, tall), Ink::Dark);
        }
        for x in (plot.x..plot.right()).step_by(2) {
            canvas.dot(x, plot.bottom() - height(self.threshold), Ink::Flip);
        }
        [self.number, self.unit].into_iter().for_each(|text| canvas.aim_with_words(text));
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use std::{string::String, vec::Vec};

    use super::*;
    use crate::{Action, Content, Frame, Moment, Name, Page, Turn, View};

    /// Every dot of the screen where these are written, from its start to its end.
    fn dots(turn: Turn, facts: &[Fact<'_>]) -> Vec<u8> {
        let scroll = Scroll::default();
        let mut dots = Vec::new();
        let mut last = None;
        loop {
            let mut frame = Frame::new();
            let content = Content::Details(Details { facts, scroll: &scroll });
            let view = View { action: Some(Action::hold("Gravar")), ..View::new(Name("Office"), content) };
            view.draw(&mut Canvas::new(&mut frame, turn, Moment::default()));
            assert!(frame.offers(Touch::Hold(Key::Ok)));
            if last.as_ref() == Some(&frame) {
                return dots;
            }
            dots.extend(frame.strips().flatten());
            last = Some(frame);
            scroll.touch(Touch::Press(Key::Down));
        }
    }

    #[test]
    fn each_place_of_a_dial_goes_round_by_itself() {
        let mut dial = Dial::new("+09:59").with_words(&["AM", "PM"], 0);
        [Key::Left, Key::Up, Key::Right, Key::Down].into_iter().for_each(|key| dial.press(key));
        assert_eq!(dial.text(), "-99:59");
        // Over the ":", to the word, and no further.
        (0..9).for_each(|_| dial.press(Key::Right));
        dial.press(Key::Up);
        assert_eq!((dial.text(), dial.word()), ("-99:59", "PM"));
        assert!(!dial.put('1') && dial.put('+') && dial.put('0') && dial.put('7'));
        assert_eq!(dial.text(), "+07:59");
    }

    #[test]
    fn no_two_values_that_ok_writes_look_the_same() {
        const VALUES: [&str; 17] = [
            "",
            " ",
            "11",
            "11 ",
            " 11",
            "OfficeGuestNetworkWest",
            "OfficeGuestNetworkWest ",
            "OfficeGuestNetwork West",
            "Reception-Private-West",
            "Reception- Private-West",
            "Reception -Private-West",
            "Reception-Private-West\n",
            "Reception-Private\n-West",
            "Office 東京",
            "Office 京都",
            "Office  東京",
            "Office □□",
        ];
        for turn in Turn::ALL {
            let all = VALUES.map(|value| dots(turn, &[Fact::new("Rede", value), Fact::new("Canal", "11")]));
            for (at, picture) in all.iter().enumerate() {
                let same = all[..at].iter().position(|other| other == picture).map(|other| VALUES[other]);
                assert!(same.is_none(), "{turn:?}: {:?} and {same:?}", VALUES[at]);
            }
        }
    }

    /// "9 s ago" becomes "10 s ago" while someone reads what is under it.
    #[test]
    fn a_value_that_grows_moves_nothing_under_it() {
        let scroll = Scroll::down(3);
        let draw = |heard| {
            let facts = [Fact::new("Ouvido", heard), Fact::new("Rede", "Office"), Fact::new("Canal", "11")];
            let facts = facts.map(|fact| [fact, Fact::new("Tipo", "Princeton"), Fact::new("Bits", "24")]).concat();
            let mut frame = Frame::new();
            let content = Content::Details(Details { facts: &facts, scroll: &scroll });
            View::new("Detalhes", content).draw(&mut Canvas::new(&mut frame, Turn::Landscape, Moment::default()));
            frame.strips().flatten().copied().collect::<Vec<u8>>()
        };
        assert!(draw("há 9 s") == draw("há 10 s"));
    }

    /// Wherever a line ends, a space or a "-" more is seen.
    #[test]
    fn a_letter_more_is_seen_at_every_end_of_a_line() {
        const NAME: &str = "OfficeGuest-NetworkWest of the 2nd floor";
        for turn in Turn::ALL {
            let mut seen: Vec<(Vec<u8>, String)> = Vec::new();
            for end in 1..=NAME.len() {
                let name = &NAME[..end];
                let more = (0..=end).flat_map(|at| [" ", "-"].map(|more| [&name[..at], more, &name[at..]].concat()));
                for value in more.chain([name.into()]) {
                    seen.push((dots(turn, &[Fact::new("Rede", &value)]), value));
                }
            }
            seen.sort_unstable();
            seen.dedup();
            let same = seen.windows(2).find(|pair| pair[0].0 == pair[1].0).map(|pair| (&pair[0].1, &pair[1].1));
            assert!(same.is_none(), "{turn:?}: {same:?}");
        }
    }

    /// The lines are others in portrait, and the person goes on reading where they were.
    #[test]
    fn turning_it_keeps_the_place_in_a_text() {
        let text = "STRING Have a good day at the beach with a dolphin ENTER\nDELAY 500\n".repeat(6);
        let facts = [Fact::new("Link", &text), Fact::new("Rede", "Office"), Fact::new("Texto", &text)];
        for (is_page, action) in
            [true, false].into_iter().flat_map(|kind| [None, Some(Action::hold("Rodar"))].map(|action| (kind, action)))
        {
            let draw = |scroll: &Scroll, turn| {
                let mut frame = Frame::new();
                let page = Content::Page(Page::new(&text, scroll));
                let content = if is_page { page } else { Content::Details(Details { facts: &facts, scroll }) };
                View { action, ..View::new("Texto", content) }.draw(&mut Canvas::new(
                    &mut frame,
                    turn,
                    Moment::default(),
                ));
                frame
            };
            let ways = [(Turn::Landscape, Turn::Portrait), (Turn::Portrait, Turn::LeftHanded)];
            for (lines, (turn, other)) in [1, 4, 9, i32::MAX].into_iter().flat_map(|lines| ways.map(|way| (lines, way)))
            {
                let scroll = Scroll::down(lines);
                let before = draw(&scroll, turn);
                assert!(draw(&scroll, other) != before && draw(&scroll, turn) == before, "{turn:?}: {lines}");
                // One line back and one down is the same place again.
                scroll.touch(Touch::Press(Key::Up));
                assert!(draw(&scroll, turn) != before);
                scroll.touch(Touch::Press(Key::Down));
                assert!(draw(&scroll, turn) == before);
            }
        }
    }

    /// OK runs or writes all of it, so who goes through it page by page has to see all of it.
    #[test]
    fn no_page_goes_over_a_line_that_was_not_there() {
        const LINES: usize = 40;
        let text = (0..LINES).map(|line| std::format!("L{line:02}\n")).collect::<String>();
        let facts = [Fact::new("Id", "7"); LINES];
        let titles = ["demo.txt", "remote_of_the_gate_at_home_old_201.sub", &"long_name_".repeat(6)];
        let draw = |name, scroll: &Scroll, is_page, turn| {
            let content = match is_page {
                true => Content::Page(Page::new(&text, scroll)),
                false => Content::Details(Details { facts: &facts, scroll }),
            };
            let view = View { action: Some(Action::press("Run").sends()), ..View::new(Name(name), content) };
            view.draw(&mut Canvas::new(&mut Frame::new(), turn, Moment::default()));
            let (fact, letter) = scroll.at.get();
            if is_page { letter / 4 } else { fact / 2 }
        };
        for (turn, name) in Turn::ALL.into_iter().flat_map(|turn| titles.map(|name| (turn, name))) {
            for is_page in [true, false] {
                let furthest = draw(name, &Scroll::down(i32::MAX), is_page, turn);
                let shown = LINES - furthest;
                for (key, start, end) in [(Key::Right, 0, furthest), (Key::Left, i32::MAX, 0)] {
                    let scroll = Scroll::down(start);
                    let mut at = draw(name, &scroll, is_page, turn);
                    while at != end {
                        scroll.touch(Touch::Press(key));
                        let next = draw(name, &scroll, is_page, turn);
                        let lines = next.abs_diff(at);
                        assert!((1..shown.max(2)).contains(&lines), "{turn:?} {name} {key:?}: {lines} of {shown}");
                        at = next;
                    }
                }
            }
        }
    }

    struct Tall<'a>(&'a [i32]);

    impl Lines for Tall<'_> {
        fn first(&self) -> Option<Place> {
            Some((0, 0))
        }

        fn after(&self, (_, at): Place) -> (i32, Option<Place>) {
            (self.0[at], (at + 1 < self.0.len()).then_some((0, at + 1)))
        }
    }

    /// However tall its lines are.
    #[test]
    fn a_page_has_as_much_as_fits_and_a_line_of_the_one_before() {
        // More of them than anyone knows the places of.
        let tall = [11, 10, 10, 10, 11, 11, 10, 11, 10, 10, 10, 10, 10, 11].repeat(9);
        let sum = |from: usize, to: usize| tall[from..=to].iter().sum::<i32>();
        let lines = Tall(&tall);
        let (laid, _) = Laid::out(&lines, (0, 0));
        for (height, line) in (5..70).flat_map(|height| (0..tall.len()).map(move |line| (height, line))) {
            let spot = laid.around(|spot| spot.index >= line).1;
            let next = laid.page(spot, height, 1).index;
            let is_last = line + 1 == tall.len();
            assert!(next == line + usize::from(!is_last) || sum(line, next) <= height, "{height} {line}: {next}");
            assert!(next + 1 >= tall.len() || sum(line, next + 1) > height, "{height} {line}: {next}");
            let before = laid.page(spot, height, -1).index;
            assert!(before == line.saturating_sub(1) || sum(before, line) <= height, "{height} {line}: {before}");
            assert!(before == 0 || sum(before - 1, line) > height, "{height} {line}: {before}");
        }
    }

    #[test]
    fn no_two_scripts_look_the_same() {
        let draw = |text, turn| {
            let mut frame = Frame::new();
            let scroll = Scroll::default();
            let page = Page::new(text, &scroll);
            let action = Some(Action::hold("Run"));
            View { action, ..View::new("Script", Content::Page(page)) }.draw(&mut Canvas::new(
                &mut frame,
                turn,
                Moment::default(),
            ));
            frame
        };
        for turn in Turn::ALL {
            let texts = [
                "STRING Have a good day ENTER",
                "STRING Have a good day\nENTER",
                "STRING Have a good day \nENTER",
                "STRING Have a good  day ENTER",
                " STRING Have a good day ENTER",
                "STRING Have a good_day ENTER",
                "STRING Have a good_ day ENTER",
                "STRING Have a good day\n\nENTER",
                "STRING Have a gooд day ENTER",
                "STRING Have a gooж day ENTER",
                "STRING Have a good\tday ENTER",
            ];
            for (text, other) in texts.iter().flat_map(|text| texts.map(|other| (*text, other))) {
                let is_same = draw(text, turn).strips().eq(draw(other, turn).strips());
                assert_eq!(is_same, text == other, "{turn:?}: {text:?} and {other:?}");
            }
        }
    }
}
