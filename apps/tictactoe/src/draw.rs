// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, LINE, Line, Weight, drawing};

use crate::game::{End, Game, Mark, SIDE};

/// From one square to the next, with the line between them.
const STEP: i32 = 21;
const BOARD: i32 = STEP * SIDE as i32 - 1;

const OK: Drawing = drawing!(".###." "#####" "#####" "#####" ".###.");
const X: Drawing = drawing!(
    "##.........##"
    "###.......###"
    ".###.....###."
    "..###...###.."
    "...###.###..."
    "....#####...."
    ".....###....."
    "....#####...."
    "...###.###..."
    "..###...###.."
    ".###.....###."
    "###.......###"
    "##.........##"
);
const O: Drawing = drawing!(
    "....#####...."
    "..#########.."
    ".###.....###."
    ".##.......##."
    "##.........##"
    "##.........##"
    "##.........##"
    "##.........##"
    "##.........##"
    ".##.......##."
    ".###.....###."
    "..#########.."
    "....#####...."
);

/// What is beside the board.
pub struct Side<'a> {
    /// Whose turn it is, or how the round ended.
    pub state: &'a str,
    /// What OK does, when it does something.
    pub ok: Option<&'a str>,
}

pub fn draw(game: &Game, cursor: u8, side: &Side<'_>, canvas: &mut Canvas<'_>) {
    let (width, height) = (canvas.width(), canvas.height());
    let end = game.end();
    let (board, mut rest, foot) = if canvas.is_portrait() {
        let foot = Area::new(0, height - 11, width, 11);
        let board = Area::new(1, foot.y - BOARD - 4, BOARD, BOARD);
        (board, Area::new(2, 2, width - 4, board.y), foot)
    } else {
        let board = Area::new(1, 1, BOARD, BOARD);
        let x = board.right() + 5;
        (board, Area::new(x, 2, width - x - 2, height), Area::new(x, height - 11, width - x - 2, 11))
    };
    draw_board(game, end.as_ref(), cursor, &mut canvas.part(board));

    for (name, won) in [("X", game.x), ("O", game.o)] {
        let line = rest.take_top(LINE + 1);
        canvas.write(name, line.x, line.y, Align::Left, Weight::Regular);
        let won = Line::from_format(format_args!("{won}"));
        canvas.write(won.as_str(), line.right(), line.y, Align::Right, Weight::Bold);
    }
    rest.take_top(if canvas.is_portrait() { 5 } else { 9 });
    let weight = if end.is_some() { Weight::Bold } else { Weight::Regular };
    canvas.write(side.state, rest.x, rest.y, Align::Left, weight);

    if let Some(ok) = side.ok {
        let room = OK.width() + 3 + Weight::Regular.width(ok);
        let x = if canvas.is_portrait() { (width - room) / 2 } else { foot.right() - room };
        canvas.draw(&OK, x, foot.y + 3);
        canvas.write(ok, x + OK.width() + 3, foot.y + 2, Align::Left, Weight::Regular);
    }
}

fn draw_board(game: &Game, end: Option<&End>, cursor: u8, canvas: &mut Canvas<'_>) {
    for line in (1..i32::from(SIDE)).map(|line| line * STEP - 1) {
        canvas.fill(Area::new(line, 0, 1, BOARD), Ink::Dark);
        canvas.fill(Area::new(0, line, BOARD, 1), Ink::Dark);
    }
    for (square, mark) in (0..).zip(game.board) {
        let (x, y) = (i32::from(square / SIDE) * STEP, i32::from(square % SIDE) * STEP);
        match mark {
            Some(Mark::X) => canvas.draw(&X, x + 3, y + 3),
            Some(Mark::O) => canvas.draw(&O, x + 3, y + 3),
            None => {}
        }
        let whole = Area::new(x, y, STEP - 1, STEP - 1).inset(1, 1);
        match end {
            Some(End::Won(_, line)) if line.contains(&square) => canvas.select(whole),
            None if square == cursor => canvas.outline(whole),
            _ => {}
        }
    }
}
