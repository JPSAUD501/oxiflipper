// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;

use crate::{
    action::{Aside, ROW},
    canvas::{Area, Canvas},
    drawing,
    drawing::Drawing,
    frame::{Fit, Ink, WIDTH},
    keys::{Key, Touch},
    letters::{
        Align, ExactLine, LINE, Weight, count_lines, exact_lines, exact_value, exact_width_within, shortened, wrap,
    },
    line::Line,
    list::scroll_bar,
    numerals::{NUMERAL_HEIGHT, numerals_width},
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
    /// What became of the last change: "Sent", "Off".
    pub state: &'a str,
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

/// How tall a number is with its arrows.
const LEAST: i32 = NUMERAL_HEIGHT + 14;

impl Value<'_> {
    /// What it needs in portrait, when it is this wide. In landscape the title has one line.
    pub(crate) fn least_height(&self, width: i32) -> i32 {
        LEAST + self.state_height(width) + self.facts_height(width - 4)
    }

    /// In portrait. In landscape it is at the foot.
    fn state_height(&self, width: i32) -> i32 {
        count_lines(self.state, width, Weight::Regular) * LINE + 1
    }

    fn facts_height(&self, width: i32) -> i32 {
        self.facts.iter().map(|fact| fact.height_as(Packing::Airy, width)).sum()
    }

    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>) {
        self.draw_parts(canvas);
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
        let unit = self.number.chars().filter(|letter| !is_of_number(letter));
        let names = self.facts.iter().flat_map(|fact| core::iter::once('\n').chain(fact.name.chars()));
        unit.chain(names).for_each(|letter| _ = step.push(letter));
        step
    }

    fn draw_parts(&self, canvas: &mut Canvas<'_>) {
        let is_used = |key| self.pressed == Some(key);
        let number = numerals_width(self.number);
        let mut area = canvas.area();
        let portrait = canvas.is_portrait();
        let state_height = if portrait { self.state_height(area.width) } else { 0 };
        let height_in = |width| self.facts_height(width);
        let place = if portrait {
            // The facts need their place more than the number needs air.
            area.take_top((area.height - state_height - height_in(area.width - 4)).clamp(LEAST, 36))
        } else {
            area.take_left(48)
        };
        let place = place.center(number, NUMERAL_HEIGHT);
        canvas.write_numerals(self.number, place.x, place.y);
        // The arrows go over the digits and leave out the unit.
        let middle = place.x + numerals_width(self.number.trim_end_matches('°')) / 2;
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
            let state = area.take_bottom(state_height);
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
        let packing = Packing::ALL.into_iter().find(|packing| height_as(*packing) <= area.height);
        let packing = packing.unwrap_or(Packing::Least);
        area.take_top((area.height - height_as(packing)).max(0) / 2);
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
        let room = || width - Weight::Regular.width(self.name) - 4 - arrows;
        let is_beside = is_cut || weight.width_within(self.value, room()).is_some();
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

/// A number typed digit by digit: a frequency, a time. Left and Right go to a digit, and Up and Down change it.
#[derive(Clone)]
pub struct Dial {
    text: Line,
    at: usize,
}

impl Dial {
    /// Anything in the text that is not a digit stays as it is.
    pub fn new(text: &str) -> Self {
        let mut line = Line::default();
        text.chars().all(|character| line.push(character));
        let at = line.as_str().bytes().position(|byte| byte.is_ascii_digit()).unwrap_or(0);
        Self { text: line, at }
    }

    pub fn text(&self) -> &str {
        self.text.as_str()
    }

    /// Where in the text the digit is that Up and Down change.
    pub const fn at(&self) -> usize {
        self.at
    }

    pub fn press(&mut self, key: Key) {
        let bytes = self.text().as_bytes();
        let is_digit = |at: &usize| bytes.get(*at).is_some_and(u8::is_ascii_digit);
        match key {
            Key::Left => self.at = (0..self.at).rev().find(is_digit).unwrap_or(self.at),
            Key::Right => self.at = (self.at + 1..bytes.len()).find(is_digit).unwrap_or(self.at),
            Key::Up | Key::Down => {
                if let Some(digit) = bytes.get(self.at).filter(|byte| byte.is_ascii_digit()) {
                    let next = (digit - b'0' + if key == Key::Up { 1 } else { 9 }) % 10 + b'0';
                    self.text.replace_ascii(self.at, next);
                }
            }
            Key::Ok | Key::Back => {}
        }
    }

    fn draw(&self, canvas: &mut Canvas<'_>, unit: &str, note: &str) {
        let (text, mut area) = (self.text(), canvas.area());
        let place = if canvas.is_portrait() {
            let place = area.take_top(60).center(numerals_width(text), NUMERAL_HEIGHT);
            canvas.write(unit, area.width / 2, place.bottom() + 12, Align::Center, Weight::Regular);
            canvas.write_lines(note, area.inset(2, 0), Align::Center, Weight::Regular);
            place
        } else {
            // The note is at the foot, where the action would be, so the number stays where it is.
            let place = area.center(numerals_width(text) + Weight::Regular.width(unit) + 5, NUMERAL_HEIGHT);
            canvas.write(unit, place.right(), place.bottom() - 7, Align::Right, Weight::Regular);
            place
        };
        canvas.write_numerals(text, place.x, place.y);
        let before = numerals_width(&text[..self.at]);
        let middle = place.x + if self.at == 0 { 0 } else { before + 2 } + 3;
        canvas.draw_arrow(Key::Up, middle - 2, place.y - 6, None);
        canvas.draw_arrow(Key::Down, middle - 2, place.bottom() + 3, None);
    }
}

/// A [`Dial`] on a screen.
#[derive(Clone, Copy)]
pub struct Dialing<'a> {
    pub dial: &'a Dial,
    pub unit: &'a str,
    /// Why this number cannot be used, or nothing. The screen offers no action until it can.
    pub note: &'a str,
}

impl Dialing<'_> {
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>) {
        self.dial.draw(canvas, self.unit, self.note);
        // OK is for this number, and not for another one that came as the key went down.
        [self.dial.text(), self.unit].into_iter().for_each(|text| canvas.aim_with_words(text));
    }
}

/// Which of several texts, and how far into it. A text that changes does not move the ones after it.
type Place = (usize, usize);
/// Gives where each line starts, and how tall it is.
type Lines<'a> = dyn Fn(&mut dyn FnMut(Place, i32)) + 'a;

/// How far into a text the person is. It is a place in the text and not a number of lines, because the lines are others
/// when the device is turned.
#[derive(Clone, Default, Debug)]
pub struct Scroll {
    /// Where the first line in sight starts.
    at: Cell<Place>,
    /// The lines to go over in the next picture, which knows where they are.
    steps: Cell<i32>,
    /// The same in pages. Only the picture knows how many lines a page has.
    pages: Cell<i32>,
}

/// All that a [`Scroll`] knows, for one that is somewhere else.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Reached {
    pub at: (usize, usize),
    /// What the next picture still has to go over.
    pub steps: i32,
    pub pages: i32,
}

impl Scroll {
    pub const fn reached(&self) -> Reached {
        Reached { at: self.at.get(), steps: self.steps.get(), pages: self.pages.get() }
    }

    pub fn reach(&self, Reached { at, steps, pages }: Reached) {
        self.at.set(at);
        self.steps.set(steps);
        self.pages.set(pages);
    }

    /// This many lines under the start.
    pub const fn down(lines: i32) -> Self {
        Self { at: Cell::new((0, 0)), steps: Cell::new(lines), pages: Cell::new(0) }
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

    /// Which lines are in sight in this height. Only the person changes the place: what one way to hold the device cannot
    /// show is there again in the other.
    ///
    /// `each_line` lays out all of the text each time that it is called, which is what a picture of a long one costs. So it
    /// is called once, and once more for each page, or for the steps when there is none.
    fn sight(&self, each_line: &Lines<'_>, height: i32) -> Sight {
        let at = self.at.get();
        let (mut line, mut end) = (Spot::default(), Spot::default());
        let mut last = [Spot::default(); MOST_IN_SIGHT];
        each_spot(each_line, &mut |spot| {
            line = if spot.start <= at { spot } else { line };
            last[spot.index % MOST_IN_SIGHT] = spot;
            end = Spot { index: spot.index + 1, top: spot.bottom(), ..spot };
        });
        // The first one from which on all fit.
        let last = last.into_iter().take(end.index);
        let furthest = last.filter(|spot| end.top - spot.top <= height).min_by_key(|spot| spot.index).unwrap_or(end);

        line = line.or_before(furthest);
        let (steps, pages) = (self.steps.take(), self.pages.take());
        let mut from = line.index.saturating_add_signed(steps as isize).min(furthest.index);
        let mut first = if from == furthest.index { furthest } else { line };
        if pages == 0 && from != first.index {
            first = page_from(each_line, height, from, 0);
        }
        for _ in 0..pages.unsigned_abs() {
            first = page_from(each_line, height, from, pages.signum()).or_before(furthest);
            from = first.index;
        }
        if first.index != line.index && first.index < end.index {
            self.at.set(first.start);
        }
        Sight { first: first.index, furthest: furthest.index, count: end.index }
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
struct Sight {
    first: usize,
    /// The first line when the last one is in sight.
    furthest: usize,
    count: usize,
}

/// No picture has room for more lines.
const MOST_IN_SIGHT: usize = WIDTH / LINE as usize + 1;

fn each_spot(each_line: &Lines<'_>, see: &mut dyn FnMut(Spot)) {
    let (mut index, mut top) = (0, 0);
    each_line(&mut |start, tall| {
        see(Spot { index, start, top, tall });
        index += 1;
        top += tall;
    });
}

impl Spot {
    const fn bottom(self) -> i32 {
        self.top + self.tall
    }

    const fn or_before(self, other: Self) -> Self {
        if self.index < other.index { self } else { other }
    }
}

/// The first line of the page after the one that starts with this line, of the one before it, or of the same one. They
/// share a line, when more than one fits.
fn page_from(each_line: &Lines<'_>, height: i32, from: usize, way: i32) -> Spot {
    let mut page = Spot::default();
    let mut over = [Spot::default(); MOST_IN_SIGHT];
    let mut bottom = 0;
    each_spot(each_line, &mut |spot| {
        if spot.index < from {
            over[spot.index % MOST_IN_SIGHT] = spot;
        } else if spot.index == from {
            page = spot;
            bottom = spot.top + height;
            if way < 0 {
                let over = over.into_iter().take(from);
                let has_room = |over: &Spot| over.index + 1 == from || over.top + height >= spot.bottom();
                page = over.filter(has_room).min_by_key(|over| over.index).unwrap_or(spot);
            }
        } else if way > 0 && (spot.index == from + 1 || spot.bottom() <= bottom) {
            page = spot;
        }
    });
    page
}

/// Where a part of a text starts in it.
fn start_in(text: &str, part: &str) -> usize {
    part.as_ptr() as usize - text.as_ptr() as usize
}

/// Everything known about a thing: see [`Scroll::touch`].
#[derive(Clone, Copy)]
pub struct Details<'a> {
    /// The names are ours, and a value can come from anywhere. Where OK does something that takes the name of a thing,
    /// every letter and space of a value is told apart, as in a [`Page`] that OK runs.
    pub facts: &'a [Fact<'a>],
    pub scroll: &'a Scroll,
}

/// One line of [`Details`].
#[derive(Clone, Copy)]
enum Part<'a> {
    Name(&'a Fact<'a>),
    Value(&'a str),
    Exact(ExactLine<'a>),
}

impl Part<'_> {
    const fn height(&self) -> i32 {
        match self {
            Self::Name(_) => ROW,
            Self::Value(_) | Self::Exact(_) => LINE,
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

    /// Gives each line, and where it starts. Each name and each value is a text of its own.
    fn each(&self, width: i32, is_exact: bool, show: &mut dyn FnMut(Place, Part<'a>)) {
        for (fact, at) in self.facts.iter().zip(0..) {
            show((2 * at, 0), Part::Name(fact));
            let start = |line| (2 * at + 1, start_in(fact.value, line));
            let room = width - 8;
            let is_under = Self::beside(fact, width, is_exact).is_none();
            if is_under && is_exact {
                exact_value(fact.value, room, 0, Weight::Bold)
                    .for_each(|line| show(start(line.line), Part::Exact(line)));
            } else if is_under {
                wrap(fact.value, room, Weight::Bold).for_each(|line| show(start(line), Part::Value(line)));
            }
        }
    }

    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>, is_exact: bool) {
        let (width, height) = (canvas.width() - 3, canvas.height());
        let each_line = |show: &mut dyn FnMut(Place, i32)| {
            self.each(width, is_exact, &mut |start, part| show(start, part.height()));
        };
        let Sight { first, furthest, count } = self.scroll.sight(&each_line, height);
        // OK is about all of it, and not only what is in sight.
        aim_with_facts(canvas, self.facts);
        for fact in self.facts {
            if is_exact {
                canvas.need_words(fact.name);
            }
            // Wherever the person is in it, so that whoever makes the screen sees it at once.
            if count_lines(fact.name, width - 4, Weight::Regular) > 1 {
                canvas.worsen(Fit::Broken);
            }
        }

        let (mut y, mut index) = (0, 0);
        self.each(width, is_exact, &mut |_, part| {
            index += 1;
            if index > first && y + part.height() <= height {
                Self::draw_part(canvas, part, y, width, is_exact);
            }
            y += if index > first { part.height() } else { 0 };
        });
        if furthest > 0 {
            let bar = canvas.area().take_right(3);
            scroll_bar(&mut canvas.part(bar), first as i32, (count - furthest) as i32, count as i32);
        }
    }

    fn draw_part(canvas: &mut Canvas<'_>, part: Part<'_>, y: i32, width: i32, is_exact: bool) {
        let fact = match part {
            Part::Name(fact) => fact,
            Part::Value(line) => return canvas.write(line, 6, y + 1, Align::Left, Weight::Bold),
            Part::Exact(line) => return canvas.write_exactly(&line, 6, y + 1, Weight::Bold),
        };
        let line = Area::new(2, y + 1, width - 4, LINE);
        canvas.write_lines(fact.name, line, Align::Left, Weight::Regular);
        let Some(value) = Self::beside(fact, width, is_exact) else { return };
        if is_exact {
            canvas.write_exactly(&ExactLine::of(fact.value), width - 2 - value, y + 2, Weight::Bold);
        } else {
            canvas.write(fact.value, width - 2, y + 2, Align::Right, Weight::Bold);
        }
    }
}

/// Before a line that goes on from the one over it.
const GOES_ON: Drawing = drawing!("#...." "#..#." "#####" "...#.");

/// A text to read: see [`Scroll::touch`].
#[derive(Clone, Copy)]
pub struct Page<'a> {
    pub text: &'a str,
    pub scroll: &'a Scroll,
}

impl Page<'_> {
    /// `is_exact` is for what OK runs: then no two texts look the same.
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>, is_exact: bool) {
        let room = canvas.width() - 8;
        let further = GOES_ON.width() + 3;
        // OK runs all of it, and not only what is in sight.
        canvas.aim_with(self.text);
        let each = |show: &mut dyn FnMut(ExactLine<'_>)| {
            if is_exact {
                exact_lines(self.text, room, further).for_each(show);
            } else {
                wrap(self.text, room, Weight::Regular).map(ExactLine::of).for_each(show);
            }
        };
        let each_line =
            |show: &mut dyn FnMut(Place, i32)| each(&mut |line| show((0, start_in(self.text, line.line)), LINE));
        let Sight { first, furthest, count } = self.scroll.sight(&each_line, canvas.height());
        let shown = (canvas.height() / LINE) as usize;
        if furthest > 0 {
            let bar = canvas.area().take_right(3);
            scroll_bar(&mut canvas.part(bar), first as i32, shown as i32, count as i32);
        }
        let mut index = 0;
        each(&mut |line| {
            if (first..first + shown).contains(&index) {
                let y = 1 + (index - first) as i32 * LINE;
                if line.goes_on {
                    canvas.draw(&GOES_ON, 2, y + 1);
                }
                if is_exact {
                    canvas.write_exactly(&line, if line.goes_on { 2 + further } else { 2 }, y, Weight::Regular);
                } else {
                    canvas.write(line.line, 2, y, Align::Left, Weight::Regular);
                }
            }
            index += 1;
        });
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
}

impl Graph<'_> {
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>) {
        let mut area = canvas.area();
        let number = if canvas.is_portrait() { area.take_top(36) } else { area.take_left(62) };
        let place = number.center(numerals_width(self.number), NUMERAL_HEIGHT + 3 + LINE);
        canvas.write_numerals(self.number, place.x, place.y);
        canvas.write(self.unit, place.x + place.width / 2, place.bottom() - LINE + 1, Align::Center, Weight::Regular);

        let plot = area.inset(3, 3);
        let height = |sample: u8| plot.height * i32::from(sample.min(100)) / 100;
        for (sample, column) in self.samples.iter().rev().zip(0..plot.width / 3) {
            let tall = height(*sample).max(1);
            canvas.fill(Area::new(plot.right() - 2 - 3 * column, plot.bottom() - tall, 2, tall), Ink::Dark);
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
    use crate::{Action, Content, Frame, Moment, Name, Turn, View};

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
                let page = Content::Page(Page { text: &text, scroll });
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
                true => Content::Page(Page { text: &text, scroll }),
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

    /// However tall its lines are.
    #[test]
    fn a_page_has_as_much_as_fits_and_a_line_of_the_one_before() {
        let tall = [11, 10, 10, 10, 11, 11, 10, 11, 10, 10, 10, 10, 10, 11];
        let sum = |from: usize, to: usize| tall[from..=to].iter().sum::<i32>();
        let each_line = |show: &mut dyn FnMut(Place, i32)| tall.iter().for_each(|tall| show((0, 0), *tall));
        for (height, line) in (5..70).flat_map(|height| (0..tall.len()).map(move |line| (height, line))) {
            let next = page_from(&each_line, height, line, 1).index;
            let is_last = line + 1 == tall.len();
            assert!(next == line + usize::from(!is_last) || sum(line, next) <= height, "{height} {line}: {next}");
            assert!(next + 1 >= tall.len() || sum(line, next + 1) > height, "{height} {line}: {next}");
            let before = page_from(&each_line, height, line, -1).index;
            assert!(before == line.saturating_sub(1) || sum(before, line) <= height, "{height} {line}: {before}");
            assert!(before == 0 || sum(before - 1, line) > height, "{height} {line}: {before}");
        }
    }

    #[test]
    fn no_two_scripts_look_the_same() {
        let draw = |text, turn| {
            let mut frame = Frame::new();
            let page = Page { text, scroll: &Scroll::default() };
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
