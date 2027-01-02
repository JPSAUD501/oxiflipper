// SPDX-License-Identifier: GPL-3.0-only

//! The two screens of a script that are a picture: the one with things at free places, and the one with buttons at free
//! places. They are drawn here, because what is on them is in the memory of the script.
//!
//! It is code of its own beside that of the other [screens](super::gui), which most scripts do without.

use oxiflipper_design::{Align, Area, CELL, Canvas, Frame, Ink, LINE, NUMERAL_HEIGHT, Text as Written, Turn, Weight};
use oxiflipper_ports::Stopped;
use oxiflipper_script::{Class, List, Text, Value, Values};

use super::devices::Device;
use super::gui::{Image, Screens, image, read};
use super::kinds::{Sort, thing};
use super::lends::Lends;
use super::pictures::Pictured;
use super::texts::parts;
use crate::work::{DOTS, Found, Screen, Shows};

/// What a script made with [`Screens`], for who draws it.
#[derive(Default)]
pub struct Drawn(pub Pictured);

/// It has nothing that a script finds.
pub const CLASSES: &[Class] = &[];

/// How tall a capital is.
const CAPITAL: i32 = 7;

/// How far apart the big numbers of Momentum begin, all of them and the space too. Scripts put other things around them.
const NUMERAL: i32 = 12;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Font {
    Primary,
    Secondary,
    /// All of its letters are as wide, as in Momentum, so that columns line up.
    Even,
    Numbers,
}

impl Font {
    fn of(name: &[u8]) -> Self {
        match name {
            b"primary" => Self::Primary,
            b"keyboard" => Self::Even,
            b"big_numbers" | b"bit_numbers" => Self::Numbers,
            _ => Self::Secondary,
        }
    }

    const fn weight(self) -> Weight {
        if matches!(self, Self::Primary) { Weight::Bold } else { Weight::Regular }
    }
}

/// Where a text is, by one letter for each way: `tl` is under and to the right of its place, and `br` over and to the left.
fn placed(align: &[u8]) -> Option<(Align, i32)> {
    let [down, across] = align else { return None };
    // In halves of its height.
    let down = match down {
        b't' => 0,
        b'c' => 1,
        b'b' => 2,
        _ => return None,
    };
    let across = match across {
        b'l' => Align::Left,
        b'm' => Align::Center,
        b'r' => Align::Right,
        _ => return None,
    };
    Some((across, down))
}

/// Draws an area with corners that are as round as this, or only its edge. All of a circle is corners.
fn shape(canvas: &mut Canvas<'_>, area: Area, radius: i32, is_filled: bool) {
    let is_inside = |x: i32, y: i32| {
        let across = (area.x + radius - x).max(x - (area.right() - 1 - radius)).max(0);
        let down = (area.y + radius - y).max(y - (area.bottom() - 1 - radius)).max(0);
        let is_in = x >= area.x && x < area.right() && y >= area.y && y < area.bottom();
        is_in && across * across + down * down <= radius * radius + radius
    };
    let (right, bottom) = (area.right().min(canvas.width()), area.bottom().min(canvas.height()));
    for (x, y) in (area.y.max(0)..bottom).flat_map(|y| (area.x.max(0)..right).map(move |x| (x, y))) {
        let around = [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)];
        if is_inside(x, y) && (is_filled || around.into_iter().any(|(x, y)| !is_inside(x, y))) {
            canvas.dot(x, y, Ink::Dark);
        }
    }
}

fn first_line_of(text: &str) -> &str {
    let line = parts(text, b'\n').next().unwrap_or_default();
    line.strip_suffix('\r').unwrap_or(line)
}

fn line(canvas: &mut Canvas<'_>, from: (i32, i32), to: (i32, i32)) {
    let ((mut x, mut y), across, down) = (from, (to.0 - from.0).abs(), (to.1 - from.1).abs());
    let (right, below) = ((to.0 - from.0).signum(), (to.1 - from.1).signum());
    let mut rest = across - down;
    loop {
        canvas.dot(x, y, Ink::Dark);
        if (x, y) == to {
            return;
        }
        let twice = 2 * rest;
        if twice >= -down {
            rest -= down;
            x += right;
        }
        if twice <= across {
            rest += across;
            y += below;
        }
    }
}

/// Writes a text around a place, on as many lines as it has.
fn write(
    canvas: &mut Canvas<'_>,
    lends: &Lends,
    text: &str,
    (x, y): (i32, i32),
    (align, halves): (Align, i32),
    font: Font,
) {
    if font == Font::Numbers {
        let width = NUMERAL * text.chars().count() as i32;
        let left = match align {
            Align::Left => x,
            Align::Center => x - width / 2,
            Align::Right => x - width,
        };
        for (letter, at) in text.chars().zip(0..) {
            let mut bytes = [0; 4];
            let letter = &*letter.encode_utf8(&mut bytes);
            let left = left + NUMERAL * at + (NUMERAL - (lends.numerals_width)(letter)) / 2;
            canvas.write_numerals(letter, left, y - halves * NUMERAL_HEIGHT / 2);
        }
        return;
    }
    let height = LINE * (parts(text, b'\n').count() as i32 - 1) + CAPITAL;
    for (text, row) in parts(text, b'\n').zip(0..) {
        let top = y - halves * height / 2 + LINE * row;
        if font == Font::Even {
            let width = CELL * text.chars().count() as i32 - 1;
            let left = match align {
                Align::Left => x,
                Align::Center => x - width / 2,
                Align::Right => x - width,
            };
            (lends.even)(canvas, text, left, top);
            continue;
        }
        // These letters are a little wider than the ones the script was made for.
        let over = if align == Align::Left { x + (lends.width)(text, font.weight()) - canvas.width() } else { 0 };
        let x = x - over.clamp(0, x.max(0));
        canvas.write(text, x, top, align, font.weight());
    }
}

/// What a key does, at the bottom of the display where that key is.
fn button(canvas: &mut Canvas<'_>, lends: &Lends, key: &[u8], words: &str) {
    let width = (lends.width)(words, Weight::Regular) + 10;
    let height = LINE + 2;
    let left = match key {
        b"left" => 0,
        b"center" => (canvas.width() - width) / 2,
        _ => canvas.width() - width,
    };
    let place = Area::new(left, canvas.height() - height, width, height);
    (lends.fill)(canvas, place, Ink::Clear);
    let words_at = if key == b"right" { left + 3 } else { left + 8 };
    canvas.write(words, words_at, place.y + 2, Align::Left, Weight::Regular);
    // Which key it is, as a mark beside the words.
    let (x, y) = (if key == b"right" { place.right() - 5 } else { left + 3 }, place.y + height / 2 - 1);
    for step in 0..3 {
        let area = match key {
            b"left" => Area::new(x + step, y - step, 1, 2 * step + 1),
            b"right" => Area::new(x + 2 - step, y - step, 1, 2 * step + 1),
            _ => Area::new(x, y - 1, 3, 3),
        };
        (lends.fill)(canvas, area, Ink::Dark);
    }
    (lends.select)(canvas, place);
}

/// Every number of a script is somewhere near the display, so that nothing here takes long.
pub(super) fn near(number: Option<f64>) -> i32 {
    number.map_or(0, |number| number.clamp(-512.0, 512.0) as i32)
}

/// The number at this place of a thing.
pub(super) fn number(values: &dyn Values, child: List, place: usize) -> i32 {
    near(read(values, child, place))
}

fn picture(values: &dyn Values, child: List, place: usize) -> Option<Image> {
    read::<Value>(values, child, place).and_then(|value| image(values, value))
}

/// The word at this place of a thing.
pub(super) fn word(values: &dyn Values, child: List, place: usize) -> &[u8] {
    read::<Text>(values, child, place).map_or(b"", |text| values.text(text))
}

impl Screens {
    fn draw_image(
        &self,
        canvas: &mut Canvas<'_>,
        lends: &Lends,
        values: &dyn Values,
        image: Image,
        (left, top): (i32, i32),
    ) {
        self.dots(values, image, lends, &mut |x, y| canvas.dot(left + x, top + y, Ink::Dark));
    }

    /// Draws the picture of the screen that is there.
    #[inline(never)]
    fn draw(&mut self, values: &dyn Values, canvas: &mut Canvas<'_>, lends: &Lends) {
        match self.seen() {
            Some((at, view)) if view.sort == Sort::Panel => self.draw_panel(canvas, lends, values, at, view.at),
            Some((at, view)) => self.draw_widget(canvas, lends, values, at, view.at),
            None => {}
        }
    }

    fn draw_widget(&mut self, canvas: &mut Canvas<'_>, lends: &Lends, values: &dyn Values, at: u8, first_line: usize) {
        for row in 0..self.count(values, at) {
            let Some(child) = self.child(values, at, row) else { continue };
            let number = |place| number(values, child, place);
            let (x, y) = (number(thing!(Widget.x)), number(thing!(Widget.y)));
            let (width, height) = (number(thing!(Widget.w)), number(thing!(Widget.h)));
            let text = (lends.text)(word(values, child, thing!(Widget.text)));
            let (align, halves) = placed(word(values, child, thing!(Widget.align))).unwrap_or((Align::Left, 0));
            let is_filled = read(values, child, thing!(Widget.fill)).unwrap_or(false);
            let radius = number(thing!(Widget.radius)).max(0);
            match word(values, child, thing!(Widget.element)) {
                b"string" => {
                    let font = Font::of(word(values, child, thing!(Widget.font)));
                    write(canvas, lends, first_line_of(text), (x, y), (align, halves), font);
                }
                b"string_multiline" => {
                    let font = Font::of(word(values, child, thing!(Widget.font)));
                    write(canvas, lends, text, (x, y), (align, halves), font);
                }
                b"text_box" => {
                    let width = width.max(8);
                    let most = ((height + LINE - CAPITAL) / LINE).max(1) as usize;
                    let count = (lends.lines)(text, width, &mut |_, _| {});
                    let strips = count > most && read(values, child, thing!(Widget.stripToDots)).unwrap_or(false);
                    let tall = LINE * (count.min(most) as i32 - 1) + CAPITAL;
                    let left = match align {
                        Align::Left => x,
                        Align::Center => x + width / 2,
                        Align::Right => x + width,
                    };
                    let top = y + halves * (height - tall).max(0) / 2;
                    (lends.lines)(text, width, &mut |row, line| {
                        let place = (left, top + LINE * row as i32);
                        let mut write = |line: &str| canvas.write(line, place.0, place.1, align, Weight::Regular);
                        // The last line that has room, when there are more after it.
                        if strips && row + 1 == most {
                            let rest = text.get(line.as_ptr() as usize - text.as_ptr() as usize..).unwrap_or_default();
                            write((lends.started)(first_line_of(rest), width).as_str());
                        } else if row < most {
                            write(line);
                        }
                    });
                }
                b"text_scroll" => {
                    let across = (width - 3).max(8);
                    let (count, seen) = ((lends.lines)(text, across, &mut |_, _| {}), (height / LINE).max(1) as usize);
                    let last = count.saturating_sub(seen);
                    let first = first_line.min(last);
                    (lends.lines)(text, across, &mut |row, line| {
                        if (first..first + seen).contains(&row) {
                            canvas.write(line, x, y + LINE * (row - first) as i32, Align::Left, Weight::Regular);
                        }
                    });
                    if last > 0 {
                        // Where it is in the whole, at its right.
                        let tall = (height * seen as i32 / count as i32).max(3);
                        let top = (height - tall) * first as i32 / last as i32;
                        (lends.fill)(canvas, Area::new(x + width - 2, y + top, 2, tall), Ink::Dark);
                    }
                    // A key that went past the end does not have to come all the way back.
                    self.stay(at, first);
                }
                b"button" => button(canvas, lends, word(values, child, thing!(Widget.button)), text),
                b"icon" => {
                    if let Some(image) = picture(values, child, thing!(Widget.iconData)) {
                        self.draw_image(canvas, lends, values, image, (x, y));
                    }
                }
                b"rect" => shape(canvas, Area::new(x, y, width, height), radius.min(width.min(height) / 2), is_filled),
                b"circle" => {
                    shape(canvas, Area::new(x - radius, y - radius, 2 * radius + 1, 2 * radius + 1), radius, is_filled);
                }
                b"line" => {
                    let (from_x, from_y) = (number(thing!(Widget.x1)), number(thing!(Widget.y1)));
                    line(canvas, (from_x, from_y), (number(thing!(Widget.x2)), number(thing!(Widget.y2))));
                }
                _ => {}
            }
        }
    }

    fn draw_panel(&self, canvas: &mut Canvas<'_>, lends: &Lends, values: &dyn Values, at: u8, selected: usize) {
        let mut button = 0;
        for row in 0..self.count(values, at) {
            let Some(child) = self.child(values, at, row) else { continue };
            let [x, y] = [thing!(Panel.x), thing!(Panel.y)].map(|place| number(values, child, place));
            let Some(image) = picture(values, child, thing!(Panel.icon)) else {
                let text = (lends.text)(word(values, child, thing!(Panel.text)));
                // Momentum writes from the foot of the letters.
                write(canvas, lends, text, (x, y), (Align::Left, 2), Font::of(word(values, child, thing!(Panel.font))));
                continue;
            };
            let is_selected = word(values, child, thing!(Panel.type)) == b"button" && {
                button += 1;
                button == selected + 1
            };
            let other = picture(values, child, thing!(Panel.iconSelected)).filter(|_| is_selected).unwrap_or(image);
            self.draw_image(canvas, lends, values, other, (x, y));
            // Many of Momentum's pairs are one picture here.
            let is_same = match (image, other) {
                (Image::Ours { icon: one, .. }, Image::Ours { icon: other, .. }) => one == other,
                (one, other) => one == other,
            };
            if is_selected && is_same {
                let (width, height) = self.size(values, other);
                (lends.select)(canvas, Area::new(x, y, width, height));
            }
        }
    }
}

impl Device for Drawn {
    fn shows(&self, _: &dyn Values) -> Option<Shows> {
        let (_, view) = self.seen()?;
        let what = if view.sort == Sort::Panel { Screen::Panel } else { Screen::Drawing };
        Some(Shows { view: view.shown(), title: Written::default(), what })
    }

    fn tells<'v>(
        &mut self,
        values: &'v dyn Values,
        _: u32,
        has_changed: bool,
        lends: &Lends,
        says: &mut dyn FnMut(&mut Option<Found>) -> Result<(), Stopped>,
    ) -> Result<Option<&'v [u8]>, Stopped> {
        let Some((_, view)) = self.seen().filter(|_| has_changed) else { return Ok(None) };
        let is_upright = view.sort == Sort::Panel;
        let mut frame = Frame::new();
        let turn = if is_upright { Turn::Portrait } else { Turn::Landscape };
        self.draw(values, &mut (lends.canvas)(&mut frame, turn), lends);
        tell_dots(&frame, is_upright, says)?;
        Ok(None)
    }
}

/// In a call of its own, because what it tells is large and nothing of it is there while the picture is drawn.
#[inline(never)]
fn tell_dots(
    frame: &Frame,
    is_upright: bool,
    says: &mut dyn FnMut(&mut Option<Found>) -> Result<(), Stopped>,
) -> Result<(), Stopped> {
    (0..1024)
        .step_by(DOTS)
        .try_for_each(|from| says(&mut Some(Found::Dots(from as u16, dots(frame, is_upright, from)))))
}

/// The dots from this byte on, eight in each, from the picture as it is seen. An upright one is half as wide.
fn dots(frame: &Frame, is_upright: bool, from: usize) -> [u8; DOTS] {
    let width = if is_upright { 64 } else { 128 };
    core::array::from_fn(|place| {
        (0..8).fold(0, |byte, bit| {
            let dot = (from + place) * 8 + bit;
            let (x, y) = (dot % width, dot / width);
            // The display as it is built.
            let is_dark = if is_upright { frame.is_dark(y as _, (63 - x) as _) } else { frame.is_dark(x as _, y as _) };
            byte | u8::from(is_dark) << bit
        })
    })
}
