// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Ink, LINE, Line, Weight};
use oxiflipper_keypad::{Number, width, write};
use oxiflipper_kit::Language;

use crate::formula::Token;

/// What is under the formula.
pub enum Under {
    Nothing,
    /// What it comes to so far.
    SoFar(Number),
    Answer(Number),
    Words(&'static str),
}

impl Under {
    pub fn text(&self, room: i32, language: Language) -> Line {
        let number = |number: &Number, weight: Weight| {
            // A comma is a dot wider than a point.
            let number = number.fitted(Number::ALL, room - width("= ", weight) - 2, weight);
            language.number(format_args!("= {}", number.as_str()))
        };
        match self {
            Self::Nothing => Line::default(),
            Self::SoFar(so_far) => number(so_far, Weight::Regular),
            Self::Answer(answer) => number(answer, Weight::Bold),
            Self::Words(words) => Line::from_format(format_args!("{words}")),
        }
    }
}

/// The formula from the top, and what it comes to at the foot. What is typed is at the end, so when there are too many
/// lines the first ones go.
pub fn draw(canvas: &mut Canvas<'_>, tokens: &[Token], under: &Under, language: Language) {
    let mut room = canvas.area().inset(2, 0);
    let foot = room.take_bottom(LINE);
    // With one line there is no dot to spare: the tail of a "," would touch what is under it.
    room.take_top(if canvas.is_portrait() { 1 } else { 0 });
    let weight = if matches!(under, Under::Answer(_)) { Weight::Bold } else { Weight::Regular };
    write(canvas, under.text(room.width, language).as_str(), foot.right(), foot.y, Align::Right, weight);

    let lines = (room.height / LINE).max(1);
    // The bar after the last one has its place.
    let most = room.width - 3;
    // The first ones give way, one after the other, until the rest has room beside the dots.
    let dots = width("…", Weight::Regular) + 1;
    let first = (0..tokens.len()).find(|first| {
        let start = if *first > 0 { dots } else { 0 };
        places(&tokens[*first..], start, most, language).all(|(_, line, _)| line < lines)
    });
    let first = first.unwrap_or(0);
    let start = if first > 0 { dots } else { 0 };
    if first > 0 {
        write(canvas, "…", room.x, room.y, Align::Left, Weight::Regular);
    }
    let mut end = (room.x + start, room.y);
    for (face, line, x) in places(&tokens[first..], start, most, language) {
        let face = if x == 0 { face.trim_start() } else { face };
        let (x, y) = (room.x + x, room.y + line * LINE);
        write(canvas, face, x, y, Align::Left, Weight::Regular);
        end = (x + width(face, Weight::Regular) + 1, y);
    }
    if !matches!(under, Under::Answer(_)) {
        canvas.fill(Area::new(end.0, end.1 - 1, 1, LINE - 1), Ink::Dark);
    }
}

/// Each with the line that it is on, and where on it. The name of a function stays in one piece.
fn places(
    tokens: &[Token],
    start: i32,
    room: i32,
    language: Language,
) -> impl Iterator<Item = (&'static str, i32, i32)> {
    tokens.iter().scan((0, start), move |(line, x), token| {
        let face = token.shown(language);
        let wide = width(face, Weight::Regular) + 1;
        if *x > 0 && *x + wide > room {
            (*line, *x) = (*line + 1, 0);
        }
        let place = (face, *line, *x);
        *x += wide;
        Some(place)
    })
}
