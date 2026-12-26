// SPDX-License-Identifier: GPL-3.0-only

//! A grey picture as black and white dots, and what the camera boards on the serial line say.
//!
//! [`Dither`] turns the grey of a picture into dots, row by row, in the three ways that Camera Suite offers or with a plain
//! threshold. The boards do this by themselves today, and the app only names the [`Way`]. It is here too for whatever gives
//! the grey, such as a file.
//!
//! An ESP32-CAM speaks at [`SPEED`]. With the firmware of Camera Suite, or in the camera mode of a Mayhem board, it sends
//! rows of dots, which [`Rows`] finds and a [`Picture`] keeps. In its other modes a Mayhem board sends text, which is for
//! [`Text`]. What an app says to them is a [`Command`], a [`Mode`] or one of the [`MESSAGES`] for the light.
//!
//! The pictures go to the card as a [`bitmap`].

#![no_std]
#![forbid(unsafe_code)]

pub mod bitmap;
mod camera;
mod settings;
mod text;
mod way;

pub use camera::{BYTES, Command, Mode, Orientation, Picture, Row, Rows, Step, WIDTH, start, wake};
pub use settings::{Settings, TYPE, VERSION};
pub use text::{ALARM, MESSAGES, Message, Said, Text};
pub use way::{Dither, Way};

/// How fast all of these boards speak, in baud.
pub const SPEED: u32 = 230_400;
