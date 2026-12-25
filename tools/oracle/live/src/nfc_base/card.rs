// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::blocks::Answering;
use oxiflipper_nfc::{Card as _, Reply, a};

use super::{
    Card, EMPTY_BLOCK, Repeating, a_number, an_ats, checked, frame, hex, is_an_empty_block, talk, unhex, written,
};
use crate::chance::Chance;
use crate::oracle::Oracle;
use crate::tally::Tally;

/// Any frames, to our card and to Momentum's. After the first difference the two are not at the same place any more, so the
/// conversation ends there.
pub fn any_frames(oracle: &mut Oracle, chance: &mut Chance, count: usize) -> Tally {
    let mut tally = Tally::new("Any frames to both cards");
    for _ in 0..count {
        let number = a_number(chance, 7);
        let card = Card::new(&number, an_ats(chance));
        let words = some_frames(chance).join(" ");
        let theirs = match oracle.ask(&format!("nfc-base card {} {words}", card.file())) {
            Ok(theirs) => theirs,
            Err(crash) => {
                let why = is_an_empty_block(&crash).then_some(EMPTY_BLOCK);
                tally.differ("a conversation", why, || format!("{words}, ATS {}", hex(&card.ats)));
                continue;
            }
        };

        let mut chip = a::Chip::new(card.identity, Answering::new(card.ats(), Repeating));
        chip.chosen();
        let mut so_far = SoFar::new(&card.ats);
        let mut lines = talk(&theirs).into_iter().peekable();
        while let Some(line) = lines.next() {
            let Some(question) = line.strip_prefix("reader ") else { continue };
            let theirs = lines.peek().and_then(|line| line.strip_prefix("card "));
            let sent = unhex(question);
            let ours = match chip.heard(&frame(&sent)) {
                Reply::Send { frame, .. } => Some(written(frame)),
                _ => None,
            };
            let what = name(&sent);
            if ours.as_deref() == theirs {
                tally.same(format!("{what}: {}", if ours.is_some() { "the same answer" } else { "both silent" }));
                so_far.goes_on(&sent, ours);
                continue;
            }
            tally.differ(what, so_far.why(&sent, ours.as_deref()), || {
                format!("{question}: ours {ours:?}, theirs {theirs:?}, in {words}, ATS {}", hex(&card.ats))
            });
            break;
        }
    }
    tally
}

/// As the oracle takes them: most get their checksum there. The reader starts by calling the card by a number.
fn some_frames(chance: &mut Chance) -> Vec<String> {
    let number = if chance.one_in(2) { 0 } else { chance.below(15) as u8 };
    let mut toggle = 0;
    let mut frames = vec![vec![0xE0, 0x80 | number]];
    for _ in 0..1 + chance.below(6) {
        let length = 1 + chance.below(12);
        // A reader that gave a number mostly uses it.
        let has_number = if number == 0 { chance.one_in(6) } else { !chance.one_in(12) };
        let called = if chance.one_in(12) { chance.byte() & 0x0F } else { number };
        let start = |first: u8| if has_number { vec![first | 8, called] } else { vec![first] };
        frames.push(match chance.below(13) {
            0..=6 => {
                let more = if chance.one_in(8) { 0x10 } else { 0 };
                let mut block = start(2 | toggle | more);
                if chance.one_in(8) {
                    block[0] |= 4;
                    block.push(chance.byte());
                }
                toggle ^= 1;
                block.extend(chance.bytes(length));
                block
            }
            7 => start(chance.pick(&[0xA2, 0xA3, 0xB2, 0xB3])),
            8 => vec![0xD0 | called, 0x11, chance.pick(&[0, 0, 1, 5])],
            9 => start(0xC2),
            10 => [start(0xF2), vec![chance.byte() & 0x3F]].concat(),
            11 => vec![0x50, 0],
            _ => chance.bytes(length),
        });
    }
    let word = |bytes: &Vec<u8>| match chance.below(15) {
        0 => hex(&[&bytes[..], &[1, 2]].concat()),
        1 => format!("+{}", hex(&[&bytes[..], &[1, 2]].concat())),
        _ => format!("+{}", hex(bytes)),
    };
    frames.iter().map(word).collect()
}

/// The blocks of ISO14443-4, by the bits that the standard gives them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Block {
    Information { has_more: bool },
    Received,
    Goodbye,
    Wait,
}

fn block(first: u8) -> Option<Block> {
    match first {
        _ if first & 0b1110_0010 == 0b0000_0010 => Some(Block::Information { has_more: first & 0x10 != 0 }),
        _ if first & 0b1110_0110 == 0b1010_0010 => Some(Block::Received),
        _ if first & 0b1111_0111 == 0b1100_0010 => Some(Block::Goodbye),
        _ if first & 0b1111_0111 == 0b1111_0010 => Some(Block::Wait),
        _ => None,
    }
}

fn name(sent: &[u8]) -> &'static str {
    match sent {
        [0xE0, ..] => "how does it talk",
        [0x50, 0, _, _] => "go to sleep",
        [first, ..] if first & 0xF0 == 0xD0 => "a bit rate",
        [first, ..] => match block(*first) {
            Some(Block::Information { has_more: true }) => "a part of a command",
            Some(Block::Information { has_more: false }) => "a command",
            Some(Block::Received) => "a block that says what was received",
            Some(Block::Goodbye) => "a goodbye",
            Some(Block::Wait) => "a yes to more time",
            None => "no block",
        },
        [] => "nothing",
    }
}

/// What a conversation needs to be judged by, taken from the frames alone and not from our card.
struct SoFar {
    takes_numbers: bool,
    /// The reader gave it.
    number: u8,
    /// The last block of the card.
    last: Option<String>,
}

impl SoFar {
    fn new(ats: &[u8]) -> Self {
        let before = (ats[1] & 0x30).count_ones() as usize;
        Self { takes_numbers: ats[1] & 0x40 != 0 && ats[2 + before] & 2 != 0, number: 0, last: None }
    }

    fn goes_on(&mut self, sent: &[u8], answer: Option<String>) {
        match sent {
            [0xE0, reader, ..] if answer.is_some() => (self.number, self.last) = (reader & 0x0F, None),
            [first, ..] if answer.is_some() && first & 0xF0 != 0xD0 => self.last = answer,
            _ => {}
        }
    }

    /// Whether it is the last block of the card, with a number or without one, as the reader has it now.
    fn says_again(&self, ours: Option<&str>) -> bool {
        let block = |answer: &str| {
            let mut bytes = unhex(answer);
            bytes.truncate(bytes.len() - 2);
            if bytes[0] & 8 != 0 {
                bytes[0] ^= 8;
                bytes.remove(1);
            }
            bytes
        };
        ours.map(block) == self.last.as_deref().map(block)
    }

    /// Why ours is right when it answers this and Momentum does not do the same.
    fn why(&self, sent: &[u8], ours: Option<&str>) -> Option<&'static str> {
        let (&first, rest) = sent[..sent.len().checked_sub(2)?].split_first()?;
        if first & 0xF0 == 0xD0 {
            return match rest {
                _ if ours.is_some() => None,
                _ if first & 0x0F != self.number => Some("it is for another card"),
                [has_rates, rate, ..] if has_rates & 0x10 != 0 && rate & 0x0F != 0 => Some("it cannot go faster"),
                _ => None,
            };
        }
        let called = if first & 8 != 0 { rest.first().map(|byte| byte & 0x0F) } else { None };
        let is_short = first & 8 != 0 && called.is_none();
        let Some(kind) = block(first).filter(|_| !is_short) else {
            return ours.is_none().then_some("it is no block of the standard");
        };
        let is_for_me = match called {
            Some(called) => self.takes_numbers && called == self.number,
            None => !self.takes_numbers || self.number == 0,
        };
        if !is_for_me {
            return ours.is_none().then_some("it is for another card");
        }

        let answer = |kind: u8| {
            let start = called.map_or(vec![kind], |called| vec![kind | 8, called]);
            Some(hex(&checked(&start)))
        };
        let ours = ours.map(str::to_owned);
        match kind {
            Block::Received if self.last.is_none() && ours.is_none() => Some("there is no block to say again"),
            Block::Received if self.says_again(ours.as_deref()) => Some("it says its last block again"),
            Block::Received if ours == answer(0xA2 | (first ^ 1) & 1) => Some("it received the last one"),
            Block::Information { has_more: true } if ours == answer(0xA2 | first & 1) => Some("it waits for the rest"),
            Block::Information { .. } if first & 4 != 0 && rest.get(usize::from(called.is_some())) == Some(&0xFE) => {
                Some("it has the address FE, which Momentum takes for none")
            }
            Block::Goodbye if ours == answer(0xC2) => Some("it says no more than goodbye"),
            _ => None,
        }
    }
}
