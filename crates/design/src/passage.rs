// SPDX-License-Identifier: GPL-3.0-only

//! How one whole picture becomes the next. The language is in docs/design/interface.md, under Motion.
//!
//! There is one picture beside the new one: what is on the display right now. Each step turns more of it into the new
//! one, in place. So a passage that is cut goes on from what the person sees, and never jumps.

use crate::{
    canvas::{Area, Canvas, Motion},
    frame::{Frame, HEIGHT, Ink, WIDTH},
    keys::Turn,
    motion::{FRAME, WAVES},
};

/// How long a passage takes until the picture is at rest, in milliseconds. Its first step is there at once, so this is
/// four pictures and the last one.
///
/// Assumed: nobody measured yet how long this display takes to change a dot.
const LASTS: u32 = 4 * FRAME;
/// The same for the start of the device, which nobody does again and again.
const TIDE: u32 = 6 * FRAME;
/// How long the picture takes to close when the device goes off, in milliseconds.
pub const CLOSING: u32 = 9 * FRAME;

/// All of a way, of which a passage has gone a part.
const WHOLE: i32 = 256;

/// A rectangle of the display as it is built, whichever way it is held.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Place {
    left: u8,
    top: u8,
    right: u8,
    bottom: u8,
}

impl Place {
    const ALL: Self = Self { left: 0, top: 0, right: WIDTH as u8, bottom: HEIGHT as u8 };

    fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        let near = |at: i32, most: usize| at.clamp(0, most as i32) as u8;
        Self {
            left: near(left, WIDTH),
            top: near(top, HEIGHT),
            right: near(right, WIDTH),
            bottom: near(bottom, HEIGHT),
        }
    }

    const fn width(self) -> i32 {
        self.right as i32 - self.left as i32
    }

    const fn height(self) -> i32 {
        self.bottom as i32 - self.top as i32
    }

    const fn is_in(self, other: Self) -> bool {
        self.left >= other.left && self.top >= other.top && self.right <= other.right && self.bottom <= other.bottom
    }

    /// The dot in its middle.
    const fn middle(self) -> Self {
        let (x, y) = ((self.left + self.right) / 2, self.top + (self.bottom - self.top) / 2);
        Self { left: x, top: y, right: x, bottom: y }
    }

    /// Between this one and another.
    fn toward(self, other: Self, gone: i32) -> Self {
        let on_way = |from: u8, to: u8| i32::from(from) + (i32::from(to) - i32::from(from)) * gone / WHOLE;
        Self::new(
            on_way(self.left, other.left),
            on_way(self.top, other.top),
            on_way(self.right, other.right),
            on_way(self.bottom, other.bottom),
        )
    }

    /// The part of it next to one side, so many dots deep.
    fn beside(self, side: Side, deep: i32) -> Self {
        let Self { left, top, right, bottom } = self;
        let near = |at: u8, by: i32| (i32::from(at) + by).max(0) as u8;
        match side {
            Side::Left => Self { right: near(left, deep).min(right), ..self },
            Side::Right => Self { left: near(right, -deep).max(left), ..self },
            Side::Top => Self { bottom: near(top, deep).min(bottom), ..self },
            Side::Bottom => Self { top: near(bottom, -deep).max(top), ..self },
        }
    }

    /// The rows of it, as the bits of a column.
    const fn rows(self) -> u64 {
        if self.top >= self.bottom { 0 } else { (u64::MAX >> (HEIGHT as u32 - self.height() as u32)) << self.top }
    }

    fn columns(self) -> core::ops::Range<usize> {
        usize::from(self.left)..usize::from(self.right)
    }
}

/// A side of the display as it is built.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

impl Side {
    const fn opposite(self) -> Self {
        match self {
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Top,
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }

    /// Where this side of the person's picture is.
    const fn held(self, turn: Turn) -> Self {
        match (turn, self) {
            (Turn::Landscape, side) => side,
            (Turn::LeftHanded, side) => side.opposite(),
            (Turn::Portrait, Self::Top) => Self::Left,
            (Turn::Portrait, Self::Bottom) => Self::Right,
            (Turn::Portrait, Self::Left) => Self::Bottom,
            (Turn::Portrait, Self::Right) => Self::Top,
        }
    }
}

/// What a picture says of itself to the one that comes before it, or after it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stage {
    /// What is neither the title nor what the keys do.
    body: Place,
    /// What is selected in it.
    focus: Option<Place>,
    /// The words under it that say what OK does.
    ok: Option<Place>,
    /// Which tab this is, and of how many.
    tab: Option<(u8, u8)>,
    is_sheet: bool,
    has_more: bool,
}

impl Stage {
    pub const NONE: Self =
        Self { body: Place::ALL, focus: None, ok: None, tab: None, is_sheet: false, has_more: false };

    /// What OK opens comes out of here: the thing that is selected, or the words of OK.
    fn origin(&self) -> Option<Place> {
        self.focus.or(self.ok)
    }
}

/// These are for what lays a picture out.
impl Canvas<'_> {
    fn place(&self, area: Area) -> Place {
        let [(left, top), (right, bottom)] =
            [(area.x, area.y), (area.right() - 1, area.bottom() - 1)].map(|(x, y)| self.nearest(x, y));
        Place::new(left.min(right), top.min(bottom), left.max(right) + 1, top.max(bottom) + 1)
    }

    /// Everything but the title and what the keys do. Say it before that is drawn.
    pub(crate) fn hold_body(&mut self, area: Area) {
        let body = self.place(area);
        let stage = self.stage();
        (stage.body, stage.focus) = (body, None);
    }

    /// What is selected is here, and the screen that OK opens comes out of it. The largest one counts, and what
    /// [`Canvas::select`] turns over does so by itself.
    pub fn focus(&mut self, area: Area) {
        let place = self.place(area);
        let stage = self.stage();
        let size = |place: Place| place.width() * place.height();
        if place.is_in(stage.body) && stage.focus.is_none_or(|before| size(before) < size(place)) {
            stage.focus = Some(place);
        }
    }

    pub(crate) fn hold_ok(&mut self, area: Area) {
        self.stage().ok = Some(self.place(area));
    }

    pub(crate) fn hold_tab(&mut self, selected: usize, count: usize) {
        self.stage().tab = Some((selected as u8, count as u8));
    }

    /// It asks the person for something, so it comes from below and goes there again.
    pub(crate) fn be_sheet(&mut self) {
        self.stage().is_sheet = true;
    }

    /// Down opens more about it, from below.
    pub(crate) fn have_more(&mut self) {
        self.stage().has_more = true;
    }
}

/// Which way the next picture comes, as the person sees it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    /// What was selected opens, and becomes the screen.
    Into,
    /// The screen goes back into what it came out of.
    Back,
    /// It comes over what is there, from this side: Down from above, Up from below, and the others from beside it.
    Over(From),
    /// What is there goes away to this side, and the next one was under it.
    Away(From),
    /// The same for the lock, which is heavy: it falls over everything, and is lifted off.
    Shut,
    Lift,
    /// Another tab, from its side.
    Aside(From),
    /// One takes the place of the other: a result that of its work.
    Change,
    /// The picture turns to the way it is held now.
    Turn {
        is_clockwise: bool,
    },
    /// The water of the start rises, and the first screen is under it.
    Tide,
}

/// A side of the picture, as the person sees it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum From {
    Above,
    Below,
    Left,
    Right,
}

impl From {
    const fn side(self, turn: Turn) -> Side {
        let side = match self {
            Self::Above => Side::Top,
            Self::Below => Side::Bottom,
            Self::Left => Side::Left,
            Self::Right => Side::Right,
        };
        side.held(turn)
    }
}

impl Way {
    /// What two pictures of the same area say about the way between them. `opens` is whether the screen changed at all,
    /// and `is_down` whether Down did it.
    pub fn between(before: &Frame, after: &Frame, went: Option<Went>) -> Option<Self> {
        let (old, new) = (before.stage(), after.stage());
        if let (Some((from, count)), Some((to, same))) = (old.tab, new.tab)
            && from != to
            && count == same
        {
            return Some(Self::Aside(if to > from { From::Right } else { From::Left }));
        }
        Some(match went? {
            _ if new.is_sheet && !old.is_sheet => Self::Over(From::Below),
            _ if old.is_sheet && !new.is_sheet => Self::Away(From::Below),
            Went::Down if old.has_more => Self::Over(From::Below),
            Went::Back if new.has_more => Self::Away(From::Below),
            Went::Back => Self::Back,
            Went::Ok if old.origin().is_some() => Self::Into,
            Went::Ok | Went::Down | Went::ByItself => Self::Change,
        })
    }

    const fn lasts(self) -> u32 {
        match self {
            Self::Tide => TIDE,
            Self::Change => LASTS - FRAME,
            Self::Turn { .. } => LASTS + FRAME,
            _ => LASTS,
        }
    }

    /// To another way to hold it. Upright, the picture is a quarter of a turn to the left of where it was in landscape.
    pub const fn turn(from: Turn, to: Turn) -> Self {
        let is_clockwise = matches!(
            (from, to),
            (Turn::Portrait, Turn::Landscape)
                | (Turn::LeftHanded, Turn::Portrait)
                | (Turn::LeftHanded, Turn::Landscape)
        );
        Self::Turn { is_clockwise }
    }

    /// How thick the edge of what moves is.
    const fn edge(self) -> i32 {
        if matches!(self, Self::Shut | Self::Lift) { 6 } else { 1 }
    }
}

/// How the app got to another screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Went {
    /// With OK, or another key that opens what is selected.
    Ok,
    /// With Down, which opens more about what is there.
    Down,
    Back,
    /// No key did it.
    ByItself,
}

/// A picture on its way to the next one.
pub struct Passage {
    /// What is on the display.
    picture: Frame,
    way: Way,
    turn: Turn,
    /// Where it comes out of.
    from: Option<Place>,
    since: u32,
    /// When the last step was, if there was one.
    stepped: Option<u32>,
}

impl Passage {
    /// From the picture that is on the display.
    pub fn new(picture: Frame, way: Way, turn: Turn, now: u32) -> Self {
        let from = picture.stage().origin();
        Self { picture, way, turn, from, since: now, stepped: None }
    }

    /// Goes another way from here, because a key went down or something came. `before` is the picture that it was on its
    /// way to.
    pub fn turn_to(&mut self, before: &Frame, way: Way, turn: Turn, now: u32) {
        // What nobody saw yet is not where it comes from.
        if self.stepped.is_some() {
            self.from = before.stage().origin();
        }
        (self.way, self.turn, self.since, self.stepped) = (way, turn, now, None);
    }

    pub const fn is_over(&self, now: u32) -> bool {
        now.wrapping_sub(self.since) >= self.way.lasts()
    }

    /// Whether it is time for the next step.
    pub fn is_due(&self, now: u32) -> bool {
        self.stepped.is_none_or(|stepped| now.wrapping_sub(stepped) >= FRAME)
    }

    /// The picture for the display now, on the way to `next`, which may have changed since the last step.
    pub fn step(&mut self, next: &Frame, now: u32) -> &Frame {
        self.stepped = Some(now);
        let (new, gone) = (next.stage(), gone(now.wrapping_sub(self.since), self.way.lasts()));
        let Self { picture, turn, way, from, .. } = self;
        match *way {
            Way::Into => {
                let from = from.unwrap_or(new.body.middle());
                picture.lay_around(next, new.body);
                let open = from.toward(new.body, gone);
                picture.lay(next, open);
                picture.frame(open, new.body);
            }
            Way::Back => {
                let to = new.origin().unwrap_or(new.body.middle());
                let left = new.body.toward(to, gone);
                picture.lay_around(next, left);
                picture.frame(left, new.body);
            }
            Way::Over(from) | Way::Aside(from) => {
                let place = if matches!(way, Way::Aside(_)) { new.body } else { Place::ALL };
                picture.lay_around(next, place);
                picture.cover(next, place, from.side(*turn), gone, way.edge());
            }
            Way::Shut => picture.cover(next, Place::ALL, Side::Top.held(*turn), gone, way.edge()),
            Way::Away(from) => picture.uncover(next, from.side(*turn), gone, way.edge()),
            Way::Lift => picture.uncover(next, Side::Top.held(*turn), gone, way.edge()),
            Way::Change => {
                picture.lay_where(next, |x| {
                    let row = |y: usize| if DITHER[y % 4][x % 4] < gone * 16 / WHOLE { 0x1111 << y } else { 0 };
                    let rows: u64 = (0..4).map(row).sum();
                    rows * 0x0001_0001_0001_0001
                });
            }
            Way::Turn { is_clockwise } => picture.sweep(next, is_clockwise, gone),
            Way::Tide => picture.flood(next, *turn, gone, now),
        }
        &self.picture
    }
}

/// How much of the way it has gone after this time, from 0 to [`WHOLE`]. It starts fast and settles, and its first
/// picture is already on the way.
fn gone(age: u32, lasts: u32) -> i32 {
    let left = WHOLE * lasts.saturating_sub(age) as i32 / (lasts + FRAME) as i32;
    WHOLE - left * left / WHOLE
}

/// In which order the dots of each four by four change.
const DITHER: [[i32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// The rows of this column that the four blades of a propeller went over, a quarter of a turn each.
fn swept(x: i32, gone: i32, is_clockwise: bool) -> u64 {
    // From the middle of the display, which is between two dots.
    let across = 2 * x + 1 - WIDTH as i32;
    let is_over = |y: i32| {
        let down = 2 * y + 1 - HEIGHT as i32;
        let is_first = ((across > 0) == (down > 0)) == is_clockwise;
        let (along, over) = if is_first { (across, down) } else { (down, across) };
        // Along a square on its corner, which is near enough to an angle.
        over.abs() * WHOLE <= gone * (along.abs() + over.abs())
    };
    (0..HEIGHT as i32).filter(|y| is_over(*y)).fold(0, |rows, y| rows | 1 << y)
}

impl Frame {
    /// Takes these dots of another picture.
    fn lay_where(&mut self, from: &Self, rows: impl Fn(usize) -> u64) {
        for x in 0..WIDTH {
            let rows = rows(x);
            self.set_column(x, self.column(x) & !rows | from.column(x) & rows);
        }
    }

    fn lay(&mut self, from: &Self, place: Place) {
        self.lay_where(from, |x| if place.columns().contains(&x) { place.rows() } else { 0 });
    }

    /// Everything but this place.
    fn lay_around(&mut self, from: &Self, place: Place) {
        self.lay_where(from, |x| if place.columns().contains(&x) { !place.rows() } else { u64::MAX });
    }

    fn ink(&mut self, place: Place, is_dark: bool) {
        for x in place.columns() {
            let (now, rows) = (self.column(x), place.rows());
            self.set_column(x, if is_dark { now | rows } else { now & !rows });
        }
    }

    /// A line along the edge of what opens or closes, with some air on its inside. There is none where it already is at
    /// the edge of all of it.
    fn frame(&mut self, open: Place, all: Place) {
        let is_there = |side: Side| match side {
            Side::Left => open.left > all.left,
            Side::Right => open.right < all.right,
            Side::Top => open.top > all.top,
            Side::Bottom => open.bottom < all.bottom,
        };
        for (deep, is_dark) in [(2, false), (1, true)] {
            for side in [Side::Left, Side::Right, Side::Top, Side::Bottom].into_iter().filter(|side| is_there(*side)) {
                self.ink(open.beside(side, deep), is_dark);
            }
        }
    }

    /// The next one comes over it from this side, behind an edge.
    fn cover(&mut self, next: &Self, place: Place, side: Side, gone: i32, edge: i32) {
        let most = if matches!(side, Side::Left | Side::Right) { place.width() } else { place.height() };
        let deep = most * gone / WHOLE;
        let over = place.beside(side, deep);
        self.lay(next, over);
        self.ink(over.beside(side.opposite(), edge + 1), false);
        self.ink(over.beside(side.opposite(), edge), true);
    }

    /// It goes away to this side, and the next one is under it.
    fn uncover(&mut self, next: &Self, side: Side, gone: i32, edge: i32) {
        let most = if matches!(side, Side::Left | Side::Right) { WIDTH } else { HEIGHT } as i32;
        let left = Place::ALL.beside(side, most * (WHOLE - gone) / WHOLE);
        self.lay_around(next, left);
        self.ink(left.beside(side.opposite(), edge + 1), false);
        self.ink(left.beside(side.opposite(), edge), true);
    }

    /// The blades leave the next one behind them.
    fn sweep(&mut self, next: &Self, is_clockwise: bool, gone: i32) {
        /// How far a blade is ahead of the air behind it, and that of the next picture.
        const BLADE: i32 = WHOLE / 14;
        let over = |x: usize, behind: i32| swept(x as i32, gone - behind, is_clockwise);
        self.lay_where(next, |x| over(x, 2 * BLADE));
        for x in 0..WIDTH {
            let (air, behind) = (over(x, BLADE), over(x, 2 * BLADE));
            self.set_column(x, (self.column(x) | over(x, 0) & !air) & !(air & !behind));
        }
    }

    /// The next one is under the water, which rises to the top with a wave of its own.
    fn flood(&mut self, next: &Self, turn: Turn, gone: i32, now: u32) {
        let most = if turn == Turn::Portrait { WIDTH } else { HEIGHT } as i32;
        let level = most - (most + 3) * gone / WHOLE;
        let wave = |along: i32| level + WAVES[(along + (now / FRAME) as i32).rem_euclid(WAVES.len() as i32) as usize];
        // The column of rows in which the water is below this line, or on it.
        let under = |x: usize, deep: i32| -> u64 {
            let x = x as i32;
            let from = |row: i32| u64::MAX.checked_shl(row.max(0) as u32).unwrap_or(0);
            match turn {
                Turn::Landscape => from(wave(x) + deep),
                Turn::LeftHanded => !from(HEIGHT as i32 - wave(x) - deep),
                Turn::Portrait => (0..HEIGHT as i32).filter(|y| x >= wave(*y) + deep).fold(0, |rows, y| rows | 1 << y),
            }
        };
        self.lay_where(next, |x| under(x, 3));
        for x in 0..WIDTH {
            let (line, air) = (under(x, 0) & !under(x, 1), under(x, 1) & !under(x, 3));
            self.set_column(x, self.column(x) & !air | line);
        }
    }
}

/// Closes the picture that is there, as the device goes off: to a line, to a dot, and to nothing.
pub(crate) fn close(canvas: &mut Canvas<'_>, age: u32) {
    /// Where the line is all that is left.
    const TO_LINE: u32 = 5 * FRAME;
    let (width, height) = (canvas.width(), canvas.height());
    let left = |age: u32, lasts: u32, most: i32| most * (WHOLE - gone(age, lasts)) / WHOLE;
    let open = if age < TO_LINE { left(age, TO_LINE, height).max(2) } else { 2 };
    let across = match age.checked_sub(TO_LINE) {
        None => width,
        Some(age) if age < CLOSING - TO_LINE - FRAME => left(age, CLOSING - TO_LINE - FRAME, width).max(4),
        Some(_) => 0,
    };
    let left = canvas.area().center(across, open);
    canvas.fill(Area::new(0, 0, width, left.y), Ink::Clear);
    canvas.fill(Area::new(0, left.bottom(), width, height - left.bottom()), Ink::Clear);
    canvas.fill(Area::new(0, left.y, left.x, open), Ink::Clear);
    canvas.fill(Area::new(left.right(), left.y, width - left.right(), open), Ink::Clear);
    canvas.fill(Area { height: 1, ..left }, Ink::Dark);
    canvas.fill(Area { y: left.bottom() - 1, height: 1, ..left }, Ink::Dark);
    if canvas.moment().motion == Motion::Full {
        canvas.keep_moving();
    }
}
