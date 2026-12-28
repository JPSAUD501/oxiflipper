// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, LINE, Line, ROW, Weight};
use oxiflipper_kit::{Mark, draw_foot, draw_mark};
use oxiflipper_table::draw_die;

use crate::{
    Yatzee,
    game::{BOXES, DICE, ROLLS},
    words::Words,
};

pub fn draw(app: &Yatzee, words: &Words, canvas: &mut Canvas<'_>) {
    let game = &app.game;
    let points = (Mark::Down, words.points);
    let foot = match game.rolls {
        0 => draw_foot(canvas, &[points, (Mark::Ok, words.roll)]),
        ROLLS => draw_foot(canvas, &[(Mark::Ok, words.score)]),
        _ => {
            let keep = (Mark::Ok, if game.kept[app.die] { words.let_go } else { words.keep });
            let all = [(Mark::Up, words.roll), points, keep];
            draw_foot(canvas, if game.can_roll() { &all } else { &all[1..] })
        }
    };

    let total = Line::from_format(format_args!("{} {}", words.total, game.total()));
    let when = if game.rolls == 0 {
        Line::from_format(format_args!("{} {}/{BOXES}", words.turn, game.turn()))
    } else {
        Line::from_format(format_args!("{} {}/{ROLLS}", words.nth_roll, game.rolls))
    };
    // The dice stay where they are, however many lines the keys take.
    let end = if canvas.is_portrait() { canvas.height() - 3 * ROW - 1 } else { foot };
    let mut room = Area { height: end, ..canvas.area() };
    let line = room.take_top(ROW);
    if canvas.is_portrait() {
        canvas.write(total.as_str(), line.width / 2, 2, Align::Center, Weight::Bold);
        let line = room.take_top(LINE);
        canvas.write(when.as_str(), line.width / 2, line.y + 1, Align::Center, Weight::Regular);
    } else {
        canvas.write(total.as_str(), 2, 2, Align::Left, Weight::Bold);
        canvas.write(when.as_str(), line.width - 2, 2, Align::Right, Weight::Regular);
    }

    // In portrait five of them side by side would be too small to read.
    let (size, air, in_a_row) = if canvas.is_portrait() { (16, 5, 3) } else { (19, 5, DICE) };
    // The mark of the one that OK is for goes under it.
    let tall = size + 8;
    let rows = DICE.div_ceil(in_a_row) as i32;
    let mut y = room.center(0, rows * tall).y;
    for (row, dice) in app.shown().chunks(in_a_row).enumerate() {
        let mut x = (canvas.width() - dice.len() as i32 * (size + air) + air) / 2;
        for (column, face) in dice.iter().enumerate() {
            let at = row * in_a_row + column;
            draw_die(canvas, x, y, size, *face, game.kept[at]);
            if game.can_keep() && at == app.die {
                draw_mark(canvas, Mark::Up, x + (size - 5) / 2, y + size);
            }
            x += size + air;
        }
        y += tall;
    }
}
