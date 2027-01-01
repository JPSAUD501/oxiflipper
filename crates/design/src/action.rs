// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    canvas::{Area, Canvas},
    drawing,
    frame::{Fit, Ink},
    keys::{HOLD, Key},
    letters::{Align, Weight},
    {Drawing, Icon},
};

/// How tall a line with something to choose or do is: the text, and a dot of air over it.
pub const ROW: i32 = 11;
/// The display smears anything smoother.
const STEPS: u32 = 6;

/// A dot is a press.
pub(crate) const PRESS: Drawing = drawing!(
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

/// The same while it is too early for it: see [`Moment::too_early`](crate::Moment::too_early).
const EARLY_PRESS: Drawing = drawing!(
    ".###."
    "#...#"
    "#...#"
    "#...#"
    ".###."
);
const EARLY_HELD: Drawing = drawing!(
    ".###......."
    "#...#.#####"
    "#...#.#...#"
    "#...#.#####"
    ".###......."
);

/// Right, before its word, and while it is too early for it.
const GO: Drawing = drawing!("#..." "##.." "###." "####" "###." "##.." "#...");
const EARLY_GO: Drawing = drawing!("#..." "##.." "#.#." "#..#" "#.#." "##.." "#...");
/// The same for Left.
const GO_LEFT: Drawing = drawing!("...#" "..##" ".###" "####" ".###" "..##" "...#");
const EARLY_GO_LEFT: Drawing = drawing!("...#" "..##" ".#.#" "#..#" ".#.#" "..##" "...#");

/// What the person does with OK for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Takes {
    Press,
    /// It has to stay down for [`HOLD`]. This is for what skips the screen that would ask: a gate that opens from a
    /// list, everything that was typed and goes at once.
    Hold,
    /// It starts as OK goes down, and what lasts goes on until it is up, as with any remote. The screen gets a
    /// [`Touch::Hold`](crate::Touch::Hold) and a [`Touch::Release`](crate::Touch::Release).
    Down,
}

/// What OK does here. Drawing it is what makes OK do it: a screen asks [`Frame::offers`](crate::Frame::offers) about a
/// touch, so what it says and what it does are the same.
#[derive(Clone, Copy)]
pub struct Action<'a> {
    pub label: &'a str,
    pub takes: Takes,
    /// It makes the device act on something else: a radio, a reader, a computer. The shell only lets out what began
    /// with one of these.
    pub sends: bool,
    /// It cannot be taken back, gives something away, or keeps something under the name that is there.
    pub commits: bool,
}

/// What has to be on the picture before an action counts. OK, the arrows and the marks of all of them go by this.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Needs {
    Nothing,
    /// Our words, clear and whole. If what it acts on has a name, the person could read all of it.
    Words,
    /// The same, and there has to be a [`Name`](crate::Name): two gates have the same words.
    Name,
}

/// What a key does on a picture, to be compared with what it does on another one.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Meaning {
    pub takes: Takes,
    pub sends: bool,
    pub commits: bool,
    /// What the person does with the key does not say it: a press deletes, too.
    pub needs: Needs,
    /// Again and again while the key is down.
    pub(crate) repeats: bool,
    /// What it does, to what, and with which value, each in short. They are apart, because a room with the name "Hall"
    /// and the value "Bedroom" is not the other way round.
    pub(crate) label: u32,
    pub(crate) target: u32,
    pub(crate) values: u32,
}

/// What an arrow does as its key goes down, when that is more than to go through what is on the screen.
#[derive(Clone, Copy)]
pub(crate) struct Aside<'a> {
    pub action: Action<'a>,
    /// It is for the value that the person saw, as OK is. Without this it goes on from whatever is there by then.
    pub is_for_value: bool,
    /// Again and again while it is down. More of something does, and what turns a thing on and off does not.
    pub repeats: bool,
}

impl<'a> Aside<'a> {
    /// A command of a remote.
    pub const fn sends(words: &'a str, repeats: bool) -> Self {
        Self { action: Action::press(words).sends(), is_for_value: false, repeats }
    }
}

impl Meaning {
    /// Of a key that does nothing.
    pub(crate) const NONE: Self = Self {
        takes: Takes::Press,
        sends: false,
        commits: false,
        needs: Needs::Nothing,
        repeats: false,
        label: 0,
        target: 0,
        values: 0,
    };

    /// Whether both do the same to the same thing, whatever else there is to know about it. A list takes a held key for
    /// what the screen of the thing does at once.
    pub fn is_for_the_same(self, other: Self) -> bool {
        Self { values: other.values, ..self }.is_like(other)
    }

    /// Whether it does the same, whatever the person does with the key and has to see before.
    pub fn is_like(self, other: Self) -> bool {
        Self { takes: other.takes, commits: other.commits, needs: other.needs, ..self } == other
    }
}

/// How much of this width is full when a key has been down for so long.
pub(crate) fn filled(width: i32, down_for: u32) -> i32 {
    width * (down_for.min(HOLD) * STEPS / HOLD) as i32 / STEPS as i32
}

impl<'a> Action<'a> {
    pub const fn press(label: &'a str) -> Self {
        Self { label, takes: Takes::Press, sends: false, commits: false }
    }

    /// It does not wait for OK to come up.
    pub const fn at_once(label: &'a str) -> Self {
        Self { label, takes: Takes::Down, sends: false, commits: false }
    }

    /// It fills as OK gets to [`HOLD`]. It [`commits`](Self::commits), because nothing asks after it, unless it is
    /// [`harmless`](Self::harmless).
    pub const fn hold(label: &'a str) -> Self {
        Self { label, takes: Takes::Hold, sends: false, commits: true }
    }

    /// For a held key that is there at once, also when it lights the display. A gate can be sent again, and who holds
    /// OK in the dark wants it to open.
    pub const fn harmless(self) -> Self {
        Self { commits: false, ..self }
    }

    pub const fn sends(self) -> Self {
        Self { sends: true, ..self }
    }

    /// For what cannot be taken back, such as to delete, for a permission, and for a name that is given. It is there
    /// when the person could see all of what it is about, whether it takes a press or a held key, and neither the
    /// second half of a double tap nor a key right after the display was dark does it. A [`Question`](crate::Question)
    /// and a [`Prompt`](crate::system::Prompt) say so by themselves. It is never done as OK goes down, because then
    /// there is no way out of it.
    pub const fn commits(self) -> Self {
        let takes = if matches!(self.takes, Takes::Hold) { Takes::Hold } else { Takes::Press };
        Self { commits: true, takes, ..self }
    }

    pub(crate) const fn needs(&self) -> Needs {
        match self {
            Self { sends: true, .. } => Needs::Name,
            Self { commits: true, .. } | Self { takes: Takes::Hold, .. } => Needs::Words,
            _ => Needs::Nothing,
        }
    }

    /// Whether the person has to see all of what it acts on before it is there.
    pub(crate) const fn is_guarded(&self) -> bool {
        !matches!(self.needs(), Needs::Nothing)
    }

    pub(crate) const fn is_held(&self) -> bool {
        matches!(self.takes, Takes::Hold)
    }

    const fn mark(&self) -> Drawing<'static> {
        if self.is_held() { HELD } else { PRESS }
    }

    pub(crate) fn width(&self) -> i32 {
        self.mark().width() + 3 + Weight::Regular.width(self.label)
    }

    /// Whether OK is on its way to it. What is under it is then clear, and it fills with black.
    pub(crate) const fn is_filling(&self, canvas: &Canvas<'_>) -> bool {
        self.is_held() && canvas.frame.moment.ok_down_for > 0
    }

    /// Draws it in one row, from this corner. Beside a long name there is only room for the mark.
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>, x: i32, y: i32, has_label: bool) {
        let mark = match self.is_held() {
            _ if !canvas.is_too_early(Key::Ok, self) => self.mark(),
            true => EARLY_HELD,
            false => EARLY_PRESS,
        };
        if !(self.is_held() && canvas.frame.moment.hides_hold) {
            canvas.draw(&mark, x, y + 3);
        }
        if has_label {
            canvas.write(self.label, x + mark.width() + 3, y + 2, Align::Left, Weight::Regular);
        }
    }

    /// Fills the place it is drawn in. It is only full when the hold is done. Says whether there is something to see.
    pub(crate) fn fill(&self, canvas: &mut Canvas<'_>, x: i32, y: i32, has_label: bool) -> bool {
        let area = self.area(x, y, has_label);
        let full = if self.is_held() { canvas.filled(area.width, canvas.frame.moment.ok_down_for) } else { 0 };
        canvas.fill_to(area, full);
        full > 0 || self.is_filling(canvas)
    }

    /// While a long name goes by OK does nothing yet. How much of it did is in the place of the action.
    pub(crate) fn draw_wait(&self, canvas: &mut Canvas<'_>, x: i32, y: i32, has_label: bool) {
        // Inside the selected row, away from its edge.
        draw_wait(canvas, Area { y: y + 2, height: 7, ..self.area(x, y, has_label) }.inset(1, 0));
    }

    /// The place it is drawn in, from the same corner.
    pub(crate) fn area(&self, x: i32, y: i32, has_label: bool) -> Area {
        Area::new(x - 2, y, 4 + if has_label { self.width() } else { self.mark_width() }, ROW)
    }

    pub(crate) const fn mark_width(&self) -> i32 {
        self.mark().width()
    }
}

/// How much of a long name went by, in the place of what waits for all of it: a line over the dots that are still to
/// come. It does not look like a [`Progress`](crate::Progress), because no work goes on.
pub(crate) fn draw_wait(canvas: &mut Canvas<'_>, place: Area) {
    if let Some(percent) = canvas.frame.said.name_passed {
        let y = place.y + place.height / 2;
        let done = place.width * i32::from(percent.min(100)) / 100;
        canvas.fill(Area::new(place.x, y - 1, done, 3), Ink::Dark);
        (done + 1..place.width).step_by(3).for_each(|x| canvas.dot(place.x + x, y, Ink::Dark));
    }
}

/// The strip at the end of a screen: what OK does and, when it does more than go back, what Back does.
pub(crate) struct Foot<'a> {
    pub action: Option<Action<'a>>,
    pub back: Option<&'a str>,
    /// What Down opens.
    pub more: Option<&'a str>,
    pub left: Option<Action<'a>>,
    pub right: Option<Action<'a>>,
    /// What a held OK does, beside what a press of it does.
    pub held: Option<Action<'a>>,
    /// What became of the last press, or why there is nothing on OK. In portrait the content has room for it.
    pub state: &'a str,
    /// A list needs the dot that the line over it takes.
    pub has_rule: bool,
    /// Where there is an action on one row and none on another, its place stays, so that the list does not jump.
    pub keeps_place: bool,
}

/// From the arrow of what Down opens to its word.
const ARROW: i32 = 8;
/// The same for Right, whose arrow is not as wide.
const NARROW_ARROW: i32 = 7;
/// What the arrow of Right takes beside the mark of Back, when both keys do the same.
const BESIDE: i32 = 7;

impl<'a> Foot<'a> {
    /// Where the words start upright. Each key has a line of its own there, and all of them are one block in the
    /// middle: the marks in a column, and the words in the next one.
    fn words_at(&self, width: i32) -> i32 {
        let of = |action: Action<'a>| (action.mark_width() + 3, action.label);
        let beside = |action: Action<'a>| (NARROW_ARROW, action.label);
        let lines = [
            self.back.map(|back| (self.back_marks(), back)),
            self.more.map(|more| (ARROW, more)),
            self.left.map(beside),
            self.right.filter(|_| !self.shares_a_word()).map(beside),
            self.action.map(of),
            self.held.map(of),
        ];
        let marks = lines.iter().flatten().map(|(mark, _)| *mark).max().unwrap_or(0);
        let words = lines.iter().flatten().map(|(_, words)| Weight::Regular.width(words)).max().unwrap_or(0);
        ((width - marks - words) / 2).max(0) + marks
    }

    /// What the mark of Back takes, with that of Right when both do the same.
    fn back_marks(&self) -> i32 {
        Icon::BACK.width() + 3 + if self.shares_a_word() { BESIDE } else { 0 }
    }

    /// Whether Right does what Back does, so that one word is enough for both.
    fn shares_a_word(&self) -> bool {
        self.right.is_some_and(|right| !right.is_guarded() && self.back == Some(right.label))
    }

    pub fn height(&self, canvas: &Canvas<'_>) -> i32 {
        let has_action = self.action.is_some() || self.keeps_place;
        let has_right = self.right.is_some() && !self.shares_a_word();
        let words = [self.back.is_some(), self.more.is_some(), self.left.is_some(), has_right];
        let lines = words.into_iter().chain([has_action, self.held.is_some()]).map(i32::from).sum();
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
        let actions = [self.action, self.left, self.right, self.held];
        let canvas = &mut canvas.plain_if(actions.into_iter().flatten().any(|action| action.is_guarded()));
        let (portrait, width, bottom) = (canvas.is_portrait(), canvas.width(), canvas.height() - ROW);
        if self.has_rule {
            canvas.rule(0);
        }
        let words_at = self.words_at(width);
        let (mut left, mut top) = (2, if portrait { 1 } else { bottom });
        // Where OK has to end.
        let mut end = width;
        if let Some(back) = self.back {
            let marks = self.back_marks();
            let total = marks + Weight::Regular.width(back);
            let x = if portrait { words_at - marks } else { left };
            canvas.draw(&Icon::BACK, x, top + 2);
            if self.shares_a_word() {
                canvas.draw_arrow_as(&GO, Key::Right, x + Icon::BACK.width() + 3, top + 2, None);
            }
            canvas.write(back, x + marks, top + 2, Align::Left, Weight::Regular);
            (left, top) = if portrait { (left, top + ROW) } else { (x + total + 6, top) };
        }
        if let Some(more) = self.more {
            let total = ARROW + Weight::Regular.width(more);
            let x = if portrait { words_at - ARROW } else { left };
            canvas.draw_arrow(Key::Down, x, top + 4, None);
            canvas.write(more, x + ARROW, top + 2, Align::Left, Weight::Regular);
            (left, top) = if portrait { (left, top + ROW) } else { (x + total + 6, top) };
        }
        let right = self.right.filter(|_| !self.shares_a_word()).map(|right| (Key::Right, right, &GO, &EARLY_GO));
        let sides = self.left.map(|left| (Key::Left, left, &GO_LEFT, &EARLY_GO_LEFT)).into_iter().chain(right);
        for (key, action, arrow, early) in sides {
            let total = NARROW_ARROW + Weight::Regular.width(action.label);
            // Three answers are where their keys are: OK is between the two.
            let is_far = !portrait && self.left.is_some() && key == Key::Right;
            let x = match (portrait, is_far) {
                (true, _) => words_at - NARROW_ARROW,
                (_, true) => width - total - 2,
                (_, false) => left,
            };
            canvas.need_words(action.label);
            // Nobody sees that an arrow has to be held.
            if action.takes != Takes::Press {
                canvas.worsen(Fit::Broken);
            }
            let does = action.is_guarded().then_some(Aside { action, is_for_value: true, repeats: false });
            let arrow = if canvas.is_too_early(key, &action) { early } else { arrow };
            canvas.draw_arrow_as(arrow, key, x, top + 2, does);
            if does.is_none() || canvas.frame.said.can_offer_hold() {
                canvas.write(action.label, x + NARROW_ARROW, top + 2, Align::Left, Weight::Regular);
                canvas.press_in(key, &action, Area::new(x - 2, top, total + 4, ROW));
            } else if !portrait || self.action.is_none_or(|action| !action.is_guarded()) {
                // In portrait the line of OK is under it, and both wait for the same name.
                draw_wait(canvas, Area::new(x, top + 2, total, 7));
            }
            if is_far {
                end = x - 4;
            } else {
                (left, top) = if portrait { (left, top + ROW) } else { (x + total + 6, top) };
            }
        }
        if !portrait && !self.state.is_empty() {
            canvas.write(self.state, left, top + 2, Align::Left, Weight::Regular);
            left += Weight::Regular.width(self.state) + 4;
        }
        // Side by side in landscape, and one over the other in portrait: the press is always the first.
        let held = self.held.map_or(0, |held| held.width() + 2);
        let needed = match (&self.action, portrait) {
            (Some(action), true) => {
                let words = [Some(action.label), self.held.map(|held| held.label)].into_iter().flatten();
                words_at + words.map(|words| Weight::Regular.width(words)).max().unwrap_or(0) + 1
            }
            (Some(action), false) => left + action.width() + 2 + if held > 0 { held + 4 } else { 0 },
            (None, _) => 0,
        };
        if needed > if portrait { width } else { end } {
            canvas.worsen(Fit::Broken);
        }
        if let Some(held) = &self.held {
            let x = if portrait { words_at - held.mark_width() - 3 } else { width - held.width() - 2 };
            if canvas.offer(held, true) {
                held.draw(canvas, x, bottom, true);
                held.fill(canvas, x, bottom, true);
            } else {
                held.draw_wait(canvas, x, bottom, true);
            }
        }
        if let Some(action) = &self.action {
            let (right, bottom) = match (held, portrait) {
                (0, false) => (end, bottom),
                (0, true) => (width, bottom),
                (_, true) => (width, bottom - ROW),
                (held, false) => (width - held - 4, bottom),
            };
            let x = match (portrait, self.left) {
                (true, _) => words_at - action.mark_width() - 3,
                (_, Some(_)) => ((width - action.width()) / 2).clamp(left, (right - action.width() - 2).max(left)),
                (_, None) => right - action.width() - 2,
            };
            canvas.hold_ok(action.area(x, bottom, true));
            if canvas.offer(action, false) {
                action.draw(canvas, x, bottom, true);
                action.fill(canvas, x, bottom, true);
                canvas.press_in(Key::Ok, action, action.area(x, bottom, true));
            } else {
                action.draw_wait(canvas, x, bottom, true);
            }
        }
    }
}
