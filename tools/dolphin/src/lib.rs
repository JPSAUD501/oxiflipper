// SPDX-License-Identifier: GPL-3.0-only

//! Draws the dolphin of Oxiflipper wherever it moves: the theme of ours, for the card, and the pieces that the firmware has
//! in it. Both come from one puppet, so it has the same body everywhere.
//!
//! The theme is not in the repository, because [`draw`] and [`theme::files`] make it: `cargo bundle` calls them too.

mod dolphin;
mod motion;
pub mod parts;
mod picture;
mod props;
pub mod sheet;
mod stage;
mod stories;
pub mod theme;
mod things;

use theme::Animation;

/// The animations with these names, or all of them.
pub fn draw(names: &[&str]) -> Vec<Animation> {
    let stories: Vec<_> = stories::all().filter(|story| names.is_empty() || names.contains(&story.name)).collect();
    stories::draw(&stories)
}
