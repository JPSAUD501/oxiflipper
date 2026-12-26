// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, LINE, Line, Weight, drawing};

use crate::{
    board::{Board, Color, Kind, Piece, bit, is_dark, squares},
    game::Played,
};

/// From one square to the next, with the line between them, which is only there around what is marked.
const STEP: i32 = 8;
/// The whole board, with the line at its end. It is one dot more than the display is high.
const BOARD: i32 = 8 * STEP + 1;
const FOOT: i32 = 11;

/// What OK does right now.
const OK: Drawing = drawing!(".###." "#####" "#####" "#####" ".###.");

// The pieces of smallchesslib.
const PAWN: [Drawing; 2] = [
    drawing!("......." "......." "......." "..##..." ".#..#.." ".#..#.." "######."),
    drawing!("......." "......." "......." "..##..." ".####.." ".####.." "######."),
];
const ROOK: [Drawing; 2] = [
    drawing!("######." "#....#." "##..##." ".#..#.." "##..##." "#....#." "######."),
    drawing!("######." "######." ".####.." ".####.." ".####.." "######." "######."),
];
const KNIGHT: [Drawing; 2] = [
    drawing!("......." "..##..." ".#..#.." "#....#." "###..#." ".#...#." ".#####."),
    drawing!("......." "..##..." ".####.." "######." "##.###." "..####." ".#####."),
];
const BISHOP: [Drawing; 2] = [
    drawing!("......." "...#..." "..#.#.." ".#...#." "..#.#.." "..###.." "##...##"),
    drawing!("......." "...#..." "..###.." ".#####." "..###.." ".#####." "##...##"),
];
const KING: [Drawing; 2] = [
    drawing!("......." "...#..." ".##.##." "#.....#" "#.#.#.#" ".#...#." ".#####."),
    drawing!("......." "...#..." ".#####." "##.#.##" "#######" ".#####." ".#####."),
];
const QUEEN: [Drawing; 2] = [
    drawing!("......." "#.#.#.#" "##.#.##" "#.....#" "#.....#" ".#...#." ".#####."),
    drawing!("......." "#.#.#.#" "#######" "#######" "#######" ".#####." ".#####."),
];

fn of(piece: Piece) -> &'static Drawing<'static> {
    let [white, black] = match piece.kind {
        Kind::Pawn => &PAWN,
        Kind::Knight => &KNIGHT,
        Kind::Bishop => &BISHOP,
        Kind::Rook => &ROOK,
        Kind::Queen => &QUEEN,
        Kind::King => &KING,
    };
    match piece.color {
        Color::White => white,
        Color::Black => black,
    }
}

/// What is on the board, besides the pieces.
pub struct Marks {
    /// Whose side is the closest one to the person.
    pub below: Color,
    pub cursor: Option<u8>,
    pub picked: Option<u8>,
    /// Where the picked piece may go.
    pub targets: u64,
}

/// What is beside the board.
pub struct Side<'a> {
    /// Whose turn it is, or how the game ended.
    pub state: &'a str,
    pub note: &'a str,
    pub is_over: bool,
    /// What OK does, when it does something.
    pub ok: Option<&'a str>,
    /// How far a long thought is.
    pub percent: Option<u8>,
}

/// The number of a square on the board as it is seen, by rows from the corner on top at the left, and the other way
/// around.
pub fn seen(square: u8, below: Color) -> u8 {
    match below {
        Color::White => square ^ 56,
        Color::Black => square ^ 7,
    }
}

pub fn name(square: u8) -> Line {
    Line::from_format(format_args!("{}{}", char::from(b'a' + square % 8), square / 8 + 1))
}

pub fn draw(board: &Board, played: &[Option<Played>], marks: &Marks, side: &Side<'_>, canvas: &mut Canvas<'_>) {
    let (width, height) = (canvas.width(), canvas.height());
    let (place, mut rest, foot) = if canvas.is_portrait() {
        let foot = Area::new(2, height - FOOT, width - 4, FOOT);
        let place = Area::new(0, foot.y - BOARD, width, BOARD);
        (place, Area::new(2, 1, width - 4, place.y), foot)
    } else {
        let x = BOARD + 3;
        let foot = Area::new(x, height - FOOT, width - x - 1, FOOT);
        (Area::new(0, 0, BOARD, height), Area::new(x, 1, foot.width, height), foot)
    };
    let last = played.first().copied().flatten();
    draw_board(board, last, marks, &mut canvas.part(place));
    if canvas.is_portrait() {
        canvas.fill(Area::new(0, place.y, width, 1), Ink::Dark);
        canvas.fill(Area::new(0, place.bottom() - 1, width, 1), Ink::Dark);
    } else {
        canvas.fill(Area::new(BOARD - 1, 0, 1, height), Ink::Dark);
    }

    let state = rest.take_top(LINE);
    let weight = if side.is_over { Weight::Bold } else { Weight::Regular };
    canvas.write(side.state, state.x, state.y, Align::Left, weight);
    let note = rest.take_top(LINE + 1);
    canvas.write(side.note, note.x, note.y, Align::Left, Weight::Regular);
    for played in played.iter().rev().flatten() {
        let line = rest.take_top(LINE);
        canvas.draw(of(played.piece), line.x, line.y);
        let text = Line::from_format(format_args!("{}-{}", name(played.by.from).as_str(), name(played.by.to).as_str()));
        canvas.write(text.as_str(), line.x + 10, line.y, Align::Left, Weight::Regular);
        if played.is_promotion {
            let x = line.x + 10 + Weight::Regular.width(text.as_str()) + 3;
            canvas.draw(of(Piece { kind: played.by.becomes, ..played.piece }), x, line.y);
        }
    }

    if let Some(cursor) = marks.cursor {
        canvas.write(name(cursor).as_str(), foot.right(), foot.y + 1, Align::Right, Weight::Regular);
    }
    if let Some(percent) = side.percent {
        let percent = Line::from_format(format_args!("{percent}%"));
        canvas.write(percent.as_str(), foot.x, foot.y + 1, Align::Left, Weight::Regular);
    }
    if let Some(ok) = side.ok {
        canvas.draw(&OK, foot.x, foot.y + 2);
        canvas.write(ok, foot.x + OK.width() + 3, foot.y + 1, Align::Left, Weight::Regular);
    }
}

fn draw_board(board: &Board, last: Option<Played>, marks: &Marks, canvas: &mut Canvas<'_>) {
    let corner = |square: u8| {
        let seen = seen(square, marks.below);
        (i32::from(seen % 8) * STEP, i32::from(seen / 8) * STEP)
    };
    for square in 0..64 {
        let (x, y) = corner(square);
        match board.piece(square) {
            Some(piece) => canvas.draw(of(piece), x + 1, y + 1),
            None if is_dark(square) => {
                for dot in 0..9 {
                    canvas.dot(x + 2 + dot % 3 * 2, y + 2 + dot / 3 * 2, Ink::Dark);
                }
            }
            None => {}
        }
    }
    // The line around a square, whole or with every second dot.
    let around = |square: u8, every: usize, canvas: &mut Canvas<'_>| {
        let (x, y) = corner(square);
        for at in (0..=STEP).step_by(every) {
            for (dx, dy) in [(at, 0), (at, STEP), (0, at), (STEP, at)] {
                canvas.dot(x + dx, y + dy, Ink::Dark);
            }
        }
    };
    if let Some(picked) = marks.picked {
        around(picked, 1, canvas);
        for square in squares(marks.targets) {
            if board.all() & bit(square) != 0 {
                around(square, 2, canvas);
            } else {
                let (x, y) = corner(square);
                canvas.fill(Area::new(x + 1, y + 1, STEP - 1, STEP - 1), Ink::Clear);
                canvas.fill(Area::new(x + 3, y + 3, 3, 3), Ink::Dark);
            }
        }
    } else if let Some(last) = last {
        around(last.by.from, 2, canvas);
        around(last.by.to, 2, canvas);
    }
    if let Some(cursor) = marks.cursor {
        let (x, y) = corner(cursor);
        canvas.fill(Area::new(x, y, STEP + 1, STEP + 1), Ink::Flip);
    }
}
