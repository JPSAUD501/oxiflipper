// SPDX-License-Identifier: GPL-3.0-only

//! Where the display of the toy goes on ours.

use oxiflipper_design::{Area, Canvas, Ink, Key};

use crate::{
    art::{ICON, SIZE},
    toy::{Buttons, COLUMNS, ICONS, Picture, ROWS},
};

/// How the pet is shown while the device is held sideways. Held upright there is one way that uses all of the width.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Layout {
    Small,
    #[default]
    Big,
    /// It fills the display, and an icon covers a corner of it while it is on.
    Full,
    /// The top of the toy is on the left, for who turns the device.
    TurnedLeft,
    TurnedRight,
}

/// Which way the top of the toy points.
#[derive(Clone, Copy)]
enum Top {
    Up,
    Left,
    Right,
}

struct Place {
    top: Top,
    /// Where the picture starts, and how large a dot is.
    x: i32,
    y: i32,
    dot: i32,
}

impl Layout {
    pub const ALL: [Self; 5] = [Self::Small, Self::Big, Self::Full, Self::TurnedLeft, Self::TurnedRight];

    /// What the file of the settings calls it.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Small => "Small",
            Self::Big => "Big",
            Self::Full => "Full",
            Self::TurnedLeft => "Turned left",
            Self::TurnedRight => "Turned right",
        }
    }

    pub const fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }

    pub const fn previous(self) -> Self {
        Self::ALL[(self as usize + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    /// The keys of the toy that a key of the device is, and none for Back. For whoever turned the device the keys turn
    /// with it. What is over the others is A and C at once.
    pub fn buttons(self, key: Key) -> Buttons {
        const BOTH: Buttons = Buttons::A.and(Buttons::C);
        // As the person sees them: on the left, under OK, on the right, over it.
        let [left, under, right, over] = match self {
            Self::Small | Self::Big | Self::Full => [Key::Left, Key::Down, Key::Right, Key::Up],
            Self::TurnedLeft => [Key::Down, Key::Right, Key::Up, Key::Left],
            Self::TurnedRight => [Key::Up, Key::Left, Key::Down, Key::Right],
        };
        match key {
            Key::Back => Buttons::NONE,
            key if key == left => Buttons::A,
            key if key == right => Buttons::C,
            key if key == over => BOTH,
            key if key == under || key == Key::Ok => Buttons::B,
            _ => Buttons::NONE,
        }
    }
}

impl Place {
    const fn of(layout: Layout, is_portrait: bool) -> Self {
        let (top, x, y, dot) = match layout {
            _ if is_portrait => (Top::Up, 0, 48, 2),
            Layout::Small => (Top::Up, 32, 16, 2),
            Layout::Big => (Top::Up, 16, 8, 3),
            Layout::Full => (Top::Up, 0, 0, 4),
            Layout::TurnedLeft => (Top::Left, 48, 0, 2),
            Layout::TurnedRight => (Top::Right, 48, 0, 2),
        };
        Self { top, x, y, dot }
    }
}

/// The corner of an icon.
const fn icon_at(layout: Layout, is_portrait: bool, icon: usize) -> (i32, i32) {
    let (along, is_lower) = ((icon % 4) as i32, icon >= 4);
    // Over or under the picture, or on its left or right.
    let (over, beside) = (if is_lower { 50 } else { 0 }, 1 + 16 * along);
    match layout {
        _ if is_portrait => (beside, if is_lower { 86 } else { 28 }),
        Layout::Small => (32 + beside, over),
        // Over and under it there is no room for them.
        Layout::Big => (if is_lower { 113 } else { 1 }, beside),
        Layout::Full => (38 * along, over),
        Layout::TurnedLeft => (if is_lower { 84 } else { 30 }, 50 - beside),
        Layout::TurnedRight => (if is_lower { 30 } else { 84 }, beside),
    }
}

pub fn draw(picture: &Picture, layout: Layout, canvas: &mut Canvas<'_>) {
    let is_portrait = canvas.is_portrait();
    let Place { top, x, y, dot } = Place::of(layout, is_portrait);
    for row in 0..ROWS {
        for column in (0..COLUMNS).filter(|column| picture.is_dark(*column, row)) {
            let (across, down) = turned(top, column as i32, row as i32, [COLUMNS as i32, ROWS as i32]);
            canvas.fill(Area::new(x + dot * across, y + dot * down, dot, dot), Ink::Dark);
        }
    }
    let covers = layout == Layout::Full && !is_portrait;
    for (icon, drawing) in (0..ICONS).zip(&ICON) {
        let (x, y) = icon_at(layout, is_portrait, icon);
        if !picture.is_lit(icon) {
            // Where it will be. The keys go from one to the next, so it helps to see how many there are.
            if !covers {
                canvas.fill(Area::new(x + SIZE / 2 - 1, y + SIZE / 2 - 1, 2, 2), Ink::Dark);
            }
            continue;
        }
        canvas.fill(Area::new(x, y, SIZE, SIZE), Ink::Clear);
        for (column, row) in drawing.dots() {
            let (across, down) = turned(top, column, row, [SIZE, SIZE]);
            canvas.dot(x + across, y + down, Ink::Dark);
        }
    }
}

/// Where a dot goes when what it is in, of this width and height, is turned.
const fn turned(top: Top, column: i32, row: i32, [width, height]: [i32; 2]) -> (i32, i32) {
    match top {
        Top::Up => (column, row),
        Top::Left => (row, width - 1 - column),
        Top::Right => (height - 1 - row, column),
    }
}
