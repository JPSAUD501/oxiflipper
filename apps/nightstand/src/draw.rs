// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Line, Weight, numerals_width};
use oxiflipper_kit::Clock;
use oxiflipper_timepiece::{minutes, segments};

use crate::words::Words;

/// How tall the digits are with the device held upright, where hours and minutes have a row each.
const UPRIGHT: i32 = 34;

/// The time, as large as there is room for.
pub fn clock(canvas: &mut Canvas<'_>, clock: &Clock, words: &Words) {
    let (width, height) = (canvas.width(), canvas.height());
    let [_, minute, second] = clock.time.time();
    let (hour, half) = clock.hour(clock.time);
    let (day, date) = (words.day(clock), words.date(clock));
    let second = Line::from_format(format_args!("{second:02}"));
    if canvas.is_portrait() {
        canvas.write(day, width / 2, 2, Align::Center, Weight::Regular);
        canvas.write(date.as_str(), width / 2, 12, Align::Center, Weight::Regular);
        in_rows(canvas, hour.into(), minute.into());
        // With AM or PM beside them, both are in the middle.
        let beside = if half.is_empty() { 0 } else { Weight::Regular.width(half) + 4 };
        let x = (width - numerals_width(second.as_str()) - beside) / 2;
        canvas.write_numerals(second.as_str(), x, height - 15);
        canvas.write(half, x + 20, height - 8, Align::Left, Weight::Regular);
        return;
    }
    let date = Line::from_format(format_args!("{day}, {}", date.as_str()));
    canvas.write(date.as_str(), width / 2, 2, Align::Center, Weight::Regular);
    let time = Line::from_format(format_args!("{hour:02}:{minute:02}"));
    let place = segments::write(canvas, time.as_str(), Area::new(2, 14, 102, height - 16));
    canvas.write_numerals(second.as_str(), place.right() + 5, place.bottom() - 14);
    canvas.write(half, place.right() + 13, place.y + 1, Align::Center, Weight::Regular);
}

/// What the stopwatch says is large now, and the clock is over it.
pub fn stopwatch(canvas: &mut Canvas<'_>, clock: &Clock, seconds: u32, words: &Words) {
    let (width, height) = (canvas.width(), canvas.height());
    let time = clock.to_second(clock.time);
    if canvas.is_portrait() {
        canvas.write(time.as_str(), width / 2, 2, Align::Center, Weight::Regular);
        canvas.write(words.date(clock).as_str(), width / 2, 12, Align::Center, Weight::Regular);
        in_rows(canvas, seconds / 60, seconds % 60);
        return;
    }
    canvas.write(time.as_str(), 2, 2, Align::Left, Weight::Regular);
    canvas.write(words.date(clock).as_str(), width - 2, 2, Align::Right, Weight::Regular);
    segments::write(canvas, minutes(seconds).as_str(), Area::new(2, 14, width - 4, height - 16));
}

fn in_rows(canvas: &mut Canvas<'_>, over: u32, under: u32) {
    let width = canvas.width() - 4;
    for (number, y) in [(over, 26), (under, 26 + UPRIGHT + 4)] {
        let digits = Line::from_format(format_args!("{number:02}"));
        segments::write(canvas, digits.as_str(), Area::new(2, y, width, UPRIGHT));
    }
}
