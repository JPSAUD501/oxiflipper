// SPDX-License-Identifier: GPL-3.0-only

use core::{num::NonZeroU32, ops::Range};

use crate::{
    action::{Action, Aside},
    drawing::Drawing,
    frame::{Fit, Frame, HEIGHT, Ink, NamesRead, WIDTH},
    glide::Trail,
    keys::{Key, Turn},
    lent::Lent,
    list::{EARLY_LEFT, EARLY_RIGHT},
    passage::Stage,
    scene::Past,
    theme::Theme,
    toward::Toward,
};
use oxiflipper_quick::{Along, Strokes, digest};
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
    #[inline(never)]
    pub fn take_top(&mut self, rows: i32) -> Self {
        let taken = Self { height: rows.min(self.height), ..*self };
        self.y += taken.height;
        self.height -= taken.height;
        taken
    }

    #[inline(never)]
    pub fn take_bottom(&mut self, rows: i32) -> Self {
        let height = rows.min(self.height);
        self.height -= height;
        Self { y: self.bottom(), height, ..*self }
    }

    #[inline(never)]
    pub fn take_left(&mut self, columns: i32) -> Self {
        let taken = Self { width: columns.min(self.width), ..*self };
        self.x += taken.width;
        self.width -= taken.width;
        taken
    }

    #[inline(never)]
    pub fn take_right(&mut self, columns: i32) -> Self {
        let width = columns.min(self.width);
        self.width -= width;
        Self { x: self.right(), width, ..*self }
    }

    /// The same rectangle with this many dots less on each side.
    pub const fn inset(self, columns: i32, rows: i32) -> Self {
        Self::new(self.x + columns, self.y + rows, self.width - 2 * columns, self.height - 2 * rows)
    }

    /// The same rectangle, this much further on.
    const fn moved(self, x: i32, y: i32) -> Self {
        Self { x: self.x.saturating_add(x), y: self.y.saturating_add(y), ..self }
    }

    /// Where a thing of this size sits in the middle.
    #[inline(never)]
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
#[derive(Clone, Copy)]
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

impl Moment {
    /// A picture at rest, which nobody waits for.
    pub(crate) const NONE: Self = Self {
        now: 0,
        age: 0,
        name_late: 0,
        ok_down_for: 0,
        ok_held_for: None,
        names_read: NamesRead::NONE,
        reads_all: false,
        hides_hold: false,
        too_early: [false; 6],
        armed: None,
        motion: Motion::Less,
        past: Past::NOTHING,
    };
}

impl Default for Moment {
    fn default() -> Self {
        Self::NONE
    }
}

/// What can be seen of a part, by its sides. There is none of it when two of them met.
#[derive(Clone, Copy)]
struct Sight {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Sight {
    const fn of(area: Area) -> Self {
        Self { left: area.x, top: area.y, right: area.right(), bottom: area.bottom() }
    }

    fn common(self, area: Area) -> Self {
        Self {
            left: self.left.max(area.x),
            top: self.top.max(area.y),
            right: self.right.min(area.right()),
            bottom: self.bottom.min(area.bottom()),
        }
    }

    fn area(self) -> Area {
        let (width, height) = (self.right.saturating_sub(self.left), self.bottom.saturating_sub(self.top));
        Area::new(self.left, self.top, width.max(0), height.max(0))
    }
}

/// A part of the picture. It starts at 0, 0 whatever part it is, and nothing drawn on it leaves it. It is small, because a
/// picture has many parts: what is the same for all of them is in the [`Frame`].
pub struct Canvas<'f> {
    pub(crate) frame: &'f mut Frame,
    /// Where things were. A picture at rest has none.
    trail: Option<&'f mut Trail>,
    /// None for our own letters and icons.
    pub(crate) theme: Option<&'f Theme<'f>>,
    /// Where it is on the display. It may go past `visible`.
    part: Area,
    visible: Sight,
    /// How the device is held.
    held: Turn,
    /// Where the top of this part is on the display as it is built.
    top: Toward,
    /// For letters and drawings.
    ink: Ink,
    /// See [`Self::again`].
    is_again: bool,
}

/// Which way dots go, as the person sees them.
#[derive(Clone, Copy)]
pub(crate) enum Way {
    Down,
    Across,
}

/// How many of them go together.
const MOST_DOTS: i32 = u16::BITS as i32;

/// Which of as many dots are in sight, when the first one is here.
#[inline(always)]
fn seen(start: i32, from: i32, end: i32) -> u16 {
    let before = |place: i32| ((1_u32 << (place - start).clamp(0, MOST_DOTS)) - 1) as u16;
    before(end) & !before(from)
}

/// The first of these dots, with room between them: eight for two times their size, or five for three times.
#[inline(always)]
const fn apart(dots: u32, times: i32) -> u16 {
    const fn spread(dots: u32, (by, mask): (u32, u32)) -> u32 {
        (dots << by | dots) & mask
    }
    /// The dots that there is room for, and how they get there.
    static WAYS: [(u32, [(u32, u32); 3]); 2] =
        [(0xff, [(4, 0x0f0f), (2, 0x3333), (1, 0x5555)]), (0x1f, [(8, 0x100f), (4, 0x10c3), (2, 0x1249)])];
    let (most, [first, then, last]) = &WAYS[(times == 3) as usize];
    spread(spread(spread(dots & *most, *first), *then), *last) as u16
}

/// Where the two sides of a corner are alike, and unlike the other two: `across` and `down` say where those on a line are
/// unlike each other.
#[inline(always)]
const fn corner(side: u32, edge: u32, across: u32, down: u32) -> u32 {
    !(side ^ edge) & across & down
}

impl<'f> Canvas<'f> {
    pub fn new(frame: &'f mut Frame, turn: Turn, moment: Moment) -> Self {
        (frame.moment, frame.lent) = (moment, Lent::HERE);
        Self::whole(frame, turn)
    }

    /// All of the display, for the moment that the frame has.
    fn whole(frame: &'f mut Frame, turn: Turn) -> Self {
        let top = Toward::of(turn);
        let (part, visible) = (top.whole(), Sight::of(top.whole()));
        Self { frame, trail: None, theme: None, part, visible, held: turn, top, ink: Ink::Dark, is_again: false }
    }

    /// For a picture that shows how things get from where they were to where they are now.
    pub fn with_trail(self, trail: &'f mut Trail) -> Self {
        Self { trail: Some(trail), ..self }
    }

    #[inline(never)]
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
        let visible = Sight::of(toward.turn(seen.visible.area(), whole));
        Canvas { top, part: toward.turn(seen.part, whole), visible, ..seen }
    }

    /// All of this part, for letters and drawings in another ink: [`Ink::Clear`] on something dark, and [`Ink::Flip`]
    /// where nobody knows what is under them. What a shape or an area is filled with is said to each.
    pub fn with_ink(&mut self, ink: Ink) -> Canvas<'_> {
        Canvas { ink, ..self.part(self.area()) }
    }

    /// All of the display for another way to hold it, as it is held now.
    fn held_as(&mut self, turn: Turn) -> Canvas<'_> {
        let (trail, theme, is_again) = (self.trail.as_deref_mut(), self.theme, self.is_again);
        Canvas { trail, theme, is_again, ..Canvas::whole(self.frame, turn) }
    }

    /// All of the display, as whoever holds it upright sees it, however it is held now. For what only has that shape:
    /// see [`Turn::upright`] for its keys.
    pub fn upright(&mut self) -> Canvas<'_> {
        self.held_as(Turn::Portrait)
    }

    /// All of the display, as whoever holds it in landscape sees it, however it is held now. For a picture that is as wide
    /// as the display.
    pub fn sideways(&mut self) -> Canvas<'_> {
        self.held_as(if self.held == Turn::LeftHanded { Turn::LeftHanded } else { Turn::Landscape })
    }

    /// All of the display, as whoever turns it to have the keys on the right sees it, however it is held now. For a wide
    /// picture that would lose its dots in portrait. What a key means there is what was [pressed](Turn::pressed).
    pub fn landscape(&mut self) -> Canvas<'_> {
        Canvas::whole(self.frame, Turn::Landscape)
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
        let said = self.frame.said;
        draw(&mut self.cleared(area));
        self.frame.said = said;
    }

    #[inline(never)]
    fn cleared(&mut self, area: Area) -> Canvas<'_> {
        let place = self.placed(area);
        let mut canvas = self.part(self.area());
        (canvas.visible, canvas.is_again) = (canvas.visible.common(place), true);
        canvas.fill(area, Ink::Clear);
        canvas
    }

    /// The same area in the whole picture.
    pub(crate) const fn placed(&self, area: Area) -> Area {
        area.moved(self.part.x, self.part.y)
    }

    /// The same area of the whole picture in this part.
    pub(crate) const fn in_part(&self, area: Area) -> Area {
        area.moved(-self.part.x, -self.part.y)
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
        self.frame.moment
    }

    pub(crate) const fn ink(&self) -> Ink {
        self.ink
    }

    /// The columns of this part that anyone can see.
    #[inline(never)]
    pub(crate) const fn columns_in_sight(&self) -> Range<i32> {
        let from = self.part.x;
        self.visible.left.saturating_sub(from)..self.visible.right.saturating_sub(from)
    }

    /// The same for its rows.
    #[inline(never)]
    pub(crate) const fn rows_in_sight(&self) -> Range<i32> {
        let from = self.part.y;
        self.visible.top.saturating_sub(from)..self.visible.bottom.saturating_sub(from)
    }

    /// Whether the display is taller than it is wide, whatever the size of this part.
    pub const fn is_portrait(&self) -> bool {
        matches!(self.held, Turn::Portrait)
    }

    /// Puts a picture of the whole display here that was drawn somewhere else, for the same way to hold the device. These are
    /// its [`strips`](Frame::strips), and what of it is [`kept`](Frame::kept).
    pub fn copy(&mut self, strips: &[u8; WIDTH * HEIGHT / 8], [left, right, top, bottom]: [u8; 4]) {
        self.frame.strips = *strips;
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
        let (x, y, sight) = (self.part.x.saturating_add(x), self.part.y.saturating_add(y), &self.visible);
        if x >= sight.left && x < sight.right && y >= sight.top && y < sight.bottom {
            let (column, row) = self.top.on_display(x, y);
            self.frame.dot(column as usize, row as usize, ink);
        }
    }

    /// Puts the dots of some lines side by side here, each with its first one in the lowest bit: the columns of a letter,
    /// or the rows of a picture. Says whether all of them are in sight, and changed something there.
    #[inline(never)]
    pub(crate) fn strokes(&mut self, x: i32, y: i32, lines: &[u16], way: Way) -> bool {
        /// Which way the lines go on the display as it is built, for each side that the top can be on, and whether each of
        /// them is before the last one.
        static ALONG: [[(Along, bool); 2]; 4] = [
            [(Along::Down, false), (Along::Right, false)],
            [(Along::Left, false), (Along::Down, true)],
            [(Along::Up, true), (Along::Left, true)],
            [(Along::Right, true), (Along::Up, false)],
        ];
        let (x, y, sight) = (self.part.x.saturating_add(x), self.part.y.saturating_add(y), &self.visible);
        let (columns, rows) = ((x, sight.left, sight.right), (y, sight.top, sight.bottom));
        let ((first, from, end), (start, over, under)) = match way {
            Way::Down => (columns, rows),
            Way::Across => (rows, columns),
        };
        let seen = seen(start, over, under);
        let is_clear = |lines: Option<&[u16]>| lines.unwrap_or_default().iter().all(|dots| *dots == 0);
        let line = |at: i32| at.saturating_sub(first).max(0).min(lines.len() as i32) as usize;
        let (from, end) = (line(from), line(end));
        let shown = lines.get(from..end).unwrap_or_default();
        if seen == 0 || shown.is_empty() {
            return is_clear(Some(lines));
        }
        let at = match way {
            Way::Down => self.top.on_display(x + from as i32, y),
            Way::Across => self.top.on_display(x, y + from as i32),
        };
        let (along, is_back) = ALONG[self.top as usize][way as usize];
        oxiflipper_quick::stroke(
            &mut self.frame.strips,
            &Strokes { lines: shown, seen, at, along, is_back, ink: self.ink },
        ) && (shown.len() == lines.len() || is_clear(lines.get(..from)) && is_clear(lines.get(end..)))
    }

    #[inline(never)]
    pub(crate) fn worsen(&mut self, fit: Fit) {
        // What is on its way is cut by an edge, and lies over other things.
        if cfg!(feature = "said") && !self.is_again {
            self.frame.said.fit = self.frame.said.fit.max(fit);
        }
    }

    /// The title, which says which screen this is.
    pub(crate) fn name_screen(&mut self, title: &str) {
        let title = digest(0, title.as_bytes());
        self.frame.said.title = title;
        self.trail().into_iter().for_each(|trail| trail.name_screen(title));
    }

    /// Something here looks different after this many milliseconds, whatever happens: see [`Frame::next_in`]. Whoever
    /// draws by the time of the [`Moment`] says so for as long as it goes on, because nothing else brings the next picture.
    #[inline(never)]
    pub fn moves(&mut self, every: u32) {
        let next = &mut self.frame.said.next_in;
        *next = Some(next.map_or(every, |next| next.min(every)));
    }

    /// Whether the person read all of it before, on another screen of the same thing.
    pub(crate) fn is_name_read(&self, name: NonZeroU32) -> bool {
        self.frame.moment.reads_all || self.frame.moment.names_read.has(name)
    }

    /// A value that OK sends or acts on, for words that are ours.
    pub(crate) fn aim_with_words(&mut self, words: &str) {
        self.need_clear(words);
        self.frame.said.aim_with(words);
    }

    /// Makes OK do this, and says whether it does, so that its mark is not drawn if not. Draw everything else first:
    /// what comes later can only take it back. Without words that can be read nobody knows what it does. `is_held` is for what
    /// a held OK does beside what a press of it does.
    pub(crate) fn offer(&mut self, action: &Action<'_>, is_held: bool) -> bool {
        self.need_words(action.label);
        self.frame.said.offer(action, is_held)
    }

    /// For a [`Content::Drawing`](crate::Content::Drawing) whose four arrows each do one thing with a press and another
    /// one when they are held, as OK does: see [`Frame::holds_arrows`].
    pub fn hold_arrows(&mut self) {
        self.frame.said.are_arrows_held = true;
    }

    /// The arrow of a key that does something at once. `does` is for one that acts on something, as an
    /// [`Action::sends`] or an [`Action::commits`] does. While nobody can tell on what, there is no such arrow.
    pub(crate) fn draw_arrow(&mut self, key: Key, x: i32, y: i32, does: Option<&Aside<'_>>) {
        // Nothing that Up and Down do `commits`.
        let drawing = match key {
            Key::Left if does.is_some_and(|does| self.is_too_early(key, &does.action)) => &EARLY_LEFT,
            Key::Right if does.is_some_and(|does| self.is_too_early(key, &does.action)) => &EARLY_RIGHT,
            _ => key.mark(),
        };
        self.draw_arrow_as(drawing, key, x, y, does);
    }

    pub(crate) fn draw_arrow_as(&mut self, drawing: &Drawing<'_>, key: Key, x: i32, y: i32, does: Option<&Aside<'_>>) {
        if !self.is_in_sight(Area::new(x, y, drawing.width(), drawing.height())) {
            return self.worsen(Fit::Broken);
        }
        if let Some(does) = does {
            self.frame.said.add_arrow(key, does);
            if !self.frame.said.can_offer_hold() {
                return;
            }
        }
        self.draw(drawing, x, y);
    }

    /// Whether this key does not do it yet: see [`Moment::too_early`].
    pub(crate) const fn is_too_early(&self, key: Key, action: &Action<'_>) -> bool {
        action.commits && self.frame.moment.too_early[key as usize]
    }

    /// Shows that the finger is on the key that does this. It is done as the key comes up, and there is still a way
    /// out.
    pub(crate) fn press_in(&mut self, key: Key, action: &Action<'_>, area: Area) {
        if action.commits && self.frame.moment.armed == Some(key) {
            self.select(area);
        }
    }

    /// The same for a part of the selected row, all but the edge around it. Give it before the row is turned over. The
    /// tails of the letters are on the lower edge, so it leaves a dot free on each side of them, or a "g" would be a
    /// "q".
    pub(crate) fn press_row_in(&mut self, key: Key, action: &Action<'_>, area: Area) {
        if !action.commits || self.frame.moment.armed != Some(key) {
            return;
        }
        self.select(area);
        let edge = area.bottom();
        let mut tails = u32::from(self.is_dark(area.x, edge));
        for x in area.x..area.right().min(self.width()) {
            tails = tails << 1 | u32::from(self.is_dark(x + 1, edge));
            if tails & 0b111 != 0 {
                self.dot(x, edge, Ink::Flip);
            }
        }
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
        &mut self.frame.said.stage
    }

    /// Also just outside of this part.
    #[inline(never)]
    pub fn is_dark(&self, x: i32, y: i32) -> bool {
        // What is over an edge is a place far past the other one.
        let (column, row) = self.top.on_display(self.part.x + x, self.part.y + y);
        self.frame.is_dark(column as usize, row as usize)
    }

    #[inline(always)]
    pub fn fill(&mut self, area: Area, ink: Ink) {
        self.fill_at(area.x, area.y, area.width, area.height, ink);
    }

    /// Each side by itself, because most of what is filled is put together for this.
    #[inline(never)]
    fn fill_at(&mut self, x: i32, y: i32, width: i32, height: i32, ink: Ink) {
        if let Some((columns, rows)) = self.in_sight(Area::new(x, y, width, height)) {
            self.frame.fill(columns, rows, ink);
        }
    }

    /// Where this is on the display as it is built. Only what is in sight, so that a wrong size costs nothing.
    fn in_sight(&self, area: Area) -> Option<(Range<usize>, Range<usize>)> {
        let place = self.visible.common(self.placed(area)).area();
        (place.width > 0 && place.height > 0).then(|| self.top.ranges(place))
    }

    /// Whether anyone can see all of this.
    fn is_in_sight(&self, area: Area) -> bool {
        let place = self.placed(area);
        self.visible.common(place).area() == place
    }

    /// Turns dark and clear around, leaving the four corner dots. It is what "selected" looks like.
    pub fn select(&mut self, area: Area) {
        self.focus(area);
        self.turn_over(area);
    }

    /// The same for what is not the thing itself, such as how long its key was held.
    #[inline(never)]
    pub(crate) fn turn_over(&mut self, area: Area) {
        if area.width > 0 && area.height > 0 {
            self.fill(Area::new(area.x + 1, area.y, area.width - 2, 1), Ink::Flip);
            self.fill(Area::new(area.x, area.y + 1, area.width, area.height - 2), Ink::Flip);
            self.fill(Area::new(area.x + 1, area.bottom() - 1, area.width - 2, 1), Ink::Flip);
        }
    }

    /// A line around the area, without its corner dots. The picture is broken when it is not whole in sight.
    pub fn outline(&mut self, area: Area) {
        if !self.is_in_sight(area) {
            self.worsen(Fit::Broken);
        }
        self.fill(Area::new(area.x + 1, area.y, area.width - 2, 1), Ink::Dark);
        self.fill(Area::new(area.x + 1, area.bottom() - 1, area.width - 2, 1), Ink::Dark);
        self.fill(Area::new(area.x, area.y + 1, 1, area.height - 2), Ink::Dark);
        self.fill(Area::new(area.right() - 1, area.y + 1, 1, area.height - 2), Ink::Dark);
    }

    /// A dotted line across, one dot tall. It leaves out the dots that would touch the tail of a letter over it.
    pub fn rule(&mut self, y: i32) {
        let (mut before, mut x) = (self.is_dark(-1, y - 1), 0);
        while x < self.part.width {
            let after = self.is_dark(x + 1, y - 1);
            if !before && !after && !self.is_dark(x, y - 1) {
                self.dot(x, y, Ink::Dark);
            }
            (before, x) = (after, x + 2);
        }
    }

    pub fn draw(&mut self, drawing: &Drawing<'_>, x: i32, y: i32) {
        self.draw_dots(drawing, x, y);
    }

    /// The same for one that is read, as a large digit is. One that is lost, or that falls where nobody can tell it from
    /// what is there, breaks the picture.
    pub(crate) fn draw_letter(&mut self, drawing: &Drawing<'_>, x: i32, y: i32) {
        if !self.draw_dots(drawing, x, y) {
            self.worsen(Fit::Broken);
        }
    }

    #[inline(never)]
    fn draw_dots(&mut self, drawing: &Drawing<'_>, x: i32, y: i32) -> bool {
        /// How many of its rows go together.
        const TOGETHER: usize = 8;
        let (mut rows, mut is_clean, mut from, mut column) = ([0; TOGETHER], true, 0, 0);
        while from < drawing.height() {
            for (row, dots) in (from..).zip(&mut rows) {
                *dots = drawing.part(column, row) as u16;
            }
            is_clean &= self.strokes(x.saturating_add(column), y.saturating_add(from), &rows, Way::Across);
            column += MOST_DOTS;
            if column >= drawing.width() {
                (from, column) = (from + TOGETHER as i32, 0);
            }
        }
        is_clean
    }

    /// The drawing at twice its size, with its stairs smoothed.
    pub fn draw_large(&mut self, drawing: &Drawing<'_>, x: i32, y: i32) {
        self.draw_scaled(drawing, x, y, 2);
    }

    /// The drawing at two or three times its size. A stair is cut, and a corner stays one.
    #[inline(never)]
    pub(crate) fn draw_scaled(&mut self, drawing: &Drawing<'_>, x: i32, y: i32, times: i32) {
        for from in (0..drawing.width()).step_by(if times == 3 { 5 } else { 8 }) {
            // With one more on each side.
            let part = |row| drawing.part(from - 1, row);
            let (mut up, mut here) = (0, part(0));
            for row in 0..drawing.height() {
                let down = part(row + 1);
                let (left, right) = (here << 1, here >> 1);
                let (upright, across) = (up ^ down, left ^ right);
                let [over, under] =
                    [up, down].map(|edge| [corner(left, edge, across, upright), corner(right, edge, across, upright)]);
                let of = |is_cut: u32, side: u32| apart((side & is_cut | here & !is_cut) >> 1, times);
                // Where the dot in the middle of a side goes with the cut of one of its two corners.
                let middle = |cuts: [u32; 2], far: [u32; 2], side: u32| {
                    of(cuts[0] & (here ^ far[1]) | cuts[1] & (here ^ far[0]), side)
                };
                let line = |cuts: [u32; 2], edge: u32| {
                    let (first, last) = (of(cuts[0], left), of(cuts[1], right));
                    if times == 3 {
                        first | middle(cuts, [edge << 1, edge >> 1], edge) << 1 | last << 2
                    } else {
                        first | last << 1
                    }
                };
                let (first, last) = (line(over, up), line(under, down));
                let (x, y) = (x + times * from, y + times * row);
                if times == 3 {
                    let first_side = middle([over[0], under[0]], [up << 1, down << 1], left);
                    let last_side = middle([over[1], under[1]], [up >> 1, down >> 1], right);
                    let between = first_side | of(0, 0) << 1 | last_side << 2;
                    self.strokes(x, y, &[first, between, last], Way::Across);
                } else {
                    self.strokes(x, y, &[first, last], Way::Across);
                }
                (up, here) = (here, down);
            }
        }
    }
}
