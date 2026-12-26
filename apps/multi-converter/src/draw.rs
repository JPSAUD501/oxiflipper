// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Canvas, LINE, Line, Weight, wrap};
use oxiflipper_keypad::{Number, width};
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
    /// `room` is for a number that goes on.
    pub fn text(&self, room: i32, language: Language) -> Line {
        match self {
            Self::Text(text) => language.number(text.as_str()),
            // A comma is a dot wider than a point.
            Self::Number(number) => language.number(number.fitted(Number::ALL, room - 1, Weight::Bold).as_str()),
            Self::Words(words) => Line::from_format(format_args!("{words}")),
        }
    }

    /// Bold, unless that is what keeps it from fitting on one line.
    fn weight(&self, text: &str, room: i32) -> Weight {
        let is_bold = !matches!(self, Self::Words(_)) && width(text, Weight::Bold) <= room;
        if is_bold { Weight::Bold } else { Weight::Regular }
    }
}

/// The number that is typed, and under it what it comes to. The name goes over its number, or before it when the lines
/// are needed. `note` takes the place of the result for as long as the finger does not move on.
pub fn draw(canvas: &mut Canvas<'_>, from: &Side<'_>, to: &Side<'_>, note: Option<&str>, language: Language) {
    let mut room = canvas.area().inset(2, 0);
    room.take_top(1);
    let wide = room.width;
    let texts = [from, to].map(|side| side.value.text(wide, language));
    let counts =
        [0, 1].map(|at| lines(texts[at].as_str(), [from, to][at].value.weight(texts[at].as_str(), wide), wide));
    let has_lines = (2 + counts[0] + counts[1]) * LINE <= room.height;
    for ((side, text), (count, is_result)) in
        [from, to].into_iter().zip(&texts).zip(counts.into_iter().zip([false, true]))
    {
        let text = text.as_str();
        let weight = side.value.weight(text, wide);
        let is_beside = !has_lines && count == 1;
        let name = room.take_top(LINE);
        canvas.write(side.name, name.x, name.y, Align::Left, Weight::Regular);
        let place = if is_beside { name } else { room.take_top(count * LINE) };
        if let Some(note) = note.filter(|_| is_result) {
            canvas.write(note, place.right(), place.y, Align::Right, Weight::Regular);
        } else {
            for (line, at) in wrap(text, wide, weight).zip(0..) {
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

fn lines(text: &str, weight: Weight, wide: i32) -> i32 {
    wrap(text, wide, weight).count() as i32
}
