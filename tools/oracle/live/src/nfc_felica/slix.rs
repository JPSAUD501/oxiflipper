// SPDX-License-Identifier: GPL-3.0-only

//! A tag of NXP.

use oxiflipper_iso15693::Card;
use oxiflipper_slix::{Chip, Condition, Model, NXP, Nxp, Password, Slix};

use super::tag::{self, after};
use super::{Answer, Curious, Question, SEED, Tag, Why, array, frame_v};
use crate::chance::Chance;

pub fn some(chance: &mut Chance) -> (Tag, Slix) {
    // The kind is in two bits of the fourth byte.
    let [_, _, _, _, uid @ ..]: [u8; 8] = array(chance);
    let [a, b, c, d] = uid;
    let [family, kind] = chance.pick(&[[1, 0x08], [1, 0x08], [1, 0x10], [2, 0x00], [3, 0x00]]);
    let mut tag = tag::with_uid(chance, [0xE0, NXP, family, kind, a, b, c, d]);
    tag.format(4 * (1 + chance.below(7) as u16), 4);
    for at in 0..tag.blocks() {
        assert!(tag.write(at, &chance.bytes(4)));
    }
    let model = Model::of(tag.uid).expect("a SLIX");
    let mut slix = Slix::new();
    for password in Password::ALL.into_iter().filter(|password| model.has(*password)) {
        slix.set_password(password, array(chance));
    }
    slix.is_private = model.has(Password::Privacy) && chance.one_in(3);
    slix.is_eas_locked = chance.one_in(4);
    if model == Model::Slix2 {
        slix.signature = Some(array(chance));
        (slix.pointer, slix.condition) = (chance.below(20) as u8, Condition(chance.byte() & 0x33));
        slix.is_condition_locked = chance.one_in(4);
    }
    (tag, slix)
}

pub fn chip<'a>(card: &'a mut Card, slix: &'a mut Slix) -> Chip<'a> {
    let model = Model::of(card.uid).expect("a SLIX");
    Chip::with(card, Nxp::new(model, slix, SEED))
}

pub struct Asker {
    /// What it has of any tag.
    tag: tag::Asker,
    model: Model,
    slix: Slix,
    uid: [u8; 8],
    /// The last random number of our tag, and of Momentum's, which remembers it without the field.
    random: [[u8; 2]; 2],
    is_deaf: bool,
    /// It was told to hide while it was hidden, which ours does not hear, and Momentum's can turn deaf from.
    was_told_hidden: bool,
    has_new_password: bool,
    /// The passwords that were said, by their place.
    said: u8,
}

const RANDOM: u8 = 0xB2;
const SET_PASSWORD: u8 = 0xB3;
const WRITE_PASSWORD: u8 = 0xB4;
const PROTECT: u8 = 0xB6;
const HIDE: u8 = 0xBA;
const INFO: u8 = 0xAB;
const SIGNATURE: u8 = 0xBD;

const HIDDEN: &str = "a hidden tag of Momentum answers all but a search";
const DEAF: &str = "after a wrong password a tag hears nothing until the field was gone";
const ONLY_PRIVACY: &str = "only the privacy password can be said to every tag at once";
const BACKWARDS: &str = "Momentum keeps a new password backwards";
const ONLY_ONE: &str = "a new password can be given to one tag, and not to every tag at once";
const SILENT: &str = "a tag of NXP is silent when it refuses what was said to every tag";
const ALARM: &str = "Momentum knows nothing of the bit for the gate of a shop";
const MODELS: &str = "every tag of Momentum has the commands of a SLIX2";
const REFUSED: &str = "Momentum is silent, or turns deaf, where a tag of NXP refuses";

impl Asker {
    pub fn new(card: &Card, slix: &Slix) -> Self {
        Self {
            tag: tag::Asker::new(card),
            model: Model::of(card.uid).expect("a SLIX"),
            slix: slix.clone(),
            uid: card.uid,
            random: [[0; 2]; 2],
            is_deaf: false,
            was_told_hidden: false,
            has_new_password: false,
            said: 0,
        }
    }

    /// A password for this command, right or wrong, behind the random number of each tag.
    fn hidden(&self, chance: &mut Chance, name: &'static str, command: u8, password: Password) -> Question {
        let mut bytes = self.slix.password(password);
        if chance.one_in(6) {
            bytes[chance.below(4)] ^= 1;
        }
        let is_for_all = chance.one_in(3);
        let question = |[low, high]: [u8; 2]| {
            let mut question = vec![if is_for_all { 0x02 } else { 0x22 }, command, NXP];
            if !is_for_all {
                question.extend(self.uid.iter().rev());
            }
            if command == SET_PASSWORD {
                question.push(1 << password as u8);
            }
            let [a, b, c, d] = bytes;
            question.extend([d ^ low, c ^ high, b ^ low, a ^ high]);
            frame_v(&question)
        };
        Question { name, ours: question(self.random[0]), theirs: question(self.random[1]) }
    }

    fn a_password(&self, chance: &mut Chance) -> Password {
        chance.pick(&Password::ALL)
    }
}

impl Curious for Asker {
    fn next(&mut self, chance: &mut Chance) -> Option<Question> {
        let password = self.a_password(chance);
        let block = chance.below(30) as u8;
        // Whoever wants something of a hidden tag opens it first, most of the time.
        let what = if self.slix.is_private && !chance.one_in(4) { chance.below(2) } else { chance.below(16) };
        let has_random = self.random[0] != [0; 2];
        Some(match what {
            0 | 1 if !has_random => self.tag.about(chance, "a random number", &[RANDOM, NXP], &[]),
            0 if self.slix.is_private => self.hidden(chance, "a password", SET_PASSWORD, Password::Privacy),
            0..=2 => self.hidden(chance, "a password", SET_PASSWORD, password),
            3 => self.tag.about(chance, "a random number", &[RANDOM, NXP], &[]),
            4 => self.tag.about(chance, "what NXP knows of it", &[INFO, NXP], &[]),
            5 => self.tag.about(chance, "its signature", &[SIGNATURE, NXP], &[]),
            6 => {
                let new = [&[1 << password as u8][..], &chance.bytes(4)].concat();
                self.tag.about(chance, "a new password", &[WRITE_PASSWORD, NXP], &new)
            }
            7 => {
                let condition = chance.byte() & 0x33;
                self.tag.about(chance, "a protected page", &[PROTECT, NXP], &[block, condition])
            }
            8 if self.model != Model::Slix => self.hidden(chance, "to be hidden", HIDE, Password::Privacy),
            9 => {
                let command = chance.pick(&[0xA2, 0xA3, 0xA5]);
                self.tag.about(chance, "the alarm", &[command, NXP], &[])
            }
            10 => self.tag.about(chance, "the command of another maker", &[INFO, 0x07], &[]),
            _ => {
                let question = self.tag.next(chance);
                if question.is_none() {
                    (self.is_deaf, self.was_told_hidden) = (false, false);
                    (self.said, self.random[0]) = (0, [0; 2]);
                }
                return question;
            }
        })
    }

    fn is_same(&self, question: &Question, ours: Answer<'_>, theirs: Answer<'_>) -> bool {
        let is_random = question.ours.bytes().get(1) == Some(&RANDOM);
        is_random && matches!((ours, theirs), (Some([0, _, _]), Some([0, _, _])))
    }

    fn why(&self, question: &Question, ours: Answer<'_>, theirs: Answer<'_>) -> Option<Why> {
        let bytes = question.ours.bytes();
        let Some(&[flags, command]) = bytes.first_chunk() else { return self.tag.why(question, ours, theirs) };
        let is_for_all = flags & 0x24 == 0;
        let is_error = theirs == Some(&[0x01, 0x0F]);
        if self.is_deaf {
            return ours.is_none().then_some(()).and_then(|()| Why::goes_on(DEAF));
        }
        if self.slix.is_private && ours.is_none() {
            // What it did for the reader, ours did not do.
            return Some(Why { why: HIDDEN, goes_on: theirs != Some(&[0]) });
        }
        if self.was_told_hidden && theirs.is_none() {
            return Why::over(HIDDEN);
        }
        match command {
            SET_PASSWORD | HIDE if self.has_new_password && ours == Some(&[0]) && theirs.is_none() => {
                Why::over(BACKWARDS)
            }
            WRITE_PASSWORD if is_for_all && ours.is_none() => Why::over(ONLY_ONE),
            // It has an empty answer where there is no block.
            tag::READ_MANY if is_for_all && ours.is_none() && theirs == Some(&[0]) => Why::goes_on(tag::ONE_TOO_MANY),
            SET_PASSWORD if is_for_all && ours.is_none() && bytes[3] != 0x04 => Why::over(ONLY_PRIVACY),
            // The one too many is the first of the part that is protected.
            tag::READ_MANY
                if is_error
                    && ours.is_some_and(|ours| ours[0] == 0)
                    && after(bytes) == usize::from(self.slix.pointer) =>
            {
                Why::goes_on(tag::ONE_TOO_MANY)
            }
            0xA2..=0xA5 if theirs.is_none() => Why::over(ALARM),
            INFO | SIGNATURE if self.model != Model::Slix2 => Why::goes_on(MODELS),
            _ if is_for_all && ours.is_none() && is_error => Why::goes_on(SILENT),
            RANDOM..=HIDE if ours == Some(&[0x01, 0x0F]) && theirs.is_none() => Why::over(REFUSED),
            _ => self.tag.why(question, ours, theirs),
        }
    }

    fn told(&mut self, question: &Question, ours: Answer<'_>, theirs: Answer<'_>) {
        self.tag.told(question, ours, theirs);
        let bytes = question.ours.bytes();
        let Some(&[flags, command]) = bytes.first_chunk() else { return };
        let data = bytes.get(if flags & 0x20 == 0 { 3 } else { 11 }..bytes.len() - 2).unwrap_or_default();
        if command == RANDOM {
            for (random, answer) in self.random.iter_mut().zip([ours, theirs]) {
                if let Some(&[0, a, b]) = answer {
                    *random = [a, b];
                }
            }
        }
        match (command, ours, theirs) {
            (SET_PASSWORD, Some([0]), _) => {
                self.said |= data[0];
                self.slix.is_private &= data[0] != 0x04;
            }
            (PROTECT, Some([0]), _) => self.slix.pointer = data[0],
            (HIDE, Some([0]), _) => self.slix.is_private = true,
            // One that cannot be said to all, or that the tag does not have, is not a wrong one.
            (SET_PASSWORD, None, _)
                if flags & 0x20 == 0 && (data.first() != Some(&0x04) || !self.model.has(Password::Privacy)) => {}
            (HIDE, None, _) if self.slix.is_private => self.was_told_hidden = true,
            (SET_PASSWORD | HIDE, None, _) if data.len() >= 4 => self.is_deaf = true,
            (WRITE_PASSWORD, Some([0]), _) => {
                let password = Password::ALL.into_iter().find(|password| 1 << *password as u8 == data[0]);
                if let (Some(password), &[_, d, c, b, a]) = (password, data) {
                    self.slix.set_password(password, [a, b, c, d]);
                    self.has_new_password = true;
                }
            }
            _ => {}
        }
    }
}
