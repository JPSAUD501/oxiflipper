// SPDX-License-Identifier: GPL-3.0-only

//! What the oracle shows, as `play` writes it.

use oxiflipper_packs::Tail;

/// The oracle has the two sides that a bubble is drawn with, and we have where its tail is.
pub fn as_ours(line: &str) -> String {
    let words: Vec<&str> = line.splitn(9, ' ').collect();
    match words[..] {
        [at, name, y, picture, bubble_x, bubble_y, across, along, text] => {
            format!("{at} {name} {y} {picture} {bubble_x} {bubble_y} {:?} {text}", tail(across, along))
        }
        _ => line.to_owned(),
    }
}

/// The tail that a bubble has when it is drawn with these two sides.
fn tail(across: &str, along: &str) -> Option<Tail> {
    Some(match (across, along) {
        ("Left", "Top") => Tail::LeftTop,
        ("Left", "Center") => Tail::LeftCenter,
        ("Left", "Bottom") => Tail::LeftBottom,
        ("Right", "Top") => Tail::RightTop,
        ("Right", "Center") => Tail::RightCenter,
        ("Right", "Bottom") => Tail::RightBottom,
        ("Center", "Top") => Tail::CenterTop,
        ("Center", "Bottom") => Tail::CenterBottom,
        _ => return None,
    })
}
