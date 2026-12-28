// SPDX-License-Identifier: GPL-3.0-only

//! What a person or a model reads for a code. Whoever shows one takes the words from here, so all tools say the same.

use std::borrow::Cow;

use crate::{
    PROBLEMS,
    oxi::problem::{About, Code},
};

/// The words for a code such as "NO_CARD", and for the rest that came with it. None for a code that a newer device has.
/// `about` is a name such as "FREE_NAME", and `subject` is what it is about.
pub fn said(code: &str, again_after_ms: u32, about: &str, subject: &str) -> Option<Cow<'static, str>> {
    if let Some(more) = About::from_str_name(about).and_then(|about| more(about, subject)) {
        return Some(more.into());
    }
    if code == Code::StoppedByPerson.as_str_name() {
        return Some(stopped_by_person(again_after_ms).into());
    }
    PROBLEMS.iter().find(|(known, _)| *known == code).map(|(_, said)| (*said).into())
}

/// What says more than the code: what is in the way, and what to do next.
fn more(about: About, subject: &str) -> Option<String> {
    // It can be a name from the card or from another program, and it goes to a terminal.
    let subject: String = subject.chars().filter(|letter| !letter.is_control()).collect();
    Some(match about {
        About::Nothing => return None,
        About::WrongValue => {
            format!(
                "The value of \"{subject}\" is not one that can be. Look at what it takes, change it and ask again."
            )
        }
        About::FreeName => format!("Something has that name already. \"{subject}\" is free: ask again with that one."),
        About::HeldBy => {
            format!("{subject} has what this needs. Ask again when that is over, or ask the person to end it.")
        }
        About::SoundOff => {
            "The person turned the sound off in the settings of the Flipper, so nothing was played. Leave \
                            it so, or ask them to turn it on."
                .into()
        }
        About::VibrationOff => {
            "The person turned vibration off in the settings of the Flipper, so it did not vibrate. \
                                Leave it so, or ask them to turn it on."
                .into()
        }
    })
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
