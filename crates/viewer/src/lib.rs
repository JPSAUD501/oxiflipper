// SPDX-License-Identifier: GPL-3.0-only

//! What the apps that look into a file share. A file can be of any size, so only the part around what is in sight is in
//! memory: [`Document`]. [`Pager`] goes through it row by row and page by page, for any [`Flow`] of rows, and
//! [`Viewing`] is the rest of such an app: choosing a file, the menu, what is known of the file, and coming back to the
//! same place in it.

#![no_std]
#![forbid(unsafe_code)]

mod bytes;
mod document;
mod memory;
mod pager;
mod viewing;
mod words;

pub use bytes::{CELL, Rows, address, ask_address, draw_bytes, draw_unknown, is_printable, place_of};
pub use document::Document;
pub use pager::{BAR, Flow, Pager, ask_percent, draw_bar, line_start, part_of, row_of};
pub use viewing::{Next, Problem, Viewer, Viewing};
