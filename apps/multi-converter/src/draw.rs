// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Canvas, LINE, Line, Weight, wrap};
use oxiflipper_keypad::{Number, halves, width};
use oxiflipper_kit::Language;

/// One of the two numbers, and the name of its unit.
pub struct Side<'a> {
    pub name: &'a str,
    pub value: Value,
}

#[expect(clippy::large_enum_variant, reason = "there is no heap, and it is gone as soon as it is drawn")]
pub enum Value {
    /// Digits that all count. A binary number may take more than one line.
    Text(Line),
    Number(Number),
    Words(&'static str),
}

impl Value {
    /// `room` is for a number that goes on, on one line or on two.
    pub fn text(&self, room: i32, has_two: bool, language: Language) -> Line {
        let fits = |number: &str| {
            // Measured as it is shown: a comma is a dot wider than a point.
            let text = language.number(number);
            let rest = halves(text.as_str(), room, Weight::Bold)[1];
            if has_two { width(rest, Weight::Bold) <= room } else { rest.is_empty() }
        };
        match self {
            Self::Text(text) => language.number(text.as_str()),
            Self::Number(number) => language.number(number.longest(Number::ALL, fits).as_str()),
            Self::Words(words) => Line::from_format(format_args!("{words}")),
        }
    }

    /// The same in lines, and how they are written: in bold, unless that is what keeps it from fitting on one line.
    fn lines<'a>(&self, text: &'a str, room: i32) -> (impl Iterator<Item = &'a str> + Clone + use<'a>, Weight) {
        let halves = halves(text, room, Weight::Bold);
        let is_number = matches!(self, Self::Number(_));
        let weight = if is_number || matches!(self, Self::Text(_)) && halves[1].is_empty() {
            Weight::Bold
        } else {
            Weight::Regular
        };
        let halves = halves.into_iter().filter(move |half| is_number && !half.is_empty());
        (halves.chain(wrap(if is_number { "" } else { text }, room, weight)), weight)
    }
}

/// The number that is typed, and under it what it comes to. The name goes over its number, or before it when the lines
/// are needed. `note` takes the place of the result for as long as the finger does not move on.
pub fn draw(canvas: &mut Canvas<'_>, from: &Side<'_>, to: &Side<'_>, note: Option<&str>, language: Language) {
    let mut room = canvas.area().inset(2, 0);
    room.take_top(1);
    let wide = room.width;
    let texts = [from, to].map(|side| side.value.text(wide, canvas.is_portrait(), language));
    let counts =
        [(from, &texts[0]), (to, &texts[1])].map(|(side, text)| side.value.lines(text.as_str(), wide).0.count() as i32);
    let has_lines = (2 + counts[0] + counts[1]) * LINE <= room.height;
    for ((side, text), (count, is_result)) in
        [from, to].into_iter().zip(&texts).zip(counts.into_iter().zip([false, true]))
    {
        let (lines, weight) = side.value.lines(text.as_str(), wide);
        let is_beside = !has_lines && count == 1;
        let name = room.take_top(LINE);
        canvas.write(side.name, name.x, name.y, Align::Left, Weight::Regular);
        let place = if is_beside { name } else { room.take_top(count * LINE) };
        if let Some(note) = note.filter(|_| is_result) {
            canvas.write(note, place.right(), place.y, Align::Right, Weight::Regular);
        } else {
            for (line, at) in lines.zip(0..) {
                canvas.write(line, place.right(), place.y + at * LINE, Align::Right, weight);
            }
        }
        // Air between the two, when there is any.
        if !is_result {
            let used = (2 + counts[0] + counts[1]) * LINE;
            room.take_top(((canvas.height() - 1 - used) / 3).clamp(0, 6));
        }
    }
}
