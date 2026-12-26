// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;
use oxiflipper_nfc::{Checksum, Choice, Cycles, Frame, Heard, Listen, Receive, Session, Technology, Trouble};

use crate::{Model, command};

/// How long a card has to answer. The datasheet says 310 microseconds. Momentum waits this long, which has in it that the
/// chip of the Flipper notices an answer late.
pub(crate) const ANSWER: Cycles = Cycles(8494);

/// How many turns the cards take.
const TURNS: u8 = 16;

/// How many other cards are sent away until the one from before counts as absent.
const MOST_OTHERS: u8 = 16;

/// The number of a card, from its first byte to the last as it is written. On the field it comes the other way around.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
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
///
/// Two cards that made up the same name are both chosen. What they say together is noise, so they are asked for new names
/// when the reading starts over. Only a reader that never hears the weaker one takes them for one card.
///
/// A card only says its own number once it is chosen. So when it looks for the card from before, it sends away each other one
/// that it finds, which then stays silent until the field goes off.
#[derive(Default, Debug)]
pub struct Choosing {
    stage: Stage,
    before: Option<Identity>,
    /// The last one that was sent away, and how many were.
    other: Option<Identity>,
    others: u8,
}

#[derive(Clone, Copy, Default, Debug)]
enum Stage {
    /// The card from before is still chosen, and only hears the first question once it is not.
    StartOver,
    #[default]
    Initiate,
    Turn(u8),
    Select(u8),
    Number,
    SendAway,
}

impl Choosing {
    fn met(&mut self, card: Identity) -> Choice<Identity> {
        if self.before.is_none_or(|before| before == card) || self.others == MOST_OTHERS {
            return Choice::Chosen(card);
        }
        self.other = Some(card);
        self.others += 1;
        self.stage = Stage::SendAway;
        Choice::GoOn
    }
}

impl oxiflipper_nfc::Choosing for Choosing {
    const TECHNOLOGY: Technology = Technology::B;
    const CHECKSUM: Checksum = Checksum::B;
    const WARM_UP: Cycles = Cycles::micros(5000);
    const AFTER_ANSWER: Cycles = ANSWER;
    const AFTER_SILENCE: Cycles = Cycles::micros(1280);

    type Identity = Identity;

    fn again(before: &Identity, was_off: bool) -> Self {
        let stage = if was_off { Stage::Initiate } else { Stage::StartOver };
        Self { stage, before: Some(*before), ..Self::default() }
    }

    fn ask(&mut self, question: &mut Frame) -> Listen {
        match self.stage {
            Stage::StartOver => question.push(command::START_OVER),
            Stage::Initiate => question.extend(&command::INITIATE),
            Stage::Turn(0) => question.extend(&command::TAKE_TURNS),
            Stage::Turn(turn) => question.push(turn << 4 | command::TURN),
            Stage::Select(card) => question.extend(&[command::SELECT, card]),
            Stage::Number => question.push(command::NUMBER),
            Stage::SendAway => question.push(command::GOODBYE),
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
            // Neither has an answer.
            (Stage::StartOver | Stage::SendAway, _) => Stage::Initiate,
            (Stage::Initiate | Stage::Turn(_), Some(&[card])) => Stage::Select(card),
            (Stage::Initiate, None) if matches!(heard, Heard::Silence) => {
                return self.other.map_or(Choice::Failed(Trouble::Gone), Choice::Chosen);
            }
            (Stage::Initiate, None) => Stage::Turn(0),
            (Stage::Turn(turn), None) if turn + 1 < TURNS => Stage::Turn(turn + 1),
            (Stage::Turn(_), None) => return Choice::Failed(Trouble::Damaged),
            (Stage::Select(card), Some(&[same])) if same == card => Stage::Number,
            (Stage::Number, Some(&[a, b, c, d, e, f, g, h])) => {
                return self.met(Identity { uid: [h, g, f, e, d, c, b, a] });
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
