// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Ink, LINE, Weight, wrap};

use oxiflipper_kit::{Mark, draw_key, key_width};

use crate::{Board, Grid};

/// How far the picture jumps in each step while it is shaken. After the last one it is gone.
const JUMPS: [i32; 5] = [3, -3, 2, -2, 1];
pub const STEPS: usize = JUMPS.len();

/// Where the picture is on the display. One that was begun with the device held the other way is smaller, and whole.
struct Place {
    area: Area,
    cell: i32,
}

impl Place {
    fn new(grid: &Grid, canvas: &Canvas<'_>) -> Self {
        let cell = (canvas.width() / grid.columns()).min(canvas.height() / grid.rows());
        Self { area: canvas.area().center(cell * grid.columns(), cell * grid.rows()), cell }
    }

    const fn cell(&self, x: i32, y: i32) -> Area {
        Area::new(self.area.x + x * self.cell, self.area.y + y * self.cell, self.cell, self.cell)
    }
}

pub fn draw_board(board: &Board, canvas: &mut Canvas<'_>) {
    let place = Place::new(&board.grid, canvas);
    draw_grid(&board.grid, &place, canvas, |cell, _| Some(cell));
    draw_pencil(board, place.cell(board.x, board.y), canvas);
}

/// The picture falls apart, as in the toy that is shaken.
pub fn draw_shaken(grid: &Grid, step: usize, canvas: &mut Canvas<'_>) {
    let place = Place::new(grid, canvas);
    draw_grid(grid, &place, canvas, |cell, (x, y)| {
        let stays = (x * 7 + y * 3 + x * y) as usize % STEPS >= step;
        stays.then(|| Area { x: cell.x + JUMPS[step % STEPS], ..cell })
    });
}

/// `shift` says where a dark cell goes, and none is that it is not there.
fn draw_grid(grid: &Grid, place: &Place, canvas: &mut Canvas<'_>, shift: impl Fn(Area, (i32, i32)) -> Option<Area>) {
    for (x, y) in grid.cells().filter(|(x, y)| grid.is_dark(*x, *y)) {
        if let Some(cell) = shift(place.cell(x, y), (x, y)) {
            canvas.fill(cell, Ink::Dark);
        }
    }
    // Where the picture ends, when the display does not end there.
    let Area { x, y, width, height } = place.area;
    if x > 0 {
        canvas.fill(Area::new(x - 1, y, 1, height), Ink::Dark);
        canvas.fill(Area::new(x + width, y, 1, height), Ink::Dark);
    }
    if y > 0 {
        canvas.fill(Area::new(x, y - 1, width, 1), Ink::Dark);
        canvas.fill(Area::new(x, y + height, width, 1), Ink::Dark);
    }
}

/// A square around the cell, so that what is in it can be seen. It turns over what is under it, so it shows on dark and
/// on clear. All of it is there while the pencil is down, and only its corners while it is up. The eraser has the middle
/// of each side for its corners, and no corners while it is down.
fn draw_pencil(board: &Board, cell: Area, canvas: &mut Canvas<'_>) {
    let air = if cell.width < 4 { 2 } else { 1 };
    let square = cell.inset(-air, -air);
    let last = square.width - 1;
    for (x, y) in (0..=last).flat_map(|y| (0..=last).map(move |x| (x, y))) {
        let (from_side, from_top) = (x.min(last - x), y.min(last - y));
        let is_edge = from_side == 0 || from_top == 0;
        let from_corner = from_side + from_top;
        let is_there = match (board.erases, board.is_down) {
            (false, true) => true,
            (false, false) => from_corner < 2,
            (true, true) => from_corner > 0,
            (true, false) => from_corner > 1,
        };
        if is_edge && is_there {
            canvas.dot(square.x + x, square.y + y, Ink::Flip);
        }
    }
}

/// How to draw, in the middle of an empty picture.
pub fn draw_welcome(name: &str, keys: &[(Mark, &str)], area: Area, canvas: &mut Canvas<'_>) {
    let gap = if canvas.is_portrait() { 6 } else { 1 };
    let head = wrap(name, area.width, Weight::Bold).count() as i32 * LINE;
    let all = head + keys.len() as i32 * (gap + LINE);
    let mut rest = Area { y: area.y + (area.height - all) / 2, height: all, ..area };
    canvas.write_lines(name, rest.take_top(head), Align::Center, Weight::Bold);
    // One under the other, so that the words of all three begin at the same place.
    let mark = keys.iter().map(|key| key_width((key.0, ""))).max().unwrap_or(0);
    let wide = mark + keys.iter().map(|key| Weight::Regular.width(key.1)).max().unwrap_or(0);
    let left = rest.x + (rest.width - wide) / 2;
    for key in keys {
        rest.take_top(gap);
        let line = rest.take_top(LINE);
        draw_key(canvas, *key, left + mark - key_width((key.0, "")), line.y, Align::Left);
    }
}
