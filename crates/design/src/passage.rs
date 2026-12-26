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
        let on_way = |from: u8, to: u8| (i32::from(from) + (i32::from(to) - i32::from(from)) * gone / WHOLE) as u8;
        Self {
            left: on_way(self.left, other.left),
            top: on_way(self.top, other.top),
            right: on_way(self.right, other.right),
            bottom: on_way(self.bottom, other.bottom),
        }
    }

    /// Nothing but the line along one side.
    const fn side(self, side: Side) -> Self {
        match side {
            Side::Left => Self { right: self.left, ..self },
            Side::Right => Self { left: self.right, ..self },
            Side::Top => Self { bottom: self.top, ..self },
            Side::Bottom => Self { top: self.bottom, ..self },
        }
    }

    /// So much less on each side, except where it is already at the side of all of it.
    fn within(self, all: Self, less: u8) -> Self {
        let Self { left, top, right, bottom } = self;
        Self {
            left: if left > all.left { left + less } else { left },
            top: if top > all.top { top + less } else { top },
            right: if right < all.right { right.saturating_sub(less) } else { right },
            bottom: if bottom < all.bottom { bottom.saturating_sub(less) } else { bottom },
        }
    }

    /// The rows of it in this column.
    fn rows(self, x: usize) -> u64 {
        if !(self.left..self.right).contains(&(x as u8)) || self.top >= self.bottom {
            return 0;
        }
        (u64::MAX >> (HEIGHT as u32 - self.height() as u32)) << self.top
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
    const fn edge(self) -> u8 {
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
        let (turn, way) = (*turn, *way);
        // What grows or shrinks, in which part of the display, and whether the next picture is in it or around it.
        let (all, from, to, is_inside) = match way {
            Way::Into => (new.body, from.unwrap_or(new.body.middle()), new.body, true),
            Way::Back => (new.body, new.body, new.origin().unwrap_or(new.body.middle()), false),
            Way::Aside(from) => (new.body, new.body.side(from.side(turn)), new.body, true),
            Way::Over(from) => (Place::ALL, Place::ALL.side(from.side(turn)), Place::ALL, true),
            Way::Shut => (Place::ALL, Place::ALL.side(From::Above.side(turn)), Place::ALL, true),
            Way::Away(to) => (Place::ALL, Place::ALL, Place::ALL.side(to.side(turn)), false),
            Way::Lift => (Place::ALL, Place::ALL, Place::ALL.side(From::Above.side(turn)), false),
            Way::Change => {
                let rows = |x: usize| {
                    let row = |y: usize| if DITHER[y][x % 4] < gone * 16 / WHOLE { 0x1111 << y } else { 0 };
                    Rows { next: (0..4).map(row).sum::<u64>() * 0x0001_0001_0001_0001, ..Rows::OLD }
                };
                return picture.mix(next, &rows);
            }
            Way::Turn { is_clockwise } => {
                return picture.mix(next, &|x| Rows::behind(BLADE, BLADE, &|y| swept(x as i32, y, gone, is_clockwise)));
            }
            Way::Tide => {
                let most = if turn == Turn::Portrait { WIDTH } else { HEIGHT } as i32;
                let level = most - (most + 3) * gone / WHOLE;
                let step = (now / FRAME % WAVES.len() as u32) as usize;
                let wave = |along: usize| level + WAVES[(along + step) % WAVES.len()];
                let depth = |x: usize, y: i32| match turn {
                    Turn::Landscape => y - wave(x),
                    Turn::LeftHanded => HEIGHT as i32 - 1 - y - wave(x),
                    Turn::Portrait => x as i32 - wave(y as usize),
                };
                return picture.mix(next, &|x| Rows::behind(1, 2, &|y| depth(x, y)));
            }
        };
        let part = from.toward(to, gone);
        // A line along what moves, and some air on its inside.
        let (line, air) = (part.within(all, way.edge()), part.within(all, way.edge() + 1));
        picture.mix(next, &|x| {
            let [all, part, line, air] = [all, part, line, air].map(|place| place.rows(x));
            Rows { next: if is_inside { !all | part } else { !part }, dark: part & !line, clear: line & !air }
        })
    }
}

/// What becomes of the rows of one column. Those that nothing is said about stay.
struct Rows {
    next: u64,
    dark: u64,
    clear: u64,
}

impl Rows {
    const OLD: Self = Self { next: 0, dark: 0, clear: 0 };

    /// Something goes over the picture with a line at its front, some air behind that, and then the next picture. `far`
    /// is how far behind the front a row is.
    fn behind(line: i32, air: i32, far: &dyn Fn(i32) -> i32) -> Self {
        (0..HEIGHT as i32).fold(Self::OLD, |mut rows, y| {
            let far = far(y);
            let place = match far {
                ..0 => return rows,
                _ if far < line => &mut rows.dark,
                _ if far < line + air => &mut rows.clear,
                _ => &mut rows.next,
            };
            *place |= 1 << y;
            rows
        })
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

/// How wide a blade is, as a part of its way.
const BLADE: i32 = WHOLE / 14;

/// How far behind them the four blades of a propeller left this dot, a quarter of a turn each.
fn swept(x: i32, y: i32, gone: i32, is_clockwise: bool) -> i32 {
    // From the middle of the display, which is between two dots.
    let (across, down) = (2 * x + 1 - WIDTH as i32, 2 * y + 1 - HEIGHT as i32);
    let is_first = ((across > 0) == (down > 0)) == is_clockwise;
    let over = if is_first { down } else { across }.abs();
    // Along a square on its corner, which is near enough to an angle.
    gone - over * WHOLE / (across.abs() + down.abs())
}

impl Frame {
    fn mix(&mut self, next: &Self, rows: &dyn Fn(usize) -> Rows) -> &Self {
        for x in 0..WIDTH {
            let Rows { next: rows, dark, clear } = rows(x);
            self.set_column(x, (self.column(x) & !rows | next.column(x) & rows) & !clear | dark);
        }
        self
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
