// SPDX-License-Identifier: GPL-3.0-only

//! What is known of the scripts while the engine is not there.

use oxiflipper_design::Line;

use crate::names::uses_of;
use crate::work::{Use, Uses, Work};

/// Stands for a path, which takes 260 bytes. For two with the same one, a page says too much and never too little.
type Mark = u32;

fn mark(path: &Line) -> Mark {
    // FNV-1a.
    path.as_str().bytes().fold(0x811C_9DC5, |mark, byte| (mark ^ Mark::from(byte)).wrapping_mul(0x0100_0193))
}

/// Whoever runs scripts has one of these beside the [`Engine`](super::Engine), which says here how it leaves things after
/// each work.
pub struct Standing {
    /// The script that was begun and did not end.
    pub paused: Option<Paused>,
    /// The last script that did something that its page had not said, and what that was.
    learned: Option<(Mark, Uses)>,
    /// What the script does that is looked at. The engine still has to read it as code.
    pub checks: Option<Uses>,
    /// What the script that is there can use. There is only memory for that, because it gets all that is left.
    pub uses: Uses,
}

impl Default for Standing {
    fn default() -> Self {
        Self { paused: None, learned: None, checks: None, uses: Uses::ALL }
    }
}

impl Standing {
    /// Another script has the memory for this, if this work begins one. One that goes on has what it had.
    pub fn begins(&mut self, work: &Work) {
        match work {
            _ if self.paused.is_some() => {}
            Work::Run(run) if run.is_new && !work.looks() => self.has(run.uses),
            // Nobody knows what the next lines do.
            Work::Try { line, .. } => self.uses = uses_of(line.as_str(), Uses::MOST),
            _ => {}
        }
    }

    /// These are the ones that its text names. What it loads may have files open, as the person read.
    pub(crate) fn has(&mut self, uses: Uses) {
        self.uses = if uses.have(Use::Unsaid) { uses.with(Use::Files) } else { uses };
    }

    /// What this script did before without saying it.
    pub(crate) fn learned_of(&self, path: &Line) -> Uses {
        self.learned.filter(|learned| learned.0 == mark(path)).map_or(Uses::default(), |learned| learned.1)
    }

    pub(super) fn learns(&mut self, path: &Line, one: Use) {
        self.learned = Some((mark(path), self.learned_of(path).with(one)));
    }
}

#[derive(Clone)]
pub struct Paused {
    pub path: Line,
    /// It listens to "Screen before".
    pub hears_back: bool,
}
