// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, LINE, Line, Weight, drawing};

use crate::game::{Color, Game, SIDE};

/// From one square to the next, with the line between them.
const STEP: i32 = 8;
/// The whole board. It has no line around it, so it fits in the height of the display with a dot to spare.
const BOARD: i32 = STEP * SIDE as i32 - 1;

const WHITE: Drawing = drawing!(".###." "#...#" "#...#" "#...#" ".###.");
const BLACK: Drawing = drawing!(".###." "#####" "#####" "#####" ".###.");
/// The same under the cursor, whose line needs the room.
const SMALL_WHITE: Drawing = drawing!("###" "#.#" "###");
const SMALL_BLACK: Drawing = drawing!("###" "###" "###");

/// What is beside the board.
pub struct Side<'a> {
    pub you: &'a str,
    pub flipper: &'a str,
    /// Who could do nothing with the turn.
    pub note: &'a str,
    /// Whose turn it is, or how the game ended.
    pub state: &'a str,
    pub is_over: bool,
    /// What OK does, when it does something.
    pub ok: Option<&'a str>,
}

pub fn draw(game: &Game, taken: Option<u8>, side: &Side<'_>, canvas: &mut Canvas<'_>) {
    let (width, height) = (canvas.width(), canvas.height());
    let (board, mut rest, foot) = if canvas.is_portrait() {
        let foot = Area::new(0, height - 11, width, 11);
        let board = Area::new(0, foot.y - BOARD - 3, BOARD, BOARD);
        (board, Area::new(2, 2, width - 4, board.y), foot)
    } else {
        let board = Area::new(0, 0, BOARD, BOARD);
        let x = board.right() + 5;
        (board, Area::new(x, 2, width - x - 2, height), Area::new(x, height - 11, width - x - 2, 11))
    };
    draw_board(game, taken, side.is_over, &mut canvas.part(board));

    for (name, color) in [(side.you, game.person), (side.flipper, game.person.other())] {
        let line = rest.take_top(LINE + 1);
        canvas.draw(of(color), line.x, line.y + 1);
        canvas.write(name, line.x + 8, line.y, Align::Left, Weight::Regular);
        let count = Line::from_format(format_args!("{}", game.board.count(color)));
        canvas.write(count.as_str(), line.right(), line.y, Align::Right, Weight::Bold);
    }
    rest.take_top(if canvas.is_portrait() { 0 } else { 4 });
    let note = rest.take_top(LINE);
    canvas.write(side.note, note.x, note.y, Align::Left, Weight::Regular);
    let weight = if side.is_over { Weight::Bold } else { Weight::Regular };
    canvas.write(side.state, rest.x, rest.y, Align::Left, weight);

    if let Some(ok) = side.ok {
        let room = BLACK.width() + 3 + Weight::Regular.width(ok);
        let x = if canvas.is_portrait() { (width - room) / 2 } else { foot.right() - room };
        canvas.draw(&BLACK, x, foot.y + 3);
        canvas.write(ok, x + BLACK.width() + 3, foot.y + 2, Align::Left, Weight::Regular);
    }
}

fn of(color: Color) -> &'static Drawing<'static> {
    match color {
        Color::White => &WHITE,
        Color::Black => &BLACK,
    }
}

fn draw_board(game: &Game, taken: Option<u8>, is_over: bool, canvas: &mut Canvas<'_>) {
    for line in (1..i32::from(SIDE)).map(|line| line * STEP - 1) {
        for dot in (0..BOARD).step_by(2) {
            canvas.dot(line, dot, Ink::Dark);
            canvas.dot(dot, line, Ink::Dark);
        }
    }
    let allowed = if game.is_persons_turn() && !is_over { game.board.allowed(game.person) } else { 0 };
    for square in 0..SIDE * SIDE {
        let (x, y) = (i32::from(square / SIDE) * STEP, i32::from(square % SIDE) * STEP);
        let is_cursor = square == game.cursor && !is_over;
        if is_cursor {
            canvas.outline(Area::new(x, y, STEP - 1, STEP - 1));
        }
        let has = |squares: u64| squares >> square & 1 == 1;
        let color = [Color::White, Color::Black].into_iter().find(|color| has(game.board.of(*color)));
        match color {
            Some(Color::White) if is_cursor => canvas.draw(&SMALL_WHITE, x + 2, y + 2),
            Some(Color::Black) if is_cursor => canvas.draw(&SMALL_BLACK, x + 2, y + 2),
            Some(color) => canvas.draw(of(color), x + 1, y + 1),
            None => {}
        }
        // What may be taken, and what the Flipper took last.
        if has(allowed) || taken == Some(square) && !is_cursor {
            canvas.dot(x + 3, y + 3, Ink::Flip);
        }
    }
}
