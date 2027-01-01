// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;
use oxiflipper_quick::{Cut, code, cut_exactly, part, past_spaces};
use oxiflipper_stays::Stays;

use crate::{
    Text,
    action::{Aside, ROW},
    canvas::{Area, Canvas},
    frame::{Fit, Ink},
    glide::{Part as Moves, SLIDES},
    keys::Key,
    letters::{
        Align, ExactLine, LINE, Label, Weight, count_lines, cut_words, exact_width, exactly, shortened, splits_word,
        whole_weight,
    },
    line::{Line, cut},
    numerals::{NUMERAL_HEIGHT, Numerals, Size, numerals_width},
    scroll::{Around, BAR, Lines, Place, Scroll},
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
        canvas.frame.said.aim_with(fact.value);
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

    /// What Up or Down does, to be told apart from the same key for another number of the same thing: a temperature is
    /// not a time. The number itself may change while the key is down, and what comes with it stays.
    fn step(&self, sign: &str) -> Line {
        let mut step = Line::of(sign);
        let (number, mut at) = (self.number.as_bytes(), 0);
        while let Some((_, next)) = code(number, at) {
            let letter = part(number, at, next);
            if !matches!(letter, [b'0'..=b'9' | b'-' | b'+' | b'.' | b','] | b"\xe2\x88\x92") {
                step.put(letter);
            }
            at = next;
        }
        for fact in self.facts {
            let _ = step.push('\n') && step.push_some(fact.name);
        }
        step
    }

    /// `is_beside` is whether the state goes with the facts in landscape, because the foot has no room for it.
    #[inline(never)]
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>, is_beside: bool) {
        let (mut area, portrait) = (canvas.area(), canvas.is_portrait());
        let state_height = self.state_height(if portrait { area.width } else { area.width - 51 });
        let airy = if portrait { self.facts_height(area.width - 4) } else { 0 };
        self.draw_number(canvas, &mut area, state_height + airy);
        self.draw_beside(canvas, area, state_height, airy, is_beside);
        // Left and Right cannot change two things at once.
        if self.facts.iter().filter(|fact| fact.sideways).count() > 1 {
            canvas.worsen(Fit::Broken);
        }
        // An arrow does the same whatever the number is by now, and OK may send it.
        canvas.frame.said.aim_with(self.number);
        aim_with_facts(canvas, self.facts);
    }

    /// The state and the facts, in what the number leaves. `airy` is how tall the facts are upright.
    fn draw_beside(&self, canvas: &mut Canvas<'_>, mut area: Area, state_height: i32, airy: i32, is_beside: bool) {
        let portrait = canvas.is_portrait();

        const STACKED: i32 = 2 * LINE + 3;
        let is_stacked = if portrait {
            // A second line of it does not move what is under it, while there is room.
            let kept = state_height.max(2 * LINE + 1).min(area.height - airy).max(state_height);
            canvas.write_lines(self.state, area.take_top(kept), Align::Center, Weight::Regular);
            self.facts.len() as i32 * STACKED <= area.height
        } else {
            area.take_left(3);
            false
        };
        if is_stacked {
            let middle = area.x + area.width / 2;
            for fact in self.facts {
                let y = area.take_top(STACKED).y + 2;
                canvas.write(fact.name, middle, y, Align::Center, Weight::Regular);
                let (most, weight) = (area.width - 12, fact.weight(area.width));
                let right = middle + weight.width(fact.value).min(most) / 2;
                fact.value(canvas, most + 6, right, y + LINE, weight, self);
            }
            return;
        }
        area = area.inset(if portrait { 2 } else { 0 }, 0);
        // With what the values are by now they may take more than there is. They give way, and the keys never go.
        let height_as = |packing| self.facts.iter().map(|fact| fact.height_as(packing, area.width)).sum::<i32>();
        let state = if portrait || !is_beside || self.state.is_empty() { 0 } else { state_height };
        let (mut packing, mut height) = (Packing::Airy, 0);
        for next in Packing::ALL {
            (packing, height) = (next, height_as(next));
            if height + state <= area.height {
                break;
            }
        }
        area.take_top((area.height - height - state).max(0) / 2);
        for fact in self.facts {
            let place = area.take_top(fact.height_as(packing, area.width));
            let air = i32::from(packing == Packing::Airy);
            canvas.write(fact.name, place.x, place.y + 1 + air, Align::Left, Weight::Regular);
            let is_beside = place.height <= ROW;
            let room = place.width - if is_beside { Weight::Regular.width(fact.name) + 4 } else { 0 };
            let weight = if packing < Packing::Tight { fact.weight(room) } else { Weight::Regular };
            // The values are in line, whether they have an arrow or not. One that is too wide for that has none.
            let arrow = if fact.sideways || weight.width(fact.value) <= room - 9 { 9 } else { 0 };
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

    /// The number with its arrows, in the place that it takes from the area. Upright so much goes under it.
    #[inline(never)]
    fn draw_number(&self, canvas: &mut Canvas<'_>, area: &mut Area, under: i32) {
        let number = Numerals::of(self.number);
        let (place, size) = if canvas.is_portrait() {
            // The facts need their place more than the number needs air.
            let room = area.height - under;
            let size = Size::on_a_line(&number, area.width - 4, room - ARROWS);
            (area.take_top(room.clamp(LEAST, size.of(&number).1 + ARROWS + 4)), size)
        } else {
            (area.take_left(48), Size::Plain)
        };
        let (width, (wide, tall)) = (place.width, size.of(&number));
        let place = place.center(wide, tall);
        if self.is_off {
            canvas.outline_number(&number, size, place.x, place.y);
        } else {
            canvas.roll_number(&number, size, Area { x: 0, width, ..place });
        }
        // It blinks once with the change that it sends.
        if self.sends && self.pressed.is_some() {
            canvas.select(place.inset(-3, -1));
        }
        // The arrows go over the digits and leave out the unit.
        let middle = place.x + size.times() * numerals_width(digits_of(self.number)) / 2;
        for (key, sign) in [(Key::Up, "+"), (Key::Down, "−")] {
            let step = self.step(sign);
            let y = draw_arrow(canvas, key, middle, place, self.sends.then_some(&Aside::sends(step.as_str(), true)));
            if self.pressed == Some(key) {
                canvas.select(Area::new(middle - 4, y - 1, 9, 5));
            }
        }
    }
}

/// A number without its unit, when that is a "°".
fn digits_of(number: &str) -> &str {
    let mut digits = number;
    while let Some(before) = digits.strip_suffix("°") {
        digits = before;
    }
    digits
}

/// The arrow over what Up changes, or under what Down changes, with its point over this column. Says in which row it is.
fn draw_arrow(canvas: &mut Canvas<'_>, key: Key, middle: i32, place: Area, does: Option<&Aside<'_>>) -> i32 {
    let y = if key == Key::Up { place.y - 6 } else { place.bottom() + 3 };
    canvas.draw_arrow(key, middle - 2, y, does);
    y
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
        let (weight, arrows) = match (packing < Packing::Tight, self.sideways) {
            (true, sideways) => (Weight::Bold, if sideways { 18 } else { 9 }),
            (false, sideways) => (Weight::Regular, if sideways { 15 } else { 0 }),
        };
        let is_cut = packing == Packing::Least || packing == Packing::Short && !self.sideways;
        let needed = Weight::Regular.width(self.name) + 4 + weight.width(self.value) + arrows;
        let lines = if is_cut || needed <= width { LINE } else { 2 * LINE };
        lines + i32::from(packing == Packing::Airy)
    }

    /// Bold, unless it does not fit like that, with its arrows, on a line this wide.
    fn weight(&self, width: i32) -> Weight {
        let arrows = if self.sideways { 15 } else { 0 };
        let has_room = Weight::Bold.width(self.value) <= width - arrows;
        if has_room { Weight::Bold } else { Weight::Regular }
    }

    /// Its value up to `right`, with the arrows that change it around. It has this much room on the left of that.
    fn value(&self, canvas: &mut Canvas<'_>, room: i32, right: i32, y: i32, weight: Weight, of: &Value<'_>) {
        let room = room - if self.sideways { 6 } else { 0 };
        let (mut text, mut width) = (self.value, weight.width(self.value));
        let is_whole = width <= room;
        let short;
        if !is_whole {
            short = shortened(text, room, weight);
            (text, width) = (short.as_str(), weight.width(short.as_str()));
            canvas.worsen(Fit::Shortened);
        }
        let write = |canvas: &mut Canvas<'_>, text: &str, aside: i32| {
            canvas.write(text, right + aside, y, Align::Right, weight);
        };
        write(canvas, text, 0);
        if !self.sideways {
            return;
        }
        if is_whole {
            canvas.slide_choice(text, Area::new(right - width - 2, y - 1, width + 3, LINE), &write);
        }
        let sends = Aside::sends(self.name, false);
        for (key, x) in [(Key::Left, right - width - 6), (Key::Right, right + 3)] {
            canvas.draw_arrow(key, x, y + 1, of.sends.then_some(&sends));
            if of.pressed == Some(key) {
                canvas.select(Area::new(x - 1, y, 5, 7));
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
        let wide = match &self.words {
            Some([one, other]) => weight.width(one.as_str()).max(weight.width(other.as_str())),
            None => weight.width(unit),
        };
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
        let (middle, place) = if self.at == text.len() {
            (beside.x + wide / 2, Area { height: 7, ..beside })
        } else {
            // A text with no digit has no place that changes, and may start with any letter.
            let part = |from| digits.width(cut(text, from..=self.at));
            (place.x + part(0) - part(self.at) + part(self.at) / 2, place)
        };
        // They go from digit to digit.
        let middle = canvas.glide(Moves::Left, middle, SLIDES);
        for key in [Key::Up, Key::Down] {
            draw_arrow(canvas, key, middle, place, None);
        }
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
        let fits = |digits: Self| digits.width(text) <= room;
        match () {
            () if portrait && fits(Self::Huge) => Self::Huge,
            () if fits(Self::Large) => Self::Large,
            () if fits(Self::Small(Weight::Bold)) => Self::Small(Weight::Bold),
            () => Self::Small(Weight::Regular),
        }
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
            Self::Small(weight) => canvas.write(text, place.x, place.y, Align::Left, weight),
            Self::Huge | Self::Large => {
                let size = if let Self::Huge = self { Size::Double } else { Size::Plain };
                canvas.roll_number(&Numerals::of(text), size, place);
            }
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

const fn is_name(of: usize) -> bool {
    of.is_multiple_of(2)
}

impl Lines for Known<'_> {
    fn first(&self) -> Option<Place> {
        (!self.facts.is_empty()).then_some((0, 0))
    }

    fn after(&self, at @ (of, _): Place) -> (i32, Option<Place>) {
        let Some(fact) = self.facts.get(of / 2) else { return (LINE, None) };
        let (text, tall) = if is_name(of) { (fact.name, ROW + self.air(at)) } else { (fact.value, LINE) };
        // A name that goes on has no room for a value.
        if self.beside(fact, at).is_none() {
            let next = self.cut(fact, at).next;
            if next < text.len() {
                return (tall, Some((of, next)));
            }
            let first = if self.is_exact { 0 } else { past_spaces(fact.value.as_bytes(), 0) };
            if is_name(of) && (self.is_exact || first < fact.value.len()) {
                return (tall, Some((of + 1, first)));
            }
        }
        let next = of / 2 + 1;
        (tall, (next < self.facts.len()).then_some((2 * next, 0)))
    }

    fn draw(&self, canvas: &mut Canvas<'_>, at @ (of, start): Place, y: i32) {
        let Some(fact) = self.facts.get(of / 2) else { return };
        let (y, right) = (y + 1 + self.air(at), self.width - 2);
        if let Some(value) = self.beside(fact, at) {
            self.write_name(canvas, fact.name, y, value + 4);
            if self.is_exact {
                canvas.write_exactly(&ExactLine::of(fact.value), right - value, y + 1, Weight::Bold);
            } else {
                canvas.write(fact.value, right, y + 1, Align::Right, Weight::Bold);
            }
            return;
        }
        let line = self.cut(fact, at);
        if is_name(of) {
            return self.write_name(canvas, cut(fact.name, start..line.end), y, 0);
        }
        let weight = self.weight(fact, of);
        if self.is_exact {
            canvas.write_exactly(&ExactLine::cut(fact.value, start, line), self.start(), y, weight);
        } else {
            // Its lines are one text.
            let line = cut(fact.value, start..line.end).trim_ascii_end();
            canvas.write_ours(line, self.start(), y, Align::Left, weight);
        }
    }
}

impl Known<'_> {
    /// What says that a value belongs to the name over it. The width is what is short upright, and there it is the air
    /// over the first line of the name. In landscape it is where the value starts.
    const fn air(&self, (of, start): Place) -> i32 {
        if self.portrait && is_name(of) && start == 0 { 2 } else { 0 }
    }

    const fn start(&self) -> i32 {
        if self.portrait { 2 } else { 6 }
    }

    const fn room(&self) -> i32 {
        self.width - self.start() - 2
    }

    fn weight(&self, fact: &Fact<'_>, of: usize) -> Weight {
        if let Some((_, weight)) = self.weight.get().filter(|(last, _)| *last == of) {
            return weight;
        }
        let weight = whole_weight(fact.value, self.room());
        self.weight.set(Some((of, weight)));
        weight
    }

    /// A value goes beside its name if both fit, and under it if not. This is how wide it is there.
    fn beside(&self, fact: &Fact<'_>, (of, start): Place) -> Option<i32> {
        if !is_name(of) || start > 0 {
            return None;
        }
        let room = self.width - 12 - Weight::Regular.width(fact.name);
        let needed = if self.is_exact { exact_width(fact.value, Weight::Bold) } else { Weight::Bold.width(fact.value) };
        (needed <= room).then_some(needed)
    }

    /// The line that starts here, of a name that has its value under it, or of a value.
    fn cut(&self, fact: &Fact<'_>, (of, start): Place) -> Cut {
        if is_name(of) {
            return cut_words(fact.name, start, self.width - 4, Weight::Regular);
        }
        let weight = self.weight(fact, of);
        if self.is_exact {
            // No line starts further in, because each has a mark of its own.
            cut_exactly(fact.value.as_bytes(), start, &exactly(weight, self.room(), 0, false))
        } else {
            cut_words(fact.value, start, self.room(), weight)
        }
    }

    fn write_name(&self, canvas: &mut Canvas<'_>, name: &str, y: i32, beside: i32) {
        let line = Area::new(2, y, self.width - 4 - beside, LINE);
        canvas.write_lines(name.trim_ascii_end(), line, Align::Left, Weight::Regular);
    }
}

impl Details<'_> {
    #[inline(never)]
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>, is_exact: bool) {
        // OK is about all of it, and not only what is in sight.
        aim_with_facts(canvas, self.facts);
        let (width, portrait) = (canvas.width() - BAR, canvas.is_portrait());
        for fact in self.facts {
            if is_exact {
                canvas.need_words(fact.name);
            }
            // Wherever the person is in it, so that whoever makes the screen sees it at once.
            if splits_word(fact.name, width - 4, Weight::Regular) {
                canvas.worsen(Fit::Broken);
            }
        }
        let lines = Known { facts: self.facts, width, is_exact, portrait, weight: Cell::new(None) };
        self.scroll.show(&lines, canvas, &Around { has_end: true, mark: None, whole: 0 });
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
    use crate::{Action, Content, Frame, Moment, Name, Page, Touch, Turn, View};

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
