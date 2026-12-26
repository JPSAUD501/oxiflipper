// SPDX-License-Identifier: GPL-3.0-only

use core::ops::RangeInclusive;

use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, LINE, Weight};
use oxiflipper_packs::{Bubble, Size, Stood, Tail};

use crate::{Paused, Piece};

/// What the screen has of an animation: the picture that shows and the next one, and what the dolphin says.
#[derive(Clone)]
pub struct Act {
    pictures: [[u8; Size::MOST_BYTES]; 2],
    /// With whether each stays as it is on a dark display.
    sizes: [Option<(Size, bool)>; 2],
    /// Which of the two shows.
    shown: usize,
    bubble: Option<Bubble>,
    speaks: bool,
    /// The one that plays, and where it is.
    plays: Option<Paused>,
    lacks_files: bool,
}

impl Default for Act {
    fn default() -> Self {
        Self::new()
    }
}

impl Act {
    /// How far the corner of a bubble comes out of it.
    const TAIL: i32 = 4;

    pub const fn new() -> Self {
        Self {
            pictures: [[0; Size::MOST_BYTES]; 2],
            sizes: [None; 2],
            shown: 0,
            bubble: None,
            speaks: false,
            plays: None,
            lacks_files: false,
        }
    }

    /// Whether another picture shows now.
    pub fn hear(&mut self, piece: Piece) -> bool {
        let next = 1 - self.shown;
        match piece {
            Piece::Begins(name) => {
                (self.plays, self.lacks_files) = (Some(Paused { name, stood: Stood::default() }), false);
            }
            Piece::Stands { has_list } => {
                *self = Self { lacks_files: !has_list, ..Self::new() };
                return true;
            }
            Piece::Size { size, stays } => self.sizes[next] = Some((size, stays)),
            Piece::Dots { at, dots } => {
                let from = usize::from(at) * Piece::DOTS;
                if let Some(place) = self.pictures[next].get_mut(from..from + Piece::DOTS) {
                    place.copy_from_slice(&dots);
                }
            }
            Piece::Bubble(bubble) => (self.bubble, self.speaks) = (bubble, false),
            Piece::Shows { is_other, speaks, stood } => {
                if is_other {
                    self.shown = next;
                }
                self.speaks = speaks;
                if let Some(plays) = &mut self.plays {
                    plays.stood = stood;
                }
                return true;
            }
        }
        false
    }

    /// Where it is, for whoever starts it again after something else was open.
    pub fn paused(&self) -> Option<Paused> {
        self.plays.clone()
    }

    /// There is no picture before the first one came, and when none can be read.
    pub fn has_picture(&self) -> bool {
        self.picture().is_some()
    }

    /// Nothing plays, because there is no list of animations on the card.
    pub fn lacks_files(&self) -> bool {
        self.lacks_files
    }

    /// What the dolphin says now.
    pub fn says(&self) -> Option<&str> {
        self.bubble.as_ref().filter(|_| self.speaks).map(|bubble| bubble.text.as_str())
    }

    fn picture(&self) -> Option<Drawing<'_>> {
        let (size, _) = self.sizes[self.shown]?;
        Drawing::of(size.width().into(), size.height().into(), &self.pictures[self.shown])
    }

    /// The picture stands on the lower edge, where its author put it, and a bubble goes over it. Held upright there is only
    /// room for half of it, so it is drawn at half its size, with the words below.
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        let Some(picture) = self.picture() else { return };
        let stays = self.sizes[self.shown].is_some_and(|(_, stays)| stays);
        if !canvas.is_portrait() {
            let top = canvas.height() - picture.height();
            canvas.draw(&picture, 0, top);
            if stays {
                canvas.part(Area::new(0, top, picture.width(), picture.height())).keep();
            }
            if let Some(bubble) = self.bubble.as_ref().filter(|_| self.speaks) {
                balloon(canvas, bubble.x.into(), bubble.y.into(), bubble.text.as_str(), bubble.tail);
            }
            return;
        }
        let place = canvas.area().center(picture.width() / 2, picture.height() / 2);
        half(canvas, &picture, place.x, place.y);
        if stays {
            canvas.part(place).keep();
        }
        let top = place.bottom() + 4;
        let below = Area { y: top, height: (canvas.height() - top).max(0), ..canvas.area() };
        if let Some(words) = self.says() {
            canvas.write_lines(oxiflipper_design::Name(words), below, Align::Center, Weight::Regular);
        }
    }
}

/// A dot is as most of the four that it stands for. With two of each it is what the picture has less of, so that a line as
/// thin as a dot stays: a dark one by day, and a light one by night.
fn half(canvas: &mut Canvas<'_>, picture: &Drawing<'_>, x: i32, y: i32) {
    let is_night = 2 * picture.dots().count() as i32 > picture.width() * picture.height();
    let least = if is_night { 3 } else { 2 };
    for row in 0..picture.height() / 2 {
        for column in 0..picture.width() / 2 {
            let is_dark = |(dx, dy): &(i32, i32)| picture.is_dark(2 * column + dx, 2 * row + dy);
            if [(0, 0), (1, 0), (0, 1), (1, 1)].iter().filter(|dot| is_dark(dot)).count() >= least {
                canvas.dot(x + column, y + row, Ink::Dark);
            }
        }
    }
}

/// What the dolphin says, in a bubble with its corner at this place. One that would leave the display moves back into it,
/// because our letters are not as wide as those that the animation was made with.
pub fn balloon(canvas: &mut Canvas<'_>, x: i32, y: i32, text: &str, tail: Option<Tail>) {
    let (width, height) = balloon_size(text);
    let x = x.min(canvas.width() - width).max(0);
    let y = y.min(canvas.height() - height).max(0);
    let frame = Area::new(x, y, width, height);
    canvas.fill(frame, Ink::Clear);
    canvas.outline(frame);
    for (line, at) in text.lines().zip(0..) {
        canvas.write(line, x + 4, y + 4 + at * LINE, Align::Left, Weight::Regular);
    }
    if let Some(tail) = tail {
        draw_tail(canvas, frame, tail);
    }
}

/// How much of the display such a bubble takes, without its corner.
pub fn balloon_size(text: &str) -> (i32, i32) {
    let widest = text.lines().map(|line| Weight::Regular.width(line)).max().unwrap_or(0);
    (widest + 8, text.lines().count() as i32 * LINE + 4)
}

/// Where the point is on its side, which way it comes out, the steps along the side, and how far each of them still does.
type Point = ((i32, i32), (i32, i32), RangeInclusive<i32>, fn(i32) -> i32);

/// A corner that comes out of one side of the frame, pointing up, down or straight away from it.
fn draw_tail(canvas: &mut Canvas<'_>, frame: Area, tail: Tail) {
    const REACH: i32 = Act::TAIL;
    let (left, right) = (frame.x, frame.right() - 1);
    let (top, bottom) = (frame.y, frame.bottom() - 1);
    let (across, along) = (frame.x + (frame.width - 1) / 2, frame.y + (frame.height - 1) / 2);
    let (origin, out, steps, slopes): Point = match tail {
        Tail::LeftTop => ((left, top), (-1, 0), 0..=REACH, |step| REACH - step),
        Tail::LeftCenter => ((left, along), (-1, 0), -REACH..=REACH, |step| REACH - step.abs()),
        Tail::LeftBottom => ((left, bottom), (-1, 0), -REACH..=0, |step| REACH + step),
        Tail::RightTop => ((right, top), (1, 0), 0..=REACH, |step| REACH - step),
        Tail::RightCenter => ((right, along), (1, 0), -REACH..=REACH, |step| REACH - step.abs()),
        Tail::RightBottom => ((right, bottom), (1, 0), -REACH..=0, |step| REACH + step),
        Tail::CenterTop => ((across, top), (0, -1), -REACH..=REACH, |step| REACH - step.abs()),
        Tail::CenterBottom => ((across, bottom), (0, 1), -REACH..=REACH, |step| REACH - step.abs()),
    };
    // In a corner of the frame its edge goes on to the point.
    let is_corner = !matches!(tail, Tail::LeftCenter | Tail::RightCenter | Tail::CenterTop | Tail::CenterBottom);
    for step in steps {
        let reach = slopes(step);
        let base = if out.0 == 0 { (origin.0 + step, origin.1) } else { (origin.0, origin.1 + step) };
        for far in 0..=reach {
            let is_edge = far == reach || is_corner && step == 0;
            let ink = if is_edge { Ink::Dark } else { Ink::Clear };
            canvas.dot(base.0 + out.0 * far, base.1 + out.1 * far, ink);
        }
    }
}
