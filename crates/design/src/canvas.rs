// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;

use crate::{
    action::{Action, Aside},
    drawing::Drawing,
    frame::{Fit, Frame, HEIGHT, Ink, NamesRead, WIDTH, digest},
    glide::Trail,
    keys::{Key, Turn},
    letters::Weight,
    list::{EARLY_LEFT, EARLY_RIGHT, TO_DOWN, TO_LEFT, TO_RIGHT, TO_UP},
    passage::Stage,
    scene::Past,
};

/// A rectangle, in dots.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Area {
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self { x, y, width, height }
    }

    pub const fn right(self) -> i32 {
        self.x + self.width
    }

    pub const fn bottom(self) -> i32 {
        self.y + self.height
    }

    /// Takes this many rows off the top, and keeps the rest.
    pub fn take_top(&mut self, rows: i32) -> Self {
        let taken = Self { height: rows.min(self.height), ..*self };
        self.y += taken.height;
        self.height -= taken.height;
        taken
    }

    pub fn take_bottom(&mut self, rows: i32) -> Self {
        let height = rows.min(self.height);
        self.height -= height;
        Self { y: self.bottom(), height, ..*self }
    }

    pub fn take_left(&mut self, columns: i32) -> Self {
        let taken = Self { width: columns.min(self.width), ..*self };
        self.x += taken.width;
        self.width -= taken.width;
        taken
    }

    pub fn take_right(&mut self, columns: i32) -> Self {
        let width = columns.min(self.width);
        self.width -= width;
        Self { x: self.right(), width, ..*self }
    }

    /// The same rectangle with this many dots less on each side.
    pub const fn inset(self, columns: i32, rows: i32) -> Self {
        Self::new(self.x + columns, self.y + rows, self.width - 2 * columns, self.height - 2 * rows)
    }

    const fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }

    fn common(self, other: Self) -> Self {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let (right, bottom) = (self.right().min(other.right()), self.bottom().min(other.bottom()));
        Self::new(x, y, (right - x).max(0), (bottom - y).max(0))
    }

    /// Where a thing of this size sits in the middle.
    pub const fn center(self, width: i32, height: i32) -> Self {
        Self::new(self.x + (self.width - width) / 2, self.y + (self.height - height) / 2, width, height)
    }
}

/// How much moves. The person sets it.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Stays)]
pub enum Motion {
    /// Everything that says something by it.
    Full,
    /// Only what goes on or takes long. One picture is there, and then the next one is. A picture that nobody sees on a
    /// display, as in a test, is drawn so.
    #[default]
    Less,
}

/// The time, as a picture needs it. All in milliseconds.
#[derive(Clone, Copy, Default)]
pub struct Moment {
    pub now: u32,
    /// How long ago the screen, or what is selected on it, changed. Everything that moves starts from here.
    pub age: u32,
    /// How long after that the names on the picture came, when something brought them by itself.
    pub name_late: u32,
    /// For how long OK is down, on its way to a hold.
    pub ok_down_for: u32,
    /// The long names that the person already read: see [`Frame::names_read`]. They rest at their end from the start.
    pub names_read: NamesRead,
    /// Whoever looks reads all of a name at once, as a program does. None has to go by first.
    pub reads_all: bool,
    /// The mark of a held action is away for now. It blinks when a person only tapped OK.
    pub hides_hold: bool,
    /// What an [`Action::commits`] does is not there yet, because nobody had the time to read what it is about. For
    /// each key, in the order of [`Key`].
    pub too_early: [bool; 6],
    /// The key that is down for what is done as it comes up.
    pub armed: Option<Key>,
    pub motion: Motion,
    /// What the picture before this one showed, so that an end comes out of what went on: see [`Frame::past`].
    pub past: Past,
}

/// A part of the picture. It starts at 0, 0 whatever part it is, and nothing drawn on it leaves it.
pub struct Canvas<'f> {
    frame: &'f mut Frame,
    turn: Turn,
    moment: Moment,
    /// Where it is on the display. It may go past `visible`.
    part: Area,
    visible: Area,
    /// Where things were. A picture at rest has none.
    trail: Option<&'f mut Trail>,
    /// See [`Self::again`].
    is_again: bool,
}

/// All of the picture, as the person sees it.
const fn whole(turn: Turn) -> Area {
    match turn {
        Turn::Landscape | Turn::LeftHanded => Area::new(0, 0, WIDTH as i32, HEIGHT as i32),
        Turn::Portrait => Area::new(0, 0, HEIGHT as i32, WIDTH as i32),
    }
}

/// From a place in the picture to the same place on the display as it is built.
const fn turned(turn: Turn, x: usize, y: usize) -> (usize, usize) {
    match turn {
        Turn::Landscape => (x, y),
        Turn::LeftHanded => (WIDTH - 1 - x, HEIGHT - 1 - y),
        Turn::Portrait => (y, HEIGHT - 1 - x),
    }
}

impl<'f> Canvas<'f> {
    pub fn new(frame: &'f mut Frame, turn: Turn, moment: Moment) -> Self {
        let whole = whole(turn);
        Self { frame, turn, moment, part: whole, visible: whole, trail: None, is_again: false }
    }

    /// For a picture that shows how things get from where they were to where they are now.
    pub fn with_trail(self, trail: &'f mut Trail) -> Self {
        Self { trail: Some(trail), ..self }
    }

    pub fn part(&mut self, area: Area) -> Canvas<'_> {
        let part = Area { x: self.part.x + area.x, y: self.part.y + area.y, ..area };
        Canvas {
            frame: self.frame,
            turn: self.turn,
            moment: self.moment,
            part,
            visible: self.visible.common(part),
            trail: self.trail.as_deref_mut(),
            is_again: self.is_again,
        }
    }

    /// All of the display, as whoever holds it upright sees it, however it is held now. For what only has that shape:
    /// see [`Turn::upright`] for its keys.
    pub fn upright(&mut self) -> Canvas<'_> {
        let canvas = Canvas::new(self.frame, Turn::Portrait, self.moment);
        Canvas { trail: self.trail.as_deref_mut(), is_again: self.is_again, ..canvas }
    }

    pub(crate) fn trail(&mut self) -> Option<&mut Trail> {
        self.trail.as_deref_mut()
    }

    pub(crate) const fn is_again(&self) -> bool {
        self.is_again
    }

    /// Clears this area and draws what is there once more, somewhere on its way. Only its dots count. What the picture
    /// says and what the keys do on it is known from drawing it at rest, before this.
    pub(crate) fn again(&mut self, area: Area, draw: impl FnOnce(&mut Canvas<'_>)) {
        let said = self.frame.said();
        let place = self.placed(area);
        let mut canvas = self.part(self.area());
        (canvas.visible, canvas.is_again) = (canvas.visible.common(place), true);
        canvas.fill(area, Ink::Clear);
        draw(&mut canvas);
        self.frame.say(said);
    }

    /// The same area in the whole picture.
    pub(crate) const fn placed(&self, area: Area) -> Area {
        Area { x: self.part.x + area.x, y: self.part.y + area.y, ..area }
    }

    /// The same area of the whole picture in this part.
    pub(crate) const fn in_part(&self, area: Area) -> Area {
        Area { x: area.x - self.part.x, y: area.y - self.part.y, ..area }
    }

    pub const fn area(&self) -> Area {
        Area::new(0, 0, self.part.width, self.part.height)
    }

    pub const fn width(&self) -> i32 {
        self.part.width
    }

    pub const fn height(&self) -> i32 {
        self.part.height
    }

    pub const fn turn(&self) -> Turn {
        self.turn
    }

    pub const fn moment(&self) -> Moment {
        self.moment
    }

    /// Whether the display is taller than it is wide, whatever the size of this part.
    pub const fn is_portrait(&self) -> bool {
        matches!(self.turn, Turn::Portrait)
    }

    pub fn dot(&mut self, x: i32, y: i32, ink: Ink) {
        let (x, y) = (self.part.x + x, self.part.y + y);
        if let Some((x, y)) = self.on_display(x, y) {
            self.frame.dot(x, y, ink);
        }
    }

    /// A dot of a letter. One that is lost, or that falls on something dark, breaks the picture.
    pub(crate) fn letter_dot(&mut self, x: i32, y: i32) {
        match self.on_display(self.part.x + x, self.part.y + y) {
            Some((x, y)) if !self.frame.is_dark(x, y) => self.frame.dot(x, y, Ink::Dark),
            _ => self.worsen(Fit::Broken),
        }
    }

    pub(crate) fn worsen(&mut self, fit: Fit) {
        // What is on its way is cut by an edge, and lies over other things.
        if !self.is_again {
            self.frame.worsen(fit);
        }
    }

    /// What OK acts on is only named in part, so nothing that takes a held key is offered.
    pub(crate) const fn cut_name(&mut self) {
        self.frame.cut_name();
    }

    /// The same, for as long as it goes by. This much of it did, from 0 to 100.
    pub(crate) fn pass_name(&mut self, percent: u8) {
        self.frame.pass_name(percent);
    }

    pub(crate) const fn name_passed(&self) -> Option<u8> {
        self.frame.name_passed()
    }

    /// The title, which says which screen this is.
    pub(crate) fn name_screen(&mut self, title: &str) {
        self.frame.name_screen(title);
        let title = self.frame.title();
        self.trail().into_iter().for_each(|trail| trail.name_screen(title));
    }

    /// A name that has to be told apart before OK does anything.
    pub(crate) fn add_name(&mut self, name: &str) {
        self.frame.add_name(name);
    }

    /// Something here looks different after this many milliseconds, whatever happens: see [`Frame::next_in`]. Whoever
    /// draws by the time of the [`Moment`] says so for as long as it goes on, because nothing else brings the next picture.
    pub fn moves(&mut self, every: u32) {
        self.frame.moves(every);
    }

    /// What is shown here, for the next picture.
    pub(crate) const fn pass_on(&mut self, past: Past) {
        self.frame.pass_on(past);
    }

    /// All of a long name went by.
    pub(crate) fn finish_name(&mut self, name: &str) {
        self.frame.finish_name(digest(0, name));
    }

    /// Whether it did before, on another screen of the same thing.
    pub(crate) fn is_name_read(&self, name: &str) -> bool {
        self.moment.reads_all || self.moment.names_read.has(digest(0, name))
    }

    /// What OK acts on, whose name is drawn here.
    pub(crate) fn aim(&mut self, target: &str) {
        self.frame.aim(target);
    }

    /// The same, for a [`Name`](crate::Name).
    pub(crate) fn aim_at_name(&mut self, name: &str) {
        self.frame.aim_at_name(name);
    }

    /// A value that is drawn here, and that OK sends or acts on. It may change by itself.
    pub(crate) fn aim_with(&mut self, value: &str) {
        self.frame.aim_with(value);
    }

    /// The same, for words that are ours.
    pub(crate) fn aim_with_words(&mut self, words: &str) {
        self.need_clear(words);
        self.aim_with(words);
    }

    /// For words that are ours. What came from somewhere else is a [`Name`](crate::Name) or the value of a
    /// [`Fact`](crate::Fact) of [`Details`](crate::Details), which tell apart letters that we do not have and spaces
    /// that nobody would see. Here nothing does, so a picture where OK needs them is broken.
    pub(crate) fn need_clear(&mut self, words: &str) {
        let is_clear = words.is_empty() || words.split([' ', '\n']).all(|word| !word.is_empty());
        if !is_clear || words.chars().any(|letter| !matches!(letter, ' ' | '\n') && !Weight::Regular.has(letter)) {
            self.frame.blur_words();
        }
    }

    /// OK answers or types here: see [`Frame::is_answered`].
    pub(crate) fn answer(&mut self) {
        self.frame.answer();
    }

    /// Makes OK do this, and says whether it does, so that its mark is not drawn if not. Draw everything else first:
    /// what comes later can only take it back. Without words that can be read nobody knows what it does.
    pub(crate) fn offer(&mut self, action: &Action<'_>) -> bool {
        self.need_words(action.label);
        let is_safe = !action.is_guarded() || self.can_offer_hold();
        if is_safe {
            self.frame.offer(action);
        } else {
            self.frame.wait_for(action);
        }
        is_safe
    }

    /// The same for what a held OK does, beside what a press of it does.
    pub(crate) fn offer_held(&mut self, action: &Action<'_>) -> bool {
        self.need_words(action.label);
        let is_safe = self.can_offer_hold();
        if is_safe {
            self.frame.offer_held(action);
        } else {
            self.frame.wait_for_held();
        }
        is_safe
    }

    /// For a [`Content::Drawing`](crate::Content::Drawing) whose four arrows each do one thing with a press and another
    /// one when they are held, as OK does: see [`Frame::holds_arrows`].
    pub fn hold_arrows(&mut self) {
        self.frame.hold_arrows();
    }

    /// For the words of a key: there have to be some, and all of them can be read.
    pub(crate) fn need_words(&mut self, words: &str) {
        let is_read = |letter: char| letter == ' ' || Weight::Regular.has(letter);
        if words.trim().is_empty() || !words.chars().all(is_read) {
            self.worsen(Fit::Broken);
        }
    }

    /// The arrow of a key that does something at once. `does` is for one that acts on something, as an
    /// [`Action::sends`] or an [`Action::commits`] does. While nobody can tell on what, there is no such arrow.
    pub(crate) fn draw_arrow(&mut self, key: Key, x: i32, y: i32, does: Option<Aside<'_>>) {
        let is_early = does.is_some_and(|does| self.is_too_early(key, &does.action));
        let drawing = match key {
            // Nothing that these do `commits`.
            Key::Up => &TO_UP,
            Key::Down => &TO_DOWN,
            Key::Left if is_early => &EARLY_LEFT,
            Key::Right if is_early => &EARLY_RIGHT,
            Key::Left => &TO_LEFT,
            Key::Right => &TO_RIGHT,
            Key::Ok | Key::Back => return,
        };
        self.draw_arrow_as(drawing, key, x, y, does);
    }

    pub(crate) fn draw_arrow_as(&mut self, drawing: &Drawing<'_>, key: Key, x: i32, y: i32, does: Option<Aside<'_>>) {
        let place = Area::new(self.part.x + x, self.part.y + y, drawing.width(), drawing.height());
        if place.common(self.visible) != place {
            return self.worsen(Fit::Broken);
        }
        if let Some(does) = does {
            self.frame.add_arrow(key, does);
            if !self.can_offer_hold() {
                return;
            }
        }
        self.draw(drawing, x, y);
    }

    /// For keys that do something without an arrow of their own, as those beside a switch.
    pub(crate) fn act_aside(&mut self, keys: [Key; 2], does: Option<Aside<'_>>) {
        for (key, does) in keys.into_iter().zip([does; 2]) {
            if let Some(does) = does {
                self.frame.add_arrow(key, does);
            }
        }
    }

    /// Whether this key does not do it yet: see [`Moment::too_early`].
    pub(crate) const fn is_too_early(&self, key: Key, action: &Action<'_>) -> bool {
        action.commits && self.moment.too_early[key as usize]
    }

    /// Shows that the finger is on the key that does this. It is done as the key comes up, and there is still a way
    /// out.
    pub(crate) fn press_in(&mut self, key: Key, action: &Action<'_>, area: Area) {
        if action.commits && self.moment.armed == Some(key) {
            self.select(area);
        }
    }

    /// The same for a part of the selected row, all but the edge around it. Give it before the row is turned over. The
    /// tails of the letters are on the lower edge, so it leaves a dot free on each side of them, or a "g" would be a
    /// "q".
    pub(crate) fn press_row_in(&mut self, key: Key, action: &Action<'_>, area: Area) {
        if !action.commits || self.moment.armed != Some(key) {
            return;
        }
        self.select(area);
        let edge = area.bottom();
        let (mut before, mut is_tail) = (false, self.is_dark(area.x, edge));
        for x in area.x..area.right().min(self.width()) {
            let after = self.is_dark(x + 1, edge);
            if before || is_tail || after {
                self.dot(x, edge, Ink::Flip);
            }
            (before, is_tail) = (is_tail, after);
        }
    }

    /// Whether the picture so far is whole enough for an action that takes a held key.
    pub(crate) fn can_offer_hold(&self) -> bool {
        self.frame.can_offer_hold()
    }

    /// The place on the display, when it is in sight.
    fn on_display(&self, x: i32, y: i32) -> Option<(usize, usize)> {
        if !self.visible.contains(x, y) {
            return None;
        }
        Some(turned(self.turn, x as usize, y as usize))
    }

    /// The nearest place on the display, also for what is out of sight.
    pub(crate) fn nearest(&self, x: i32, y: i32) -> (i32, i32) {
        let whole = whole(self.turn);
        let at = |at: i32, most: i32| at.clamp(0, most - 1) as usize;
        let (x, y) = turned(self.turn, at(self.part.x + x, whole.width), at(self.part.y + y, whole.height));
        (x as i32, y as i32)
    }

    pub(crate) const fn stage(&mut self) -> &mut Stage {
        self.frame.stage_mut()
    }

    /// Also just outside of this part.
    pub(crate) fn is_dark(&self, x: i32, y: i32) -> bool {
        let (x, y) = (self.part.x + x, self.part.y + y);
        whole(self.turn).contains(x, y) && {
            let (column, row) = turned(self.turn, x as usize, y as usize);
            self.frame.is_dark(column, row)
        }
    }

    pub fn fill(&mut self, area: Area, ink: Ink) {
        // Only what is in sight, so that a wrong size costs nothing.
        let visible = Area { x: self.visible.x - self.part.x, y: self.visible.y - self.part.y, ..self.visible };
        let area = area.common(visible);
        for y in area.y..area.bottom() {
            for x in area.x..area.right() {
                self.dot(x, y, ink);
            }
        }
    }

    /// Turns dark and clear around, leaving the four corner dots. It is what "selected" looks like.
    pub fn select(&mut self, area: Area) {
        self.focus(area);
        self.turn_over(area);
    }

    /// The same for what is not the thing itself, such as how long its key was held.
    pub(crate) fn turn_over(&mut self, area: Area) {
        if area.width > 0 && area.height > 0 {
            self.fill(Area::new(area.x + 1, area.y, area.width - 2, 1), Ink::Flip);
            self.fill(Area::new(area.x, area.y + 1, area.width, area.height - 2), Ink::Flip);
            self.fill(Area::new(area.x + 1, area.bottom() - 1, area.width - 2, 1), Ink::Flip);
        }
    }

    /// A line around the area, without its corner dots. The picture is broken when it is not whole in sight.
    pub fn outline(&mut self, area: Area) {
        let place = Area { x: self.part.x + area.x, y: self.part.y + area.y, ..area };
        if place.common(self.visible) != place {
            self.worsen(Fit::Broken);
        }
        self.fill(Area::new(area.x + 1, area.y, area.width - 2, 1), Ink::Dark);
        self.fill(Area::new(area.x + 1, area.bottom() - 1, area.width - 2, 1), Ink::Dark);
        self.fill(Area::new(area.x, area.y + 1, 1, area.height - 2), Ink::Dark);
        self.fill(Area::new(area.right() - 1, area.y + 1, 1, area.height - 2), Ink::Dark);
    }

    /// A dotted line across, one dot tall. It leaves out the dots that would touch the tail of a letter over it.
    pub fn rule(&mut self, y: i32) {
        for x in (0..self.part.width).step_by(2) {
            if !(x - 1..=x + 1).any(|x| self.is_dark(x, y - 1)) {
                self.dot(x, y, Ink::Dark);
            }
        }
    }

    pub fn draw(&mut self, drawing: &Drawing<'_>, x: i32, y: i32) {
        for (column, row) in drawing.dots() {
            self.dot(x + column, y + row, Ink::Dark);
        }
    }

    /// The drawing at twice its size, with its stairs smoothed.
    pub fn draw_large(&mut self, drawing: &Drawing<'_>, x: i32, y: i32) {
        for row in 0..drawing.height() {
            for column in 0..drawing.width() {
                let at = |dx, dy| drawing.is_dark(column + dx, row + dy);
                let (up, down, left, right) = (at(0, -1), at(0, 1), at(-1, 0), at(1, 0));
                let corner = |a: bool, b: bool| if a == b && up != down && left != right { a } else { at(0, 0) };
                let corners = [(0, 0, left, up), (1, 0, right, up), (0, 1, left, down), (1, 1, right, down)];
                for (dx, dy, a, b) in corners {
                    if corner(a, b) {
                        self.dot(x + 2 * column + dx, y + 2 * row + dy, Ink::Dark);
                    }
                }
            }
        }
    }
}
