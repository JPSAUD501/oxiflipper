// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Drawing, Line, NUMERAL_HEIGHT, Weight, drawing, numerals_width};

use crate::{
    count::{BALLS, Count, OUTS, STRIKES},
    words::Words,
};

const LEFT: Drawing = drawing!("..#" ".##" "###" ".##" "..#");
const RIGHT: Drawing = drawing!("#.." "##." "###" "##." "#..");
const UP: Drawing = drawing!("..#.." ".###." "#####");
const DOWN: Drawing = drawing!("#####" ".###." "..#..");
const DISC: Drawing = drawing!(".###." "#####" "#####" "#####" ".###.");
const RING: Drawing = drawing!(".###." "#...#" "#...#" "#...#" ".###.");
/// From one disc to the next.
const STEP: i32 = 8;

/// One of the three that are counted, with the key that counts it.
struct Part<'a> {
    name: &'a str,
    key: &'static Drawing<'static>,
    count: u8,
    most: u8,
}

/// `note` is what the last key ended.
pub fn draw(count: Count, can_undo: bool, note: &str, words: &Words, canvas: &mut Canvas<'_>) {
    let parts = [
        Part { name: words.balls, key: &LEFT, count: count.balls, most: BALLS },
        Part { name: words.strikes, key: &UP, count: count.strikes, most: STRIKES },
        Part { name: words.outs, key: &RIGHT, count: count.outs, most: OUTS },
    ];
    let (width, height) = (canvas.width(), canvas.height());
    let undo = can_undo.then_some((&DOWN, words.undo));
    let batter = (count.balls > 0 || count.strikes > 0).then_some((&DISC, words.next_batter));
    if canvas.is_portrait() {
        for (part, y) in parts.iter().zip([2, 31, 60]) {
            draw_row(part, &mut canvas.part(Area::new(2, y, width - 4, 28)));
        }
        canvas.write(note, width / 2, 91, Align::Center, Weight::Bold);
        for ((key, name), y) in
            [undo, batter].into_iter().zip([height - 23, height - 11]).filter_map(|(key, y)| Some((key?, y)))
        {
            draw_key(key, name, (width - key_width(key, name)) / 2, y, canvas);
        }
    } else {
        for (part, x) in parts.iter().zip([0, 43, 86]) {
            draw_column(part, &mut canvas.part(Area::new(x, 2, 42, 38)));
        }
        canvas.write(note, width / 2, 42, Align::Center, Weight::Bold);
        if let Some((key, name)) = undo {
            draw_key(key, name, 2, height - 11, canvas);
        }
        if let Some((key, name)) = batter {
            draw_key(key, name, width - 2 - key_width(key, name), height - 11, canvas);
        }
    }
}

fn draw_column(part: &Part<'_>, canvas: &mut Canvas<'_>) {
    let middle = canvas.width() / 2;
    canvas.write(part.name, middle, 0, Align::Center, Weight::Regular);
    draw_count(part, middle, 12, canvas);
    draw_discs(part, middle - (i32::from(part.most) * STEP - 3) / 2, 31, canvas);
}

fn draw_row(part: &Part<'_>, canvas: &mut Canvas<'_>) {
    canvas.write(part.name, 0, 0, Align::Left, Weight::Regular);
    draw_discs(part, 0, 13, canvas);
    draw_count(part, canvas.width() - 10, 3, canvas);
}

/// The number, with the key on the side where it is on the device.
fn draw_count(part: &Part<'_>, middle: i32, y: i32, canvas: &mut Canvas<'_>) {
    let count = Line::from_format(format_args!("{}", part.count));
    let width = numerals_width(count.as_str());
    let x = middle - width / 2;
    canvas.write_numerals(count.as_str(), x, y);
    let key_x = if core::ptr::eq(part.key, &RIGHT) { x + width + 3 } else { x - 3 - part.key.width() };
    canvas.draw(part.key, key_x, y + (NUMERAL_HEIGHT - part.key.height()) / 2);
}

fn draw_discs(part: &Part<'_>, x: i32, y: i32, canvas: &mut Canvas<'_>) {
    for at in 0..part.most {
        canvas.draw(if at < part.count { &DISC } else { &RING }, x + i32::from(at) * STEP, y);
    }
}

fn key_width(key: &Drawing, name: &str) -> i32 {
    key.width() + 3 + Weight::Regular.width(name)
}

fn draw_key(key: &Drawing, name: &str, x: i32, y: i32, canvas: &mut Canvas<'_>) {
    canvas.draw(key, x, y + 3 + (DISC.height() - key.height()) / 2);
    canvas.write(name, x + key.width() + 3, y + 2, Align::Left, Weight::Regular);
}
