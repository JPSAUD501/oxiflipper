// SPDX-License-Identifier: GPL-3.0-only

//! What draws the letters and whole screens is large, and the firmware always has it. So a part that is loaded from the
//! card does not bring its own: it asks the canvas that it was given, which knows where the one of the firmware is.

use crate::{Align, Area, Canvas, Journey, View, Weight, letters::Label, numerals::Numerals};

pub(crate) struct Lent {
    view: fn(&View<'_>, &mut Canvas<'_>),
    journey: fn(&Journey<'_>, &mut Canvas<'_>),
    write: fn(&mut Canvas<'_>, &str, [i32; 2], Align, Weight),
    lines: fn(&mut Canvas<'_>, Label<'_>, Area, Align, Weight) -> i32,
    numerals: fn(&mut Canvas<'_>, &str, [i32; 2]),
}

impl Lent {
    /// None where nobody borrows, so that an app in its cage and the updater do not carry what they do not draw.
    pub const HERE: Option<&'static Self> = if cfg!(feature = "lends") {
        Some(&Self {
            view: |view, canvas| view.draw_here(canvas),
            journey: |journey, canvas| journey.draw_here(canvas),
            write: |canvas, text, [x, y], align, weight| canvas.write_here(text, x, y, align, weight),
            lines: |canvas, label, area, align, weight| canvas.write_label(label, area, align, weight),
            numerals: |canvas, text, [x, y]| canvas.write_numerals_within(&Numerals::of(text), x, y, 0),
        })
    } else {
        None
    };
}

impl View<'_> {
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        if !cfg!(feature = "borrows") {
            self.draw_here(canvas);
        } else if let Some(lent) = canvas.frame.lent {
            (lent.view)(self, canvas);
        }
    }
}

impl Journey<'_> {
    /// Without a [`View`], for a program that has no room for one.
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        if !cfg!(feature = "borrows") {
            self.draw_here(canvas);
        } else if let Some(lent) = canvas.frame.lent {
            (lent.journey)(self, canvas);
        }
    }
}

impl Canvas<'_> {
    /// Writes with the top of the capitals at `y`.
    pub fn write(&mut self, text: &str, x: i32, y: i32, align: Align, weight: Weight) {
        if !cfg!(feature = "borrows") {
            self.write_here(text, x, y, align, weight);
        } else if let Some(lent) = self.frame.lent {
            (lent.write)(self, text, [x, y], align, weight);
        }
    }

    /// Writes on as many lines as it takes, and says how many. What happens when the area is too small for it depends
    /// on whose words they are: see [`Label`].
    pub fn write_lines<'a>(&mut self, label: impl Into<Label<'a>>, area: Area, align: Align, weight: Weight) -> i32 {
        let label = label.into();
        if !cfg!(feature = "borrows") {
            return self.write_label(label, area, align, weight);
        }
        self.frame.lent.map_or(0, |lent| (lent.lines)(self, label, area, align, weight))
    }

    /// Writes the digits from this corner. A character with no large form is left out, and breaks the picture.
    pub fn write_numerals(&mut self, text: &str, x: i32, y: i32) {
        if !cfg!(feature = "borrows") {
            self.write_numerals_within(&Numerals::of(text), x, y, 0);
        } else if let Some(lent) = self.frame.lent {
            (lent.numerals)(self, text, [x, y]);
        }
    }
}
