// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;

use crate::Protocol;

const ROOTS: [Protocol; 5] =
    [Protocol::Iso14443_3a, Protocol::Iso14443_3b, Protocol::Iso15693_3, Protocol::Felica, Protocol::St25tb];

/// Finds out what a card is, by trying one protocol after the other.
///
/// It only knows the order. Whoever has the families asks the [next](Self::next) one if it knows the card, which is a new
/// [`Session`](crate::Session) that ends well or not, and says so with [`tried`](Self::tried). A card or a phone can be
/// several things at once.
///
/// A new session starts without the field. The one before can have left the card where it only hears blocks, and it would
/// seem to be gone.
///
/// First the protocols that stand on none are tried in a circle, until one is there and all others had their turn after
/// it. Then come those that stand on what was found. The first of these can go on with the session of its parent, with
/// [`Session::then`](crate::Session::then), when that was the last one to talk to the card.
#[derive(Clone, PartialEq, Eq, Default, Debug, Stays)]
pub struct Scan {
    stage: Stage,
    /// A bit for each protocol, by its place in [`Protocol::ALL`].
    found: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
enum Stage {
    Root {
        at: usize,
        first: Option<usize>,
    },
    /// The place in all of them.
    Child(usize),
    Over,
}

impl Default for Stage {
    fn default() -> Self {
        Self::Root { at: 0, first: None }
    }
}

impl Scan {
    pub fn new() -> Self {
        Self::default()
    }

    /// What to try now. None is when it is over, and then something was found. Without a card it goes on for ever.
    pub fn next(&self) -> Option<Protocol> {
        match self.stage {
            Stage::Root { at, .. } => ROOTS.get(at).copied(),
            Stage::Child(at) => Protocol::ALL.get(at).copied(),
            Stage::Over => None,
        }
    }

    /// Whether the card knows the protocol that was next.
    pub fn tried(&mut self, is_there: bool) {
        let Some(protocol) = self.next() else { return };
        if is_there {
            self.found |= bit(protocol);
        }
        self.stage = match self.stage {
            Stage::Root { at, first } => {
                let first = first.or(is_there.then_some(at));
                let at = (at + 1) % ROOTS.len();
                if first == Some(at) { self.child_from(0) } else { Stage::Root { at, first } }
            }
            Stage::Child(at) => self.child_from(at + 1),
            Stage::Over => Stage::Over,
        };
    }

    /// The next protocol whose parent is there. A child comes after its parent, so it was tried by then.
    fn child_from(&self, start: usize) -> Stage {
        let is_open = |at: &usize| Protocol::ALL[*at].parent().is_some_and(|parent| self.found & bit(parent) != 0);
        (start..Protocol::ALL.len()).find(is_open).map_or(Stage::Over, Stage::Child)
    }

    /// What the card is, without those that another one stands on.
    pub fn found(&self) -> impl Iterator<Item = Protocol> {
        let found = self.found;
        let is_there = move |protocol: &Protocol| found & bit(*protocol) != 0;
        Protocol::ALL
            .into_iter()
            .filter(is_there)
            .filter(move |below| !Protocol::ALL.iter().any(|above| is_there(above) && above.is_above(*below)))
    }
}

const fn bit(protocol: Protocol) -> u16 {
    1 << protocol as u16
}
