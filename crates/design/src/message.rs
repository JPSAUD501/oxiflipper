// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    Drawing, Icon,
    action::{Action, ROW},
    canvas::{Area, Canvas},
    drawing,
    frame::Ink,
    letters::{Align, LINE, Label, Name, Weight, count_lines},
    list::Row,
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
    /// The device is sending or answering a reader right now. It has two waves on each side, or one that comes and goes
    /// where there is only room for that.
    Emitting(Icon),
    /// For the moments that are ours: the first start, an empty list, the end of a long job.
    Large(&'a Drawing),
}

#[derive(Clone, Copy)]
pub enum Progress {
    /// From 0 to 100.
    Known(u8),
    Unknown,
}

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
            Self::Icon(_) | Self::Emitting(_) => (2 * Icon::SIZE, 2 * Icon::SIZE),
            Self::Large(drawing) => (drawing.width(), drawing.height()),
        }
    }

    /// `room` is how wide its place is.
    fn draw(&self, canvas: &mut Canvas<'_>, x: i32, y: i32, room: i32) {
        match self {
            Self::Icon(icon) => canvas.draw_large(icon.drawing(), x, y),
            Self::Large(drawing) => canvas.draw(drawing, x, y),
            Self::Emitting(icon) => {
                canvas.draw_large(icon.drawing(), x, y);
                let is_odd = (canvas.moment().age / 400 % 2) as i32;
                // A still picture says it too: it has the first wave.
                let waves = if room >= self.size().0 + 2 * 10 { 1 + is_odd } else { 1 - is_odd };
                for wave in 0..waves {
                    for (column, row) in WAVE.dots() {
                        canvas.dot(x + 20 + 5 * wave + column, y + 6 + row, Ink::Dark);
                        canvas.dot(x - 3 - 5 * wave - column, y + 6 + row, Ink::Dark);
                    }
                }
            }
        }
    }
}

impl Message<'_> {
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>) {
        // "For 1 h" is not "for 8 h".
        [self.heading, self.body].into_iter().for_each(|words| canvas.aim_with_words(words));
        self.draw_about(self.body.into(), canvas);
    }

    /// What it needs when it is this wide. The picture can go, and the words cannot.
    pub(crate) fn least_height(&self, width: i32, portrait: bool) -> i32 {
        let width = width - 2 * Self::edge(portrait);
        let words = count_lines(self.heading, width, Weight::Bold) + count_lines(self.body, width, Weight::Regular);
        words * LINE + if self.progress.is_some() { ROW - 1 } else { 0 }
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
        if let Some(progress) = self.progress {
            // Two dots under it, and one over it, which with the air of the last line of text is as much.
            let place = area.take_bottom(ROW - 1).inset(4, 0);
            progress.draw(&mut canvas.part(Area { y: place.y + 1, height: 7, ..place }));
        }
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
                Picture::Emitting(_) => 32,
                _ => 28,
            });
            let room = place.width;
            let place = place.center(width, height);
            beside.width -= 2;
            if lines(beside.width) * LINE <= area.height {
                self.picture.draw(canvas, place.x, place.y, room);
                return words(canvas, beside, Align::Left);
            }
        }
        words(canvas, alone, Align::Left);
    }
}

impl Progress {
    pub(crate) fn draw(self, canvas: &mut Canvas<'_>) {
        canvas.outline(canvas.area());
        let inside = canvas.area().inset(2, 2);
        match self {
            Self::Known(percent) => {
                let width = inside.width * i32::from(percent.min(100)) / 100;
                canvas.fill(Area { width, ..inside }, Ink::Dark);
            }
            // Two blocks that never touch an end, so that nobody takes them for a part that is done.
            Self::Unknown => {
                let step = (canvas.moment().age / 300 % 4) as i32;
                let eighth = inside.width / 8;
                let first = inside.x + eighth / 2 + step * inside.width / 6;
                for x in [first, first + 2 * eighth] {
                    canvas.fill(Area { x, width: eighth, ..inside }, Ink::Dark);
                }
            }
        }
    }
}

/// Something only the person can decide. The title is all of the question, with what cannot be taken back: "Delete for
/// good?". The first answer is the safe one, and it is the one selected at first. An
/// answer is one word, or two: it has one line.
#[derive(Clone, Copy)]
pub struct Question<'a> {
    pub icon: Icon,
    /// What it is about.
    pub thing: Name<'a>,
    pub answers: &'a [Action<'a>],
    pub selected: usize,
}

impl Question<'_> {
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>) {
        let mut area = canvas.area();
        let height = self.answers.len() as i32 * ROW;
        // The air over the first answer goes when that gives the name one more line.
        let over = i32::from((area.height - height) % LINE == LINE - 1);
        let answers = area.take_bottom(height - over);
        let message = Message { picture: Picture::Icon(self.icon), heading: "", body: "", progress: None };
        canvas.aim(self.thing.0);
        message.draw_about(self.thing.into(), &mut canvas.part(area));
        let mut canvas = canvas.part(answers);
        let mut draw = |at: usize| {
            let place = Area::new(0, at as i32 * ROW - over, answers.width, ROW);
            if let Some(answer) = self.answers.get(at) {
                Row::answer(*answer).draw(&mut canvas.part(place), at == self.selected);
            }
        };
        // The selected one comes last, because all of the others decide what OK may do.
        (0..self.answers.len()).filter(|at| *at != self.selected).for_each(&mut draw);
        draw(self.selected);
    }
}
