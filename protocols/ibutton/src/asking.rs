// SPDX-License-Identifier: GPL-3.0-only

use crate::exchange::rom;
use crate::{Answer, Exchange, Job, Rom, Search, Speed, Step};

/// Asks for the number of the key that is there, and for nothing else, as a door does.
///
/// It searches first, because that also says whether there are two. A key that does not know how to be searched for is
/// asked as if it were alone.
#[derive(Debug, Default)]
pub struct Asking(Now);

#[derive(Debug)]
enum Now {
    Searching(Search),
    Reading(Exchange),
}

impl Default for Now {
    fn default() -> Self {
        Self::Searching(Search::new())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Asked {
    Nobody,
    One(Rom),
    /// There is more than one key, so none of them is the one that was meant.
    Several,
    /// The check of what came is wrong: a bad contact, or two at once that do not know how to be searched for.
    Wrong(Rom),
}

impl Asking {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Job for Asking {
    type Outcome = Asked;

    fn begin(&mut self) -> Step<Asked> {
        let mut search = Search::new();
        let step = search.begin();
        self.0 = Now::Searching(search);
        match step {
            Step::Do(op) => Step::Do(op),
            Step::Done(_) => Step::Done(Asked::Nobody),
        }
    }

    fn go_on(&mut self, answer: Answer) -> Step<Asked> {
        match &mut self.0 {
            Now::Searching(search) => match search.go_on(answer) {
                Step::Do(op) => Step::Do(op),
                Step::Done(_) if matches!(answer, Answer::Present(_) | Answer::Held) => Step::Done(Asked::Nobody),
                Step::Done(Some(rom)) if rom.is_right() && rom != NOTHING => {
                    Step::Done(if search.has_more() { Asked::Several } else { Asked::One(rom) })
                }
                Step::Done(_) => {
                    let mut exchange = Exchange::read_rom(Speed::Regular);
                    let step = exchange.begin();
                    self.0 = Now::Reading(exchange);
                    match step {
                        Step::Do(op) => Step::Do(op),
                        Step::Done(_) => Step::Done(Asked::Nobody),
                    }
                }
            },
            Now::Reading(exchange) => match exchange.go_on(answer) {
                Step::Do(op) => Step::Do(op),
                Step::Done(got) => Step::Done(match got.map(|got| rom(&got)) {
                    None | Some(NOTHING | SILENCE) => Asked::Nobody,
                    Some(rom) if rom.is_right() => Asked::One(rom),
                    Some(rom) => Asked::Wrong(rom),
                }),
            },
        }
    }
}

/// The check of nothing but zeros is a zero too. That is a wire that something holds low, and no key.
const NOTHING: Rom = Rom([0; 8]);
/// It was there and said no more.
const SILENCE: Rom = Rom([0xFF; 8]);
