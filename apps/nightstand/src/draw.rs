// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Battery as Gauge, Canvas, Ink, LINE, Line, Status, Weight, numerals_width};
use oxiflipper_kit::{Battery, Clock};
use oxiflipper_timepiece::{minutes, segments};

use crate::words::Words;

/// How tall the digits are with the device held upright, where hours and minutes have a row each.
const UPRIGHT: i32 = 34;
/// How much of a row the battery takes.
const BATTERY: i32 = 15;
/// Where the digits begin, under what is written over them.
const DIGITS: i32 = 14;
const ROWS: i32 = 26;

/// The time, as large as there is room for.
pub fn clock(canvas: &mut Canvas<'_>, clock: &Clock, battery: Battery, words: &Words) {
    let (width, height) = (canvas.width(), canvas.height());
    let [_, minute, second] = clock.time.time();
    let (hour, half) = clock.hour(clock.time);
    let (day, date) = (words.day(clock), words.date(clock));
    let second = Line::from_format(format_args!("{second:02}"));
    if canvas.is_portrait() {
        canvas.write(day, width / 2, 2, Align::Center, Weight::Regular);
        canvas.write(date.as_str(), width / 2, 12, Align::Center, Weight::Regular);
        in_rows(canvas, hour.into(), minute.into());
        // The battery is beside them, under AM or PM.
        let wide = numerals_width(second.as_str()) + 4;
        let x = (width - wide - BATTERY) / 2;
        canvas.write_numerals(second.as_str(), x, height - 15);
        canvas.write(half, x + wide + 1, height - 16, Align::Left, Weight::Regular);
        charge(canvas, battery, x + wide, height - 9);
        return;
    }
    let date = Line::from_format(format_args!("{day}, {}", date.as_str()));
    canvas.write(date.as_str(), width / 2, 2, Align::Center, Weight::Regular);
    let time = Line::from_format(format_args!("{hour:02}:{minute:02}"));
    let place = segments::write(canvas, time.as_str(), Area::new(2, DIGITS, 102, height - DIGITS - 2));
    // At the right edge there is room for the bar.
    let x = place.right() + 4;
    canvas.write_numerals(second.as_str(), x, place.bottom() - 14);
    canvas.write(half, x + 8, place.y + 1, Align::Center, Weight::Regular);
    charge(canvas, battery, x, place.y + 10);
}

/// What the stopwatch says is large now, and the clock is over it.
pub fn stopwatch(canvas: &mut Canvas<'_>, clock: &Clock, battery: Battery, seconds: u32, words: &Words) {
    let (width, height) = (canvas.width(), canvas.height());
    let time = clock.to_second(clock.time);
    if canvas.is_portrait() {
        let wide = Weight::Regular.width(time.as_str()) + 3;
        let x = (width - wide - BATTERY) / 2;
        canvas.write(time.as_str(), x, 2, Align::Left, Weight::Regular);
        charge(canvas, battery, x + wide, 1);
        canvas.write(words.date(clock).as_str(), width / 2, 12, Align::Center, Weight::Regular);
        in_rows(canvas, seconds / 60, seconds % 60);
        return;
    }
    let date = words.date(clock);
    canvas.write(time.as_str(), 2, 2, Align::Left, Weight::Regular);
    canvas.write(date.as_str(), width - 2, 2, Align::Right, Weight::Regular);
    let between = width + Weight::Regular.width(time.as_str()) - Weight::Regular.width(date.as_str());
    charge(canvas, battery, (between - BATTERY) / 2, 1);
    segments::write(canvas, minutes(seconds).as_str(), Area::new(2, DIGITS, width - 4, height - DIGITS - 2));
}

/// How bright the display is, at the right edge.
pub fn bar(canvas: &mut Canvas<'_>, percent: u8) {
    let (top, height) =
        if canvas.is_portrait() { (ROWS, 2 * UPRIGHT + 4) } else { (DIGITS, canvas.height() - DIGITS - 2) };
    let place = Area::new(canvas.width() - 3, top, 3, height);
    canvas.fill(place, Ink::Clear);
    canvas.outline(place);
    let full = (place.height - 2) * i32::from(percent) / 100;
    canvas.fill(Area::new(place.x + 1, place.bottom() - 1 - full, 1, full), Ink::Dark);
}

/// As the firmware shows it over a screen.
fn charge(canvas: &mut Canvas<'_>, Battery { percent, is_charging }: Battery, x: i32, y: i32) {
    let battery = Gauge { charge: percent, is_charging, ..Gauge::default() };
    let status = Status { battery, ..Status::default() };
    status.draw_over(&mut canvas.part(Area::new(x, y, BATTERY, LINE)));
}

fn in_rows(canvas: &mut Canvas<'_>, over: u32, under: u32) {
    let width = canvas.width() - 4;
    for (number, y) in [(over, ROWS), (under, ROWS + UPRIGHT + 4)] {
        let digits = Line::from_format(format_args!("{number:02}"));
        segments::write(canvas, digits.as_str(), Area::new(2, y, width, UPRIGHT));
    }
}
