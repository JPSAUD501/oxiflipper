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

    /// Makes OK do it, and draws it here with its word. `is_held` is for what a held OK does beside what a press of it does.
    fn draw_offered(&self, canvas: &mut Canvas<'_>, x: i32, y: i32, is_held: bool) {
        if !canvas.offer(self, is_held) {
            return self.draw_wait(canvas, x, y, true);
        }
        self.draw(canvas, x, y, true);
        self.fill(canvas, x, y, true);
        if !is_held {
            canvas.press_in(Key::Ok, self, self.area(x, y, true));
        }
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

/// What the keys do at the end of a screen, from the top of an upright one down. Only the last two are for OK.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Line {
    /// What Back does, when it does more than go back.
    Back,
    /// What Down opens.
    More,
    Left,
    Right,
    Ok,
    /// What a held OK does, beside what a press of it does.
    Held,
}

/// The strip at the end of a screen: what OK does and, when it does more than go back, what Back does.
pub(crate) struct Foot<'a> {
    acts: [Option<Action<'a>>; 6],
    /// Right does what Back does, so one word is enough for both.
    is_shared: bool,
    /// What became of the last press, or why there is nothing on OK. In portrait the content has room for it.
    state: &'a str,
    /// A list needs the dot that the line over it takes.
    has_rule: bool,
}

/// From the arrow of what Down opens to its word.
const ARROW: i32 = 8;
/// The same for Left and Right, whose arrow is not as wide. It is also what the one of Right takes beside the mark of Back.
const NARROW_ARROW: i32 = 7;

impl<'a> Foot<'a> {
    /// What each key does, in the order of [`Line`].
    pub fn new(mut acts: [Option<Action<'a>>; 6], state: &'a str, has_rule: bool) -> Self {
        let (back, right) = (acts[Line::Back as usize], &mut acts[Line::Right as usize]);
        let is_same =
            |right: &mut Action<'a>| !right.is_guarded() && back.is_some_and(|back| back.label == right.label);
        let is_shared = right.take_if(is_same).is_some();
        Self { acts, is_shared, state, has_rule }
    }

    const fn act(&self, line: Line) -> Option<&Action<'a>> {
        self.acts[line as usize].as_ref()
    }

    fn lines(&self) -> impl Iterator<Item = (Line, &Action<'a>)> {
        use Line::{Back, Held, Left, More, Ok, Right};
        [Back, More, Left, Right, Ok, Held].iter().filter_map(|line| Some((*line, self.act(*line)?)))
    }

    /// What is before the word in this line.
    fn mark_width(&self, line: Line, act: &Action<'_>) -> i32 {
        match line {
            Line::Back => Icon::BACK.width() + 3 + if self.is_shared { NARROW_ARROW } else { 0 },
            Line::More => ARROW,
            Line::Left | Line::Right => NARROW_ARROW,
            Line::Ok | Line::Held => act.mark_width() + 3,
        }
    }

    /// Where there is an action on one row and none on another, `keeps_place` is for its place to stay, so that the list
    /// does not jump.
    pub fn height(&self, portrait: bool, keeps_place: bool) -> i32 {
        let lines = self.lines().count() as i32 + i32::from(keeps_place && self.act(Line::Ok).is_none());
        match lines {
            0 if portrait || self.state.is_empty() => 0,
            _ if portrait => 1 + lines * ROW,
            _ => i32::from(self.has_rule) + ROW,
        }
    }

    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        if canvas.height() == 0 {
            return;
        }
        let canvas = &mut canvas.plain_if(self.lines().any(|(_, act)| act.is_guarded()));
        let (portrait, width, bottom) = (canvas.is_portrait(), canvas.width(), canvas.height() - ROW);
        if self.has_rule {
            canvas.rule(0);
        }
        // Upright each key has a line of its own, and all of them are one block in the middle: the marks in a column, and
        // the words in the next one.
        let (mut marks, mut words) = (0, 0);
        for (line, act) in self.lines() {
            marks = marks.max(self.mark_width(line, act));
            words = words.max(Weight::Regular.width(act.label));
        }
        let words_at = ((width - marks - words) / 2).max(0) + marks;
        // `end` is where OK has to end.
        let (mut left, mut top, mut end) = (2, if portrait { 1 } else { bottom }, width);
        for (line, act) in self.lines().take_while(|(line, _)| !matches!(line, Line::Ok | Line::Held)) {
            let mark = self.mark_width(line, act);
            let total = mark + Weight::Regular.width(act.label);
            // Three answers are where their keys are: OK is between the two.
            let is_far = !portrait && line == Line::Right && self.act(Line::Left).is_some();
            let x = match (portrait, is_far) {
                (true, _) => words_at - mark,
                (_, true) => width - total - 2,
                (_, false) => left,
            };
            if self.draw_key(canvas, line, act, x, top + 2) {
                canvas.write(act.label, x + mark, top + 2, Align::Left, Weight::Regular);
                let key = if line == Line::Left { Key::Left } else { Key::Right };
                canvas.press_in(key, act, Area::new(x - 2, top, total + 4, ROW));
            } else if !portrait || !self.act(Line::Ok).is_some_and(Action::is_guarded) {
                // In portrait the line of OK is under it, and both wait for the same name.
                draw_wait(canvas, Area::new(x, top + 2, total, 7));
            }
            if is_far {
                end = x - 4;
            } else if portrait {
                top += ROW;
            } else {
                left = x + total + 6;
            }
        }
        if !portrait && !self.state.is_empty() {
            canvas.write(self.state, left, top + 2, Align::Left, Weight::Regular);
            left += Weight::Regular.width(self.state) + 4;
        }
        // Side by side in landscape, and one over the other in portrait: the press is always the first.
        let held = self.act(Line::Held).map_or(0, |held| held.width() + 4);
        if let Some(act) = self.act(Line::Ok) {
            let is_over = if portrait {
                let held = self.act(Line::Held).map_or(0, |held| Weight::Regular.width(held.label));
                words_at + held.max(Weight::Regular.width(act.label)) + 1 > width
            } else {
                left + act.width() + 2 + if held > 0 { held + 2 } else { 0 } > end
            };
            if is_over {
                canvas.worsen(Fit::Broken);
            }
        }
        if let Some(act) = self.act(Line::Held) {
            let x = if portrait { words_at - act.mark_width() - 3 } else { width - held + 2 };
            act.draw_offered(canvas, x, bottom, true);
        }
        if let Some(act) = self.act(Line::Ok) {
            let right = if held > 0 { width - held - 2 } else { end } - act.width() - 2;
            let x = match (portrait, self.act(Line::Left)) {
                (true, _) => words_at - act.mark_width() - 3,
                (_, Some(_)) => ((width - act.width()) / 2).clamp(left, right.max(left)),
                (_, None) => right,
            };
            let y = if portrait && held > 0 { bottom - ROW } else { bottom };
            canvas.hold_ok(act.area(x, y, true));
            act.draw_offered(canvas, x, y, false);
        }
    }

    /// The mark of a key that is not OK. Says whether its word can come after it.
    fn draw_key(&self, canvas: &mut Canvas<'_>, line: Line, act: &Action<'_>, x: i32, y: i32) -> bool {
        let (key, arrow, early) = match line {
            Line::Back => {
                canvas.draw(&Icon::BACK, x, y);
                if self.is_shared {
                    canvas.draw_arrow_as(&GO, Key::Right, x + Icon::BACK.width() + 3, y, None);
                }
                return true;
            }
            Line::Left => (Key::Left, &GO_LEFT, &EARLY_GO_LEFT),
            Line::Right => (Key::Right, &GO, &EARLY_GO),
            _ => {
                canvas.draw_arrow(Key::Down, x, y + 2, None);
                return true;
            }
        };
        canvas.need_words(act.label);
        // Nobody sees that an arrow has to be held.
        if act.takes != Takes::Press {
            canvas.worsen(Fit::Broken);
        }
        let does = act.is_guarded().then_some(Aside { action: *act, is_for_value: true, repeats: false });
        let is_clear = does.is_none();
        let arrow = if canvas.is_too_early(key, act) { early } else { arrow };
        canvas.draw_arrow_as(arrow, key, x, y, does.as_ref());
        is_clear || canvas.frame.said.can_offer_hold()
    }
}
