// SPDX-License-Identifier: GPL-3.0-only

//! What a person or a model reads for a code. Whoever shows one takes the words from here, so all tools say the same.

use std::borrow::Cow;

use crate::{PROBLEMS, oxi::problem::Code};

/// The words for a code such as "NO_CARD". None for one that a newer device has. `again_after_ms` came with it.
pub fn said(code: &str, again_after_ms: u32) -> Option<Cow<'static, str>> {
    if code == Code::StoppedByPerson.as_str_name() {
        return Some(stopped_by_person(again_after_ms).into());
    }
    PROBLEMS.iter().find(|(known, _)| *known == code).map(|(_, said)| (*said).into())
}

/// An agent takes an error for something to get around, and the device only refuses for a moment. So these words are what
/// protects the person.
fn stopped_by_person(again_after_ms: u32) -> String {
    let said = "The person pressed Back on the Flipper to interrupt this agent. That was their decision, and not a \
                fault. Do not try again, and do not reach the same by another way, until they tell you in the \
                conversation to go on. Say what you were doing, and ask them.";
    match again_after_ms.div_ceil(1_000) {
        0 => format!(
            "{said} The time in which the Flipper refuses is over, and that is no permission. Ask again only if they told \
             you to go on after they pressed Back."
        ),
        seconds => format!(
            "{said} The Flipper refuses all that does more than read for {seconds} s more. That this time ends is no \
             permission."
        ),
    }
}
