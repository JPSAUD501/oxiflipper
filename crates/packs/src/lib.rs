// SPDX-License-Identifier: GPL-3.0-only

//! The files that change how the device looks, as Momentum has them: a pack of pictures, letters and animations, and which
//! animation the home screen plays. What the files are is in docs/architecture/packs.md.
//!
//! Nothing here opens a file, waits, draws or knows the time. Whoever has the card gives the bytes in pieces of any size,
//! and chance and the time come in as values. A pack does not fit in memory, so only this is kept: one [`Animation`], with
//! where its bubbles are, the [`Bubble`] that shows, a picture or two, and the letters, which are looked up all the time.
//!
//! A pack comes from anywhere, so none of its numbers is trusted. What is wrong with one file is a [`Flaw`] or an
//! [`Error`](oxiflipper_files::Error) with its line, and it hides nothing else of the pack.

#![no_std]
#![forbid(unsafe_code)]

#[cfg(feature = "make")]
extern crate alloc;

mod animation;
mod choice;
mod film;
mod flaw;
mod folder;
mod font;
#[cfg(feature = "make")]
pub mod make;
mod manifest;
mod notice;
mod picture;
mod pieces;
mod playing;
mod text;

pub use animation::{Animation, AnimationReader, Bubble, BubbleReader, Tail};
pub use choice::{Conditions, Draw, Tally};
pub use film::{Cut, Film, Held, Sum};
pub use flaw::Flaw;
pub use folder::{FILM, Frame, Home, LONGEST_PACK_NAME, OLD_FOLDER, PACKS, Path, Spelling, is_name, order};
pub use font::{Font, Glyph};
pub use manifest::{BUILT_IN, Entry, ManifestReader, Span};
pub use notice::{Card, Notice, Notices};
pub use picture::{Moving, Picture, PictureReader, Size, Slides, slide_length};
pub use pieces::{Letters, icon_names};
pub use playing::{Pace, Playing, Stay, Stood, Turn};
pub use text::Text;
