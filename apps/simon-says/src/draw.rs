// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Canvas, Drawing, Ink, Line, Weight, drawing, numerals_width};

use crate::{
    game::{LIVES, Way},
    words::Words,
};

/// The four sides, for the screen before a game.
pub const SIDES: Drawing = drawing! {
    "....#####...."
    "...#######..."
    "....#####...."
    ".#...###...#."
    "##....#....##"
    "#.#.......#.#"
    "#..#.....#..#"
    "#.#.......#.#"
    "##.........##"
    ".#....#....#."
    ".....#.#....."
    "....#...#...."
    "....#####...."
};
const HEART: Drawing = drawing!(".##.##." "#######" "#######" ".#####." "..###.." "...#...");
const NO_HEART: Drawing = drawing!(".##.##." "#..#..#" "#.....#" ".#...#." "..#.#.." "...#...");

/// From the middle of the board to its edge.
const RADIUS: i32 = 28;
/// What is left free in the middle.
const HUB: i32 = 6;

/// The side of the board on which this place is, from the middle. Two that touch have a gap between them.
fn side(x: i32, y: i32) -> Option<Way> {
    let far = x * x + y * y;
    let is_on = (HUB * HUB..=RADIUS * RADIUS).contains(&far) && (x.abs() - y.abs()).abs() > 2;
    is_on.then_some(match (x.abs() > y.abs(), x < 0, y < 0) {
        (true, true, _) => Way::Left,
        (true, false, _) => Way::Right,
        (false, _, true) => Way::Up,
        (false, _, false) => Way::Down,
    })
}

fn draw_board(lit: Option<Way>, x: i32, y: i32, canvas: &mut Canvas<'_>) {
    let places = || -RADIUS..=RADIUS;
    for (right, down) in places().flat_map(|down| places().map(move |right| (right, down))) {
        let Some(way) = side(right, down) else { continue };
        let is_edge = || {
            [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(across, up)| side(right + across, down + up) != Some(way))
        };
        if lit == Some(way) || is_edge() {
            canvas.dot(x + right, y + down, Ink::Dark);
        }
    }
}

pub struct Look<'a> {
    pub lit: Option<Way>,
    /// Whose turn it is, or what came of it.
    pub says: &'a str,
    pub round: u16,
    pub lives: u8,
    pub words: &'a Words,
}

impl Look<'_> {
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        let (width, height) = (canvas.width(), canvas.height());
        let number = Line::from_format(format_args!("{}", self.round));
        if canvas.is_portrait() {
            let middle = width / 2;
            canvas.write(self.says, middle, 6, Align::Center, Weight::Bold);
            draw_board(self.lit, middle, height / 2 - 14, canvas);
            canvas.write(self.words.round, middle, 86, Align::Center, Weight::Regular);
            canvas.write_numerals(number.as_str(), middle - numerals_width(number.as_str()) / 2, 97);
            self.draw_lives(middle, height - 11, canvas);
        } else {
            let middle = (width - height) / 2;
            canvas.write(self.says, middle, 4, Align::Center, Weight::Bold);
            canvas.write(self.words.round, middle, 20, Align::Center, Weight::Regular);
            canvas.write_numerals(number.as_str(), middle - numerals_width(number.as_str()) / 2, 31);
            self.draw_lives(middle, height - 12, canvas);
            draw_board(self.lit, width - height / 2, height / 2, canvas);
        }
    }

    fn draw_lives(&self, middle: i32, y: i32, canvas: &mut Canvas<'_>) {
        if self.lives == 0 {
            return canvas.write(self.words.last_try, middle, y, Align::Center, Weight::Regular);
        }
        let step = HEART.width() + 3;
        let left = middle - (step * i32::from(LIVES) - 3) / 2;
        for at in 0..LIVES {
            let heart = if at < self.lives { &HEART } else { &NO_HEART };
            canvas.draw(heart, left + step * i32::from(at), y);
        }
    }
}
