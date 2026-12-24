// SPDX-License-Identifier: GPL-3.0-only

//! What screens are made of. The reasons for these measures are in docs/design/interface.md.

use embedded_graphics::{
    mono_font::{
        MonoFont, MonoTextStyle,
        iso_8859_1::{FONT_6X10, FONT_7X13_BOLD},
    },
    pixelcolor::BinaryColor,
    prelude::*,
    primitives::{Line, PrimitiveStyle, Rectangle, RoundedRectangle},
    text::{Alignment, Baseline, Text, TextStyleBuilder},
};

use crate::frame::{Frame, HEIGHT, WIDTH};

const TITLE: MonoFont<'static> = FONT_7X13_BOLD;
const BODY: MonoFont<'static> = FONT_6X10;

const MARGIN: i32 = 4;
const CONTENT_TOP: i32 = 16;
const ROW: i32 = 12;
const ROWS: usize = 4;

/// The screen's name, over the line that separates it from the content.
pub fn title(frame: &mut Frame, name: &str) {
    write(frame, name, Point::new(MARGIN, 0), &TITLE, BinaryColor::On);
    let line = Line::new(Point::new(0, 14), Point::new(WIDTH as i32 - 1, 14));
    let Ok(()) = line.into_styled(PrimitiveStyle::with_stroke(BinaryColor::On, 1)).draw(frame);
}

/// Rows to choose from. The selected one is filled, and the list moves to keep it in sight.
pub fn list<'a>(frame: &mut Frame, items: impl Iterator<Item = &'a str>, selected: usize) {
    let first = (selected + 1).saturating_sub(ROWS);
    for (row, (index, item)) in items.enumerate().skip(first).take(ROWS).enumerate() {
        let top = Point::new(0, CONTENT_TOP + row as i32 * ROW);
        let color = if index == selected {
            fill(frame, Rectangle::new(top, Size::new(WIDTH as u32, ROW as u32)));
            BinaryColor::Off
        } else {
            BinaryColor::On
        };
        write(frame, item, top + Point::new(MARGIN, 1), &BODY, color);
    }
}

pub fn paragraph(frame: &mut Frame, lines: &[&str]) {
    for (row, line) in lines.iter().enumerate() {
        write(frame, line, Point::new(MARGIN, CONTENT_TOP + 4 + row as i32 * ROW), &BODY, BinaryColor::On);
    }
}

/// What the center key does here, in the bottom right corner.
pub fn action(frame: &mut Frame, label: &str) {
    let width = (label.chars().count() as u32 + 1) * BODY.character_size.width;
    let corner = Point::new(WIDTH as i32 - width as i32, HEIGHT as i32 - ROW);
    fill(frame, Rectangle::new(corner, Size::new(width, ROW as u32)));
    write(frame, label, corner + Point::new(3, 1), &BODY, BinaryColor::Off);
}

fn fill(frame: &mut Frame, area: Rectangle) {
    let shape = RoundedRectangle::with_equal_corners(area, Size::new_equal(2));
    let Ok(()) = shape.into_styled(PrimitiveStyle::with_fill(BinaryColor::On)).draw(frame);
}

fn write(frame: &mut Frame, text: &str, at: Point, font: &MonoFont<'_>, color: BinaryColor) {
    let style = TextStyleBuilder::new().alignment(Alignment::Left).baseline(Baseline::Top).build();
    let Ok(_) = Text::with_text_style(text, at, MonoTextStyle::new(font, color), style).draw(frame);
}
