// SPDX-License-Identifier: GPL-3.0-only

//! What every screen of Oxiflipper is made of, for our own screens and for mods. The reasons are in
//! docs/design/interface.md.

#![no_std]
#![forbid(unsafe_code)]

mod action;
pub mod brand;
mod canvas;
mod drawing;
mod frame;
mod icons;
mod keyboard;
mod keys;
mod letters;
mod line;
mod list;
mod message;
mod motion;
mod numerals;
mod pad;
mod page;
mod pins;
mod signal;
mod status;
pub mod system;
mod value;
mod view;

pub use action::{Action, Meaning, Needs, ROW, Takes};
pub use canvas::{Area, Canvas, Moment};
pub use drawing::Drawing;
#[doc(hidden)]
pub use drawing::pack;
pub use frame::{Fit, Frame, HEIGHT, Ink, NamesRead, WIDTH};
pub use icons::Icon;
pub use keyboard::{Alphabet, Commands, Keyboard, Typing};
pub use keys::{Begins, DELAY, HOLD, Key, Keys, REPEAT, TAP, Touch, Turn};
pub use letters::{Align, LINE, Label, Name, Weight, wrap};
pub use line::{LONGEST, Line, Text, free_name, is_same_name};
pub use list::{Detail, List, Row, Rows, leap, step, within};
pub use message::{Found, Journey, Message, Picture, Progress, Question};
pub use numerals::{NUMERAL_HEIGHT, numerals_width};
pub use pad::{Axis, Does, Pad, Side};
pub use page::{Bytes, Page, Reading};
pub use signal::{Color, Light, Pattern, Rhythm, Signal};
pub use status::{Battery, Gauge, Ground, Mark, Status};
pub use value::{Details, Dial, Dialing, Fact, Graph, Marks, Reached, Scroll, Value};
pub use view::{Content, Tabs, View};
