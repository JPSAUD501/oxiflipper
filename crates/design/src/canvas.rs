// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

use crate::{
    action::{Action, Aside},
    drawing::Drawing,
    feel::Feel,
    frame::{Fit, Frame, HEIGHT, Ink, NamesRead, WIDTH},
    glide::Trail,
    keys::{Key, Turn},
    lent::Lent,
    letters::{Weight, only_letters},
    list::{EARLY_LEFT, EARLY_RIGHT, TO_DOWN, TO_LEFT, TO_RIGHT, TO_UP},
    passage::Stage,
    scene::Past,
    theme::Theme,
    toward::Toward,
};
use oxiflipper_stays::Stays;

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
        self.x.saturating_add(self.width)
    }

    pub const fn bottom(self) -> i32 {
        self.y.saturating_add(self.height)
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
        Self::new(x, y, right.saturating_sub(x).max(0), bottom.saturating_sub(y).max(0))
    }

    /// The same rectangle, this much further on.
    const fn moved(self, x: i32, y: i32) -> Self {
        Self { x: self.x.saturating_add(x), y: self.y.saturating_add(y), ..self }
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
    /// For how long OK is held since then. There is none while it is not.
    pub ok_held_for: Option<u32>,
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
    /// How the device is held.
    held: Turn,
    /// Where the top of this part is on the display as it is built.
    top: Toward,
    /// For letters and drawings.
    ink: Ink,
    moment: Moment,
    /// Where it is on the display. It may go past `visible`.
    part: Area,
    visible: Area,
    /// Where things were. A picture at rest has none.
    trail: Option<&'f mut Trail>,
    /// See [`Self::again`].
    is_again: bool,
    /// None for our own letters and icons.
    pub(crate) theme: Option<&'f Theme<'f>>,
    pub(crate) lent: Option<&'static Lent>,
}

/// Which way dots go, as the person sees them.
#[derive(Clone, Copy)]
enum Way {
    Down,
    Across,
}

/// How many of them go together.
const MOST_DOTS: i32 = u16::BITS as i32;

/// Which of as many dots are in sight, when the first one is here.
fn seen(start: i32, sight: Range<i32>) -> u16 {
    let before = |place: i32| ((1_u32 << (place - start).clamp(0, MOST_DOTS)) - 1) as u16;
    before(sight.end) & !before(sight.start)
}

/// The first eight of these dots, each with a clear one after it.
const fn apart(dots: u32) -> u16 {
    let dots = dots & 0xff;
    let dots = (dots << 4 | dots) & 0x0f0f;
    let dots = (dots << 2 | dots) & 0x3333;
    ((dots << 1 | dots) & 0x5555) as u16
}

impl<'f> Canvas<'f> {
    pub fn new(frame: &'f mut Frame, turn: Turn, moment: Moment) -> Self {
        let top = Toward::of(turn);
        let (part, visible) = (top.whole(), top.whole());
        let (trail, is_again, theme) = (None, false, None);
        Self { frame, held: turn, top, ink: Ink::Dark, moment, part, visible, trail, is_again, theme, lent: Lent::HERE }
    }

    /// For a picture that shows how things get from where they were to where they are now.
    pub fn with_trail(self, trail: &'f mut Trail) -> Self {
        Self { trail: Some(trail), ..self }
    }

    pub fn part(&mut self, area: Area) -> Canvas<'_> {
        let part = area.moved(self.part.x, self.part.y);
        let visible = self.visible.common(part);
        Canvas { frame: self.frame, part, visible, trail: self.trail.as_deref_mut(), ..*self }
    }

    /// The same part for what is turned: a word along the side of a chart, an arrow that points down. All that is drawn
    /// on it has its top toward this side, and its first place is the upper left corner of who looks from there.
    pub fn turned(&mut self, area: Area, toward: Toward) -> Canvas<'_> {
        let (whole, top) = (self.top.whole(), toward.from(self.top));
        let seen = self.part(area);
        Canvas { top, part: toward.turn(seen.part, whole), visible: toward.turn(seen.visible, whole), ..seen }
    }

    /// All of this part, for letters and drawings in another ink: [`Ink::Clear`] on something dark, and [`Ink::Flip`]
    /// where nobody knows what is under them. What a shape or an area is filled with is said to each.
    pub fn with_ink(&mut self, ink: Ink) -> Canvas<'_> {
        Canvas { ink, ..self.part(self.area()) }
    }

    /// All of the display, as whoever holds it upright sees it, however it is held now. For what only has that shape:
    /// see [`Turn::upright`] for its keys.
    pub fn upright(&mut self) -> Canvas<'_> {
        let canvas = Canvas::new(self.frame, Turn::Portrait, self.moment);
        let trail = self.trail.as_deref_mut();
        Canvas { trail, is_again: self.is_again, theme: self.theme, lent: self.lent, ..canvas }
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

    /// All of the display, as whoever turns it to have the keys on the right sees it, however it is held now. For a wide
    /// picture that would lose its dots in portrait. What a key means there is what was [pressed](Turn::pressed).
    pub fn landscape(&mut self) -> Canvas<'_> {
        Canvas { lent: self.lent, ..Canvas::new(self.frame, Turn::Landscape, self.moment) }
    }

    /// All of the display, as whoever holds it in landscape sees it, however it is held now. For a picture that is as wide
    /// as the display.
    pub fn sideways(&mut self) -> Canvas<'_> {
        let turn = if self.turn() == Turn::LeftHanded { Turn::LeftHanded } else { Turn::Landscape };
        let canvas = Canvas::new(self.frame, turn, self.moment);
        let trail = self.trail.as_deref_mut();
        Canvas { trail, is_again: self.is_again, theme: self.theme, lent: self.lent, ..canvas }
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
        self.held
    }

    pub const fn moment(&self) -> Moment {
        self.moment
    }

    pub(crate) const fn ink(&self) -> Ink {
        self.ink
    }

    /// The columns of this part that anyone can see.
    pub(crate) const fn columns_in_sight(&self) -> Range<i32> {
        let from = self.part.x;
        self.visible.x.saturating_sub(from)..self.visible.right().saturating_sub(from)
    }

    /// The same for its rows.
    pub(crate) const fn rows_in_sight(&self) -> Range<i32> {
        let from = self.part.y;
        self.visible.y.saturating_sub(from)..self.visible.bottom().saturating_sub(from)
    }

    /// Whether the display is taller than it is wide, whatever the size of this part.
    pub const fn is_portrait(&self) -> bool {
        matches!(self.held, Turn::Portrait)
    }

    /// Puts a picture of the whole display here that was drawn somewhere else, for the same way to hold the device. These are
    /// its [`strips`](Frame::strips), and what of it is [`kept`](Frame::kept).
    pub fn copy(&mut self, strips: &[u8; WIDTH * HEIGHT / 8], [left, right, top, bottom]: [u8; 4]) {
        self.frame.copy(strips);
        if left < right && top < bottom {
            self.frame.keep(left.into()..right.into(), top.into()..bottom.into());
        }
    }

    /// All of this part stays as it is drawn when the person has a dark display, where all else is turned over. It is for
    /// what is wrong or cannot be read as a negative: a code for the camera of a phone with the edge around it, a photo, a
    /// night. What lies over it stays too.
    pub fn keep(&mut self) {
        if let Some((columns, rows)) = self.in_sight(self.area()) {
            self.frame.keep(columns, rows);
        }
    }

    pub fn dot(&mut self, x: i32, y: i32, ink: Ink) {
        let (x, y) = (self.part.x.saturating_add(x), self.part.y.saturating_add(y));
        if let Some((x, y)) = self.on_display(x, y) {
            self.frame.dot(x, y, ink);
        }
    }

    /// The columns of a letter from here on, each with its top dot in the lowest bit. One that is lost, or that falls
    /// where nobody can tell it from what is there, breaks the picture.
    pub(crate) fn letter_columns(&mut self, x: i32, y: i32, columns: &[u16]) {
        let (x, y) = (self.part.x.saturating_add(x), self.part.y.saturating_add(y));
        let sight = self.visible.x..self.visible.right();
        let seen = seen(y, self.visible.y..self.visible.bottom());
        let mut is_clean = true;
        for (dots, x) in columns.iter().zip(x..) {
            let shown = if sight.contains(&x) { dots & seen } else { 0 };
            is_clean &= (shown == 0 || self.dots(x, y, shown, Way::Down)) && shown == *dots;
        }
        if !is_clean {
            self.worsen(Fit::Broken);
        }
    }

    /// The same for one column of a theme. It is in sight, and where it falls on something dark the picture is not broken:
    /// whether that can be is decided with our letters.
    pub(crate) fn column(&mut self, x: i32, y: i32, dots: u16) {
        let (x, y) = (self.part.x.saturating_add(x), self.part.y.saturating_add(y));
        if dots != 0 {
            self.dots(x, y, dots, Way::Down);
        }
    }

    /// Puts these dots of one row here, from the first one in the lowest bit on. Says whether all of them are in sight,
    /// and changed something there.
    pub(crate) fn dots_across(&mut self, x: i32, y: i32, dots: u16) -> bool {
        let (x, y) = (self.part.x.saturating_add(x), self.part.y.saturating_add(y));
        let is_there = (self.visible.y..self.visible.bottom()).contains(&y);
        let shown = if is_there { dots & seen(x, self.visible.x..self.visible.right()) } else { 0 };
        (shown == 0 || self.dots(x, y, shown, Way::Across)) && shown == dots
    }

    /// Puts dots here that are in sight, and says whether each of them changed something. The place is that of the first
    /// one in the whole picture, and may be before its edge.
    ///
    /// A picture has thousands of dots, and one by one they take longer than all else that it needs. A byte of the
    /// display has eight of a column, so those go together, and the others at least share their place.
    ///
    /// In the firmware each loop has it in its place. An app has a copy of what it draws with, and less room than time.
    #[cfg_attr(feature = "said", inline(always))]
    fn dots(&mut self, x: i32, y: i32, dots: u16, way: Way) -> bool {
        use Toward::{Down, Left, Right, Up};
        let (start, line) = if let Way::Down = way { (y, x as usize) } else { (x, y as usize) };
        // Where they start on the display, and all of them from there on.
        let from = |start: i32, dots: u16| if start < 0 { (0, dots >> -start) } else { (start as usize, dots) };
        let back_from = |end: usize| from(end as i32 - MOST_DOTS - start, dots.reverse_bits());
        let (first, dots) = match (self.top, way) {
            (Up, _) | (Left, Way::Down) | (Right, Way::Across) => from(start, dots),
            (Down, Way::Across) | (Right, Way::Down) => back_from(WIDTH),
            (Down, Way::Down) | (Left, Way::Across) => back_from(HEIGHT),
        };
        // One place for each of the two, because all of this is in the loop that writes a letter.
        let line = match (self.top, way) {
            (Up, _) | (Left, Way::Across) | (Right, Way::Down) => line,
            (Down, Way::Down) | (Right, Way::Across) => WIDTH - 1 - line,
            (Down, Way::Across) | (Left, Way::Down) => HEIGHT - 1 - line,
        };
        if matches!((self.top, way), (Up | Down, Way::Down) | (Left | Right, Way::Across)) {
            self.frame.dots_down(line, first, dots, self.ink)
        } else {
            self.frame.dots_across(first, line, dots, self.ink)
        }
    }

    pub(crate) fn worsen(&mut self, fit: Fit) {
        // What is on its way is cut by an edge, and lies over other things.
        if cfg!(feature = "said") && !self.is_again {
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

    /// All of a long name went by. This is its [`digest`](crate::frame::digest).
    pub(crate) fn finish_name(&mut self, name: u32) {
        self.frame.finish_name(name);
    }

    /// Where the keys are on this picture, for how they feel.
    pub(crate) const fn feels(&mut self) -> &mut Feel {
        self.frame.feels()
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
        let is_clear = only_letters(words).all(|letter| {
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
        if words.bytes().all(|byte| byte == b' ') || !only_letters(words).all(is_read) {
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
    #[inline(always)]
    fn on_display(&self, x: i32, y: i32) -> Option<(usize, usize)> {
        if !self.visible.contains(x, y) {
            return None;
        }
        Some(self.top.on_display(x as usize, y as usize))
    }

    /// Where this is on the display as it is built, and what is out of sight is at the nearest edge of it.
    pub(crate) fn nearest(&self, area: Area) -> (Range<usize>, Range<usize>) {
        let (area, whole) = (self.placed(area), self.top.whole());
        // `clamp` would bring the words of its panic into every app.
        let near = |from: i32, to: i32, most: i32| {
            let from = from.max(0).min(most - 1);
            (from, to.max(1).min(most) - from)
        };
        let (x, width) = near(area.x, area.right(), whole.width);
        let (y, height) = near(area.y, area.bottom(), whole.height);
        self.top.ranges(Area { x, y, width, height })
    }

    pub(crate) const fn stage(&mut self) -> &mut Stage {
        self.frame.stage_mut()
    }

    /// Also just outside of this part.
    #[cfg_attr(feature = "said", inline(always))]
    pub fn is_dark(&self, x: i32, y: i32) -> bool {
        let (x, y) = (self.part.x + x, self.part.y + y);
        self.top.whole().contains(x, y) && {
            let (column, row) = self.top.on_display(x as usize, y as usize);
            self.frame.is_dark(column, row)
        }
    }

    pub fn fill(&mut self, area: Area, ink: Ink) {
        if let Some((columns, rows)) = self.in_sight(area) {
            self.frame.fill(columns, rows, ink);
        }
    }

    /// Where this is on the display as it is built. Only what is in sight, so that a wrong size costs nothing.
    fn in_sight(&self, area: Area) -> Option<(Range<usize>, Range<usize>)> {
        let place = area.moved(self.part.x, self.part.y).common(self.visible);
        if place.width == 0 || place.height == 0 {
            return None;
        }
        Some(self.top.ranges(place))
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
        let place = area.moved(self.part.x, self.part.y);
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

    /// The same for one that is read, as a large digit is: see [`Self::letter_columns`].
    pub(crate) fn draw_letter(&mut self, drawing: &Drawing<'_>, x: i32, y: i32) {
        if !self.draw_dots(drawing, x, y) {
            self.worsen(Fit::Broken);
        }
    }

    fn draw_dots(&mut self, drawing: &Drawing<'_>, x: i32, y: i32) -> bool {
        let mut is_clean = true;
        for (row, below) in drawing.rows().zip(0..) {
            for (column, dots) in row {
                is_clean &= self.dots_across(x.saturating_add(column), y.saturating_add(below), dots);
            }
        }
        is_clean
    }

    /// The drawing at twice its size, with its stairs smoothed.
    pub fn draw_large(&mut self, drawing: &Drawing<'_>, x: i32, y: i32) {
        for column in (0..drawing.width()).step_by(8) {
            // With one more on each side.
            let part = |row| drawing.part(column - 1, row);
            let (mut up, mut here) = (0, part(0));
            for row in 0..drawing.height() {
                let down = part(row + 1);
                let (left, right) = (here << 1, here >> 1);
                for (edge, below) in [(up, 0), (down, 1)] {
                    let half = |side: u32| {
                        let is_smooth = !(side ^ edge) & (up ^ down) & (left ^ right);
                        apart((side & is_smooth | here & !is_smooth) >> 1)
                    };
                    self.dots_across(x + 2 * column, y + 2 * row + below, half(left) | half(right) << 1);
                }
                (up, here) = (here, down);
            }
        }
    }

    /// The same at three times its size, for the one picture of a whole display.
    pub(crate) fn draw_huge(&mut self, drawing: &Drawing<'_>, x: i32, y: i32) {
        /// How many of its columns go together: three dots of each, in the sixteen of a row.
        const TOGETHER: i32 = 5;
        for from in (0..drawing.width()).step_by(TOGETHER as usize) {
            // With one more on each side.
            let part = |row| drawing.part(from - 1, row);
            let (mut up, mut here) = (0, part(0));
            for row in 0..drawing.height() {
                let down = part(row + 1);
                let mut rows = [0_u16; 3];
                for column in 1..=TOGETHER.min(drawing.width() - from) {
                    let around =
                        [up, here, down].map(|row| [column - 1, column, column + 1].map(|at| row >> at & 1 == 1));
                    for (to, dots) in rows.iter_mut().zip(thrice(around)) {
                        *to |= dots << (3 * (column - 1));
                    }
                }
                for (dots, below) in rows.into_iter().zip(0..) {
                    self.dots_across(x + 3 * from, y + 3 * row + below, dots);
                }
                (up, here) = (here, down);
            }
        }
    }
}

/// The nine dots that one becomes among those around it. A stair is cut, and a corner stays one.
fn thrice([[a, b, c], [d, e, f], [g, h, i]]: [[bool; 3]; 3]) -> [u16; 3] {
    // Whether the two sides of each corner are alike, and unlike the other two.
    let [ab, bc, dg, gi] = [
        d == b && b != f && d != h,
        b == f && b != d && f != h,
        d == h && d != b && h != f,
        h == f && h != d && f != b,
    ];
    let of = |is_cut: bool, side: bool| if is_cut { side } else { e };
    let row = |[left, middle, right]: [bool; 3]| u16::from(left) | u16::from(middle) << 1 | u16::from(right) << 2;
    [
        row([of(ab, d), of(ab && e != c || bc && e != a, b), of(bc, f)]),
        row([of(ab && e != g || dg && e != a, d), e, of(bc && e != i || gi && e != c, f)]),
        row([of(dg, d), of(dg && e != i || gi && e != g, h), of(gi, f)]),
    ]
}
