// SPDX-License-Identifier: GPL-3.0-only

//! The code of a pairing over the work that waits for that computer or phone. Nothing is sent yet, so the work goes on
//! behind the code with the yes that it has, and is back in front as soon as somebody is there.

use super::Shell;
use crate::app::App;

impl<A: App> Shell<A> {
    /// Whether what is over the screen is there to bring whom the screen waits for.
    pub(super) fn is_meeting(&self) -> bool {
        self.guests.pairs() && self.app.nature().is_meeting
    }

    /// The code is gone, and the work under it was never away. It says whether that is how it is: anything else that comes
    /// back begins again, and sends nothing until a key says so.
    pub(super) fn goes_on_after_the_code(&mut self) -> bool {
        let nature = self.app.nature();
        if self.guests.is_on() || self.is_covered() || !nature.is_sending() || self.allowed != Some(nature.says) {
            return false;
        }
        self.has_news = false;
        (self.changed, self.began, self.is_stale) = (self.now, self.now, true);
        self.saying = nature.pattern().map(|pattern| (pattern, self.now));
        self.settle();
        true
    }

    /// Somebody is there, and what waited for them begins. The code has nothing more to say.
    pub(super) fn ends_the_code(&mut self) -> bool {
        let nature = self.app.nature();
        if !self.guests.pairs() || !nature.is_sending() || nature.is_meeting || self.allowed != Some(nature.says) {
            return false;
        }
        self.guests.is_settled();
        self.goes_on_after_the_code()
    }
}
