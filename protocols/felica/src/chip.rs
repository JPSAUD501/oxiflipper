// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::{Checksum, Cycles, Frame, Reply};

use crate::choosing::{FIRST_SLOT, SLOT};
use crate::command::{
    ANY_SYSTEM, DONE, DONE_AND_WORN, LITE_READ, LITE_WRITE, POLL, READ, REQUEST_RESPONSE, REQUEST_SERVICE,
    REQUEST_SYSTEMS, SEARCH, WRITE, Wanted, say, split, wanted,
};
use crate::records::Node;
use crate::{Access, Card, Kind, LiteBlock, Permissions, Proof, System};

/// When a card starts to answer. Assumed: Momentum starts as soon as it has the answer, which takes about as long.
const ANSWER_AFTER: Cycles = Cycles(4096);

/// The systems that every Lite has, and the one for NDEF messages, which it can have besides.
const LITE: u16 = 0x88B4;
const NDEF: u16 = 0x12FC;
/// The bit rates of 212 and 424 kbit/s, as a card says them.
const RATES: [u8; 2] = [0x00, 0x83];

/// The most blocks of a Lite that a reader can ask for at once, and that it can write.
const MOST_READ: usize = 4;
const MOST_WRITTEN: usize = 2;
/// The most blocks of a Standard. More would not fit in a frame.
const MOST_OF_STANDARD: usize = 15;
/// The most services that a reader can ask about at once.
const MOST_SERVICES: u8 = 32;

/// The write counter of a Lite, from table 3-3 of Sony's manual of the Lite-S (M741): where it stops while the numbers of
/// the card can still be changed, where it stops after that, and after how many writes the card says that it wears out.
const LAST_COUNT_WHILE_OPEN: u32 = 0x00FF_FFFF;
const LAST_COUNT: u32 = 0x00FF_FE00;
const WORN_AFTER: u32 = 10_000;

/// Why a card does not do something: the first byte is a bit for the block that is wrong, or all of them.
const ALL: u8 = 0xFF;
const BAD_SERVICE_COUNT: u8 = 0xA1;
const BAD_BLOCK_COUNT: u8 = 0xA2;
const BAD_SERVICE_ORDER: u8 = 0xA3;
const BAD_SERVICE: u8 = 0xA6;
const BAD_MODE: u8 = 0xA7;
const BAD_BLOCK: u8 = 0xA8;
const NOT_LOWER: u8 = 0xA9;
const TWO_PROOFS: u8 = 0xB0;
const NEEDS_LOGIN: u8 = 0xB1;
const BAD_PROOF: u8 = 0xB2;

/// A card that lets itself be found, and answers out of what is known of another one.
///
/// A Lite does all that a real one does, also what a reader writes into it. A Standard says which systems, areas and
/// services it has and gives the blocks that need no key, and takes no writing.
#[derive(Debug)]
pub struct Chip<'a> {
    card: &'a mut Card,
    answer: Frame,
    /// What makes a card take one slot or another.
    seed: u32,
    /// What a reader and a Lite have in common since the reader said its challenge.
    proof: Option<Proof>,
    is_logged_in: bool,
    /// The configuration that counts. What a reader writes into it only does after the field was gone.
    permissions: Permissions,
}

impl<'a> Chip<'a> {
    /// The seed is any number that is not the same every time.
    pub fn new(card: &'a mut Card, seed: u32) -> Self {
        let permissions = card.permissions();
        let mut chip =
            Self { card, answer: Frame::new(), seed: seed | 1, proof: None, is_logged_in: false, permissions };
        chip.forget();
        chip
    }

    /// With all that readers wrote into it.
    pub fn card(&self) -> &Card {
        self.card
    }

    /// The code of the first system, for a radio that answers searches by itself.
    pub fn system(&self) -> Option<u16> {
        match self.card.kind() {
            Kind::Lite => Some(self.lite_system()),
            Kind::Standard | Kind::Other => self.card.systems().next().map(|system| system.code),
        }
    }

    fn lite_system(&self) -> u16 {
        let [high, low, ..] = self.card.data(LiteBlock::SysC);
        // Nobody read it.
        if [high, low] == [0, 0] { LITE } else { u16::from_be_bytes([high, low]) }
    }

    fn forget(&mut self) {
        self.proof = None;
        self.is_logged_in = false;
        self.permissions = self.card.permissions();
        if self.card.kind() == Kind::Lite {
            self.change(LiteBlock::State, |state| state[0] = 0);
            if !self.permissions.is_system_writable() && self.count() > LAST_COUNT {
                self.set_count(0);
            }
        }
    }

    fn change(&mut self, block: LiteBlock, change: impl FnOnce(&mut [u8; 16])) {
        let status = self.card.block(block).map_or([0; 2], |block| block.status);
        let mut data = self.card.data(block);
        change(&mut data);
        self.card.write(block, status, &data);
    }

    fn count(&self) -> u32 {
        let [a, b, c, ..] = self.card.data(LiteBlock::Wcnt);
        u32::from_le_bytes([a, b, c, 0])
    }

    fn set_count(&mut self, count: u32) {
        self.change(LiteBlock::Wcnt, |data| data[..3].copy_from_slice(&count.to_le_bytes()[..3]));
    }

    fn last_count(&self) -> u32 {
        if self.permissions.is_system_writable() { LAST_COUNT_WHILE_OPEN } else { LAST_COUNT }
    }

    /// The system that a reader looks for, and its place.
    fn searched(&self, code: [u8; 2]) -> Option<(u8, u16)> {
        let is_it = |system: u16| {
            system.to_be_bytes().iter().zip(code).all(|(ours, theirs)| theirs == ANY_SYSTEM || theirs == *ours)
        };
        match self.card.kind() {
            Kind::Lite => {
                let ndef = self.permissions.has_ndef().then_some(NDEF);
                [Some(self.lite_system()), ndef]
                    .into_iter()
                    .flatten()
                    .find(|system| is_it(*system))
                    .map(|code| (0, code))
            }
            Kind::Standard => {
                self.card.systems().find(|system| is_it(system.code)).map(|system| (system.index, system.code))
            }
            Kind::Other => (code == [ANY_SYSTEM; 2]).then_some((0, u16::MAX)),
        }
    }

    /// Answers a search, in a slot that it takes by chance.
    fn introduce(&mut self, code: [u8; 2], wants: u8, last_slot: u8) -> Option<Cycles> {
        let (system, code) = self.searched(code)?;
        let idm = match self.card.kind() {
            Kind::Standard => self.card.identity.for_system(system),
            Kind::Lite | Kind::Other => self.card.identity.idm,
        };
        let more = match wants {
            1 => &code.to_be_bytes()[..],
            2 => &RATES,
            _ => &[],
        };
        say(&mut self.answer, POLL + 1, idm, &[&self.card.identity.pmm, more]);
        // A xorshift, which does not have to be more than different every time.
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        let slot = (self.seed >> 24) as u8 & last_slot & 0x0F;
        Some(Cycles(FIRST_SLOT + SLOT * u32::from(slot)))
    }

    fn carry_out(&mut self, frame: &[u8]) -> Option<Cycles> {
        if let &[6, POLL, high, low, wants, slots] = frame {
            return self.introduce([high, low], wants, slots);
        }
        let (command, idm, rest) = split(frame)?;
        match self.card.kind() {
            Kind::Lite if idm == self.card.identity.idm => match command {
                READ => self.read(rest)?,
                WRITE => self.write(rest)?,
                _ => return None,
            },
            Kind::Standard => self.answer_as_standard(command, idm, rest)?,
            Kind::Lite | Kind::Other => return None,
        }
        Some(ANSWER_AFTER)
    }

    fn refuse(&mut self, command: u8, idm: [u8; 8], status: [u8; 2]) {
        say(&mut self.answer, command + 1, idm, &[&status]);
    }

    /// Gives blocks of a Lite.
    fn read(&mut self, rest: &[u8]) -> Option<()> {
        let idm = self.card.identity.idm;
        let result = Request::parse(rest, MOST_READ, 0, &[LITE_READ, LITE_WRITE])?
            .and_then(|request| self.may_read(&request).map(|()| request));
        let request = match result {
            Ok(request) => request,
            Err(status) => {
                self.refuse(READ, idm, status);
                return Some(());
            }
        };
        let mut data = [0; MOST_READ * 16];
        let mut numbers = [0; MOST_READ];
        let blocks = request.blocks().filter_map(|wanted| LiteBlock::with_number(wanted.number));
        // Where the blocks start for which a proof is.
        let mut start = 0;
        for (at, block) in blocks.enumerate() {
            numbers[at] = block.number();
            let before = &data[start * 16..at * 16];
            let proof = match (block, &self.proof) {
                (LiteBlock::MacA, Some(proof)) if at > 0 && at + 1 == request.count => {
                    Some(proof.of_read(&numbers[start..=at], before))
                }
                (LiteBlock::Mac, Some(proof)) if at > 0 => Some(proof.of_old_read(before)),
                _ => None,
            };
            let mut block = match (block, proof) {
                (LiteBlock::Rc | LiteBlock::Ck, _) => [0; 16],
                (LiteBlock::MacA, None) => {
                    start = at + 1;
                    [0; 16]
                }
                _ => self.card.data(block),
            };
            if let Some(proof) = proof {
                block[..8].copy_from_slice(&proof);
            }
            data[at * 16..][..16].copy_from_slice(&block);
        }
        let head = [DONE[0], DONE[1], request.count as u8];
        say(&mut self.answer, READ + 1, idm, &[&head, &data[..request.count * 16]]);
        Some(())
    }

    fn may_read(&self, request: &Request<'_>) -> Result<(), [u8; 2]> {
        let mut proof = None;
        let mut has_old_proof = false;
        for (at, wanted) in request.blocks().enumerate() {
            let bit = 1 << at;
            wanted.check(bit)?;
            let block = LiteBlock::with_number(wanted.number).ok_or([bit, BAD_BLOCK])?;
            if !self.permissions.is_writable(block) && request.service != LITE_READ {
                return Err([bit, BAD_BLOCK]);
            }
            match block {
                LiteBlock::Mac => has_old_proof = true,
                LiteBlock::MacA if self.proof.is_none() => return Err([bit, BAD_PROOF]),
                LiteBlock::MacA => proof = proof.or(Some(bit)),
                _ if self.permissions.needs_login(block, Access::Read) && !self.is_logged_in => {
                    return Err([bit, NEEDS_LOGIN]);
                }
                _ => {}
            }
            if let (Some(bit), true) = (proof, has_old_proof) {
                return Err([bit, TWO_PROOFS]);
            }
        }
        Ok(())
    }

    /// Takes a block of a Lite, and its proof.
    fn write(&mut self, rest: &[u8]) -> Option<()> {
        let idm = self.card.identity.idm;
        let status = match Request::parse(rest, MOST_WRITTEN, 16, &[LITE_WRITE])? {
            Ok(request) => self.take(&request).unwrap_or_else(|status| status),
            Err(status) => status,
        };
        self.refuse(WRITE, idm, status);
        Some(())
    }

    fn take(&mut self, request: &Request<'_>) -> Result<[u8; 2], [u8; 2]> {
        let mut blocks = request.blocks();
        let (data, _) = request.data.as_chunks();
        let (Some(first), Some(new)) = (blocks.next(), data.first()) else { return Err([ALL, BAD_BLOCK_COUNT]) };
        let block = LiteBlock::with_number(first.number).ok_or([1, BAD_BLOCK])?;
        let second = blocks.next();
        let is_proof = |wanted: Wanted| wanted.number == u16::from(LiteBlock::MacA.number());
        let has_proof = second.is_some_and(is_proof);
        let needs_proof = self.permissions.needs_proof(block);
        if block == LiteBlock::MacA || !self.permissions.is_writable(block) || needs_proof && !has_proof {
            return Err([1, BAD_BLOCK]);
        }
        first.check(1)?;
        if self.permissions.needs_login(block, Access::Write) && !self.is_logged_in {
            return Err([1, NEEDS_LOGIN]);
        }
        let count = self.count();
        if let Some(second) = second {
            if !has_proof {
                return Err([2, BAD_BLOCK]);
            }
            second.check(2)?;
            let [a, b, c, _] = count.to_le_bytes();
            let ours = self.proof.as_ref().map(|proof| proof.of_write([a, b, c], block, new));
            let is_right = match (ours, data.get(1)) {
                (Some(ours), Some(theirs)) => theirs[..8] == ours && theirs[8..11] == [a, b, c],
                _ => false,
            };
            if !is_right || count == self.last_count() {
                return Err([2, BAD_PROOF]);
            }
        }
        if block == LiteBlock::Reg && !is_lower(&self.card.data(block), new) {
            return Err([1, NOT_LOWER]);
        }
        self.keep(block, new);
        // What is lost without the field wears nothing out.
        let counts = match block {
            LiteBlock::Rc => false,
            LiteBlock::State => needs_proof,
            _ => true,
        };
        if counts && count < self.last_count() {
            self.set_count(count + 1);
        }
        let is_worn = counts && !self.permissions.is_system_writable() && count > WORN_AFTER;
        Ok(if is_worn { DONE_AND_WORN } else { DONE })
    }

    fn keep(&mut self, block: LiteBlock, new: &[u8; 16]) {
        match block {
            LiteBlock::Rc => {
                self.proof = Some(Proof::new(&self.card.data(LiteBlock::Ck), new));
            }
            // The start is the number of the card.
            LiteBlock::Id => self.change(block, |old| old[8..].copy_from_slice(&new[8..])),
            LiteBlock::Mc => {
                let permissions = self.permissions;
                self.change(block, |old| *old = permissions.written(new));
            }
            LiteBlock::State => {
                self.change(block, |old| *old = *new);
                self.is_logged_in = new[0] == 1;
            }
            _ => self.change(block, |old| *old = *new),
        }
    }

    fn answer_as_standard(&mut self, command: u8, idm: [u8; 8], rest: &[u8]) -> Option<()> {
        let Self { card, answer, .. } = self;
        let index = idm[0] >> 4;
        let system = card.system(index.into())?;
        if idm != card.identity.for_system(index) {
            return None;
        }
        match (command, rest) {
            (REQUEST_SERVICE, &[count, ref codes @ ..]) if (1..=MOST_SERVICES).contains(&count) => {
                let (codes, more) = codes.as_chunks();
                if codes.len() != usize::from(count) || !more.is_empty() {
                    return None;
                }
                answer.extend(&[11 + count * 2, REQUEST_SERVICE + 1]);
                answer.extend(&idm);
                answer.push(count);
                for code in codes {
                    let code = u16::from_le_bytes(*code);
                    let is_there = system.areas().any(|area| area.code == code)
                        || system.services().any(|service| service.code == code);
                    // The version of the key is in no file.
                    answer.extend(if is_there { &[0x00, 0x00] } else { &[0xFF, 0xFF] });
                }
            }
            // It is in the mode in which nobody is logged in.
            (REQUEST_RESPONSE, []) => say(answer, REQUEST_RESPONSE + 1, idm, &[&[0]]),
            (REQUEST_SYSTEMS, []) => {
                let count = card.systems().count() as u8;
                answer.extend(&[11 + count * 2, REQUEST_SYSTEMS + 1]);
                answer.extend(&idm);
                answer.push(count);
                card.systems().for_each(|system| answer.extend(&system.code.to_be_bytes()));
            }
            (SEARCH, &[low, high]) => {
                let (code, last) = match system.nodes().nth(u16::from_le_bytes([low, high]).into()) {
                    Some(Node::Area(area)) => (area.code, Some(last_code(&system, area.first, area.last, area.code))),
                    Some(Node::Service(service)) => (service.code, None),
                    None => (u16::MAX, None),
                };
                let last = last.map(u16::to_le_bytes);
                say(answer, SEARCH + 1, idm, &[&code.to_le_bytes(), last.as_ref().map_or(&[], |last| &last[..])]);
            }
            (READ, rest) => match Request::of_standard(rest)? {
                Ok(request) => {
                    let missing = request.blocks().enumerate().find_map(|(at, wanted)| {
                        let bit = 1 << (at % 8);
                        wanted.check(bit).err().or_else(|| {
                            let is_there = stored(&system, request.service, wanted.number).is_some();
                            (!is_there).then_some([bit, BAD_BLOCK])
                        })
                    });
                    if let Some(status) = missing {
                        say(answer, READ + 1, idm, &[&status]);
                        return Some(());
                    }
                    answer.extend(&[(13 + request.count * 16) as u8, READ + 1]);
                    answer.extend(&idm);
                    answer.extend(&[DONE[0], DONE[1], request.count as u8]);
                    let blocks = request.blocks().filter_map(|wanted| stored(&system, request.service, wanted.number));
                    blocks.for_each(|data| answer.extend(data));
                }
                Err(status) => say(answer, READ + 1, idm, &[&status]),
            },
            (WRITE, _) => say(answer, WRITE + 1, idm, &[&[ALL, BAD_SERVICE]]),
            _ => return None,
        }
        Some(())
    }
}

impl oxiflipper_nfc::Card for Chip<'_> {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        self.answer.clear();
        let Some(after) = frame.checked(Checksum::F).and_then(|frame| self.carry_out(frame)) else {
            return Reply::Silence;
        };
        self.answer.push_checksum(Checksum::F);
        Reply::Send { frame: &self.answer, after, is_last: false }
    }

    fn stir(&mut self, random: u64) {
        self.seed = random as u32 | 1;
    }

    fn field_lost(&mut self) {
        self.forget();
    }
}

fn stored<'a>(system: &System<'a>, service: u16, number: u16) -> Option<&'a [u8; 16]> {
    system.blocks().find(|block| block.service == service && u16::from(block.number) == number).map(|block| block.data)
}

/// The last code that can be in an area. A file does not have it, so it is the least that has room for what is there.
fn last_code(system: &System<'_>, first: u16, last: u16, code: u16) -> u16 {
    if code == 0 {
        return 0xFFFE;
    }
    let services = system.services().skip(first.into()).take((last.saturating_sub(first) + 1).into());
    services.map(|service| service.code).max().map_or(code, |last| last.max(code)) | 0x3F
}

/// Whether a REG block may become this: its two numbers never go up.
fn is_lower(old: &[u8; 16], new: &[u8; 16]) -> bool {
    let numbers = |block: &[u8; 16]| {
        let [a, b, c, d, e, f, g, h, ..] = *block;
        [u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([e, f, g, h])]
    };
    numbers(new).iter().zip(numbers(old)).all(|(new, old)| *new <= old)
}

/// What a reader wants of blocks: which ones, and through which service.
#[derive(Clone, Copy, Debug)]
struct Request<'a> {
    service: u16,
    count: usize,
    list: &'a [u8],
    data: &'a [u8],
}

impl Wanted {
    fn check(&self, bit: u8) -> Result<(), [u8; 2]> {
        match self {
            Self { service: 0, mode: 0, .. } => Ok(()),
            Self { service: 0, .. } => Err([bit, BAD_MODE]),
            _ => Err([bit, BAD_SERVICE_ORDER]),
        }
    }
}

impl<'a> Request<'a> {
    /// Nobody answers what is not even as long as it says. `size` is how much data comes for each block.
    fn parse(rest: &'a [u8], most: usize, size: usize, services: &[u16]) -> Option<Result<Self, [u8; 2]>> {
        let (&services_count, rest) = rest.split_first()?;
        if services_count != 1 {
            return Some(Err([ALL, BAD_SERVICE_COUNT]));
        }
        let (&[low, high, count], list) = rest.split_first_chunk()?;
        let (service, count) = (u16::from_le_bytes([low, high]), usize::from(count));
        if !(1..=most).contains(&count) {
            return Some(Err([ALL, BAD_BLOCK_COUNT]));
        }
        let mut data = list;
        for _ in 0..count {
            wanted(&mut data)?;
        }
        if data.len() != count * size {
            return None;
        }
        if !services.contains(&service) {
            return Some(Err([1, BAD_SERVICE]));
        }
        Some(Ok(Self { service, count, list, data }))
    }

    fn of_standard(rest: &'a [u8]) -> Option<Result<Self, [u8; 2]>> {
        let &[_, low, high, ..] = rest else { return None };
        Self::parse(rest, MOST_OF_STANDARD, 0, &[u16::from_le_bytes([low, high])])
    }

    fn blocks(&self) -> impl Iterator<Item = Wanted> + use<'a> {
        let mut list = self.list;
        (0..self.count).map_while(move |_| wanted(&mut list))
    }
}
