// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    canvas::{Area, Canvas},
    drawing,
    frame::Fit,
    keys::{HOLD, Key},
    letters::{Align, Weight},
    message::Progress,
    {Drawing, Icon},
};

/// How tall a line with something to choose or do is: the text, and a dot of air over it.
pub const ROW: i32 = 11;
/// The display smears anything smoother.
const STEPS: u32 = 6;

/// A dot is a press.
const PRESS: Drawing = drawing!(
    ".###."
    "#####"
    "#####"
    "#####"
    ".###."
);
/// A dot with a track is a press that goes on.
const HELD: Drawing = drawing!(
    ".###......."
    "#####.#####"
    "#####.#...#"
    "#####.#####"
    ".###......."
);

/// What OK does here. Drawing it is what makes OK do it: a screen asks [`Frame::offers`](crate::Frame::offers) about a
/// touch, so what it says and what it does are the same.
#[derive(Clone, Copy)]
pub struct Action<'a> {
    pub label: &'a str,
    /// It takes a held key, for what cannot be taken back: a signal that opens a gate, a file that is deleted.
    pub held: bool,
    /// It makes the device act on something else: a radio, a reader, a computer. The shell only lets out what began with
    /// one of these.
    pub sends: bool,
}

/// What a key does on a picture, to be compared with what it does on another one.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Meaning {
    pub held: bool,
    pub sends: bool,
    /// Again and again while the key is down.
    pub(crate) repeats: bool,
    /// What it does, to what, and with which value, each in short. They are apart, because a room with the name "Hall" and
    /// the value "Bedroom" is not the other way round.
    pub(crate) label: u32,
    pub(crate) target: u32,
    pub(crate) values: u32,
}

/// What an arrow sends as its key goes down.
#[derive(Clone, Copy)]
pub(crate) struct Sends<'a> {
    pub words: &'a str,
    /// Again and again while it is down. More of something does, and what turns a thing on and off does not.
    pub repeats: bool,
}

impl Meaning {
    /// Whether both do the same to the same thing, whatever else there is to know about it.
    pub fn is_for_the_same(self, other: Self) -> bool {
        Self { values: other.values, ..self } == other
    }
}

/// How much of this width is full when a key has been down for so long.
pub(crate) fn filled(width: i32, down_for: u32) -> i32 {
    width * (down_for.min(HOLD) * STEPS / HOLD) as i32 / STEPS as i32
}

impl<'a> Action<'a> {
    pub const fn press(label: &'a str) -> Self {
        Self { label, held: false, sends: false }
    }

    /// It fills as OK gets to [`HOLD`].
    pub const fn hold(label: &'a str) -> Self {
        Self { label, held: true, sends: false }
    }

    pub const fn sends(self) -> Self {
        Self { sends: true, ..self }
    }

    /// Whether the person has to see all of the name of what it acts on before it is there.
    pub(crate) const fn needs_name(&self) -> bool {
        self.held || self.sends
    }

    const fn mark(&self) -> Drawing {
        if self.held { HELD } else { PRESS }
    }

    pub(crate) fn width(&self) -> i32 {
        self.mark().width() + 3 + Weight::Regular.width(self.label)
    }

    /// Whether OK is on its way to it. What is under it is then clear, and it fills with black.
    pub(crate) const fn is_filling(&self, canvas: &Canvas<'_>) -> bool {
        self.held && canvas.moment().ok_down_for > 0
    }

    /// Draws it in one row, from this corner. Beside a long name there is only room for the mark.
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>, x: i32, y: i32, has_label: bool) {
        let mark = self.mark();
        if !(self.held && canvas.moment().hides_hold) {
            canvas.draw(&mark, x, y + 3);
        }
        if has_label {
            canvas.write(self.label, x + mark.width() + 3, y + 2, Align::Left, Weight::Regular);
        }
    }

    /// Fills the place it is drawn in. It is only full when the hold is done.
    pub(crate) fn fill(&self, canvas: &mut Canvas<'_>, x: i32, y: i32, has_label: bool) {
        if self.is_filling(canvas) {
            let area = self.area(x, y, has_label);
            canvas.select(Area { width: filled(area.width, canvas.moment().ok_down_for), ..area });
        }
    }

    /// While a long name goes by OK does nothing yet. How much of it did is in the place of the action.
    pub(crate) fn draw_wait(&self, canvas: &mut Canvas<'_>, x: i32, y: i32, has_label: bool) {
        if let Some(percent) = canvas.name_passed() {
            // Inside the selected row, away from its edge.
            let place = Area { y: y + 2, height: 7, ..self.area(x, y, has_label) }.inset(1, 0);
            Progress::Known(percent).draw(&mut canvas.part(place));
        }
    }

    /// The place it is drawn in, from the same corner.
    pub(crate) fn area(&self, x: i32, y: i32, has_label: bool) -> Area {
        Area::new(x - 2, y, 4 + if has_label { self.width() } else { self.mark_width() }, ROW)
    }

    pub(crate) const fn mark_width(&self) -> i32 {
        self.mark().width()
    }
}

/// The strip at the end of a screen: what OK does and, when it does more than go back, what Back does.
pub(crate) struct Foot<'a> {
    pub action: Option<Action<'a>>,
    pub back: Option<&'a str>,
    /// What Down opens.
    pub more: Option<&'a str>,
    /// What became of the last press, or why there is nothing on OK. In portrait the content has room for it.
    pub state: &'a str,
    /// A list needs the dot that the line over it takes.
    pub has_rule: bool,
    /// Where there is an action on one row and none on another, its place stays, so that the list does not jump.
    pub keeps_place: bool,
}

/// From the arrow of what Down opens to its word.
const ARROW: i32 = 8;

impl Foot<'_> {
    pub fn height(&self, canvas: &Canvas<'_>) -> i32 {
        let has_action = self.action.is_some() || self.keeps_place;
        let lines = [has_action, self.back.is_some(), self.more.is_some()].into_iter().map(i32::from).sum();
        match lines {
            0 if canvas.is_portrait() || self.state.is_empty() => 0,
            _ if canvas.is_portrait() => 1 + lines * ROW,
            _ => i32::from(self.has_rule) + ROW,
        }
    }

    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        if canvas.height() == 0 {
            return;
        }
        let (portrait, width, bottom) = (canvas.is_portrait(), canvas.width(), canvas.height() - ROW);
        if self.has_rule {
            canvas.rule(0);
        }
        let (mut left, mut top) = (2, if portrait { 1 } else { bottom });
        if let Some(back) = self.back {
            let total = Icon::BACK.width() + 3 + Weight::Regular.width(back);
            let x = if portrait { (width - total) / 2 } else { left };
            canvas.draw(&Icon::BACK, x, top + 2);
            canvas.write(back, x + Icon::BACK.width() + 3, top + 2, Align::Left, Weight::Regular);
            (left, top) = if portrait { (left, top + ROW) } else { (x + total + 6, top) };
        }
        if let Some(more) = self.more {
            let total = ARROW + Weight::Regular.width(more);
            let x = if portrait { (width - total) / 2 } else { left };
            canvas.draw_arrow(Key::Down, x, top + 4, None);
            canvas.write(more, x + ARROW, top + 2, Align::Left, Weight::Regular);
            left = x + total + 6;
        }
        if !portrait && !self.state.is_empty() {
            canvas.write(self.state, left, top + 2, Align::Left, Weight::Regular);
            left += Weight::Regular.width(self.state) + 4;
        }
        if let Some(action) = &self.action {
            let start = if portrait { 2 } else { left };
            if start + action.width() + 2 > width {
                canvas.worsen(Fit::Broken);
            }
        }
        if let Some(action) = &self.action {
            let x = if portrait { (width - action.width()) / 2 } else { width - action.width() - 2 };
            if canvas.offer(action) {
                action.draw(canvas, x, bottom, true);
                action.fill(canvas, x, bottom, true);
            } else {
                action.draw_wait(canvas, x, bottom, true);
            }
        }
    }
}
