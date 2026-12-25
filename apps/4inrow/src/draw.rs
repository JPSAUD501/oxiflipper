// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, Line, Weight, drawing};

use crate::{
    game::{COLUMNS, End, Game, Place, Player, ROWS},
    kept::Score,
    words::Words,
};

/// From one place to the next.
const PITCH: i32 = 9;

/// The two are told apart by how dark they are, and each has its letter in it.
const X: Drawing = drawing!(
    "..###.."
    ".#####."
    "##.#.##"
    "###.###"
    "##.#.##"
    ".#####."
    "..###.."
);
const O: Drawing = drawing!(
    "..###.."
    ".#...#."
    "#.....#"
    "#.....#"
    "#.....#"
    ".#...#."
    "..###.."
);
/// Around the place where the piece comes to rest.
const LANDING: Drawing = drawing!(
    "##...##"
    "#.....#"
    "......."
    "...#..."
    "......."
    "#.....#"
    "##...##"
);

/// OK, as on every other screen. It is a ring while it is too early for it.
const OK: Drawing = drawing!(".###." "#####" "#####" "#####" ".###.");
const EARLY_OK: Drawing = drawing!(".###." "#...#" "#...#" "#...#" ".###.");

pub struct Picture<'a> {
    pub game: &'a Game,
    /// The column of the next piece.
    pub column: usize,
    pub score: Score,
    /// Whether OK begins another game by now, when this one is over.
    pub is_ready: bool,
    pub words: &'a Words,
}

const fn piece(player: Player) -> &'static Drawing<'static> {
    match player {
        Player::X => &X,
        Player::O => &O,
    }
}

impl Picture<'_> {
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        if canvas.is_portrait() { self.draw_tall(canvas) } else { self.draw_wide(canvas) }
    }

    /// The board on the left, and beside it all that is said.
    fn draw_wide(&self, canvas: &mut Canvas<'_>) {
        self.draw_board(&mut canvas.part(Area::new(0, 0, 65, 64)));
        let side = &mut canvas.part(Area::new(68, 0, 60, 64));
        self.draw_news(side, 0, 2);
        side.write(self.words.wins, 0, 21, Align::Left, Weight::Regular);
        self.draw_score(Player::X, side, 0, 31);
        self.draw_score(Player::O, side, 30, 31);
        self.draw_foot(side, 0, 51);
    }

    fn draw_tall(&self, canvas: &mut Canvas<'_>) {
        self.draw_news(canvas, 2, 4);
        self.draw_board(&mut canvas.part(Area::new(0, 18, 64, 64)));
        canvas.write(self.words.wins, 2, 88, Align::Left, Weight::Regular);
        self.draw_score(Player::X, canvas, 2, 99);
        self.draw_score(Player::O, canvas, 33, 99);
        self.draw_foot(canvas, 2, 115);
    }

    /// Whose turn it is, or how it ended.
    fn draw_news(&self, canvas: &mut Canvas<'_>, x: i32, y: i32) {
        match self.game.end() {
            Some(end) => canvas.write(self.words.end(end), x, y, Align::Left, Weight::Bold),
            None => {
                canvas.write(self.words.turn, x, y, Align::Left, Weight::Bold);
                canvas.draw(piece(self.game.turn()), x + Weight::Bold.width(self.words.turn) + 5, y);
            }
        }
    }

    fn draw_score(&self, player: Player, canvas: &mut Canvas<'_>, x: i32, y: i32) {
        let won = match player {
            Player::X => self.score.x,
            Player::O => self.score.o,
        };
        canvas.draw(piece(player), x, y);
        // More would not fit beside the other one. The list has all of it.
        let count =
            if won > 999 { Line::from_format(format_args!("999+")) } else { Line::from_format(format_args!("{won}")) };
        canvas.write(count.as_str(), x + 10, y, Align::Left, Weight::Regular);
    }

    /// What OK does now, where that is not the next piece.
    fn draw_foot(&self, canvas: &mut Canvas<'_>, x: i32, y: i32) {
        if self.game.end().is_some() {
            canvas.draw(if self.is_ready { &OK } else { &EARLY_OK }, x, y + 1);
            canvas.write(self.words.new_game, x + 8, y, Align::Left, Weight::Regular);
        } else if self.game.landing(self.column).is_none() {
            canvas.write(self.words.full, x, y, Align::Left, Weight::Regular);
        }
    }

    fn draw_board(&self, canvas: &mut Canvas<'_>) {
        let left = (canvas.width() - COLUMNS as i32 * PITCH) / 2;
        let floor = canvas.height() - 1;
        canvas.fill(Area::new(0, floor, canvas.width(), 1), Ink::Dark);
        // The corner of its square, with a dot of air around each piece.
        let corner = |Place { column, row }: Place| (left + column as i32 * PITCH, floor - (row as i32 + 1) * PITCH);
        let end = self.game.end();
        for place in (0..COLUMNS).flat_map(|column| (0..ROWS).map(move |row| Place { column, row })) {
            let (x, y) = corner(place);
            match self.game.at(place) {
                Some(player) => canvas.draw(piece(player), x + 1, y + 1),
                None => canvas.dot(x + PITCH / 2, y + PITCH / 2, Ink::Dark),
            }
            if matches!(end, Some(End::Won(_))) && self.game.is_in_line(place) {
                canvas.fill(Area::new(x, y, PITCH, PITCH), Ink::Flip);
            }
        }
        if end.is_none() {
            let (x, y) = corner(Place { column: self.column, row: ROWS });
            canvas.draw(piece(self.game.turn()), x + 1, y + 1);
            if let Some(place) = self.game.landing(self.column) {
                let (x, y) = corner(place);
                canvas.draw(&LANDING, x + 1, y + 1);
            }
        }
    }
}
