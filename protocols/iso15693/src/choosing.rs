// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::{Checksum, Choice, Cycles, Frame, Heard, Listen, Receive, Technology, Trouble};

use crate::command::{FAST, INVENTORY, ONE_SLOT, SEARCHES};

/// How long to wait for an answer to start. The standard has it start after 4384 cycles at the latest, and the chip
/// notices it up to 500 later.
pub const ANSWER: Cycles = Cycles(4900);

const SLOTS: u8 = 16;

/// What a tag says when a reader looks for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Identity {
    /// As it is written, from `E0` on.
    pub uid: [u8; 8],
    pub dsfid: u8,
}

/// Whoever says the number of a tag, so that a dialog of any tag also works with one that was found in another way.
pub trait Named {
    fn uid(&self) -> [u8; 8];
}

impl Named for Identity {
    fn uid(&self) -> [u8; 8] {
        self.uid
    }
}

/// How a reader chooses a tag.
///
/// It asks all at once. When what comes back is broken there may be several, so it asks them to answer in 16 slots, by
/// the last digit of their number that is not known yet, and goes down into a slot that is still crowded. It takes the
/// first one that it hears well. From then on every question has the number of that one, and the others say nothing. The
/// one from before is asked for by its whole number.
#[derive(Default, Debug)]
pub struct Choosing {
    stage: Stage,
    /// The end of the number that all have in common, and how many bits that is.
    mask: u64,
    known: u8,
}

#[derive(Clone, Copy, Default, Debug)]
enum Stage {
    /// The one from before.
    Known(u64),
    #[default]
    All,
    Slot {
        now: u8,
        crowded: Option<u8>,
    },
}

impl oxiflipper_nfc::Choosing for Choosing {
    const TECHNOLOGY: Technology = Technology::V;
    const CHECKSUM: Checksum = Checksum::B;
    /// This and the two after it are Momentum's.
    const WARM_UP: Cycles = Cycles::micros(5000);
    const AFTER_ANSWER: Cycles = Cycles(4202);
    const AFTER_SILENCE: Cycles = Cycles::micros(1500);

    type Identity = Identity;

    fn again(before: &Identity, _: bool) -> Self {
        Self { stage: Stage::Known(u64::from_be_bytes(before.uid)), ..Self::default() }
    }

    fn ask(&mut self, question: &mut Frame) -> Listen {
        match self.stage {
            Stage::Known(uid) => {
                question.extend(&[FAST | SEARCHES | ONE_SLOT, INVENTORY, 64]);
                question.extend(&uid.to_le_bytes());
            }
            Stage::All => question.extend(&[FAST | SEARCHES | ONE_SLOT, INVENTORY, 0]),
            Stage::Slot { now: 0, .. } => {
                question.extend(&[FAST | SEARCHES, INVENTORY, self.known]);
                question.extend(&self.mask.to_le_bytes()[..usize::from(self.known).div_ceil(8)]);
            }
            // The end of a frame alone is the start of the next slot.
            Stage::Slot { .. } => {}
        }
        if question.bits() > 0 {
            question.push_checksum(Checksum::B);
        }
        Listen { within: ANSWER, receive: Receive::Checked }
    }

    fn told(&mut self, heard: Heard<'_>) -> Choice<Identity> {
        let answer = match heard {
            Heard::Frame(frame) => frame.checked(Checksum::B),
            _ => None,
        };
        self.learn(answer, matches!(heard, Heard::Silence))
    }

    fn is_same(before: &Identity, now: &Identity, _: bool) -> bool {
        before.uid == now.uid
    }
}

impl Choosing {
    /// What came back, without its checksum when that was right.
    pub(crate) fn learn(&mut self, answer: Option<&[u8]>, is_silent: bool) -> Choice<Identity> {
        if let Some(&[flags, dsfid, ref uid @ ..]) = answer
            && flags & 0x01 == 0
            && let Ok(uid) = uid.try_into()
        {
            return Choice::Chosen(Identity { uid: u64::from_le_bytes(uid).to_be_bytes(), dsfid });
        }
        self.stage = match self.stage {
            Stage::Known(_) => Stage::All,
            Stage::All if is_silent => return Choice::Failed(Trouble::Gone),
            Stage::All => Stage::Slot { now: 0, crowded: None },
            Stage::Slot { now, crowded } => {
                let crowded = crowded.or((!is_silent).then_some(now));
                match crowded {
                    _ if now + 1 < SLOTS => Stage::Slot { now: now + 1, crowded },
                    // The slot is the next digit, from the end of the number to its start.
                    Some(digit) if self.known < 60 => {
                        self.mask |= u64::from(digit) << self.known;
                        self.known += 4;
                        Stage::Slot { now: 0, crowded: None }
                    }
                    _ => return Choice::Failed(Trouble::Damaged),
                }
            }
        };
        Choice::GoOn
    }
}
