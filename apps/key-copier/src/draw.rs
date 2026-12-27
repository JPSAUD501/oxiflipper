// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Ink, Line, Weight};
use oxiflipper_qr::{Code, Level, Mode};

use crate::key::Key;
use crate::outline::{self, BASE};
use crate::words::Words;

/// How tall a digit is.
const DIGIT: i32 = 7;

/// The key in its real size, wherever the person holds the device, so that a metal one fits on it. In portrait it is
/// turned with the shoulder up, and everything else goes to the right of it.
pub fn measure(key: &Key, selected: usize, refused_by: Option<usize>, words: &Words, canvas: &mut Canvas<'_>) {
    let format = key.format();
    let is_portrait = canvas.is_portrait();
    outline::draw(key, |x, y| {
        let (x, y) = if is_portrait { (BASE + 1 - y, x) } else { (x, y) };
        canvas.dot(x, y, Ink::Dark);
    });

    let top = outline::top(format);
    for (at, cut) in key.cuts().iter().enumerate() {
        let number = Line::from_format(format_args!("{cut}"));
        let width = Weight::Bold.width(number.as_str());
        let middle = outline::middle(format, at);
        let (left, y) =
            if is_portrait { (BASE - top + 10, middle - DIGIT / 2) } else { (middle - width / 2, top - 8 - DIGIT) };
        canvas.write(number.as_str(), left, y, Align::Left, Weight::Bold);
        let edge = Area::new(left - 2, y - 1, width + 4, DIGIT + 2);
        if at == selected {
            canvas.select(edge);
        } else if refused_by == Some(at) {
            canvas.outline(edge);
        }
    }

    let (right, bottom) = (canvas.width() - 1, canvas.height() - 1 - DIGIT);
    if is_portrait {
        // Here only the end of the key leaves room.
        canvas.write(format.name, right, bottom, Align::Right, Weight::Regular);
    } else if refused_by.is_some() {
        let [before, after] = words.too_different;
        let rule = Line::from_format(format_args!("{before}{}{after}", format.neighbors));
        canvas.write(rule.as_str(), 1, 1, Align::Left, Weight::Regular);
    } else {
        canvas.write(format.name, 1, 1, Align::Left, Weight::Bold);
        canvas.write(words.save, right, 1, Align::Right, Weight::Regular);
        let ok = oxiflipper_design::Key::Ok.mark();
        canvas.draw(ok, right - Weight::Regular.width(words.save) - 3 - ok.width(), 2);
    }
}

/// The video that Momentum's app leads to.
pub const VIDEO: &str = "https://www.youtube.com/watch?v=P3-KhSJE1as";

pub fn video(words: &Words, canvas: &mut Canvas<'_>) {
    const DOT: i32 = 2;
    /// The smallest one that the link fits in.
    const VERSION: u8 = 3;
    let Some(code) = Code::new(VIDEO.as_bytes(), Mode::Bytes, VERSION, Level::Low) else { return };
    let side = code.side() as i32 * DOT;
    let edge = (canvas.width().min(canvas.height()) - side) / 2;
    let left = canvas.width() - edge - side;
    for y in 0..code.side() {
        for x in (0..code.side()).filter(|x| code.is_dark(*x, y)) {
            canvas.fill(Area::new(left + x as i32 * DOT, edge + y as i32 * DOT, DOT, DOT), Ink::Dark);
        }
    }
    canvas.part(Area::new(left - edge, 0, side + 2 * edge, side + 2 * edge)).keep();
    let room = if canvas.is_portrait() {
        Area::new(1, side + 2 * edge, canvas.width() - 2, canvas.height() - side - 2 * edge)
    } else {
        Area::new(1, 2, left - 2 * edge, canvas.height() - 2)
    };
    let align = if canvas.is_portrait() { Align::Center } else { Align::Left };
    canvas.write_lines(words.video_about, room, align, Weight::Regular);
}
