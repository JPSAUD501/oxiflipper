// SPDX-License-Identifier: GPL-3.0-only

//! The two screens of a script that are a picture: the one with things at free places, and the one with buttons at free
//! places. They are drawn here, because what is on them is in the memory of the script.

use oxiflipper_design::{
    Action, Align, Area, Button, CELL, Canvas, Drawing, Frame, Ink, Key, LINE, Moment, NUMERAL_HEIGHT, Panel,
    Text as Written, Touch, Turn, Weight, drawing, numerals_width, started, wrap,
};
use oxiflipper_script::{Text, Value, Values};

use super::gui::{Child, Gui, Image, image};
use super::host::{PICTURES, Sort};
use super::texts::utf8;

/// The dots of a whole display, as [`Found::Dots`](crate::Found::Dots) has them.
pub type Bits = [u8; 1024];

/// How tall a capital is.
const CAPITAL: i32 = 7;

/// How far apart the big numbers of Momentum begin, all of them and the space too. Scripts put other things around them.
const NUMERAL: i32 = 12;

/// How many buttons of a panel can be reached.
const BUTTONS: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Font {
    Primary,
    Secondary,
    /// All of its letters are as wide, as in Momentum, so that columns line up.
    Even,
    Numbers,
}

impl Font {
    pub fn of(name: &[u8]) -> Option<Self> {
        Some(match name {
            b"primary" => Self::Primary,
            b"secondary" => Self::Secondary,
            b"keyboard" => Self::Even,
            b"big_numbers" | b"bit_numbers" => Self::Numbers,
            _ => return None,
        })
    }

    const fn weight(self) -> Weight {
        if matches!(self, Self::Primary) { Weight::Bold } else { Weight::Regular }
    }
}

/// Where a text is, by one letter for each way: `tl` is under and to the right of its place, and `br` over and to the left.
pub fn placed(align: &[u8]) -> Option<(Align, i32)> {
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

/// Draws what is inside of a shape, or only its edge.
fn shape(canvas: &mut Canvas<'_>, area: Area, is_filled: bool, is_inside: impl Fn(i32, i32) -> bool) {
    let (right, bottom) = (area.right().min(canvas.width()), area.bottom().min(canvas.height()));
    for (x, y) in (area.y.max(0)..bottom).flat_map(|y| (area.x.max(0)..right).map(move |x| (x, y))) {
        let around = [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)];
        if is_inside(x, y) && (is_filled || around.into_iter().any(|(x, y)| !is_inside(x, y))) {
            canvas.dot(x, y, Ink::Dark);
        }
    }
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
fn write(canvas: &mut Canvas<'_>, text: &str, (x, y): (i32, i32), (align, halves): (Align, i32), font: Font) {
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
            let left = left + NUMERAL * at + (NUMERAL - numerals_width(letter)) / 2;
            canvas.write_numerals(letter, left, y - halves * NUMERAL_HEIGHT / 2);
        }
        return;
    }
    let height = LINE * (text.split('\n').count() as i32 - 1) + CAPITAL;
    for (text, row) in text.split('\n').zip(0..) {
        let top = y - halves * height / 2 + LINE * row;
        if font == Font::Even {
            let width = CELL * text.chars().count() as i32 - 1;
            let left = match align {
                Align::Left => x,
                Align::Center => x - width / 2,
                Align::Right => x - width,
            };
            canvas.write_even(text, left, top);
            continue;
        }
        // These letters are a little wider than the ones the script was made for.
        let over = if align == Align::Left { x + font.weight().width(text) - canvas.width() } else { 0 };
        let x = x - over.clamp(0, x.max(0));
        canvas.write(text, x, top, align, font.weight());
    }
}

/// What a key does, at the bottom of the display where that key is.
fn button(canvas: &mut Canvas<'_>, key: &str, words: &str) {
    let width = Weight::Regular.width(words) + 10;
    let height = LINE + 2;
    let left = match key {
        "left" => 0,
        "center" => (canvas.width() - width) / 2,
        _ => canvas.width() - width,
    };
    let place = Area::new(left, canvas.height() - height, width, height);
    canvas.fill(place, Ink::Clear);
    let words_at = if key == "right" { left + 3 } else { left + 8 };
    canvas.write(words, words_at, place.y + 2, Align::Left, Weight::Regular);
    // Which key it is, as a mark beside the words.
    let (x, y) = (if key == "right" { place.right() - 5 } else { left + 3 }, place.y + height / 2 - 1);
    for step in 0..3 {
        let area = match key {
            "left" => Area::new(x + step, y - step, 1, 2 * step + 1),
            "right" => Area::new(x + 2 - step, y - step, 1, 2 * step + 1),
            _ => Area::new(x, y - 1, 3, 3),
        };
        canvas.fill(area, Ink::Dark);
    }
    canvas.select(place);
}

/// Every number of a script is somewhere near the display, so that nothing here takes long.
fn near(number: Option<f64>) -> i32 {
    number.map_or(0, |number| number.clamp(-512.0, 512.0) as i32)
}

fn numbers<const COUNT: usize>(values: &dyn Values, child: Child, names: [&str; COUNT]) -> [i32; COUNT] {
    names.map(|name| near(child.of(values, name)))
}

fn picture(values: &dyn Values, child: Child, name: &str) -> Option<Image> {
    child.of::<Value>(values, name).and_then(|value| image(values, value))
}

/// Whether a word of a thing is this one.
fn says(values: &dyn Values, child: Child, name: &str, word: &str) -> bool {
    child.of::<Text>(values, name).is_some_and(|text| values.text(text) == word.as_bytes())
}

fn font(values: &dyn Values, child: Child) -> Font {
    let font = child.of::<Text>(values, "font");
    font.and_then(|font| Font::of(values.text(font))).unwrap_or(Font::Secondary)
}

fn aligned(values: &dyn Values, child: Child) -> (Align, i32) {
    let align = child.of::<Text>(values, "align");
    align.and_then(|align| placed(values.text(align))).unwrap_or((Align::Left, 0))
}

impl Gui {
    fn draw(&self, canvas: &mut Canvas<'_>, values: &dyn Values, image: Image, left: i32, top: i32) {
        self.dots(values, image, &mut |x, y| canvas.dot(left + x, top + y, Ink::Dark));
    }

    pub(super) fn has_button(&self, values: &dyn Values, at: u8, key: &str) -> bool {
        (0..self.count(values, at)).any(|row| {
            let child = self.child(values, at, row);
            child.is_some_and(|child| says(values, child, "element", "button") && says(values, child, "button", key))
        })
    }

    /// Which thing of a panel this button is, by the place among the buttons.
    pub(super) fn button(&self, values: &dyn Values, at: u8, selected: usize) -> Option<u32> {
        let mut buttons = (0..self.count(values, at)).filter(|row| {
            let child = self.child(values, at, *row);
            child.is_some_and(|child| says(values, child, "type", "button"))
        });
        buttons.nth(selected).map(|row| row as u32)
    }

    /// The button that an arrow goes to from this one.
    pub(super) fn beside(&self, values: &dyn Values, at: u8, selected: usize, key: Key, is_new: bool) -> usize {
        const NOTHING: Drawing<'static> = drawing!(".");
        let nowhere = Button { x: 0, y: 0, column: 0, row: 0, picture: &NOTHING, selected: None };
        let mut buttons = [nowhere; BUTTONS];
        let mut count = 0;
        for row in 0..self.count(values, at) {
            let Some(child) = self.child(values, at, row) else { continue };
            if says(values, child, "type", "button")
                && let Some(button) = buttons.get_mut(count)
            {
                [button.column, button.row] = numbers(values, child, ["matrixX", "matrixY"]);
                count += 1;
            }
        }
        let action = Action::press("");
        let panel = Panel { fixtures: &[], buttons: &buttons[..count], selected, is_pressed: false, action };
        // The area already turned the key with the picture.
        panel.step(if is_new { Touch::Press(key) } else { Touch::Repeat(key) }, Turn::Portrait)
    }

    /// The dots of the picture on the display.
    pub fn bits(&mut self, values: &dyn Values) -> Bits {
        let mut frame = Frame::new();
        let mut bits = [0; 1024];
        let Some((at, view)) = self.seen() else { return bits };
        let (sort, selected) = (view.sort, view.at);
        let is_panel = sort == Sort::Panel;
        let turn = if is_panel { Turn::Portrait } else { Turn::Landscape };
        let mut canvas = Canvas::new(&mut frame, turn, Moment::default());
        if is_panel {
            self.draw_panel(&mut canvas, values, at, selected);
        } else {
            self.draw_widget(&mut canvas, values, at, selected);
        }
        let (width, height) = if is_panel { (64, 128) } else { (128, 64) };
        for (x, y) in (0..height).flat_map(|y| (0..width).map(move |x| (x, y))) {
            // The display as it is built, from the picture as it is seen.
            let is_dark = if is_panel { frame.is_dark(y, 63 - x) } else { frame.is_dark(x, y) };
            bits[(y * width + x) / 8] |= u8::from(is_dark) << (x % 8);
        }
        bits
    }

    fn draw_widget(&mut self, canvas: &mut Canvas<'_>, values: &dyn Values, at: u8, first_line: usize) {
        for row in 0..self.count(values, at) {
            let Some(child) = self.child(values, at, row) else { continue };
            let Some(element) = child.of::<Text>(values, "element") else { continue };
            let element: Written<32> = super::texts::cut(values.text(element));
            let [x, y, width, height] = numbers(values, child, ["x", "y", "w", "h"]);
            let is_filled = child.of(values, "fill").unwrap_or(false);
            let radius = near(child.of(values, "radius")).max(0);
            match element.as_str() {
                "string" | "string_multiline" => {
                    let (align, font) = (aligned(values, child), font(values, child));
                    let Some(text) = child.of::<Text>(values, "text") else { continue };
                    let text = utf8(values.text(text));
                    let is_one = element.as_str() == "string";
                    let text = if is_one { text.lines().next().unwrap_or_default() } else { text };
                    write(canvas, text, (x, y), align, font);
                }
                "text_box" => {
                    let (align, halves) = aligned(values, child);
                    let Some(text) = child.of::<Text>(values, "text") else { continue };
                    let (text, width) = (utf8(values.text(text)), width.max(8));
                    let all = wrap(text, width, Weight::Regular);
                    let most = ((height + LINE - CAPITAL) / LINE).max(1) as usize;
                    // The last line that has room, when there are more after it.
                    let last = all.clone().nth(most).and_then(|_| all.clone().nth(most - 1));
                    let last = last.filter(|_| child.of(values, "stripToDots").unwrap_or(false));
                    let last = last.map(|last| {
                        let rest = &text[last.as_ptr() as usize - text.as_ptr() as usize..];
                        started(rest.lines().next().unwrap_or_default(), width, Weight::Regular)
                    });
                    let lines = all.take(most);
                    let tall = LINE * (lines.clone().count() as i32 - 1) + CAPITAL;
                    let left = match align {
                        Align::Left => x,
                        Align::Center => x + width / 2,
                        Align::Right => x + width,
                    };
                    let top = y + halves * (height - tall).max(0) / 2;
                    for (line, row) in lines.zip(0..) {
                        let line =
                            last.as_ref().filter(|_| row as usize + 1 == most).map_or(line, |last| last.as_str());
                        canvas.write(line, left, top + LINE * row, align, Weight::Regular);
                    }
                }
                "text_scroll" => {
                    let Some(text) = child.of::<Text>(values, "text") else { continue };
                    let lines = wrap(utf8(values.text(text)), (width - 3).max(8), Weight::Regular);
                    let (count, seen) = (lines.clone().count(), (height / LINE).max(1) as usize);
                    let last = count.saturating_sub(seen);
                    let first = first_line.min(last);
                    for (line, row) in lines.skip(first).take(seen).zip(0..) {
                        canvas.write(line, x, y + LINE * row, Align::Left, Weight::Regular);
                    }
                    if last > 0 {
                        // Where it is in the whole, at its right.
                        let tall = (height * seen as i32 / count as i32).max(3);
                        let top = (height - tall) * first as i32 / last as i32;
                        canvas.fill(Area::new(x + width - 2, y + top, 2, tall), Ink::Dark);
                    }
                    // A key that went past the end does not have to come all the way back.
                    self.stay(at, first);
                }
                "button" => {
                    let Some(text) = child.of::<Text>(values, "text") else { continue };
                    let key = ["left", "center", "right"].into_iter().find(|key| says(values, child, "button", key));
                    if let Some(key) = key {
                        button(canvas, key, utf8(values.text(text)));
                    }
                }
                "icon" => {
                    if let Some(image) = picture(values, child, "iconData") {
                        self.draw(canvas, values, image, x, y);
                    }
                }
                "rect" => {
                    let radius = radius.min(width.min(height) / 2);
                    let (right, bottom) = (x + width - 1, y + height - 1);
                    shape(canvas, Area::new(x, y, width, height), is_filled, |dot_x, dot_y| {
                        let is_in = (x..=right).contains(&dot_x) && (y..=bottom).contains(&dot_y);
                        let across = (x + radius - dot_x).max(dot_x - (right - radius)).max(0);
                        let down = (y + radius - dot_y).max(dot_y - (bottom - radius)).max(0);
                        is_in && across * across + down * down <= radius * radius + radius
                    });
                }
                "circle" => {
                    let area = Area::new(x - radius, y - radius, 2 * radius + 1, 2 * radius + 1);
                    shape(canvas, area, is_filled, |dot_x, dot_y| {
                        let (across, down) = (dot_x - x, dot_y - y);
                        across * across + down * down <= radius * radius + radius
                    });
                }
                "line" => {
                    let [from_x, from_y, to_x, to_y] = numbers(values, child, ["x1", "y1", "x2", "y2"]);
                    line(canvas, (from_x, from_y), (to_x, to_y));
                }
                _ => {}
            }
        }
    }

    fn draw_panel(&self, canvas: &mut Canvas<'_>, values: &dyn Values, at: u8, selected: usize) {
        let mut button = 0;
        for row in 0..self.count(values, at) {
            let Some(child) = self.child(values, at, row) else { continue };
            let [x, y] = numbers(values, child, ["x", "y"]);
            let Some(image) = picture(values, child, "icon") else {
                let font = font(values, child);
                if let Some(text) = child.of::<Text>(values, "text") {
                    // Momentum writes from the foot of the letters.
                    write(canvas, utf8(values.text(text)), (x, y), (Align::Left, 2), font);
                }
                continue;
            };
            let is_selected = says(values, child, "type", "button") && {
                button += 1;
                button == selected + 1
            };
            let other = picture(values, child, "iconSelected").filter(|_| is_selected).unwrap_or(image);
            self.draw(canvas, values, other, x, y);
            // Many of Momentum's pairs are one picture here.
            let is_same = match (image, other) {
                (Image::Ours(one), Image::Ours(other)) => {
                    PICTURES.get(one).map(|one| one.1) == PICTURES.get(other).map(|other| other.1)
                }
                (one, other) => one == other,
            };
            if is_selected && is_same {
                let (width, height) = self.size(values, other);
                canvas.select(Area::new(x, y, width, height));
            }
        }
    }
}
