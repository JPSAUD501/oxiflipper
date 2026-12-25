// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{
    Align, Area, Canvas, Drawing, Ink, LINE, Line, NUMERAL_HEIGHT, Weight, drawing, numerals_width,
};
use oxiflipper_keypad::{width, write};
use oxiflipper_kit::Language;

use crate::{
    band::{Colors, Count, Role},
    words::Words,
};

/// What the resistor is, in the words of the person who holds it.
pub struct Reading {
    /// Up to four digits and a point.
    pub number: Line,
    /// With its prefix.
    pub unit: Line,
    pub tolerance: Line,
    pub coefficient: Option<Line>,
}

pub struct Resistor<'a> {
    pub count: Count,
    pub colors: &'a Colors,
    /// Which band is selected.
    pub band: usize,
    pub reading: &'a Reading,
}

const UP: Drawing = drawing!("..#.." ".###." "#####");
const DOWN: Drawing = drawing!("#####" ".###." "..#..");
const LEFT: Drawing = drawing!("..#" ".##" "###" ".##" "..#");
const RIGHT: Drawing = drawing!("#.." "##." "###" "##." "#..");

/// A band that lies on its side has two letters in it.
const BAND: i32 = 14;
const BODY: i32 = 20;
/// A band that goes across has the name of its color in it.
const STRIPE: i32 = 11;

pub fn draw(canvas: &mut Canvas<'_>, resistor: &Resistor<'_>, words: &Words, language: Language) {
    if canvas.is_portrait() {
        draw_tall(canvas, resistor, words, language)
    } else {
        draw_wide(canvas, resistor, words, language)
    }
}

/// The value large, from this corner. Gives where it ends.
fn draw_value(canvas: &mut Canvas<'_>, reading: &Reading, x: i32, y: i32) -> i32 {
    let number = reading.number.as_str();
    canvas.write_numerals(number, x, y);
    let end = x + numerals_width(number) + 3;
    write(canvas, reading.unit.as_str(), end, y + NUMERAL_HEIGHT - 7, Align::Left, Weight::Bold);
    end + width(reading.unit.as_str(), Weight::Bold)
}

fn draw_wide(canvas: &mut Canvas<'_>, resistor: &Resistor<'_>, words: &Words, language: Language) {
    let (reading, right) = (resistor.reading, canvas.width() - 2);
    draw_value(canvas, reading, 2, 2);
    // Beside the value there is a line for each of them, or the only one stands on its foot.
    let foot = 2 + NUMERAL_HEIGHT - 7;
    if let Some(coefficient) = &reading.coefficient {
        write(canvas, coefficient.as_str(), right, foot, Align::Right, Weight::Regular);
    }
    let y = if reading.coefficient.is_some() { foot - LINE + 1 } else { foot };
    write(canvas, reading.tolerance.as_str(), right, y, Align::Right, Weight::Regular);

    let roles = resistor.count.roles();
    let bands = roles.len() as i32;
    // The last bands stand apart, so nobody reads the resistor from the wrong end.
    let apart = |at: i32| if bands > 3 && at >= bands - if bands == 6 { 2 } else { 1 } { 6 } else { 0 };
    let long = bands * (BAND + 2) + apart(bands - 1) + 6;
    let body = Area::new((canvas.width() - long) / 2, 25, long, BODY);
    let middle = body.y + BODY / 2;
    canvas.outline(body);
    canvas.fill(Area::new(2, middle - 1, body.x - 2, 2), Ink::Dark);
    canvas.fill(Area::new(body.right(), middle - 1, canvas.width() - 2 - body.right(), 2), Ink::Dark);
    for (role, at) in roles.iter().zip(0..) {
        let x = body.x + 4 + at * (BAND + 2) + apart(at);
        let color = resistor.colors.of(*role);
        canvas.fill(Area::new(x - 1, body.y, 1, BODY), Ink::Dark);
        canvas.fill(Area::new(x + BAND, body.y, 1, BODY), Ink::Dark);
        canvas.write(color.short().of(language), x + BAND / 2, middle - 3, Align::Center, Weight::Regular);
        if at == resistor.band as i32 {
            canvas.fill(Area::new(x, body.y, BAND, BODY), Ink::Flip);
            canvas.draw(&UP, x + BAND / 2 - 2, body.y - 5);
            canvas.draw(&DOWN, x + BAND / 2 - 2, body.bottom() + 2);
        }
    }
    let role = roles[resistor.band];
    canvas.write(words.role(role), 2, canvas.height() - LINE + 1, Align::Left, Weight::Regular);
    let color = resistor.colors.of(role).name();
    canvas.write(color.of(language), right, canvas.height() - LINE + 1, Align::Right, Weight::Bold);
}

fn draw_tall(canvas: &mut Canvas<'_>, resistor: &Resistor<'_>, words: &Words, language: Language) {
    let (reading, wide) = (resistor.reading, canvas.width());
    draw_value(canvas, reading, 2, 2);
    let y = NUMERAL_HEIGHT + 5;
    write(canvas, reading.tolerance.as_str(), 2, y, Align::Left, Weight::Regular);
    if let Some(coefficient) = &reading.coefficient {
        write(canvas, coefficient.as_str(), 2, y + LINE - 1, Align::Left, Weight::Regular);
    }

    let roles = resistor.count.roles();
    let bands = roles.len() as i32;
    let foot = canvas.height() - LINE;
    let top = y + LINE + if reading.coefficient.is_some() { LINE } else { 1 };
    let long = bands * STRIPE + 3;
    let body = Area::new(5, top + (foot - 2 - top - long) / 2, wide - 10, long);
    canvas.outline(body);
    canvas.fill(Area::new(wide / 2 - 1, top, 2, body.y - top), Ink::Dark);
    canvas.fill(Area::new(wide / 2 - 1, body.bottom(), 2, foot - 2 - body.bottom()), Ink::Dark);
    for (role, at) in roles.iter().zip(0..) {
        let place = Area::new(body.x, body.y + 1 + at * STRIPE, body.width, STRIPE);
        let name = resistor.colors.of(*role).name();
        canvas.write(name.of(language), wide / 2, place.y + 2, Align::Center, Weight::Regular);
        if at > 0 {
            canvas.part(place).rule(0);
        }
        if at == resistor.band as i32 {
            canvas.select(place);
            canvas.draw(&LEFT, 1, place.y + 3);
            canvas.draw(&RIGHT, wide - 4, place.y + 3);
        }
    }
    canvas.write(words.role(role_at(resistor)), wide / 2, foot + 1, Align::Center, Weight::Regular);
}

fn role_at(resistor: &Resistor<'_>) -> Role {
    resistor.count.roles()[resistor.band]
}
