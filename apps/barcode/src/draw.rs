// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Ink, LINE, Line, Name, Weight};

use crate::bars::{Bars, Kind, ROOM};

/// Under the bars, for the numbers.
const FOOT: i32 = LINE + 1;
/// How much further down the bars that part the digits go.
const GUARD: i32 = 5;

/// `data` is as the code has it. The bars fit.
pub fn draw(kind: Kind, data: &str, bars: &Bars, canvas: &mut Canvas<'_>) {
    if canvas.is_portrait() {
        draw_along(kind, data, bars, canvas)
    } else {
        draw_across(kind, data, bars, canvas)
    }
    canvas.keep();
}

fn draw_across(kind: Kind, data: &str, bars: &Bars, canvas: &mut Canvas<'_>) {
    let left = (canvas.width() - bars.width() as i32) / 2;
    let height = canvas.height() - FOOT - 1;
    let digits = Digits::of(kind);
    for at in (0..bars.width()).filter(|at| bars.is_dark(*at)) {
        let is_guard = digits.as_ref().is_some_and(|digits| digits.is_guard(at));
        let rows = height + if is_guard { GUARD } else { 0 };
        canvas.fill(Area::new(left + at as i32, 1, 1, rows), Ink::Dark);
    }
    let y = height + 2;
    let Some(digits) = digits else {
        canvas.write(data, canvas.width() / 2, y, Align::Center, Weight::Regular);
        return;
    };
    for (at, digit) in data.chars().enumerate() {
        let digit = Line::from_format(format_args!("{digit}"));
        canvas.write(digit.as_str(), left + digits.middle(at), y, Align::Center, Weight::Regular);
    }
}

/// In portrait the code runs down the display, where it has as much room as in landscape. The numbers go under it when
/// they fit there.
fn draw_along(kind: Kind, data: &str, bars: &Bars, canvas: &mut Canvas<'_>) {
    let grouped = Digits::of(kind).map(|digits| digits.grouped(data));
    let text = grouped.as_ref().map_or(data, Line::as_str);
    let length = bars.width() as i32;
    let width = canvas.width() - 4;
    let foot = (Weight::Regular.width(text) + width - 1) / width * LINE;
    let is_named = length + foot + 4 <= canvas.height();
    let top = (canvas.height() - length - if is_named { foot + 4 } else { 0 }) / 2;
    for at in (0..bars.width()).filter(|at| bars.is_dark(*at)) {
        canvas.fill(Area::new(2, top + at as i32, width, 1), Ink::Dark);
    }
    if is_named {
        let place = Area::new(2, top + length + 4, width, foot);
        canvas.write_lines(Name(text), place, Align::Center, Weight::Regular);
    }
}

/// Where the digits of a code from a shop go.
struct Digits {
    /// The first is before the bars.
    has_first: bool,
    /// How many there are on each side of the bars in the middle.
    half: usize,
}

impl Digits {
    fn of(kind: Kind) -> Option<Self> {
        let (has_first, half) = match kind {
            Kind::Ean13 => (true, 6),
            Kind::UpcA => (false, 6),
            Kind::Ean8 => (false, 4),
            Kind::Code39 | Kind::Code128 | Kind::Code128C | Kind::Codabar => return None,
        };
        Some(Self { has_first, half })
    }

    /// With a space where the bars part them, which is also where a line may end.
    fn grouped(&self, data: &str) -> Line {
        let mut text = Line::default();
        for (at, digit) in data.chars().enumerate() {
            let after = at.checked_sub(self.has_first.into());
            if at > 0 && after.is_some_and(|after| after % self.half == 0) {
                text.push(' ');
            }
            text.push(digit);
        }
        text
    }

    fn is_guard(&self, at: usize) -> bool {
        let middle = 3 + 7 * self.half;
        at < 3 || (middle..middle + 5).contains(&at) || at >= 2 * middle + 2 && at < ROOM
    }

    /// From the first bar.
    fn middle(&self, digit: usize) -> i32 {
        let Some(at) = digit.checked_sub(self.has_first.into()) else { return -6 };
        (3 + 7 * at + 4 + if at >= self.half { 5 } else { 0 }) as i32
    }
}
