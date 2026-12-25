// SPDX-License-Identifier: GPL-3.0-only

//! What a model reads when a code alone would make it do the wrong thing.

/// What an agent reads after Back, from a problem with `STOPPED_BY_PERSON` or the event that says the same. Every tool gives
/// it as it is: an agent takes an error for something to get around, and these words are what protects the person.
pub fn stopped_by_person(again_after_ms: u32) -> String {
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
