// SPDX-License-Identifier: GPL-3.0-only

//! The screen of a script that the person sees: what is on it. Only the two that are a picture are drawn
//! [somewhere else](super::drawing).
//!
//! It is code of its own beside what [makes](super::gui) the screens, because a script is done with that when somebody looks.

use oxiflipper_design::Text as Written;
use oxiflipper_ports::Stopped;
use oxiflipper_script::{Class, List, Text, Value, Values};

use super::devices::Device;
use super::drawing::{Drawn, word};
use super::gui::{Image, Screens, View, image, read};
use super::kinds::{Sort, property, thing};
use super::lends::Lends;
use super::question;
use super::texts::{cut, letters};
use crate::work::{BYTES, Found, ListOf, ListRow, ROWS, Screen, Shows, Small};

/// What a script made with [`Screens`], for who tells what is there.
#[derive(Default)]
pub struct Seen(pub Drawn);

/// It has nothing that a script finds.
pub const CLASSES: &[Class] = &[];

/// Whether a button is of the kind that is about the list itself.
pub(super) fn is_control(values: &dyn Values, button: List) -> bool {
    word(values, button, thing!(Buttons.type)) == b"control"
}

/// All that have one have it at the same place.
const HEADER: usize = {
    let place = property!(Submenu.header);
    assert!(property!(Buttons.header) == place && property!(Text.header) == place && property!(Bytes.header) == place);
    assert!(property!(Number.header) == place && property!(Question.header) == place);
    assert!(property!(Popup.header) == place);
    place
};

impl Screens {
    /// A screen as the area has to show it.
    fn screen(&self, values: &dyn Values, at: u8, view: &View) -> Shows {
        let rows = |of| Screen::List(of, self.count(values, at) as u32);
        let is = |place| self.field(values, at, place).unwrap_or(false);
        let number = |place, or| self.number(values, at, place).map_or(or, |number| number as i32);
        let (mut title, mut what) = (Some(HEADER), Screen::Empty);
        match view.sort {
            Sort::Loading => (title, what) = (None, Screen::Wait),
            // Who draws the last two says what they are.
            Sort::Empty | Sort::Widget | Sort::Panel => title = None,
            Sort::Submenu => what = rows(ListOf::Rows),
            Sort::Menu => (title, what) = (None, rows(ListOf::Menu)),
            Sort::Buttons => what = rows(ListOf::Buttons),
            Sort::Values => (title, what) = (None, rows(ListOf::Values)),
            Sort::Popup => what = Screen::Message,
            Sort::Question => {
                let keys = [property!(Question.left), property!(Question.center), property!(Question.right)];
                what = Screen::Question(keys.map(|place| self.written(values, at, place)));
            }
            Sort::Page => {
                let is = |place, word: &[u8]| self.text(values, at, place) == word;
                let (is_even, at_end) = (is(property!(Page.font), b"hex"), is(property!(Page.focus), b"end"));
                (title, what) = (None, Screen::Page { is_even, at_end });
            }
            Sort::Text => {
                let lengths = [property!(Text.minLength), property!(Text.maxLength)];
                let lengths = lengths.map(|place| self.number(values, at, place));
                let starts = self.written(values, at, property!(Text.defaultText));
                let (clears, is_free) = (is(property!(Text.defaultTextClear)), is(property!(Text.illegalSymbols)));
                what = question::screen(starts, lengths, clears, is_free);
            }
            Sort::Bytes => {
                let ((count, data), mut starts) = (self.data(values, at), [0; BYTES]);
                starts.iter_mut().zip(data).for_each(|(place, byte)| *place = *byte);
                what = Screen::Bytes { starts, count: count as u8 };
            }
            Sort::Number => {
                let (least, most) = (number(property!(Number.minValue), 0), number(property!(Number.maxValue), 100));
                let most = most.max(least);
                let starts = number(property!(Number.defaultValue), least).clamp(least, most);
                what = Screen::Number { starts, least, most };
            }
        }
        let title = title.map_or_else(Written::default, |place| self.written(values, at, place));
        Shows { view: view.shown(), title, what }
    }

    /// A row of the list on the display.
    fn row(&self, values: &dyn Values, at: u8, sort: Sort, row: usize, lends: &Lends) -> ListRow {
        let mut shown = ListRow::default();
        let element = self.children(values, at).map_or(Value::UNDEFINED, |all| values.element(all, row));
        if let Some(text) = values.read_as::<Text>(element) {
            shown.name = cut(values.text(text));
            return shown;
        }
        let Some(child) = values.read_as::<List>(element) else { return shown };
        let label = match sort {
            Sort::Menu => {
                let icon = read::<Value>(values, child, thing!(Menu.icon)).and_then(|icon| image(values, icon));
                shown.icon = icon.map(|image| self.small(values, image, lends));
                thing!(Menu.label)
            }
            Sort::Values => {
                if let Some(variants) = read::<List>(values, child, thing!(Values.variants)) {
                    shown.values = values.length(variants) as u32;
                    let at = read::<u32>(values, child, thing!(Values.defaultSelected)).unwrap_or(0);
                    shown.at = at.min(shown.values.saturating_sub(1));
                    // One that has no text has none.
                    _ = values.show(values.element(variants, shown.at as usize), &mut |bytes| {
                        letters(bytes).for_each(|letter| _ = shown.value.push(letter));
                    });
                }
                thing!(Values.label)
            }
            _ => {
                let before = row.checked_sub(1).and_then(|before| self.child(values, at, before));
                shown.is_apart = before.is_some_and(|before| is_control(values, before) != is_control(values, child));
                thing!(Buttons.label)
            }
        };
        shown.name = cut(word(values, child, label));
        shown
    }

    /// A picture in the size that a row has room for.
    fn small(&self, values: &dyn Values, image: Image, lends: &Lends) -> Small {
        let most = Small::MOST as i32;
        let (width, height) = self.size(values, image);
        let (width, height) = (width.clamp(1, most), height.clamp(1, most));
        let mut small = Small { width: width as u8, height: height as u8, bits: [0; _] };
        let stride = (width as usize).div_ceil(8);
        self.dots(values, image, lends, &mut |x, y| {
            if (0..width).contains(&x) && (0..height).contains(&y) {
                small.bits[y as usize * stride + x as usize / 8] |= 1 << (x % 8);
            }
        });
        small
    }
}

impl Device for Seen {
    fn shows(&self, values: &dyn Values) -> Option<Shows> {
        self.seen().map(|(at, view)| self.screen(values, at, view))
    }

    fn tells<'v>(
        &mut self,
        values: &'v dyn Values,
        look: u32,
        _: bool,
        lends: &Lends,
        says: &mut dyn FnMut(&mut Option<Found>) -> Result<(), Stopped>,
    ) -> Result<Option<&'v [u8]>, Stopped> {
        let Some((at, view)) = self.seen() else { return Ok(None) };
        match view.sort {
            Sort::Page => return Ok(Some(self.text(values, at, property!(Page.text)))),
            Sort::Question => return Ok(Some(self.text(values, at, property!(Question.text)))),
            Sort::Popup => return Ok(Some(self.text(values, at, property!(Popup.text)))),
            Sort::Submenu | Sort::Menu | Sort::Buttons | Sort::Values => {
                let first = look as usize;
                for row in first..self.count(values, at).min(first.saturating_add(ROWS)) {
                    says(&mut Some(Found::Row(row as u32, self.row(values, at, view.sort, row, lends))))?;
                }
            }
            _ => {}
        }
        Ok(None)
    }
}
