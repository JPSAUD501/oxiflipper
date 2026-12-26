// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

use crate::{
    action::{Action, Aside},
    drawing::Drawing,
    frame::{Fit, Frame, HEIGHT, Ink, NamesRead, WIDTH},
    keys::{Key, Turn},
    letters::Weight,
    list::{EARLY_LEFT, EARLY_RIGHT, TO_DOWN, TO_LEFT, TO_RIGHT, TO_UP},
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
}

/// A part of the picture. It starts at 0, 0 whatever part it is, and nothing drawn on it leaves it.
pub struct Canvas<'f> {
    frame: &'f mut Frame,
    turn: Turn,
    moment: Moment,
    /// Where it is on the display. It may go past `visible`.
    part: Area,
    visible: Area,
}

/// All of the picture, as the person sees it.
const fn whole(turn: Turn) -> Area {
    match turn {
        Turn::Landscape | Turn::LeftHanded => Area::new(0, 0, WIDTH as i32, HEIGHT as i32),
        Turn::Portrait => Area::new(0, 0, HEIGHT as i32, WIDTH as i32),
    }
}

/// Which way dots go, as the person sees them.
#[derive(Clone, Copy)]
enum Way {
    Down,
    Across,
}

/// From a place in the picture to the same place on the display as it is built.
const fn turned(turn: Turn, x: usize, y: usize) -> (usize, usize) {
    match turn {
        Turn::Landscape => (x, y),
        Turn::LeftHanded => (WIDTH - 1 - x, HEIGHT - 1 - y),
        Turn::Portrait => (y, HEIGHT - 1 - x),
    }
}

/// The first 16 of these dots, each with a clear one after it.
const fn apart(dots: u32) -> u32 {
    let dots = (dots & 0xff00) << 8 | dots & 0xff;
    let dots = (dots << 4 | dots) & 0x0f0f_0f0f;
    let dots = (dots << 2 | dots) & 0x3333_3333;
    (dots << 1 | dots) & 0x5555_5555
}

impl<'f> Canvas<'f> {
    pub fn new(frame: &'f mut Frame, turn: Turn, moment: Moment) -> Self {
        let whole = whole(turn);
        Self { frame, turn, moment, part: whole, visible: whole }
    }

    pub fn part(&mut self, area: Area) -> Canvas<'_> {
        let part = Area { x: self.part.x + area.x, y: self.part.y + area.y, ..area };
        Canvas { frame: self.frame, turn: self.turn, moment: self.moment, part, visible: self.visible.common(part) }
    }

    /// All of the display, as whoever holds it upright sees it, however it is held now. For what only has that shape:
    /// see [`Turn::upright`] for its keys.
    pub fn upright(&mut self) -> Canvas<'_> {
        Canvas::new(self.frame, Turn::Portrait, self.moment)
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

    /// The columns of this part that anyone can see.
    pub(crate) const fn columns_in_sight(&self) -> Range<i32> {
        self.visible.x - self.part.x..self.visible.right() - self.part.x
    }

    /// The same for its rows.
    pub(crate) const fn rows_in_sight(&self) -> Range<i32> {
        self.visible.y - self.part.y..self.visible.bottom() - self.part.y
    }

    /// Whether the display is taller than it is wide, whatever the size of this part.
    pub const fn is_portrait(&self) -> bool {
        matches!(self.turn, Turn::Portrait)
    }

    /// Puts a picture of the whole display here that was drawn somewhere else, for the same way to hold the device. These are
    /// its [`strips`](Frame::strips).
    pub const fn copy(&mut self, strips: &[u8; WIDTH * HEIGHT / 8]) {
        self.frame.copy(strips);
    }

    pub fn dot(&mut self, x: i32, y: i32, ink: Ink) {
        let (x, y) = (self.part.x + x, self.part.y + y);
        if let Some((x, y)) = self.on_display(x, y) {
            self.frame.dot(x, y, ink);
        }
    }

    /// Dots of a letter, one under the other from here on, with the first one in the lowest bit. One that is lost, or
    /// that falls on something dark, breaks the picture.
    pub(crate) fn letter_dots(&mut self, x: i32, y: i32, dots: u16) {
        if !self.dots(x, y, dots.into(), Way::Down) {
            self.frame.worsen(Fit::Broken);
        }
    }

    /// Makes these dots dark, from the first one in the lowest bit on. Says whether all of them are in sight, and were
    /// clear before.
    ///
    /// A picture has thousands of dots, and one by one they take longer than all else that it needs. A byte of the
    /// display has eight of a column, so those go together, and the others at least share their place.
    fn dots(&mut self, x: i32, y: i32, dots: u32, way: Way) -> bool {
        let (x, y) = (self.part.x + x, self.part.y + y);
        let Area { x: left, y: top, .. } = self.visible;
        let (right, bottom) = (self.visible.right(), self.visible.bottom());
        // Where the dots start in the direction that they go, what is in sight there, and whether the other one is.
        let (start, sight, is_there) = match way {
            Way::Down => (y, top..bottom, x >= left && x < right),
            Way::Across => (x, left..right, y >= top && y < bottom),
        };
        let before = |place: i32| ((1_u64 << (place - start).clamp(0, 32)) - 1) as u32;
        let shown = if is_there { dots & before(sight.end) & !before(sight.start) } else { 0 };
        if shown == 0 {
            return dots == 0;
        }
        // Something is in sight, so neither of these goes over an end of the display.
        let place = |start: i32| if start < 0 { u64::from(shown) >> -start } else { u64::from(shown) << start };
        let was_dark = match (self.turn, way) {
            (Turn::Landscape, Way::Down) => self.frame.dots_down(x as usize, place(y), Ink::Dark),
            (Turn::LeftHanded, Way::Down) => {
                self.frame.dots_down(WIDTH - 1 - x as usize, place(y).reverse_bits(), Ink::Dark)
            }
            (Turn::Portrait, Way::Across) => self.frame.dots_down(y as usize, place(x).reverse_bits(), Ink::Dark),
            (Turn::Landscape, Way::Across) => {
                let (x, shown) = if x < 0 { (0, shown >> -x) } else { (x, shown) };
                self.frame.dots_across(x as usize, y as usize, shown, Ink::Dark)
            }
            (Turn::LeftHanded, Way::Across) => {
                let (x, shown) = (WIDTH as i32 - 32 - x, shown.reverse_bits());
                let (x, shown) = if x < 0 { (0, shown >> -x) } else { (x, shown) };
                self.frame.dots_across(x as usize, HEIGHT - 1 - y as usize, shown, Ink::Dark)
            }
            (Turn::Portrait, Way::Down) => {
                let (y, shown) = if y < 0 { (0, shown >> -y) } else { (y, shown) };
                self.frame.dots_across(y as usize, HEIGHT - 1 - x as usize, shown, Ink::Dark)
            }
        };
        shown == dots && !was_dark
    }

    pub(crate) fn worsen(&mut self, fit: Fit) {
        self.frame.worsen(fit);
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
    }

    /// A name that has to be told apart before OK does anything.
    pub(crate) fn add_name(&mut self, name: &str) {
        self.frame.add_name(name);
    }

    /// All of a long name went by. This is its [`digest`](crate::frame::digest).
    pub(crate) fn finish_name(&mut self, name: u32) {
        self.frame.finish_name(name);
    }

    /// Whether it did before, on another screen of the same thing.
    pub(crate) fn is_name_read(&self, name: u32) -> bool {
        self.moment.reads_all || self.moment.names_read.has(name)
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
        let mut was_space = !words.is_empty();
        let is_clear = words.chars().all(|letter| {
            let is_space = matches!(letter, ' ' | '\n');
            let is_seen = if is_space { !was_space } else { Weight::Regular.has(letter) };
            was_space = is_space;
            is_seen
        });
        if !is_clear || was_space && !words.is_empty() {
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

    /// Also just outside of this part.
    pub(crate) fn is_dark(&self, x: i32, y: i32) -> bool {
        let (x, y) = (self.part.x + x, self.part.y + y);
        whole(self.turn).contains(x, y) && {
            let (column, row) = turned(self.turn, x as usize, y as usize);
            self.frame.is_dark(column, row)
        }
    }

    pub fn fill(&mut self, area: Area, ink: Ink) {
        let place = Area { x: self.part.x + area.x, y: self.part.y + area.y, ..area };
        let place = place.common(self.visible);
        if place.width == 0 || place.height == 0 {
            return;
        }
        let [left, top, right, bottom] = [place.x, place.y, place.right(), place.bottom()].map(|edge| edge as usize);
        let (columns, rows) = match self.turn {
            Turn::Landscape => (left..right, top..bottom),
            Turn::LeftHanded => (WIDTH - right..WIDTH - left, HEIGHT - bottom..HEIGHT - top),
            Turn::Portrait => (top..bottom, HEIGHT - right..HEIGHT - left),
        };
        self.frame.fill(columns, rows, ink);
    }

    /// Turns dark and clear around, leaving the four corner dots. It is what "selected" looks like.
    pub fn select(&mut self, area: Area) {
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
        let mut before = self.is_dark(-1, y - 1);
        for x in (0..self.part.width).step_by(2) {
            let after = self.is_dark(x + 1, y - 1);
            if !before && !after && !self.is_dark(x, y - 1) {
                self.dot(x, y, Ink::Dark);
            }
            before = after;
        }
    }

    pub fn draw(&mut self, drawing: &Drawing<'_>, x: i32, y: i32) {
        self.draw_dots(drawing, x, y);
    }

    /// The same for one that is read, as a large digit is: see [`Self::letter_dots`].
    pub(crate) fn draw_letter(&mut self, drawing: &Drawing<'_>, x: i32, y: i32) {
        if !self.draw_dots(drawing, x, y) {
            self.worsen(Fit::Broken);
        }
    }

    fn draw_dots(&mut self, drawing: &Drawing<'_>, x: i32, y: i32) -> bool {
        let mut is_clean = true;
        for (row, y) in drawing.rows().zip(y..) {
            for (column, dots) in row {
                is_clean &= self.dots(x + column, y, dots, Way::Across);
            }
        }
        is_clean
    }

    /// The drawing at twice its size, with its stairs smoothed.
    pub fn draw_large(&mut self, drawing: &Drawing<'_>, x: i32, y: i32) {
        const DOTS: i32 = 16;
        for row in 0..drawing.height() {
            for column in (0..drawing.width()).step_by(DOTS as usize) {
                // With one more on each side.
                let [up, here, down] = [-1, 0, 1].map(|beside| drawing.part(column - 1, row + beside));
                let (left, right) = (here << 1, here >> 1);
                for (edge, below) in [(up, 0), (down, 1)] {
                    let half = |side: u32| {
                        let is_smooth = !(side ^ edge) & (up ^ down) & (left ^ right);
                        apart((side & is_smooth | here & !is_smooth) >> 1)
                    };
                    self.dots(x + 2 * column, y + 2 * row + below, half(left) | half(right) << 1, Way::Across);
                }
            }
        }
    }
}
