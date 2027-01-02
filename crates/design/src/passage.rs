// SPDX-License-Identifier: GPL-3.0-only

//! How one whole picture becomes the next. The language is in docs/design/interface.md, under Motion.
//!
//! There is no picture beside the new one. Each step turns more of what is on the display into it, in place. So a passage
//! that is cut goes on from what the person sees, and never jumps.

use crate::{
    canvas::{Area, Canvas},
    curve::{WHOLE, mix, part, settle},
    frame::{Display, Frame, HEIGHT, WIDTH},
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
        let on_way = |from: u8, to: u8| mix(from.into(), to.into(), gone) as u8;
        Self {
            left: on_way(self.left, other.left),
            top: on_way(self.top, other.top),
            right: on_way(self.right, other.right),
            bottom: on_way(self.bottom, other.bottom),
        }
    }

    /// Nothing but the line along one side, which the person sees there.
    const fn side(self, from: From, turn: Turn) -> Self {
        // So many quarters of a turn from there to the display as it is built.
        let turned = match turn {
            Turn::Landscape => 0,
            Turn::LeftHanded => 2,
            Turn::Portrait => 3,
        };
        match (from as u8 + turned) % 4 {
            0 => Self { bottom: self.top, ..self },
            1 => Self { left: self.right, ..self },
            2 => Self { top: self.bottom, ..self },
            _ => Self { right: self.left, ..self },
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

    fn band(self) -> Band {
        let rows = from_row(self.top.into()) & !from_row(self.bottom.into());
        Band { left: self.left, right: self.right, rows }
    }
}

/// A place, for whoever goes over the columns of the display.
#[derive(Clone, Copy)]
struct Band {
    left: u8,
    right: u8,
    /// Its rows in each of its columns.
    rows: u64,
}

impl Band {
    fn rows(self, x: usize) -> u64 {
        if (self.left..self.right).contains(&(x as u8)) { self.rows } else { 0 }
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
    /// What goes on, or how it ended.
    scene: Option<Place>,
    /// Which tab this is, and of how many.
    pub tab: Option<(u8, u8)>,
    /// It asks the person for something, so it comes from below and goes there again.
    pub is_sheet: bool,
    /// Down opens more about it, from below.
    pub has_more: bool,
    /// It brings itself in, so nothing else does.
    comes_in: bool,
}

impl Stage {
    pub const NONE: Self = Self {
        body: Place::ALL,
        focus: None,
        ok: None,
        scene: None,
        tab: None,
        is_sheet: false,
        has_more: false,
        comes_in: false,
    };

    /// What OK opens comes out of here: the thing that is selected, or the words of OK.
    fn origin(&self) -> Option<Place> {
        self.focus.or(self.ok)
    }
}

/// These are for what lays a picture out.
impl Canvas<'_> {
    fn place(&self, area: Area) -> Place {
        let (columns, rows) = self.nearest(area);
        let [left, top, right, bottom] = [columns.start, rows.start, columns.end, rows.end].map(|edge| edge as u8);
        Place { left, top, right, bottom }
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
        if !cfg!(feature = "said") {
            return;
        }
        let place = self.place(area);
        let stage = self.stage();
        let size = |place: Place| place.width() * place.height();
        if place.is_in(stage.body) && stage.focus.is_none_or(|before| size(before) < size(place)) {
            stage.focus = Some(place);
        }
    }

    /// The same for a bar that is still on its way there: the screen comes out of what the person sees.
    pub(crate) fn move_focus(&mut self, area: Area) {
        let place = self.place(area);
        let focus = &mut self.stage().focus;
        *focus = focus.map(|_| place);
    }

    pub(crate) fn hold_scene(&mut self, area: Area) {
        self.stage().scene = Some(self.place(area));
    }

    pub(crate) fn hold_ok(&mut self, area: Area) {
        self.stage().ok = Some(self.place(area));
    }

    /// Something on it brings it in, as the dolphin does each step of the first start.
    pub(crate) fn come_in(&mut self) {
        self.stage().comes_in = true;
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
    Right,
    Below,
    Left,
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

    /// In milliseconds.
    pub const fn lasts(self) -> u32 {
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

/// The way of the display to the next picture.
pub struct Passage {
    way: Way,
    turn: Turn,
    /// Where it comes out of.
    from: Option<Place>,
    /// Something went on, on the picture that it began with.
    had_scene: bool,
    since: u32,
    /// When the last step was, if there was one.
    stepped: Option<u32>,
}

impl Passage {
    /// From this picture, which is on the display.
    pub fn new(before: &Frame, way: Way, turn: Turn, now: u32) -> Self {
        let (from, had_scene) = (before.stage().origin(), before.stage().scene.is_some());
        Self { way, turn, from, had_scene, since: now, stepped: None }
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
        self.left(now) == 0
    }

    /// How long it takes yet, in milliseconds.
    pub const fn left(&self, now: u32) -> u32 {
        self.way.lasts().saturating_sub(now.wrapping_sub(self.since))
    }

    /// When the next step is due, in milliseconds.
    pub fn next_in(&self, now: u32) -> u32 {
        self.stepped.map_or(0, |stepped| FRAME.saturating_sub(now.wrapping_sub(stepped))).min(self.left(now))
    }

    /// Whether the scene goes on in its place while the words around it change. Then its end comes out of it at once, and
    /// not after the passage.
    pub fn keeps_scene(&self, next: &Frame) -> bool {
        self.way == Way::Change && self.had_scene && next.stage().scene.is_some()
    }

    /// Whether what the person moves goes with it, and does not wait for its end: the mark goes to the next tab as the
    /// tab comes.
    pub const fn goes_along(&self) -> bool {
        matches!(self.way, Way::Aside(_))
    }

    /// Takes the display on, on the way to `next`, which may have changed since the last step.
    pub fn step(&mut self, next: &Frame, now: u32, display: &mut dyn Display) {
        let keeps_scene = self.keeps_scene(next);
        self.stepped = Some(now);
        let (way, turn, new) = (self.way, self.turn, next.stage());
        let gone = gone(now.wrapping_sub(self.since), way.lasts());
        // What grows or shrinks, and in which part of the display. When it goes, the next picture is around it.
        let (body, whole, middle) = (new.body, Place::ALL, new.body.middle());
        let (all, from, to) = match way {
            Way::Into => (body, self.from.unwrap_or(middle), body),
            Way::Back => (body, body, new.origin().unwrap_or(middle)),
            Way::Aside(from) => (body, body.side(from, turn), body),
            Way::Over(from) => (whole, whole.side(from, turn), whole),
            Way::Away(to) => (whole, whole, whole.side(to, turn)),
            Way::Lift => (whole, whole, whole.side(From::Above, turn)),
            _ => (whole, whole.side(From::Above, turn), whole),
        };
        let goes = matches!(way, Way::Back | Way::Away(_) | Way::Lift);
        let part = from.toward(to, gone);
        // What is over the picture, what is behind the line at its front, and what is behind the air after that.
        let levels = [0, way.edge(), way.edge() + 1].map(|less| part.within(all, less).band());
        let (all, scene) = (all.band(), new.scene.filter(|_| keeps_scene).map(Place::band));
        let water = Water::after(gone, turn, now);
        let is_turned_over = next.is_turned_over();
        for x in 0..WIDTH {
            let level = |at: u8| match way {
                Way::Change => 0,
                Way::Turn { is_clockwise } => swept(x, gone - i32::from(at) * BLADE, is_clockwise),
                Way::Tide => water.rows(x, i32::from(at + at / 2)),
                _ => levels[usize::from(at)].rows(x),
            };
            let (front, inside, behind) = (level(0), level(1), level(2));
            let rows = match way {
                Way::Change => dither(x, gone) | scene.map_or(0, |scene| scene.rows(x)),
                Way::Turn { .. } | Way::Tide => behind,
                _ if goes => !front,
                _ => !all.rows(x) | front,
            };
            let (line, air) = (front & !inside, inside & !behind);
            let (dark, clear) = if is_turned_over { (air, line) } else { (line, air) };
            display.set_column(x, (display.column(x) & !rows | next.column(x) & rows) & !clear | dark);
        }
    }
}

/// The water of the start.
struct Water {
    turn: Turn,
    step: usize,
    /// Where it is, from the side that it rises to.
    level: i32,
    /// Upright it rises from one side of the display to the other, so a column of it is all at one depth but for the waves.
    /// This is where they are at least so high.
    waves: [u64; 2],
}

impl Water {
    fn after(gone: i32, turn: Turn, now: u32) -> Self {
        let most = if turn == Turn::Portrait { WIDTH } else { HEIGHT } as i32;
        let step = (now / FRAME % WAVES.len() as u32) as usize;
        let mut waves = [0; 2];
        for y in 0..HEIGHT {
            for (rows, high) in waves.iter_mut().zip(1..) {
                *rows |= u64::from(WAVES[(y + step) % WAVES.len()] >= high) << y;
            }
        }
        Self { turn, step, level: most - (most + 3) * gone / WHOLE, waves }
    }

    /// The rows of this column that are so far under it.
    fn rows(&self, x: usize, far: i32) -> u64 {
        let (level, wave) = (self.level + far, WAVES[(x + self.step) % WAVES.len()]);
        match self.turn {
            Turn::Landscape => from_row(level + wave),
            Turn::LeftHanded => !from_row(HEIGHT as i32 - level - wave),
            Turn::Portrait => match x as i32 - level {
                ..0 => 0,
                0 => !self.waves[0],
                1 => !self.waves[1],
                2.. => u64::MAX,
            },
        }
    }
}

/// This row and all under it.
const fn from_row(row: i32) -> u64 {
    match row {
        ..=0 => u64::MAX,
        64.. => 0,
        _ => u64::MAX << row,
    }
}

/// Dots of the next picture here and there, and more of them each time.
fn dither(x: usize, gone: i32) -> u64 {
    /// In which order the dots of each four by four change.
    const ORDER: [[u8; 4]; 4] = [[0, 12, 3, 15], [8, 4, 11, 7], [2, 14, 1, 13], [10, 6, 9, 5]];
    let is_next = |order: u8| i32::from(order) < gone * 16 / WHOLE;
    let four = ORDER[x % 4].iter().rev().fold(0, |rows, order| rows << 1 | u32::from(is_next(*order)));
    let half = four * 0x1111_1111;
    u64::from(half) << 32 | u64::from(half)
}

/// How much of the way it has gone after this time, from 0 to [`WHOLE`]. Its first picture is already on the way.
fn gone(age: u32, lasts: u32) -> i32 {
    settle(part(age + FRAME, 0, lasts + FRAME))
}

/// How wide a blade is, as a part of its way.
const BLADE: i32 = WHOLE / 14;

/// The rows of a column that the four blades of a propeller went over, a quarter of a turn each.
fn swept(x: usize, gone: i32, is_clockwise: bool) -> u64 {
    const MIDDLE: i32 = HEIGHT as i32 / 2;
    if !(1..WHOLE).contains(&gone) {
        return from_row(if gone > 0 { 0 } else { HEIGHT as i32 });
    }
    // In halves of a dot, because the middle of the display is between two of them. The angle goes along a square on its
    // corner, which is near enough. In half of the column a blade begins at the middle, and in the other at the edge.
    let across = 2 * x as i32 + 1 - WIDTH as i32;
    let near = (across.abs() * gone / (WHOLE - gone) + 1) / 2;
    let far = (across.abs() * (WHOLE - gone) + gone - 1) / gone / 2;
    if (across > 0) == is_clockwise {
        !from_row(MIDDLE - far) | from_row(MIDDLE) & !from_row(MIDDLE + near)
    } else {
        from_row(MIDDLE - near) & !from_row(MIDDLE) | from_row(MIDDLE + far)
    }
}

impl Frame {
    /// Whether something on it brings it in, so that no [`Passage`] leads here.
    pub const fn comes_in(&self) -> bool {
        self.stage().comes_in
    }
}
