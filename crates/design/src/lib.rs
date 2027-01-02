// SPDX-License-Identifier: GPL-3.0-only

//! What every screen of Oxiflipper is made of, for our own screens and for mods. The reasons are in
//! docs/design/interface.md.

#![no_std]
#![forbid(unsafe_code)]

mod act;
mod action;
mod animation;
pub mod brand;
mod canvas;
mod color;
mod cover;
mod cue;
mod curve;
pub mod dolphin;
mod drawing;
mod feel;
mod frame;
mod glide;
mod hold;
mod icons;
mod keyboard;
mod keys;
mod launcher;
mod lent;
mod letters;
mod line;
mod list;
mod message;
mod motion;
mod new_name;
mod numerals;
mod opening;
mod pad;
mod page;
mod panel;
mod passage;
mod path;
mod pins;
mod scene;
mod scroll;
mod shape;
mod shapes;
mod signal;
mod status;
mod steps;
pub mod system;
pub mod theme;
mod tone;
mod toward;
mod typewriter;
mod value;
mod view;
mod words;

pub use act::{Act, Face, LevelUp, Portrait};
pub use action::{Action, Meaning, Needs, ROW, Takes};
pub use animation::Animation;
#[doc(hidden)]
pub use animation::height_of;
pub use canvas::{Area, Canvas, Moment, Motion};
pub use color::{Hsv, Rgb};
pub use cue::Cue;
pub use drawing::Drawing;
#[doc(hidden)]
pub use drawing::pack;
pub use feel::{Feel, Place};
pub use frame::{Display, Fit, Frame, HEIGHT, Ink, NamesRead, WIDTH, column};
pub use glide::Trail;
pub use hold::Hold;
pub use icons::Icon;
pub use keyboard::{Alphabet, Commands, Edit, Keyboard, Typing};
pub use keys::{Begins, DELAY, HOLD, Key, Keys, REPEAT, TAP, Touch, Turn};
pub use launcher::{About, Launch, Launcher, Launches, Style};
pub use letters::{Align, CELL, LINE, Label, Name, Weight, started, wrap};
pub use line::{LONGEST, Line, Text, cut, free_name, is_same_name};
pub use list::{Detail, List, Row, Rows, leap, step, within};
pub use message::{Found, Journey, Message, Picture, Progress, Question};
pub use motion::{FRAME, STEP};
pub use new_name::{NameWords, NewName};
pub use numerals::{NUMERAL_HEIGHT, numerals_width};
pub use pad::{Axis, Pad, Side, SideDoes};
pub use page::{Bytes, Page, Reading};
pub use panel::{Button, Fixture, Panel};
pub use passage::{From, Passage, Way, Went};
pub use path::{inside, is_same_path};
pub use scene::{Ending, Past, Scene};
pub use scroll::{Reached, Scroll};
pub use signal::{Color, FULL, Light, Pattern, Rhythm, SHORT, Signal, Stroke};
pub use status::{Battery, Gauge, Ground, Mark, Status};
pub use tone::{Heard, Tone};
pub use toward::Toward;
pub use typewriter::{Cap, Does, Modifier, Modifiers, Typewriter, TypewriterFace, TypewriterWords};
pub use value::{Details, Dial, Dialing, Fact, Graph, Marks, Value};
pub use view::{Content, Tabs, View};
pub use words::{Font, Span, span_lines};
