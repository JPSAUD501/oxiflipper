// SPDX-License-Identifier: GPL-3.0-only

use core::ops::RangeInclusive;

use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, LINE, Weight};
use oxiflipper_packs::{Bubble, Form, Size, Stood, Tail};
use oxiflipper_stays::Stays;

use crate::{Paused, Piece, camera::Camera};

/// What the screen has of an animation: the picture that shows and the next one, and what the dolphin says.
#[derive(Clone, Stays)]
pub struct Act {
    /// Both, one after the other. As two arrays the compiler would make them on the stack first.
    pictures: [u8; 2 * Size::MOST_BYTES],
    /// With whether each stays as it is on a dark display.
    sizes: [Option<(Size, Form, bool)>; 2],
    /// Which of the two shows.
    shown: usize,
    bubble: Option<Bubble>,
    speaks: bool,
    /// The one that plays, and where it is.
    plays: Option<Paused>,
    /// How many times its picture changed, up to 2.
    changes: u8,
    camera: Camera,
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
            pictures: [0; 2 * Size::MOST_BYTES],
            sizes: [None; 2],
            shown: 0,
            bubble: None,
            speaks: false,
            plays: None,
            changes: 0,
            camera: Camera::NONE,
        }
    }

    /// As a new one. The dots of its pictures may stay, because without a size nobody looks at them.
    pub fn clear(&mut self) {
        (self.sizes, self.shown, self.bubble) = ([None; 2], 0, None);
        (self.speaks, self.plays, self.changes, self.camera) = (false, None, 0, Camera::NONE);
    }

    /// Whether another picture shows now.
    pub fn hear(&mut self, piece: Piece) -> bool {
        let next = 1 - self.shown;
        match piece {
            Piece::Begins(name) => {
                (self.plays, self.changes) = (Some(Paused { name, stood: Stood::default() }), 0);
            }
            Piece::Stands => {
                self.clear();
                return true;
            }
            Piece::Size { size, form, stays } => self.sizes[next] = Some((size, form, stays)),
            Piece::Dots { at, dots } => {
                let from = usize::from(at) * Piece::DOTS;
                let picture = &mut self.pictures[next * Size::MOST_BYTES..][..Size::MOST_BYTES];
                if let Some(place) = picture.get_mut(from..from + Piece::DOTS) {
                    place.copy_from_slice(&dots);
                }
            }
            Piece::Bubble(bubble) => (self.bubble, self.speaks) = (bubble, false),
            Piece::Shows { is_other, speaks, stood } => {
                if is_other {
                    self.shown = next;
                    self.aim();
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

    /// What the dolphin says now.
    pub fn says(&self) -> Option<&str> {
        self.bubble.as_ref().filter(|_| self.speaks).map(|bubble| bubble.text.as_str())
    }

    fn picture(&self) -> Option<Drawing<'_>> {
        self.picture_in(self.shown).map(|(picture, _)| picture)
    }

    fn picture_in(&self, place: usize) -> Option<(Drawing<'_>, Form)> {
        let (size, form, _) = self.sizes[place]?;
        let dots = &self.pictures[place * Size::MOST_BYTES..][..Size::MOST_BYTES];
        Some((Drawing::of(size.width().into(), size.height().into(), dots)?, form))
    }

    /// The first picture says where there is something, and the second one what moves. After that the camera stays.
    fn aim(&mut self) {
        let Some((picture, Form::Wide)) = self.picture_in(self.shown) else { return };
        let before = match self.changes {
            0 => None,
            1 => self.picture_in(1 - self.shown),
            _ => return,
        };
        self.camera = Camera::new(&picture, before.map(|(before, _)| before).as_ref());
        self.changes += 1;
    }

    /// The picture stands on the lower edge, where its author put it, and a bubble goes over it.
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        let Some((picture, form)) = self.picture_in(self.shown) else { return };
        let stays = self.sizes[self.shown].is_some_and(|(_, _, stays)| stays);
        match (form, canvas.is_portrait()) {
            (Form::Wide, true) => return self.camera.draw(canvas, &picture, stays, self.says()),
            // The person turned the display just now, and the other pictures are on their way.
            (Form::Upright, false) => return,
            (Form::Wide, false) | (Form::Upright, true) => {}
        }
        let top = canvas.height() - picture.height();
        canvas.draw(&picture, 0, top);
        if stays {
            canvas.part(Area::new(0, top, picture.width(), picture.height())).keep();
        }
        if let Some(bubble) = self.bubble.as_ref().filter(|_| self.speaks) {
            balloon(canvas, bubble.x.into(), bubble.y.into(), bubble.text.as_str(), bubble.tail);
        }
    }
}

/// What the dolphin says, in a bubble with its corner at this place. One that would leave the display moves back into it,
/// because our letters are not as wide as those that the animation was made with.
pub fn balloon(canvas: &mut Canvas<'_>, x: i32, y: i32, text: &str, tail: Option<Tail>) {
    speak(canvas, (x, y), text.lines(), tail);
}

/// How much of the display such a bubble takes, without its corner.
pub fn balloon_size(text: &str) -> (i32, i32) {
    size_of(text.lines())
}

pub(crate) fn speak<'a>(
    canvas: &mut Canvas<'_>,
    (x, y): (i32, i32),
    lines: impl Iterator<Item = &'a str> + Clone,
    tail: Option<Tail>,
) {
    let (width, height) = size_of(lines.clone());
    let x = x.min(canvas.width() - width).max(0);
    let y = y.min(canvas.height() - height).max(0);
    let frame = Area::new(x, y, width, height);
    canvas.fill(frame, Ink::Clear);
    canvas.outline(frame);
    for (line, at) in lines.zip(0..) {
        canvas.write(line, x + 4, y + 4 + at * LINE, Align::Left, Weight::Regular);
    }
    if let Some(tail) = tail {
        draw_tail(canvas, frame, tail);
    }
}

pub(crate) fn size_of<'a>(lines: impl Iterator<Item = &'a str> + Clone) -> (i32, i32) {
    let widest = lines.clone().map(|line| Weight::Regular.width(line)).max().unwrap_or(0);
    (widest + 8, lines.count() as i32 * LINE + 4)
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
