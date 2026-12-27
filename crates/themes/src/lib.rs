// SPDX-License-Identifier: GPL-3.0-only

//! Makes themes on a computer: a folder of pictures, letters and animations goes in, and the files that a device opens
//! come out, the same ones that Momentum's `asset_packer.py` makes. What the files are, and what was decided about this, is
//! in docs/architecture/packs.md.
//!
//! [`find`] gives the themes of a folder, [`Theme::pack`] does the work in memory, and [`Packed::look`] has the code of the
//! device go over what came out. A [`Plan`] says where it all goes before anything is written. Whoever calls this only
//! asks and shows.

#![forbid(unsafe_code)]

mod device;
mod explain;
mod letters;
mod picture;
mod preview;
mod problem;
mod save;
mod source;
mod system;
mod worn;

pub use preview::Preview;
pub use problem::{Error, Kind, Problem};
pub use save::{Plan, Planned, State};
pub use source::{File, Packed, Theme, find};

/// What a device has of a theme, and all that is wrong with it.
#[derive(Debug)]
pub struct Report {
    /// How many of our kinds of letters it has some for.
    pub letters: u8,
    /// How many of our icons it takes the place of.
    pub icons: u8,
    pub animations: u8,
    /// Icons with nothing wrong, for which there is no place here.
    pub unused_icons: u16,
    pub files: usize,
    pub bytes: usize,
    /// The worst first.
    pub problems: Vec<Problem>,
}

impl Report {
    /// Whether some of it cannot be packed. Such a theme is not written.
    pub fn is_stopped(&self) -> bool {
        self.problems.iter().any(|problem| problem.kind == Kind::Stops)
    }

    /// Whether everything in it comes out as whoever made it wants.
    pub fn is_right(&self) -> bool {
        self.problems.iter().all(|problem| problem.kind == Kind::Note)
    }
}
