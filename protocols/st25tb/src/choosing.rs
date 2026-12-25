// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::{Checksum, Choice, Cycles, Frame, Heard, Listen, Receive, Session, Technology, Trouble};

use crate::{Model, command};

/// How long a card has to answer. The datasheet says 310 microseconds. Momentum waits this long, which has in it that the
/// chip of the Flipper notices an answer late.
pub(crate) const ANSWER: Cycles = Cycles(8494);

/// How many turns the cards take.
const TURNS: u8 = 16;

/// The number of a card, from its first byte to the last as it is written. On the field it comes the other way around.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Identity {
    pub uid: [u8; 8],
}

impl Identity {
    /// Which chip has such a number. None is one that nobody here knows, and Momentum crashes on it.
    pub const fn model(&self) -> Option<Model> {
        match self.uid[2] >> 2 {
            0x0 | 0x3 => Some(Model::Srix4k),
            0x4 => Some(Model::Srix512),
            0x6 => Some(Model::St25tb512Ac),
            0x7 => Some(Model::St25tb04k),
            0xC => Some(Model::St25tb512At),
            0xF => Some(Model::St25tb02k),
            _ => None,
        }
    }
}

pub type Reader<D> = Session<Choosing, D>;

/// How a reader chooses one of these cards.
///
/// Each card makes up a number from 0 to 255 when it hears a reader, and is called by that. All answer the first question
/// at once. When what comes back is broken there may be several, so they are asked to take turns, and the first one that is
/// heard well is chosen. Momentum has only the first question, and reads nothing when there are two cards.
#[derive(Default, Debug)]
pub struct Choosing {
    stage: Stage,
}

#[derive(Clone, Copy, Default, Debug)]
enum Stage {
    #[default]
    Initiate,
    Turn(u8),
    Select(u8),
    Number,
}

impl oxiflipper_nfc::Choosing for Choosing {
    const TECHNOLOGY: Technology = Technology::B;
    const CHECKSUM: Checksum = Checksum::B;
    const WARM_UP: Cycles = Cycles::micros(5000);
    const AFTER_ANSWER: Cycles = ANSWER;
    const AFTER_SILENCE: Cycles = Cycles::micros(1280);

    type Identity = Identity;

    fn ask(&mut self, question: &mut Frame) -> Listen {
        match self.stage {
            Stage::Initiate => question.extend(&command::INITIATE),
            Stage::Turn(0) => question.extend(&command::TAKE_TURNS),
            Stage::Turn(turn) => question.push(turn << 4 | command::TURN),
            Stage::Select(card) => question.extend(&[command::SELECT, card]),
            Stage::Number => question.push(command::NUMBER),
        }
        question.push_checksum(Checksum::B);
        Listen { within: ANSWER, receive: Receive::Checked }
    }

    fn told(&mut self, heard: Heard<'_>) -> Choice<Identity> {
        let answer = match heard {
            Heard::Frame(frame) => frame.checked(Checksum::B),
            _ => None,
        };
        self.stage = match (self.stage, answer) {
            (Stage::Initiate | Stage::Turn(_), Some(&[card])) => Stage::Select(card),
            (Stage::Initiate, None) if matches!(heard, Heard::Silence) => return Choice::Failed(Trouble::Gone),
            (Stage::Initiate, None) => Stage::Turn(0),
            (Stage::Turn(turn), None) if turn + 1 < TURNS => Stage::Turn(turn + 1),
            (Stage::Turn(_), None) => return Choice::Failed(Trouble::Damaged),
            (Stage::Select(card), Some(&[same])) if same == card => Stage::Number,
            (Stage::Number, Some(&[a, b, c, d, e, f, g, h])) => {
                return Choice::Chosen(Identity { uid: [h, g, f, e, d, c, b, a] });
            }
            (_, Some(_)) => return Choice::Failed(Trouble::Unexpected),
            (Stage::Select(_) | Stage::Number, None) => {
                return Choice::Failed(match heard {
                    Heard::Silence => Trouble::Silent,
                    _ => Trouble::Damaged,
                });
            }
        };
        Choice::GoOn
    }

    fn is_same(before: &Identity, now: &Identity, _: bool) -> bool {
        before == now
    }
}
