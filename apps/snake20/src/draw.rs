// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Area, Canvas, Drawing, Ink, drawing};

use crate::game::{Cell, Game, ROWS};

/// The dots from one cell to the next. One of them is clear, so that two rows of the snake side by side are two.
const SIZE: i32 = 4;
/// From the edge of the display to the first cell.
const EDGE: i32 = 2;

const HEAD: Drawing = drawing!(
    ".###."
    "#####"
    "##.##"
    "#####"
    ".###."
);
const FRUIT: Drawing = drawing!(
    "...#."
    "..#.."
    ".###."
    "#...#"
    "#...#"
    "#...#"
    ".###."
);

/// The whole display is the field, in both ways to hold it. In portrait it is turned with the device, so a game goes on
/// where it was.
pub fn draw(game: &Game, canvas: &mut Canvas<'_>) {
    canvas.outline(canvas.area());
    let is_tall = canvas.is_portrait();
    let place = |cell: Cell| {
        let (x, y) = if is_tall { (ROWS - 1 - cell.row, cell.column) } else { (cell.column, cell.row) };
        (EDGE + SIZE * i32::from(x), EDGE + SIZE * i32::from(y))
    };
    let body = game.body();
    for pair in body.windows(2) {
        // From one cell to the next, so that it is one long thing.
        let ((x, y), (to_x, to_y)) = (place(pair[0]), place(pair[1]));
        if (to_x - x).abs() + (to_y - y).abs() <= SIZE {
            let (wide, high) = ((to_x - x).abs() + SIZE - 1, (to_y - y).abs() + SIZE - 1);
            canvas.fill(Area::new(x.min(to_x), y.min(to_y), wide, high), Ink::Dark);
        }
    }
    let (x, y) = place(body[0]);
    canvas.fill(Area::new(x, y, SIZE - 1, SIZE - 1), Ink::Clear);
    canvas.draw(&HEAD, x - 1, y - 1);
    if !game.is_won() {
        let (x, y) = place(game.fruit);
        canvas.draw(&FRUIT, x - 1, y - 3);
    }
}
