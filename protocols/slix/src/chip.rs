// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_iso15693::{Access, Card, Maker, Reaction, Refusal, Request, Search, To};
use oxiflipper_nfc::Frame;

use crate::command::{
    AFI_LOCKED, ALARM, BLOCK_PROTECTION, BOTH_PASSWORDS, CONDITION_LOCKED, DESTROY, DSFID_LOCKED, EAS_ALARM,
    EAS_LOCKED, ENABLE_PRIVACY, INFO, INVENTORY_PAGE_READ, INVENTORY_READ, LOCK_EAS, LOCK_PAGE_CONDITION,
    LOCK_PASSWORD, PROTECT_EAS_AFI, PROTECT_PAGE, RANDOM, RESET_EAS, SET_EAS, SET_PASSWORD, SIGNATURE,
    STAY_QUIET_PERSISTENT, WRITE_EAS_ID, WRITE_PASSWORD, reveal,
};
use crate::{COUNTER, Condition, Model, Password, Slix};

/// What a SLIX2 says it can: all but a password for its signature.
const FEATURES: u32 = 0x0000_357F;

/// How many blocks a page of a SLIX-S has.
const PAGE: u16 = 4;
const PAGES: usize = 10;

/// The answer to a search for the tags that ring only.
const ONLY_EAS: u8 = 0x01;
/// With the whole number, however much of it was in the question.
const WHOLE_UID: u8 = 0x02;
const NO_DATA: u8 = 0x10;
const THEN_QUIET: u8 = 0x20;
const THEN_QUIET_PERSISTENT: u8 = 0x40;
/// Both of them together look for the tags that are quiet already.
const ONLY_QUIET: u8 = THEN_QUIET | THEN_QUIET_PERSISTENT;

/// What a chip of NXP does that others do not.
///
/// What Momentum's file has no line for, such as a password that nobody can change any more, is known for as long as this
/// lives. The AFI asks for its password from the start, as Momentum has it. A tag does not say whether it does.
#[derive(Debug)]
pub struct Nxp<'a> {
    slix: &'a mut Slix,
    model: Model,
    /// The last random number since the field came, and what makes the next one. Assumed: it is zeros before the first one,
    /// as in Momentum.
    random: [u8; 2],
    seed: u32,
    /// The passwords that a reader said since it gave the field. One bit for each, as in the commands.
    said: u8,
    locked: u8,
    /// It heard a wrong password, and nothing after that until the field is gone.
    is_deaf: bool,
    is_destroyed: bool,
    is_quiet: bool,
    needs_both: bool,
    has_eas_password: bool,
    has_afi_password: bool,
    eas_id: [u8; 2],
    /// The conditions of the pages of a SLIX-S, and a bit for each that is locked.
    pages: [Condition; PAGES],
    locked_pages: u16,
}

impl<'a> Nxp<'a> {
    /// The seed is any number that is not the same every time.
    pub fn new(model: Model, slix: &'a mut Slix, seed: u32) -> Self {
        Self {
            slix,
            model,
            random: [0; 2],
            seed: seed | 1,
            said: 0,
            locked: 0,
            is_deaf: false,
            is_destroyed: false,
            is_quiet: false,
            needs_both: false,
            has_eas_password: false,
            has_afi_password: true,
            eas_id: [0; 2],
            pages: [Condition(0); PAGES],
            locked_pages: 0,
        }
    }

    pub fn slix(&self) -> &Slix {
        self.slix
    }

    /// Whether a reader destroyed it. It never says anything again.
    pub fn is_destroyed(&self) -> bool {
        self.is_destroyed
    }

    /// The field was away for longer than a tag remembers to be quiet, which is [`REMEMBERS`](crate::REMEMBERS).
    pub fn has_rested(&mut self) {
        self.is_quiet = false;
    }

    fn knows(&self, password: Password) -> bool {
        self.said & password.id() != 0
    }

    /// Whether a reader said both passwords of the memory.
    fn knows_both(&self) -> Result<(), Refusal> {
        self.when(self.knows(Password::Read) && self.knows(Password::Write))
    }

    fn when(&self, is_allowed: bool) -> Result<(), Refusal> {
        if is_allowed { Ok(()) } else { Err(Refusal::Unknown) }
    }

    /// Whether a block needs a password to be read, and to be written.
    fn condition(&self, at: u16) -> (bool, bool) {
        match self.model {
            Model::Slix2 if at != COUNTER => self.slix.condition.of(at >= self.slix.pointer.into()),
            Model::SlixS => {
                let page = self.pages.get(usize::from(at / PAGE)).copied().unwrap_or_default();
                // Here the two bits are the digits of a byte.
                (page.0 & 0x01 != 0, page.0 & 0x10 != 0)
            }
            Model::Slix | Model::SlixL | Model::Slix2 => (false, false),
        }
    }

    fn may_read(&self, at: u16) -> bool {
        let (is_protected, _) = self.condition(at);
        !is_protected || self.knows(Password::Read) && (!self.needs_both || self.knows(Password::Write))
    }

    fn may_write(&self, at: u16) -> bool {
        let (read, write) = self.condition(at);
        if self.needs_both {
            return !(read || write) || self.knows_both().is_ok();
        }
        // With both bits, a SLIX-S only wants the password for writing, and a SLIX2 wants both of them.
        let wants_read = read && !(write && self.model == Model::SlixS);
        (!wants_read || self.knows(Password::Read)) && (!write || self.knows(Password::Write))
    }

    fn make_random(&mut self) -> [u8; 2] {
        // A xorshift: nobody has to trust this number, it only has to change.
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        let [_, _, low, high] = self.seed.to_le_bytes();
        self.random = [low, high];
        self.random
    }

    /// Whether this hidden password is right. If not, the tag is deaf from now on.
    fn hears_password(&mut self, password: Password, hidden: [u8; 4]) -> bool {
        let is_right = self.slix.takes_any_password || reveal(hidden, self.random) == self.slix.password(password);
        self.is_deaf = !is_right;
        is_right
    }

    /// The password that a command names, when this model has it.
    fn named(&self, id: u8) -> Result<Password, Refusal> {
        Password::with_id(id).filter(|password| self.model.has(*password)).ok_or(Refusal::NotSupported)
    }

    fn may_change_eas(&self) -> Result<(), Refusal> {
        let may = !self.slix.is_eas_locked && (!self.has_eas_password || self.knows(Password::Eas));
        self.when(may)
    }

    /// The commands that are for this tag alone, or for whoever hears them.
    fn carry_out(&mut self, card: &Card, request: &Request<'_>, answer: &mut Frame) -> Result<Reaction, Refusal> {
        let data = request.data;
        let is_slix2 = self.model == Model::Slix2;
        let has_pages = is_slix2 || self.model == Model::SlixS;
        let can_hide = self.model.has(Password::Privacy);
        match (request.command, data) {
            (RANDOM, []) => answer.extend(&self.make_random()),
            (SET_PASSWORD, &[id, a, b, c, d]) => {
                let password = self.named(id)?;
                if password != Password::Privacy && request.to != To::One {
                    return Ok(Reaction::Silence);
                }
                if !self.hears_password(password, [a, b, c, d]) {
                    return Ok(Reaction::Silence);
                }
                self.said |= password.id();
                self.slix.is_private &= password != Password::Privacy;
            }
            (WRITE_PASSWORD, &[id, d, c, b, a]) if request.to == To::One => {
                let password = self.named(id)?;
                self.when(self.knows(password) && self.locked & password.id() == 0)?;
                self.slix.set_password(password, [a, b, c, d]);
                // Whoever wants something now has to say the new one.
                self.said &= !password.id();
                return Ok(Reaction::Written);
            }
            (LOCK_PASSWORD, &[id]) => {
                let password = self.named(id)?;
                self.when(self.knows(password))?;
                self.locked |= password.id();
                return Ok(Reaction::Written);
            }
            (BOTH_PASSWORDS, []) if has_pages => {
                self.knows_both()?;
                self.needs_both = true;
                return Ok(Reaction::Written);
            }
            (PROTECT_PAGE, &[pointer, condition]) if is_slix2 => {
                self.when(!self.slix.is_condition_locked && u16::from(pointer) < COUNTER)?;
                self.knows_both()?;
                (self.slix.pointer, self.slix.condition) = (pointer, Condition(condition));
                return Ok(Reaction::Written);
            }
            (PROTECT_PAGE, &[page, condition @ (0x00 | 0x01 | 0x10 | 0x11)]) if has_pages => {
                self.when(self.locked_pages >> page.min(15) & 1 == 0)?;
                self.knows_both()?;
                *self.pages.get_mut(usize::from(page)).ok_or(Refusal::Unknown)? = Condition(condition);
                return Ok(Reaction::Written);
            }
            (LOCK_PAGE_CONDITION, &[which]) if has_pages => {
                self.knows_both()?;
                if is_slix2 {
                    self.when(which == self.slix.pointer)?;
                    self.slix.is_condition_locked = true;
                } else {
                    self.when(usize::from(which) < PAGES)?;
                    self.locked_pages |= 1 << which;
                }
                return Ok(Reaction::Written);
            }
            (BLOCK_PROTECTION, &[first, more]) if self.model == Model::SlixS => {
                let first = u16::from(first);
                self.when(first < card.blocks())?;
                for at in (first..card.blocks()).take(usize::from(more) + 1) {
                    let (read, write) = self.condition(at);
                    let is_locked = card.block(at).is_some_and(|block| block.is_locked());
                    let is_page_locked = self.locked_pages >> (at / PAGE).min(15) & 1 != 0;
                    let bits = [is_locked, read, write, is_page_locked];
                    answer.push(bits.into_iter().rev().fold(0, |byte, bit| byte << 1 | u8::from(bit)));
                }
            }
            (DESTROY, &[a, b, c, d]) if can_hide && request.to == To::One => {
                if !self.hears_password(Password::Destroy, [a, b, c, d]) {
                    return Ok(Reaction::Silence);
                }
                self.is_destroyed = true;
                return Ok(Reaction::Written);
            }
            (ENABLE_PRIVACY, &[a, b, c, d]) if can_hide => {
                if !self.hears_password(Password::Privacy, [a, b, c, d]) {
                    return Ok(Reaction::Silence);
                }
                self.slix.is_private = true;
                return Ok(Reaction::Written);
            }
            (SET_EAS | RESET_EAS, []) => {
                self.may_change_eas()?;
                self.slix.has_eas = request.command == SET_EAS;
                return Ok(Reaction::Written);
            }
            (LOCK_EAS, []) => {
                self.may_change_eas()?;
                self.slix.is_eas_locked = true;
                return Ok(Reaction::Written);
            }
            (WRITE_EAS_ID, &[low, high]) => {
                self.may_change_eas()?;
                self.eas_id = [low, high];
                return Ok(Reaction::Written);
            }
            (PROTECT_EAS_AFI, []) => {
                self.when(self.knows(Password::Eas))?;
                // The option flag has a meaning of its own here, and the tag answers at once.
                match request.has_option {
                    true => self.has_afi_password = true,
                    false => self.has_eas_password = true,
                }
            }
            (EAS_ALARM, data) => match (request.has_option, data) {
                _ if !self.slix.has_eas => return Ok(Reaction::Silence),
                (false, []) => answer.extend(&ALARM),
                (true, [0]) => answer.extend(&self.eas_id),
                (true, [8, id]) if *id == self.eas_id[0] => answer.extend(&ALARM),
                (true, [16, id @ ..]) if *id == self.eas_id => answer.extend(&ALARM),
                _ => return Ok(Reaction::Silence),
            },
            (INFO, []) if is_slix2 => {
                let locks = [
                    (card.is_afi_locked, AFI_LOCKED),
                    (self.slix.is_eas_locked, EAS_LOCKED),
                    (card.is_dsfid_locked, DSFID_LOCKED),
                    (self.slix.is_condition_locked, CONDITION_LOCKED),
                ];
                let locks = locks.into_iter().filter(|(is_locked, _)| *is_locked).fold(0, |all, (_, bit)| all | bit);
                answer.extend(&[self.slix.pointer, self.slix.condition.0, locks]);
                answer.extend(&FEATURES.to_le_bytes());
            }
            (SIGNATURE, []) if is_slix2 => answer.extend(&self.slix.signature.ok_or(Refusal::Unknown)?),
            (STAY_QUIET_PERSISTENT, []) if is_slix2 && request.to == To::One => {
                self.is_quiet = true;
                return Ok(Reaction::Silence);
            }
            _ => return Err(Refusal::NotSupported),
        }
        Ok(Reaction::Answer)
    }

    /// A search whose answer has blocks in it, and only as much of the number as the reader does not know.
    fn search(&mut self, card: &Card, search: Search, request: &Request<'_>, answer: &mut Frame) -> Option<Reaction> {
        let by_pages = request.command == INVENTORY_PAGE_READ;
        let is_known = match self.model {
            Model::Slix | Model::Slix2 => request.command == INVENTORY_READ,
            Model::SlixS | Model::SlixL => by_pages,
        };
        let options = search.extension.unwrap_or_default();
        if !is_known
            || search.extension.is_some() && self.model != Model::Slix2
            || options & ONLY_EAS != 0 && !self.slix.has_eas
        {
            return None;
        }
        if request.has_option {
            let known = search.known + if search.is_one_slot { 0 } else { 4 };
            let count = if options & WHOLE_UID != 0 { 8 } else { usize::from(64 - known.min(64)).div_ceil(8) };
            let uid = u64::from_be_bytes(card.uid).to_le_bytes();
            answer.extend(&uid[8 - count..]);
        }
        match *request.data {
            [] if options & NO_DATA != 0 => {}
            [first, more] if options & NO_DATA == 0 => {
                let size = if by_pages { PAGE } else { 1 };
                let first = u16::from(first) * size;
                let end = (first + (u16::from(more) + 1) * size).min(card.blocks());
                if first >= end {
                    return None;
                }
                for start in (first..end).step_by(size.into()) {
                    let blocks = start..(start + size).min(end);
                    let may_read = blocks.clone().all(|at| self.may_read(at));
                    match (by_pages, may_read) {
                        // A page that needs a password is in the answer as one byte that says so.
                        (true, false) => {
                            answer.push(0x0F);
                            continue;
                        }
                        (false, false) => return None,
                        (true, true) => answer.push(0x00),
                        (false, true) => {}
                    }
                    for at in blocks {
                        answer.extend(card.block(at).filter(|block| block.is_read)?.data);
                    }
                }
            }
            _ => return None,
        }
        Some(match options & ONLY_QUIET {
            THEN_QUIET => Reaction::AnswerAndQuiet,
            THEN_QUIET_PERSISTENT => {
                self.is_quiet = true;
                Reaction::Answer
            }
            _ => Reaction::Answer,
        })
    }
}

impl Maker for Nxp<'_> {
    fn hears(&self, command: u8, to: To) -> bool {
        if self.is_destroyed || self.is_deaf {
            return false;
        }
        if self.slix.is_private {
            return matches!(command, RANDOM | SET_PASSWORD);
        }
        let looks_for_quiet =
            |search: Search| search.extension.is_some_and(|options| options & ONLY_QUIET == ONLY_QUIET);
        match to {
            To::Searched(search) if self.is_quiet => search.afi.is_some() || looks_for_quiet(search),
            To::Searched(search) => !looks_for_quiet(search),
            To::Everybody => !self.is_quiet || command == EAS_ALARM,
            To::One => true,
        }
    }

    fn is_curt(&self) -> bool {
        true
    }

    fn allows(&self, _: &Card, access: Access) -> Result<(), Refusal> {
        self.when(match access {
            Access::Read(at) => self.may_read(at),
            // The counter has rules of its own.
            Access::Write(at) => self.may_write(at),
            Access::Lock(at) => self.may_write(at) && !(self.model == Model::Slix2 && at == COUNTER),
            Access::WriteOneOfMany(_) => return Err(Refusal::NotSupported),
            Access::WriteAfi | Access::LockAfi => !self.has_afi_password || self.knows(Password::Eas),
        })
    }

    fn write(&mut self, card: &mut Card, at: u16, data: &[u8]) -> Option<Result<(), Refusal>> {
        if self.model != Model::Slix2 || at != COUNTER {
            return None;
        }
        let &[low, high, _, is_protected] = data else { return Some(Err(Refusal::Malformed)) };
        if [low, high] != [1, 0] {
            // It starts at this number from now on.
            let may = self.when(self.knows(Password::Write));
            if may.is_ok() {
                card.write(at, &[low, high, 0, is_protected & 1]);
            }
            return Some(may);
        }
        let Some(&[low, high, _, needs_password]) = card.block(at).map(|block| block.data) else {
            return Some(Err(Refusal::NoSuchBlock));
        };
        let [low, high] = match u16::from_le_bytes([low, high]).checked_add(1) {
            Some(next) if needs_password == 0 || self.knows(Password::Read) => next.to_le_bytes(),
            _ => return Some(Err(Refusal::Unknown)),
        };
        card.write(at, &[low, high, 0, needs_password]);
        Some(Ok(()))
    }

    fn told(&mut self, card: &mut Card, request: &Request<'_>, answer: &mut Frame) -> Reaction {
        match request.to {
            To::Searched(search) => self.search(card, search, request, answer).unwrap_or(Reaction::Silence),
            To::One | To::Everybody => self.carry_out(card, request, answer).unwrap_or_else(Reaction::Refuse),
        }
    }

    fn ready(&mut self) {
        self.is_quiet = false;
    }

    fn stir(&mut self, random: u64) {
        self.seed = random as u32 | 1;
    }

    fn field_lost(&mut self) {
        self.said = 0;
        self.random = [0; 2];
        self.is_deaf = false;
    }
}
