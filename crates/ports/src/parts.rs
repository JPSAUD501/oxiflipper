// SPDX-License-Identifier: GPL-3.0-only

//! The parts of this firmware that are on the card and not in the flash: whether each of them is there, and is ours.

use core::future::poll_fn;
use core::task::{Context, Poll};

use oxiflipper_design::Text;
use oxiflipper_stays::Stays;

use crate::machine::Trouble;

/// Whoever loads the parts. It knows which ones this firmware was built with.
pub trait Parts {
    /// Looks at the one with this number, from 0 on, and gives nothing after the last one. It reads all of its file, so
    /// that [`State::Here`] is one that opens. Until it is ready it is called again with the same number.
    fn poll_look(&self, cx: &mut Context<'_>, number: u8) -> Poll<Result<Option<Part>, Trouble>>;

    /// Nobody waits for the answer any more.
    fn give_up(&self);
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Part {
    /// The name of the area that needs it, as on its card: "nfc". An area can have several.
    pub area: Text<16>,
    pub state: State,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum State {
    Here,
    Missing,
    /// It is whole and was built with another firmware: the number of that version, when its file says it. It can be the
    /// same number, for one that somebody built by themselves.
    Other(Option<[u16; 3]>),
    /// It is not as it was made.
    Damaged,
}

impl dyn Parts + '_ {
    pub async fn look(&self, number: u8) -> Result<Option<Part>, Trouble> {
        struct Waiting<'a>(Option<&'a dyn Parts>);
        impl Drop for Waiting<'_> {
            fn drop(&mut self) {
                if let Some(parts) = self.0 {
                    parts.give_up();
                }
            }
        }

        let mut waiting = Waiting(Some(self));
        let found = poll_fn(|cx| self.poll_look(cx, number)).await;
        waiting.0 = None;
        found
    }
}
