// SPDX-License-Identifier: GPL-3.0-only

//! What every screen of Oxiflipper is made of, for our own screens and for mods. The reasons are in
//! docs/design/interface.md.

#![no_std]
#![forbid(unsafe_code)]

mod action;
pub mod brand;
mod canvas;
mod curve;
mod drawing;
mod frame;
mod glide;
mod icons;
mod keyboard;
mod keys;
mod launcher;
mod letters;
mod line;
mod list;
mod message;
mod motion;
mod numerals;
mod pad;
mod page;
mod panel;
mod passage;
mod pins;
mod scene;
mod signal;
mod status;
mod steps;
pub mod system;
mod typewriter;
mod value;
mod view;

pub use action::{Action, Meaning, Needs, ROW, Takes};
pub use canvas::{Area, Canvas, Moment, Motion};
pub use drawing::Drawing;
#[doc(hidden)]
pub use drawing::pack;
pub use frame::{Fit, Frame, HEIGHT, Ink, NamesRead, WIDTH};
pub use glide::Trail;
pub use icons::Icon;
pub use keyboard::{Alphabet, Commands, Keyboard, Typing};
pub use keys::{Begins, DELAY, HOLD, Key, Keys, REPEAT, TAP, Touch, Turn};
pub use launcher::{About, Launch, Launcher, Launches, Style};
pub use letters::{Align, LINE, Label, Name, Weight, wrap};
pub use line::{LONGEST, Line, Text, free_name, is_same_name};
pub use list::{Detail, List, Row, Rows, leap, step, within};
pub use message::{Found, Journey, Message, Picture, Progress, Question};
pub use motion::{FRAME, STEP};
pub use numerals::{NUMERAL_HEIGHT, numerals_width};
pub use pad::{Axis, Pad, Side};
pub use page::{Bytes, Page, Reading};
pub use panel::{Button, Fixture, Panel};
pub use passage::{From, Passage, Way, Went};
pub use scene::{Ending, Past, Scene};
pub use signal::{Color, Light, Pattern, Rhythm, Signal};
pub use status::{Battery, Gauge, Ground, Mark, Status};
pub use typewriter::{Cap, Does, Modifier, Modifiers, Typewriter, TypewriterWords};
pub use value::{Details, Dial, Dialing, Fact, Graph, Marks, Scroll, Value};
pub use view::{Content, Tabs, View};
