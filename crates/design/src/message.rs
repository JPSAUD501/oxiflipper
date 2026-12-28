// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    Animation, Drawing, Icon, Portrait,
    action::{Action, ROW},
    brand::MARK,
    canvas::{Area, Canvas},
    drawing,
    frame::{Fit, Ink},
    letters::{Align, LINE, Label, Name, Weight, count_lines, splits_word},
    list::Row,
    motion::{self, STEP},
    numerals::{NUMERAL_HEIGHT, Size, numerals_width},
    pins,
};

/// One picture and what it means: a thing in use, what happened, what to do now. The words are ours. The thing they are
/// about is in the title, by its name, and what is known about it goes in [`Details`](crate::Details). A held OK is for
/// every word here, "for 1 h", so what counts by itself goes in `progress`, and never in the words.
#[derive(Clone, Copy)]
pub struct Message<'a> {
    pub picture: Picture<'a>,
    pub heading: &'a str,
    pub body: &'a str,
    pub progress: Option<Progress>,
}

#[derive(Clone, Copy)]
pub enum Picture<'a> {
    Icon(Icon),
    /// The device is sending, answering a reader or typing right now. Waves go out from it on both sides.
    Emitting(Icon),
    /// It is listening, or waiting for something to come near. The waves come in.
    Receiving(Icon),
    /// For the moments that are ours: the first start, an empty list, the end of a long job.
    Dolphin,
    Large(&'a Drawing<'a>),
    /// The same for one that moves: what the person has to do with the device, or what it is doing now. It goes on for
    /// as long as it is there.
    Moving(Animation<'a>),
    /// The dolphin of the person, as old as it is by now.
    Portrait(Portrait),
    /// The one number that all of it is about, with the words under it: a code to type somewhere else, the time that an
    /// alarm is for. Unlike the others it does not give way to the words, because it is what the person came for.
    Number(&'a str),
    /// The pins at the top of the device, and what goes to each: "9 Power". It goes first when there is little room, so
    /// the words say the same.
    Pins(&'a [(u8, &'a str)]),
}

#[derive(Clone, Copy)]
pub enum Progress {
    /// From 0 to 100. A glint goes through what is done, and then a gap along the edge of what is not, so that nobody
    /// takes a slow job for one that stopped.
    Known(u8),
    /// The same for a job that stands still, because the person stopped it.
    Paused(u8),
    /// What is left of a time that goes by, from 100 to 0. It gets shorter, and nothing goes through it, because nothing
    /// is being done.
    Left(u8),
    Unknown,
}

/// In less than this nobody would see a glint.
const NARROW: i32 = 16;
/// How long nothing moves before the glint begins again, as the way it would have gone. Longer, and the work seems to
/// stand.
const REST: i32 = 16;

/// A long job with an end, such as an update. A dolphin leaps along the sea, as far as the job is.
#[derive(Clone, Copy)]
pub struct Journey<'a> {
    pub heading: &'a str,
    pub body: &'a str,
    /// From 0 to 100.
    pub percent: u8,
}

/// The ends of short lines around a check, and which way they go.
const BURST: [(i32, i32, i32, i32); 6] =
    [(1, 0, -1, -1), (8, -2, 0, -1), (20, 1, 1, -1), (-1, 15, -1, 1), (9, 20, 0, 1), (18, 15, 1, 1)];

const WAVE: Drawing = drawing!(
    "#.."
    ".#."
    ".##"
    ".##"
    ".##"
    ".#."
    "#.."
);

impl Picture<'_> {
    fn size(&self) -> (i32, i32) {
        match self {
            Self::Icon(_) | Self::Emitting(_) | Self::Receiving(_) => (2 * Icon::SIZE, 2 * Icon::SIZE),
            Self::Dolphin => (MARK.width(), MARK.height()),
            Self::Large(drawing) => (drawing.width(), drawing.height()),
            Self::Moving(animation) => (animation.width(), animation.height()),
            Self::Portrait(_) => (Portrait::SIZE, Portrait::SIZE),
            Self::Number(number) => (numerals_width(number), NUMERAL_HEIGHT),
            Self::Pins(_) => (0, 0),
        }
    }

    /// How far its waves go on each side of it, when its place is this wide. The far ones may not fit.
    fn waves(&self, room: i32) -> i32 {
        match self {
            Self::Emitting(_) | Self::Receiving(_) if room >= self.size().0 + 2 * 10 => 10,
            Self::Emitting(_) | Self::Receiving(_) => 5,
            _ => 0,
        }
    }

    /// `room` is how wide its place is.
    fn draw(&self, canvas: &mut Canvas<'_>, x: i32, y: i32, room: i32) {
        match self {
            Self::Icon(Icon::Check) => {
                // It does not shine on the words beside it.
                let place = Area { x: x - (room - self.size().0) / 2, width: room, ..canvas.area() };
                draw_check(&mut canvas.part(place), x - place.x, y);
            }
            Self::Icon(Icon::Warning) => {
                // It shakes its head.
                let aside = [2, -2, 1].get((canvas.moment().age / STEP) as usize).copied().unwrap_or(0);
                canvas.draw_large(&canvas.icon(Icon::Warning), x + aside, y);
            }
            Self::Icon(icon) => canvas.draw_large(&canvas.icon(*icon), x, y),
            Self::Dolphin => motion::draw_mark(canvas, x, y, canvas.moment().age),
            Self::Large(drawing) => canvas.draw(drawing, x, y),
            Self::Moving(animation) => canvas.draw(&animation.at(canvas.moment().age), x, y),
            Self::Portrait(portrait) => portrait.draw(canvas, x, y),
            // They are over their words, and not beside them: see `Message::draw_under`.
            Self::Number(_) | Self::Pins(_) => {}
            Self::Emitting(icon) | Self::Receiving(icon) => {
                canvas.draw_large(&canvas.icon(*icon), x, y);
                let comes_in = matches!(self, Self::Receiving(_));
                let step = (canvas.moment().age / (3 * STEP) % 3) as i32;
                // The one beside the picture, both, and the one far from it. It is the other way round when they come
                // in, and so is the bow of each. So a still picture says it too.
                let has_both = self.waves(room) == 10;
                let near = if comes_in { step > 0 } else { step < 2 };
                let far = has_both && if comes_in { step < 2 } else { step > 0 };
                for (wave, _) in [(0, near), (1, far)].into_iter().filter(|(_, is_there)| *is_there) {
                    for (column, row) in WAVE.dots() {
                        let column = if comes_in { WAVE.width() - 1 - column } else { column };
                        canvas.dot(x + 20 + 5 * wave + column, y + 6 + row, Ink::Dark);
                        canvas.dot(x - 3 - 5 * wave - column, y + 6 + row, Ink::Dark);
                    }
                }
            }
        }
    }
}

/// Written as a hand does it, from left to right, and then it shines for a moment.
fn draw_check(canvas: &mut Canvas<'_>, x: i32, y: i32) {
    let step = (canvas.moment().age / STEP) as i32;
    let seen = [7, 13].get(step as usize).copied().unwrap_or(2 * Icon::SIZE);
    let check = canvas.icon(Icon::Check);
    canvas.part(Area::new(x, y, seen, 2 * Icon::SIZE)).draw_large(&check, 0, 0);
    if (2..5).contains(&step) {
        for (left, top, dx, dy) in BURST {
            for at in step - 2..step {
                canvas.dot(x + left + dx * at, y + top + dy * at, Ink::Dark);
            }
        }
    }
}

impl Message<'_> {
    #[inline(never)]
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>) {
        // "For 1 h" is not "for 8 h".
        [self.heading, self.body].into_iter().for_each(|words| canvas.aim_with_words(words));
        match self.picture {
            Picture::Number(_) | Picture::Pins(_) => self.draw_under(canvas),
            _ => self.draw_about(self.body.into(), canvas),
        }
    }

    /// With the picture over the words, across the whole display, whichever way it is held.
    fn draw_under(&self, canvas: &mut Canvas<'_>) {
        const AIR: i32 = 4;
        let mut area = canvas.area();
        self.draw_progress(canvas, &mut area);
        let words = area.inset(Self::edge(canvas.is_portrait()), 0);
        let lines = |words, weight| count_lines(words, area.width - 2, weight) * LINE;
        let tall = lines(self.heading, Weight::Bold) + lines(self.body, Weight::Regular);
        let room = area.height - tall - if tall > 0 { AIR } else { 0 };
        let mut picture = 0;
        match self.picture {
            Picture::Number(number) => {
                canvas.aim_with(number);
                let size = Size::for_room(number, area.width, room);
                let (wide, high) = size.of(number);
                if wide > area.width || high > room {
                    canvas.worsen(Fit::Broken);
                }
                picture = high;
                canvas.write_number(number, size, area.width, area.y + ((room - high).max(0) + 1) / 2);
            }
            Picture::Pins(pins) => {
                let high = pins::height(pins, area.width);
                if high <= room {
                    picture = high;
                    let place = Area { y: area.y + (room - high) / 2, height: high, ..area };
                    pins::draw(&mut canvas.part(place), pins);
                } else {
                    // Nobody can do without it, as they can without an icon.
                    canvas.worsen(Fit::Broken);
                }
            }
            _ => {}
        }
        let left = (room - picture).max(0);
        let above = (left + 1) / 2 + picture + if picture > 0 && tall > 0 { AIR } else { 0 };
        let mut words = Area { y: words.y + above, height: words.height - above, ..words };
        let heading = canvas.write_lines(self.heading, words, Align::Center, Weight::Bold);
        words.take_top(heading * LINE);
        canvas.write_lines(self.body, words, Align::Center, Weight::Regular);
    }

    pub(crate) fn draw_progress(&self, canvas: &mut Canvas<'_>, area: &mut Area) {
        if let Some(progress) = self.progress {
            // Two dots under it, and one over it, which with the air of the last line of text is as much.
            let place = area.take_bottom(ROW - 1).inset(4, 0);
            progress.draw(&mut canvas.part(Area { y: place.y + 1, height: 7, ..place }));
        }
    }

    /// What it needs when it is this wide. The picture can go, and the words cannot.
    pub(crate) fn least_height(&self, width: i32, portrait: bool) -> i32 {
        let width = width - 2 * Self::edge(portrait);
        let words = count_lines(self.heading, width, Weight::Bold) + count_lines(self.body, width, Weight::Regular);
        let number = if let Picture::Number(_) = self.picture { NUMERAL_HEIGHT + 4 } else { 0 };
        number + words * LINE + if self.progress.is_some() { ROW - 1 } else { 0 }
    }

    const fn edge(portrait: bool) -> i32 {
        if portrait { 1 } else { 2 }
    }

    /// With this in the place of its body.
    fn draw_about(&self, body: Label<'_>, canvas: &mut Canvas<'_>) {
        let (width, height) = self.picture.size();
        let lines = |width| count_lines(self.heading, width, Weight::Bold) + body.lines(width, Weight::Regular);
        // In landscape the words are in the middle of their height, beside the picture.
        let words = |canvas: &mut Canvas<'_>, mut area: Area, align| {
            if !canvas.is_portrait() {
                area.take_top((area.height - lines(area.width) * LINE).max(0) / 2);
            }
            let heading = canvas.write_lines(self.heading, area, align, Weight::Bold);
            area.take_top(heading * LINE);
            canvas.write_target(body, area, align, Weight::Regular);
        };
        let mut area = canvas.area();
        self.draw_progress(canvas, &mut area);
        // The words matter more than the picture, so a long text gets its place.
        let alone = area.inset(Self::edge(canvas.is_portrait()), 0);
        if canvas.is_portrait() {
            let left = area.height - height - 6 - lines(alone.width) * LINE;
            if left >= 0 {
                let air = (left / 2).min(16);
                self.picture.draw(canvas, (area.width - width) / 2, area.y + air, area.width);
                area.take_top(air + height + 6);
                return words(canvas, Area { x: alone.x, width: alone.width, ..area }, Align::Center);
            }
        } else {
            let mut beside = area;
            let place = beside.take_left(match self.picture {
                _ if area.height >= 36 => 44,
                // With a wave on each side.
                Picture::Emitting(_) | Picture::Receiving(_) => 32,
                // Its beak would touch the words.
                Picture::Portrait(_) => Portrait::SIZE + 6,
                // One that is wider than an icon keeps its air.
                _ => (width + 4).max(28),
            });
            let room = place.width;
            let left = place.x;
            let place = place.center(width, height);
            beside.width -= 2;
            if height <= area.height && lines(beside.width) * LINE <= area.height {
                // Close to the words, a wave would look like a bracket around them.
                let x = if self.picture.waves(room) > 0 { left + self.picture.waves(room) } else { place.x };
                self.picture.draw(canvas, x, place.y, room);
                return words(canvas, beside, Align::Left);
            }
        }
        words(canvas, alone, Align::Left);
    }
}

impl Progress {
    pub(crate) fn draw(self, canvas: &mut Canvas<'_>) {
        let (Self::Known(percent) | Self::Paused(percent) | Self::Left(percent)) = self else {
            return motion::swim(canvas, canvas.moment().age);
        };
        canvas.outline(canvas.area());
        let inside = canvas.area().inset(2, 2);
        let done = Area { width: inside.width * i32::from(percent.min(100)) / 100, ..inside };
        canvas.fill(done, Ink::Dark);
        if let Self::Known(_) = self {
            // From one end to the other, whatever is done, so that its pace is the same all along.
            let glint = inside.x + (canvas.moment().age / STEP) as i32 * 4 % (inside.width + REST);
            if done.width >= NARROW && glint + 2 < done.right() {
                canvas.fill(Area { x: glint, width: 2, ..inside }, Ink::Clear);
            } else {
                // Over what is still to be done it goes on along the edge.
                let edge = Area { height: 1, ..inside.inset(0, -2) };
                canvas.part(edge).fill(Area::new(glint - inside.x, 0, 4, 1), Ink::Clear);
            }
        }
    }
}

impl Journey<'_> {
    /// Without a [`View`](crate::View), for a program that has no room for one.
    #[inline(never)]
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        [self.heading, self.body].into_iter().for_each(|words| canvas.aim_with_words(words));
        let portrait = canvas.is_portrait();
        let mut area = canvas.area().inset(2, 0);
        let lines = |words, weight| count_lines(words, area.width, weight) * LINE;
        let words = lines(self.heading, Weight::Bold) + lines(self.body, Weight::Regular);
        // In portrait there is more room than any leap needs. In landscape a dot stays over the line at the foot.
        let (most, air) = if portrait { (60, 6) } else { (area.height, 1) };
        let way = area.take_top((area.height - words - air - 1).min(most));
        let age = canvas.moment().age;
        motion::travel(&mut canvas.part(way), self.percent, age);
        area.take_top(air);
        let align = Align::Center;
        let taken = canvas.write_lines(self.heading, area, align, Weight::Bold);
        area.take_top(taken * LINE);
        canvas.write_lines(self.body, area, align, Weight::Regular);
    }
}

/// Something only the person can decide. The title is all of the question, with what cannot be taken back: "Delete for
/// good?". The first answer is the safe one, and it is the one selected at first. All of the others are
/// [`Action::commits`], so they wait until the person could see all of the name. An answer is one word, or two: it has
/// one line.
#[derive(Clone, Copy)]
pub struct Question<'a> {
    pub icon: Icon,
    /// What it is about.
    pub thing: Name<'a>,
    /// What the person has to know before they answer, in a sentence: what goes, and what stays. Mostly the title and
    /// the thing say it all, and then it is empty. In landscape there is room for two lines of it over two answers,
    /// and for one when somebody else asks.
    pub words: &'a str,
    /// Which program asked for it, by its name, when it was not the person. Empty when it was.
    pub by: &'a str,
    pub answers: &'a [Action<'a>],
    pub selected: usize,
}

/// Something the device just found, and what can be done with it: "Signal heard". It looks like a [`Question`], and
/// decides nothing: each action does what it does anywhere else, so a gate that was just heard opens as one that was
/// saved.
#[derive(Clone, Copy)]
pub struct Found<'a> {
    pub icon: Icon,
    pub thing: Name<'a>,
    pub actions: &'a [Action<'a>],
    pub selected: usize,
}

impl Question<'_> {
    #[inline(never)]
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>) {
        let Self { icon, thing, words, by, answers, selected } = *self;
        let about = About { icon, thing, words, by, note: None };
        draw_choice(canvas, about, answers.len(), selected, &|at| {
            answers.get(at).map(|answer| if at == 0 { *answer } else { answer.commits() })
        });
    }
}

impl Found<'_> {
    /// `note` is what is known of the thing, one fact to a line.
    #[inline(never)]
    pub(crate) fn draw(&self, note: Option<&str>, canvas: &mut Canvas<'_>) {
        let Self { icon, thing, actions, selected } = *self;
        let about = About { icon, thing, words: "", by: "", note };
        draw_choice(canvas, about, actions.len(), selected, &|at| actions.get(at).copied());
    }
}

/// What a choice is about.
struct About<'a> {
    icon: Icon,
    thing: Name<'a>,
    words: &'a str,
    by: &'a str,
    /// What is only good to know. It may change while a key is down, because nothing is done to it.
    note: Option<&'a str>,
}

impl About<'_> {
    /// Bold, when no word of the thing is torn by that.
    fn weight(&self, width: i32, lines: i32) -> Weight {
        let is_torn = splits_word(self.thing.0, width, Weight::Bold);
        if is_torn { Weight::Regular } else { Label::from(self.thing).weight(width, lines) }
    }

    /// The thing beside its icon, and on one line under it as many of the facts as there is room for.
    fn draw_beside(&self, note: &str, canvas: &mut Canvas<'_>) {
        const AIR: i32 = 4;
        let mut area = canvas.area();
        let place = area.take_left(28).center(2 * Icon::SIZE, 2 * Icon::SIZE);
        canvas.draw_large(self.icon.drawing(), place.x, place.y);
        area.width -= 2;
        let thing = Label::from(self.thing);
        let under = i32::from(!note.is_empty());
        let most = (area.height / LINE - under).max(1);
        let weight = self.weight(area.width, most);
        let lines = thing.lines_up_to(most, area.width, weight);
        area.take_top((area.height - (lines + under) * LINE).max(0) / 2);
        canvas.write_target(thing, area.take_top(lines * LINE), Align::Left, weight);
        let mut x = area.x;
        for fact in note.lines() {
            let wide = Weight::Regular.width(fact);
            if x + wide > area.right() {
                break;
            }
            canvas.write(fact, x, area.y, Align::Left, Weight::Regular);
            x += wide + 2 * AIR;
        }
    }

    fn draw(&self, canvas: &mut Canvas<'_>) {
        // From the mark of a program to its name.
        const BESIDE: i32 = Icon::SIZE + 3;
        canvas.aim_at_name(self.thing.0);
        if let (Some(note), false) = (self.note, canvas.is_portrait()) {
            return self.draw_beside(note, canvas);
        }
        if self.words.is_empty() && self.by.is_empty() && self.note.is_none() {
            let picture = Picture::Icon(self.icon);
            return Message { picture, heading: "", body: "", progress: None }.draw_about(self.thing.into(), canvas);
        }
        canvas.aim_with_words(self.words);
        canvas.aim_with(self.by);
        let portrait = canvas.is_portrait();
        let mut area = canvas.area().inset(Message::edge(portrait), 0);
        let align = if portrait { Align::Center } else { Align::Left };
        let under = self.note.unwrap_or(self.words);
        let words = count_lines(under, area.width, Weight::Regular);
        // Who asks may take a second line in portrait, where there is room for it.
        let asker = Label::from(Name(self.by));
        let by = asker.lines(area.width - BESIDE, Weight::Regular);
        let by = by.min(if portrait { (area.height / LINE - words - 1).clamp(1, 2) } else { 1 });
        // The sentence has to be whole. A name can go by, so it has the lines that are left.
        let most = (area.height / LINE - words - by).max(1);
        let thing = Label::from(self.thing);
        let weight = if self.note.is_some() { self.weight(area.width, most) } else { thing.weight(area.width, most) };
        let lines = thing.lines_up_to(most, area.width, weight);
        let left = area.height - (lines + words + by) * LINE;
        if portrait && left >= 2 * Icon::SIZE + 8 {
            let air = (left - 2 * Icon::SIZE - 4) / 2;
            canvas.draw_large(self.icon.drawing(), (canvas.width() - 2 * Icon::SIZE) / 2, air);
            area.take_top(air + 2 * Icon::SIZE + 4);
        } else {
            area.take_top(left.max(0) / 2);
        }
        if by > 0 {
            // First, as the one who speaks.
            let place = area.take_top(by * LINE);
            let wide = asker.width(Weight::Regular).min(place.width - BESIDE);
            let x = if portrait { place.x + (place.width - BESIDE - wide) / 2 } else { place.x };
            canvas.draw(Icon::Program.drawing(), x, place.y);
            let name = Area { x: x + BESIDE, y: place.y + 1, width: wide, height: by * LINE };
            canvas.write_target(asker, name, Align::Left, Weight::Regular);
        }
        canvas.write_target(thing, area.take_top(lines * LINE), align, weight);
        canvas.write_lines(under, area, align, Weight::Regular);
    }
}

/// A thing, with what can be done under it, one to a row.
fn draw_choice<'a>(
    canvas: &mut Canvas<'_>,
    about: About<'_>,
    count: usize,
    selected: usize,
    action: &dyn Fn(usize) -> Option<Action<'a>>,
) {
    let mut area = canvas.area();
    let height = count as i32 * ROW;
    // The air over the first answer goes when that gives the name one more line.
    let over = i32::from((area.height - height) % LINE == LINE - 1);
    let answers = area.take_bottom(height - over);
    canvas.answer();
    about.draw(&mut canvas.part(area));
    let mut canvas = canvas.part(answers);
    let mut draw = |at: usize| {
        let place = Area::new(0, at as i32 * ROW - over, answers.width, ROW);
        if let Some(action) = action(at) {
            Row::answer(action).draw(&mut canvas.part(place), at == selected);
        }
    };
    // The selected one comes last, because all of the others decide what OK may do.
    (0..count).filter(|at| *at != selected).for_each(&mut draw);
    draw(selected);
}
