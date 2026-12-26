// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::{Checksum, Choice, Cycles, Frame, Heard, Listen, Receive, Technology, Trouble};

use crate::Identity;
use crate::command::{ANY_SYSTEM, POLL};
use crate::identity::PATIENCE;

/// When the first card starts to answer, and how long each of them has. The chip notices it up to 500 cycles later.
pub(crate) const FIRST_SLOT: u32 = 512 * 64;
pub(crate) const SLOT: u32 = 256 * 64;
const LATE: u32 = 500;

/// In how many slots cards can answer in each round. Two of them take the same one of 16 once in 16 times.
const SLOTS: [u8; 8] = [1, 4, 8, 16, 16, 16, 16, 16];

/// How a reader chooses a card.
///
/// It asks all at once, as Momentum does. When what comes back is broken there may be several, so it asks them to answer in
/// more and more slots, of which each card takes one by chance. It takes the first one that it hears well. From then on
/// every question has the number of that one, and the others say nothing.
///
/// The radio only hears the first answer of a round. So whoever looks for the card from before asks again when another one
/// was first.
#[derive(Default, Debug)]
pub struct Choosing {
    round: usize,
    before: Option<Identity>,
    other: Option<Identity>,
}

impl oxiflipper_nfc::Choosing for Choosing {
    const TECHNOLOGY: Technology = Technology::F;
    const CHECKSUM: Checksum = Checksum::F;
    /// This and the two after it are Momentum's.
    const WARM_UP: Cycles = Cycles::millis(20);
    const AFTER_ANSWER: Cycles = Cycles(10_000);
    const AFTER_SILENCE: Cycles = Cycles::micros(1280);

    type Identity = Identity;

    fn again(before: &Identity, _: bool) -> Self {
        Self { before: Some(*before), ..Self::default() }
    }

    fn ask(&mut self, question: &mut Frame) -> Listen {
        let slots = SLOTS[self.round];
        question.extend(&[6, POLL, ANY_SYSTEM, ANY_SYSTEM, 0, slots - 1]);
        question.push_checksum(Checksum::F);
        let last = Cycles(FIRST_SLOT + SLOT * u32::from(slots) + LATE);
        Listen { within: PATIENCE.max(last), receive: Receive::Checked }
    }

    fn told(&mut self, heard: Heard<'_>) -> Choice<Identity> {
        let answer = match heard {
            Heard::Frame(frame) => frame.checked(Checksum::F),
            _ => None,
        };
        let trouble = match (answer, heard) {
            (Some(answer), _) => {
                let Some(card) = introduced(answer) else { return Choice::Failed(Trouble::Unexpected) };
                if self.before.is_none_or(|before| before.is_same_card(&card)) {
                    return Choice::Chosen(card);
                }
                self.other = Some(card);
                Trouble::OtherCard
            }
            (None, Heard::Silence) => Trouble::Gone,
            (None, _) => Trouble::Damaged,
        };
        if self.round == 0 && trouble == Trouble::Gone {
            return Choice::Failed(trouble);
        }
        self.round += 1;
        if self.round < SLOTS.len() {
            return Choice::GoOn;
        }
        self.round = 0;
        self.other.map_or(Choice::Failed(trouble), Choice::Chosen)
    }

    fn is_same(before: &Identity, now: &Identity, _: bool) -> bool {
        before.is_same_card(now)
    }
}

/// Who a card says it is. After that can come what it was asked for besides.
fn introduced(answer: &[u8]) -> Option<Identity> {
    let (&[length, code], rest) = answer.split_first_chunk()?;
    let (idm, rest) = rest.split_first_chunk()?;
    let (pmm, _) = rest.split_first_chunk()?;
    (usize::from(length) == answer.len() && code == POLL + 1).then_some(Identity { idm: *idm, pmm: *pmm })
}
