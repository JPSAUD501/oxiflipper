// SPDX-License-Identifier: GPL-3.0-only

//! Where on the device to hold a card, a key or a reader. Nobody can guess it: the antennas are behind the back, and
//! the pins of a key are in one corner of it.

use crate::{
    Drawing, Icon,
    canvas::{Area, Canvas, Motion},
    drawing,
    frame::Ink,
    message::Picture,
    motion::STEP,
};

/// What meets the back of the device, which is seen from behind, with its top up. The window for infrared is the bar at
/// the right, and the three pins are under it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    /// A card or a tag comes to the back.
    Card,
    /// The back goes to a reader on a wall.
    Reader,
    /// A key comes to the pins.
    Key,
    /// The pins go to a reader for keys on a wall.
    KeyReader,
}

/// Seen in photographs of the documentation of the device: the pins for keys are in the corner under the window.
const BACK: Drawing = drawing!(
    "....##############################........"
    "..##################################......"
    ".####################################....."
    "######.######################.###.####...."
    "#################################..####..."
    "##################################..####.."
    "###################################..####."
    "####################################..####"
    "###############################...########"
    "#############################.......######"
    "#############################.#.#.#.######"
    "#############################.......######"
    ".#####.########################...######.."
    "..#####################################..."
    "....#################################....."
);

const CARD: Drawing = drawing!(
    "..####################.."
    ".#....................#."
    "#......................#"
    "#..#####...............#"
    "#..#.#.#...............#"
    "#..#####...............#"
    "#..#.#.#...............#"
    "#..#####...............#"
    "#......................#"
    "#......................#"
    "#..###.###.###.###.....#"
    "#......................#"
    "#......................#"
    ".#....................#."
    "..####################.."
);

const READER: Drawing = drawing!(
    ".####################."
    "#....................#"
    "#.................##.#"
    "#.................##.#"
    "#....................#"
    "#.......#######......#"
    "#......#.......#.....#"
    "#.....#..#####..#....#"
    "#.......#.....#......#"
    "#......#..###..#.....#"
    "#........#...#.......#"
    "#....................#"
    "#..........#.........#"
    "#....................#"
    "#....................#"
    "#..################..#"
    "#....................#"
    "#..################..#"
    "#....................#"
    ".####################."
);

const KEY: Drawing = drawing!(
    "....#####...."
    "..##.....##.."
    ".#...###...#."
    ".#.##...##.#."
    "#..#.....#..#"
    "#.#.......#.#"
    "#.#.......#.#"
    "#.#.......#.#"
    "#..#.....#..#"
    ".#.##...##.#."
    ".#...###...#."
    "..##.....##.."
    "....#####...."
);

const SOCKET: Drawing = drawing!(
    "....#####...."
    "..#########.."
    ".###.....###."
    ".##.......##."
    "##.........##"
    "##....#....##"
    "##...###...##"
    "##....#....##"
    "##.........##"
    ".##.......##."
    ".###.....###."
    "..#########.."
    "....#####...."
);

const WAVE: Drawing = drawing!(
    "#.."
    ".#."
    ".##"
    ".##"
    ".##"
    ".#."
    "#.."
);

impl Hold {
    pub(crate) const WIDTH: i32 = 44;
    pub(crate) const HEIGHT: i32 = 36;

    /// The same with an icon alone, for where there is no room to say where.
    pub(crate) const fn small(self, is_on: bool) -> Picture<'static> {
        match (self, is_on) {
            (Self::Card, false) => Picture::Icon(Icon::Card),
            (Self::Card, true) => Picture::Receiving(Icon::Card),
            (Self::Reader, false) => Picture::Icon(Icon::Badge),
            (Self::Reader, true) => Picture::Emitting(Icon::Badge),
            (Self::Key | Self::KeyReader, false) => Picture::Icon(Icon::Contact),
            (Self::Key, true) => Picture::Receiving(Icon::Contact),
            (Self::KeyReader, true) => Picture::Emitting(Icon::Contact),
        }
    }

    /// What moves is what the person holds in the hand that moves: the thing, or the device on its way to a wall. It
    /// comes once and stays, because the person is the one who does it now.
    pub(crate) fn draw(self, canvas: &mut Canvas<'_>, is_on: bool) {
        const DROP: i32 = 2;
        const STEPS: u32 = 3;
        /// How long a wave is there, and then is not.
        const BEAT: u32 = 3 * STEP;
        let moment = canvas.moment();
        // Whoever reads all at once is a program, and sees it where it stays.
        let step = match moment.motion {
            Motion::Full if !moment.reads_all => (moment.age / STEP).min(STEPS),
            _ => STEPS,
        };
        let away = DROP * (STEPS - step) as i32;
        if step < STEPS {
            canvas.moves(STEP);
        }
        if is_on {
            canvas.moves(BEAT - moment.now % BEAT);
        }
        let has_waves = is_on && (moment.reads_all || moment.now / BEAT % 3 != 1);
        let (thing, x, y) = match self {
            Self::Card => (&CARD, 4, 9 + away),
            Self::Reader => (&READER, 6, 11),
            Self::Key => (&KEY, 26, 14 + away),
            Self::KeyReader => (&SOCKET, 26, 14),
        };
        let goes_to_a_wall = matches!(self, Self::Reader | Self::KeyReader);
        if goes_to_a_wall {
            draw_wall(canvas);
        }
        canvas.draw(&BACK, 0, if goes_to_a_wall { -away } else { 0 });
        for row in 0..thing.height() {
            let dark = |column: &i32| thing.is_dark(*column, row);
            let ends = (0..thing.width()).find(dark).zip((0..thing.width()).rev().find(dark));
            if let Some((first, last)) = ends {
                // A clear dot all around it, so that it stands before what is behind.
                canvas.fill(Area::new(x + first - 1, y + row - 1, last - first + 3, 3), Ink::Clear);
            }
        }
        canvas.draw(thing, x, y);
        if has_waves {
            let y = y - if matches!(self, Self::Card | Self::Key) { away } else { 0 };
            let y = y + thing.height() - WAVE.height() - 1;
            let (left, right) = (x - 2, x + thing.width() + 1);
            for edge in [left - WAVE.width(), right] {
                canvas.fill(Area::new(edge, y - 1, WAVE.width() + 1, WAVE.height() + 2), Ink::Clear);
            }
            for (column, row) in WAVE.dots() {
                let column = if goes_to_a_wall { column } else { WAVE.width() - 1 - column };
                canvas.dot(left - column, y + row, Ink::Dark);
                canvas.dot(right + column, y + row, Ink::Dark);
            }
        }
    }
}

fn draw_wall(canvas: &mut Canvas<'_>) {
    const BRICK: i32 = 12;
    const COURSE: i32 = 6;
    // It ends before the words beside it begin.
    const END: i32 = Hold::WIDTH - 2;
    for (course, y) in (18..Hold::HEIGHT).step_by(COURSE as usize).enumerate() {
        canvas.fill(Area::new(0, y, END, 1), Ink::Dark);
        let first = if course % 2 == 0 { 9 } else { 3 };
        for x in (first..END).step_by(BRICK as usize) {
            canvas.fill(Area::new(x, y, 1, COURSE), Ink::Dark);
        }
    }
}
