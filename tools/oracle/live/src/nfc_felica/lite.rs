// SPDX-License-Identifier: GPL-3.0-only

//! A Lite-S.

use oxiflipper_felica::{Card, Kind, LiteBlock, Loading, Proof};
use oxiflipper_nfc::Protocol;
use oxiflipper_nfc::file::load;

use super::{Answer, Curious, Lite, Question, Why, array, frame_f};
use crate::chance::Chance;

pub const PMM: [u8; 8] = [0x00, 0xF1, 0x00, 0x00, 0x00, 0x01, 0x43, 0x00];

/// How often a card was written, where something changes.
const COUNTS: [u32; 11] = [0, 1, 0x1026, 0x1027, 0x1028, 9_999, 10_000, 10_001, 0x00FF_FDFD, 0x00FF_FDFF, 0x00FF_FE00];

pub fn some(chance: &mut Chance) -> Lite {
    let mut idm: [u8; 8] = array(chance);
    idm[0] &= 0x0F;
    let id = |rest: [u8; 8]| std::array::from_fn(|at| if at < 8 { idm[at] } else { rest[at - 8] });
    let mut file = format!(
        "Filetype: Flipper NFC device\nVersion: 4\nDevice type: FeliCa\nUID: {0}\nData format version: 2\nManufacture \
         id: {0}\nManufacture parameter: {1}\nBlocks total: 28\nBlocks read: 28\n",
        spaced(&idm),
        spaced(&PMM)
    );
    let is_closed = chance.one_in(2);
    for (at, block) in LiteBlock::all().enumerate() {
        let data: [u8; 16] = match block {
            LiteBlock::Pad(_) | LiteBlock::Reg | LiteBlock::SerC | LiteBlock::Ck => array(chance),
            LiteBlock::Id => id(array(chance)),
            LiteBlock::DId => id(PMM),
            LiteBlock::SysC => std::array::from_fn(|at| [0x88, 0xB4].get(at).copied().unwrap_or_default()),
            LiteBlock::Mc => permissions(chance, is_closed),
            LiteBlock::Wcnt => {
                let count = if is_closed { chance.pick(&COUNTS) } else { 0x00FF_FE00 + chance.below(0x200) as u32 };
                std::array::from_fn(|at| count.to_le_bytes().get(at).copied().unwrap_or_default())
            }
            LiteBlock::Rc
            | LiteBlock::Mac
            | LiteBlock::Ckv
            | LiteBlock::MacA
            | LiteBlock::State
            | LiteBlock::CrcCheck => [0; 16],
        };
        file.push_str(&format!("Block {at}: 00 00 {}\n", spaced(&data)));
    }
    let mut card = Lite::new();
    load(file.as_bytes(), Protocol::Felica, &mut Loading::new(&mut card)).expect("it is a good file");
    assert_eq!(card.kind(), Kind::Lite);
    card
}

/// Most are open, as on a card that somebody uses.
fn permissions(chance: &mut Chance, is_closed: bool) -> [u8; 16] {
    let mut mostly = |ones: bool| {
        let byte = chance.byte() & chance.byte() & chance.byte();
        if ones { !byte } else { byte }
    };
    let [a, b, r, r2, w, w2, m, m2] = [true, true, false, false, false, false, false, false].map(&mut mostly);
    let open = if is_closed { 0x00 } else { 0xFF };
    let [ndef, key, state] = [0; 3].map(|_: u8| chance.below(2) as u8);
    [a, b, open, ndef, 7, key, r, r2, w, w2, m, m2, state, 0, 0, 0]
}

fn spaced(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" ")
}

pub struct Asker {
    idm: [u8; 8],
    key: [u8; 16],
    reg: [u8; 16],
    mc: [u8; 16],
    proof: Option<Proof>,
    /// How often our card was written, and how much more often Momentum's says that it was.
    count: u32,
    more: u32,
    /// The configuration that counts once the field was gone.
    new_mc: Option<[u8; 16]>,
}

const POLL: u8 = 0x00;
const READ: u8 = 0x06;
const WRITE: u8 = 0x08;

const NO_BLOCK: &str = "Momentum is silent about a question for no block";
const REG: &str = "a REG block is written whole or not at all, and Momentum writes half of it";
const NEW_PERMISSIONS: &str = "Momentum gives the old configuration until the field was gone";
const OLD_PROOF: &str = "Momentum has no code of the older kind";
pub const COUNTER: &str = "Momentum also counts what the card keeps only as long as it has the field";
const SYSTEM: &str = "Momentum lets SYS_C be written, which nobody can";
const CLOSED_KEY: &str = "Momentum closes the key for good, also when it can be changed with a proof";
const ANY_SYSTEM: &str = "the chip of the Flipper answers a search for any system, and not the program";
const WORN: &str = "a card says that it wears out after 10000 writes, and Momentum's after 4135";

impl Asker {
    pub fn new(card: &Card) -> Self {
        let data = |block| *card.block(block).expect("it is there").data;
        let [a, b, c, ..] = data(LiteBlock::Wcnt);
        Self {
            idm: card.identity.idm,
            key: data(LiteBlock::Ck),
            reg: data(LiteBlock::Reg),
            mc: data(LiteBlock::Mc),
            proof: None,
            count: u32::from_le_bytes([a, b, c, 0]),
            more: 0,
            new_mc: None,
        }
    }

    /// Whether our card counts a write to this one.
    fn does_count(&self, block: LiteBlock) -> bool {
        match block {
            LiteBlock::Rc => false,
            LiteBlock::State => self.mc[12] & 1 != 0,
            _ => true,
        }
    }

    fn search(&self, chance: &mut Chance) -> Question {
        let system = chance.pick(&[0x88B4_u16, 0x12FC, 0xFFFF, 0xFFB4, 0x88FF, 0x12FF, 0xFFFC, 0xFE00, 0x0003]);
        let [high, low] = system.to_be_bytes();
        let more = chance.below(3) as u8;
        // The card of Momentum always takes the first slot, and ours the one that chance gives it.
        Question::both("a search", frame_f(&[&[POLL, high, low, more, 0]]))
    }

    fn read(&self, chance: &mut Chance) -> Question {
        let count = if chance.one_in(20) { chance.pick(&[0, 5]) } else { 1 + chance.below(4) };
        let mut blocks = Vec::new();
        for _ in 0..count {
            let number = if chance.one_in(20) { chance.byte() } else { a_block(chance).number() };
            // Momentum reads the last one from behind the end of its memory.
            let number = if number == LiteBlock::CrcCheck.number() { 0 } else { number };
            match chance.below(20) {
                0 => blocks.extend([0x00, number, 0]),
                1 => blocks.extend([0x80 | chance.byte() & 0x7F, number]),
                _ => blocks.extend([0x80, number]),
            }
        }
        let service = if chance.one_in(5) { 0x09 } else { 0x0B };
        let services = if chance.one_in(40) { 2 } else { 1 };
        let head = [services, service, 0, count as u8];
        Question::both("a read", frame_f(&[&[READ], &self.idm, &head, &blocks]))
    }

    fn write(&mut self, chance: &mut Chance) -> Question {
        let block = match chance.below(4) {
            0 => LiteBlock::Rc,
            1 => LiteBlock::Pad(chance.below(14) as u8),
            _ => a_block(chance),
        };
        let mut data: [u8; 16] = array(chance);
        match block {
            // A second time, a permission can be given back in ours, and in Momentum's it cannot.
            LiteBlock::Mc if self.new_mc.is_some() => return self.search(chance),
            LiteBlock::Mc => data = permissions(chance, self.mc[2] != 0xFF),
            LiteBlock::State => data = std::array::from_fn(|at| u8::from(at == 0)),
            LiteBlock::Reg if !chance.one_in(3) => {
                let lower = |at: usize| self.reg[at] & if at < 8 { data[at] } else { 0xFF };
                data = std::array::from_fn(lower);
            }
            _ => {}
        }
        let mut lists = vec![0x80, block.number()];
        let mut second = Vec::new();
        if chance.one_in(2) {
            let count = if chance.one_in(4) { self.count + self.more } else { self.count };
            let [a, b, c, _] = count.to_le_bytes();
            let mut proof = self.proof.as_ref().map_or([0; 8], |proof| proof.of_write([a, b, c], block, &data));
            if chance.one_in(8) {
                proof[chance.below(8)] ^= 1;
            }
            lists.extend([0x80, LiteBlock::MacA.number()]);
            second.extend(proof);
            second.extend([a, b, c, 0, 0, 0, 0, 0]);
        }
        let head = [1, 0x09, 0, lists.len() as u8 / 2];
        let name = if second.is_empty() { "a write" } else { "a write with a proof" };
        Question::both(name, frame_f(&[&[WRITE], &self.idm, &head, &lists, &data, &second]))
    }
}

fn a_block(chance: &mut Chance) -> LiteBlock {
    let at = chance.below(LiteBlock::COUNT);
    LiteBlock::all().nth(at).expect("there are so many")
}

/// The block of a write, what goes into it, and whether it has a proof.
fn written(question: &Question) -> Option<(LiteBlock, [u8; 16], bool)> {
    let bytes = question.ours.bytes();
    let count = (bytes.get(1) == Some(&WRITE)).then(|| usize::from(bytes[13]))?;
    let block = LiteBlock::with_number(bytes[15].into())?;
    let data = bytes[14 + count * 2..][..16].try_into().expect("16 bytes");
    Some((block, data, count == 2))
}

/// The numbers of the blocks in a question to read.
fn wanted(question: &Question) -> Option<Vec<u8>> {
    let bytes = question.ours.bytes();
    let mut list = bytes.get(14..bytes.len() - 2).filter(|_| bytes[1] == READ)?;
    let mut numbers = Vec::new();
    while let [mode, number, rest @ ..] = list {
        numbers.push(*number);
        list = if mode & 0x80 == 0 { rest.get(1..)? } else { rest };
    }
    Some(numbers)
}

impl Curious for Asker {
    fn next(&mut self, chance: &mut Chance) -> Option<Question> {
        match chance.below(12) {
            0 => {
                self.proof = None;
                self.mc = self.new_mc.take().unwrap_or(self.mc);
                if self.mc[2] != 0xFF && self.count > 0x00FF_FE00 {
                    (self.count, self.more) = (0, 0);
                }
                None
            }
            1 => Some(self.search(chance)),
            2..=6 => Some(self.read(chance)),
            _ => Some(self.write(chance)),
        }
    }

    fn why(&self, question: &Question, ours: Answer<'_>, theirs: Answer<'_>) -> Option<Why> {
        let bytes = question.ours.bytes();
        if bytes.starts_with(&[6, POLL, 0xFF, 0xFF]) {
            return (ours.is_some() && theirs.is_none()).then_some(()).and_then(|()| Why::goes_on(ANY_SYSTEM));
        }
        let is_refused = |answer: Answer<'_>| answer.is_some_and(|answer| answer[10] == 0xA8);
        let blocks = wanted(question).or_else(|| written(question).map(|(block, ..)| vec![block.number()]))?;
        if bytes[11] != 0x0B {
            if is_refused(ours) && blocks.contains(&LiteBlock::SysC.number()) {
                return Why::over(SYSTEM);
            }
            let is_key = |number: &u8| [LiteBlock::Ck, LiteBlock::Ckv].iter().any(|key| key.number() == *number);
            let needs_proof = self.mc[2] != 0xFF && self.mc[5] & 1 != 0;
            if is_refused(theirs) && needs_proof && blocks.iter().any(is_key) {
                return Why::over(CLOSED_KEY);
            }
        }
        if let Some(numbers) = wanted(question) {
            if numbers.is_empty() && ours?[9] == 0xFF && theirs.is_none() {
                return Why::goes_on(NO_BLOCK);
            }
            let (ours, theirs) = (ours?, theirs?);
            if ours.len() != theirs.len() || ours.len() != 12 + 16 * numbers.len() || ours[..12] != theirs[..12] {
                return None;
            }
            let mut why = None;
            for ((number, ours), theirs) in numbers.iter().zip(ours[12..].chunks(16)).zip(theirs[12..].chunks(16)) {
                if ours == theirs {
                    continue;
                }
                why = Some(match number {
                    0x81 if self.proof.is_some() && theirs == [0; 16] => OLD_PROOF,
                    0x88 if self.new_mc.is_some() => NEW_PERMISSIONS,
                    0x90 if self.more > 0 => COUNTER,
                    // It is over what was different before.
                    0x91 => why?,
                    _ => return None,
                });
            }
            return why.and_then(Why::goes_on);
        }
        let (block, data, has_proof) = written(question)?;
        let status = |answer: &[u8]| [answer[9], answer[10]];
        let numbers =
            |block: &[u8; 16]| [0, 4].map(|at| u32::from_le_bytes(block[at..at + 4].try_into().expect("4 bytes")));
        let is_higher = || numbers(&data).iter().zip(numbers(&self.reg)).any(|(new, old)| *new > old);
        match (status(ours?), status(theirs?)) {
            ([1, 0xA9], [0, 0] | [0xFF, 0x71]) if block == LiteBlock::Reg && is_higher() => Why::over(REG),
            ([2, 0xB2], _) | (_, [2, 0xB2]) if has_proof && self.more > 0 => Why::over(COUNTER),
            (ours @ ([0, 0] | [0xFF, 0x71]), theirs @ ([0, 0] | [0xFF, 0x71])) => {
                let is_ours_worn = self.count > 10_000 && self.does_count(block);
                let is_theirs_worn = (0x1028..0x00FF_FDFF).contains(&(self.count + self.more));
                let is_known = is_ours_worn == (ours[0] != 0) && is_theirs_worn == (theirs[0] != 0);
                is_known.then_some(()).and_then(|()| Why::goes_on(WORN))
            }
            _ => None,
        }
    }

    fn told(&mut self, question: &Question, ours: Answer<'_>, _: Answer<'_>) {
        let Some((block, data, _)) = written(question) else { return };
        if !ours.is_some_and(|ours| matches!(ours[9..11], [0, 0] | [0xFF, 0x71])) {
            return;
        }
        let last = if self.mc[2] == 0xFF { 0x00FF_FFFF } else { 0x00FF_FE00 };
        if self.count + self.more < last {
            *(if self.does_count(block) { &mut self.count } else { &mut self.more }) += 1;
        }
        match block {
            LiteBlock::Rc => self.proof = Some(Proof::new(&self.key, &data)),
            LiteBlock::Ck => self.key = data,
            LiteBlock::Reg => self.reg = data,
            LiteBlock::Mc => {
                let old = self.mc;
                self.new_mc = Some(std::array::from_fn(|at| match at {
                    0..2 if old[1] & 0x80 != 0 => old[at] & data[at],
                    2..6 if old[2] == 0xFF => data[at],
                    6..13 if old[1] & 0x80 != 0 => old[at] | data[at],
                    _ => old[at],
                }));
            }
            _ => {}
        }
    }
}
