// SPDX-License-Identifier: GPL-3.0-only

//! What reads, draws and measures letters. The firmware always has it, so a module that comes from the card is lent it here and
//! brings none of its own.

use oxiflipper_design::{
    Area, Canvas, Drawing, Frame, Icon, Ink, Line, Moment, Turn, Weight, numerals_width, started, wrap,
};

use super::texts::utf8;

/// Gives the lines of a text that has so much room across, one after the other, and says how many there are.
type Lines = fn(&str, i32, &mut dyn FnMut(usize, &str)) -> usize;

pub struct Lends {
    /// The start of these bytes that is text.
    pub text: fn(&[u8]) -> &str,
    /// A canvas on a frame, which also knows [how to write](Canvas).
    pub canvas: for<'f> fn(&'f mut Frame, Turn) -> Canvas<'f>,
    /// The picture with this number.
    pub icon: fn(u8) -> &'static Drawing<'static>,
    pub lines: Lines,
    /// The start of a text that has no room for all of it, with dots after it.
    pub started: fn(&str, i32) -> Line,
    pub width: fn(&str, Weight) -> i32,
    pub numerals_width: fn(&str) -> i32,
    /// Writes with letters that are all as wide.
    pub even: fn(&mut Canvas<'_>, &str, i32, i32),
    pub fill: fn(&mut Canvas<'_>, Area, Ink),
    pub select: fn(&mut Canvas<'_>, Area),
}

pub const LENDS: &Lends = &Lends {
    text: utf8,
    canvas: |frame, turn| Canvas::new(frame, turn, Moment::default()),
    icon: |icon| Icon::ALL.get(usize::from(icon)).unwrap_or(&Icon::File).drawing(),
    lines: |text, room, each| wrap(text, room, Weight::Regular).enumerate().map(|(at, line)| each(at, line)).count(),
    started: |text, room| started(text, room, Weight::Regular),
    width: |text, weight| weight.width(text),
    numerals_width,
    even: |canvas, text, x, y| canvas.write_even(text, x, y),
    fill: |canvas, area, ink| canvas.fill(area, ink),
    select: |canvas, area| canvas.select(area),
};
