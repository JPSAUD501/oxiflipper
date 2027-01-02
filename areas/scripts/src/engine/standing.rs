// SPDX-License-Identifier: GPL-3.0-only

//! What is known of the scripts while the engine is not there.

use oxiflipper_design::Line;

use crate::work::Uses;

/// Whoever runs scripts has one of these beside the [`Engine`](super::Engine), which says here how it leaves things after
/// each work.
#[derive(Default)]
pub struct Standing {
    /// The script that was begun and did not end.
    pub paused: Option<Paused>,
    /// The last script that did something that its page had not said, and what that was.
    pub learned: Option<(Line, Uses)>,
    /// What the script does that is looked at. The engine still has to read it as code.
    pub checks: Option<Uses>,
}

#[derive(Clone)]
pub struct Paused {
    pub path: Line,
    /// It listens to "Screen before".
    pub hears_back: bool,
}
