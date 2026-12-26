// SPDX-License-Identifier: GPL-3.0-only

use core::mem;

use oxiflipper_nfc::{Ask, Cycles, Frame, Question, Told, Trouble};

use crate::des::Tdes;
use crate::{Model, command};

/// How long to wait for any answer. Momentum's number.
const ANSWER: Cycles = Cycles(60_000);
/// A tag says yes to a new sector by saying nothing for a millisecond.
const NO_ANSWER: Cycles = Cycles::micros(1500);

/// How often a question is asked in all, when nothing comes back that makes sense.
const TRIES: u8 = 3;
/// The same for a question to which silence is an answer too. One that was only bad air would leave a card with the wrong model,
/// or without what it has.
const TRIES_OF_SILENCE: u8 = 5;

/// What opens a tag.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Secret {
    /// Of an Ultralight EV1, an NTAG21x or an NTAG I2C Plus.
    Password([u8; 4]),
    /// Of an Ultralight C.
    Key {
        /// As people write it.
        key: [u8; 16],
        /// From the generator of the device. The tag proves with it that it has the key too.
        random: [u8; 8],
    },
}

/// How it went with the last password or key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Login {
    NotTried,
    Right,
    Wrong,
    /// It was sent, and no answer came. The tag can have counted it.
    Unheard,
}

/// What the tag said to the question of whoever has the link.
pub enum Said<'a> {
    /// Nothing to that one: the link was busy with something of its own, or asks again.
    NotYet,
    Bytes(&'a [u8]),
    Yes,
    No,
    /// Nothing that makes sense, as often as it was asked.
    Lost(Trouble),
}

/// Keeps a tag awake, open and in the right sector.
///
/// A tag of this family goes back to the start after each refusal and each frame that it does not understand. Then it has to
/// be chosen, opened and sent to its sector again, before the question comes that was meant.
#[derive(Debug)]
pub struct Link {
    is_awake: bool,
    losses: u8,
    /// What came in one of the losses, and made no sense. Then the silence of the others is no answer.
    heard: Option<Trouble>,
    /// None is when it is not sure any more. Not every tag goes back to the first one when it is chosen again: Momentum's
    /// does not.
    sector: Option<u8>,
    /// No question was answered in this sector yet, so a no can also be that of a tag that still waits to hear which one.
    is_new_there: bool,
    /// How often it said no right after a change of sector. This is not a loss: that of the change can go before it.
    refusals: u8,
    doing: Doing,
    secret: Option<Secret>,
    /// Whether one that got no answer may be sent again, because the tag does not count the wrong ones.
    may_repeat: bool,
    is_open: bool,
    login: Login,
    answer: [u8; 2],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Doing {
    /// The question of whoever has the link.
    Question,
    Password,
    Key,
    /// What proves that we have the key.
    Proof([[u8; 8]; 2]),
    Sector(u8),
    SectorEnd(u8),
}

impl Link {
    pub const fn new() -> Self {
        Self {
            is_awake: false,
            losses: 0,
            heard: None,
            sector: Some(0),
            is_new_there: false,
            refusals: 0,
            doing: Doing::Question,
            secret: None,
            may_repeat: false,
            is_open: false,
            login: Login::NotTried,
            answer: [0; 2],
        }
    }

    /// The tag was chosen, which makes it forget everything.
    pub fn woke(&mut self) {
        (self.is_awake, self.is_open) = (true, false);
        self.sector = self.sector.filter(|sector| *sector == 0);
        self.doing = Doing::Question;
    }

    /// Has the tag chosen again before the next question.
    pub fn start_over(&mut self) {
        self.is_awake = false;
    }

    /// From the next question on, the tag is opened first.
    pub fn log_in(&mut self, secret: Secret, may_repeat: bool) {
        // An Ultralight C does not count wrong keys.
        self.may_repeat = may_repeat || matches!(secret, Secret::Key { .. });
        self.secret = Some(secret);
        (self.login, self.is_open) = (Login::NotTried, false);
    }

    pub fn login(&self) -> Login {
        self.login
    }

    pub fn is_logging_in(&self) -> bool {
        self.secret.is_some() && self.login == Login::NotTried
    }

    /// What opened the tag, and what it answered to a password.
    pub fn opened_with(&self) -> Option<(Secret, [u8; 2])> {
        self.secret.filter(|_| self.login == Login::Right).map(|secret| (secret, self.answer))
    }

    /// What was sent and got no answer.
    pub fn unheard(&self) -> Option<Secret> {
        self.secret.filter(|_| self.login == Login::Unheard)
    }

    pub fn forget_login(&mut self) {
        (self.secret, self.login) = (None, Login::NotTried);
    }

    /// Writes what has to come before the next question, if anything does. That one is for this sector, or for any.
    pub fn prepare(&mut self, sector: Option<u8>, question: &mut Frame) -> Option<Ask> {
        if !self.is_awake {
            return Some(Ask::Wake { turns_off: self.losses + self.refusals > 1 });
        }
        let mut within = ANSWER;
        match self.doing {
            Doing::Proof(blocks) => {
                question.push(command::MORE);
                question.extend(blocks.as_flattened());
            }
            Doing::SectorEnd(sector) => {
                question.extend(&[sector, 0, 0, 0]);
                within = NO_ANSWER;
            }
            _ => match (self.secret, sector) {
                (Some(secret), _) if !self.is_open && matches!(self.login, Login::NotTried | Login::Right) => {
                    self.doing = match secret {
                        Secret::Password(password) => {
                            question.push(command::PASSWORD);
                            question.extend(&password);
                            Doing::Password
                        }
                        Secret::Key { .. } => {
                            question.extend(&command::KEY);
                            Doing::Key
                        }
                    };
                }
                (_, sector @ Some(there)) if sector != self.sector => {
                    question.extend(&command::SECTOR);
                    self.doing = Doing::Sector(there);
                }
                _ => {
                    self.doing = Doing::Question;
                    return None;
                }
            },
        }
        Some(Ask::Send(Question::new(within)))
    }

    /// Asks the question that comes after [`prepare`](Self::prepare) had nothing more to say.
    pub const fn ask() -> Ask {
        Ask::Send(Question::new(ANSWER))
    }

    pub fn told<'a>(&mut self, told: Told<'a>, can_be_silent: bool) -> Said<'a> {
        let tries = if can_be_silent { TRIES_OF_SILENCE } else { TRIES };
        let doing = mem::replace(&mut self.doing, Doing::Question);
        let said = match told {
            Told::Checked(bytes) => Said::Bytes(bytes),
            Told::Raw(frame) if frame.bits() == 4 => match frame.bytes() {
                [command::YES] => Said::Yes,
                // It heard something else, so it is asked again. Some say this to a command that they do not know.
                [command::NOT_UNDERSTOOD] if self.losses + 1 < tries => Said::Lost(Trouble::Damaged),
                // One bit away from a yes, which is no refusal that a tag has.
                [2 | 8 | 0x0B | 0x0E] => Said::Lost(Trouble::Damaged),
                _ => Said::No,
            },
            Told::Raw(_) | Told::Broken => Said::Lost(Trouble::Damaged),
            Told::Silence => Said::Lost(Trouble::Silent),
        };
        match (doing, said) {
            (Doing::SectorEnd(sector), Said::Lost(Trouble::Silent)) => {
                (self.sector, self.is_new_there) = (Some(sector), true);
            }
            (Doing::Sector(sector), Said::Yes) => self.doing = Doing::SectorEnd(sector),
            (Doing::Password, Said::Bytes(&[first, second])) => {
                self.answer = [first, second];
                self.open();
            }
            (Doing::Key, Said::Bytes(&[command::MORE, ref theirs @ ..])) if theirs.len() == 8 => self.prove(theirs),
            (Doing::Proof([_, before]), Said::Bytes(&[0, ref theirs @ ..])) if theirs.len() == 8 => {
                self.check_proof(before, theirs);
            }
            (_, Said::Lost(trouble)) => return self.lose(doing, trouble, tries),
            (Doing::Password | Doing::Key | Doing::Proof(_), _) => {
                self.login = Login::Wrong;
                (self.is_awake, self.losses, self.heard) = (false, 0, None);
            }
            (_, Said::No) if self.is_new_there && self.refusals + 1 < tries => {
                self.refusals += 1;
                (self.is_awake, self.sector, self.is_new_there) = (false, None, false);
            }
            (_, Said::No) => {
                (self.is_awake, self.losses, self.heard, self.refusals) = (false, 0, None, 0);
                return Said::No;
            }
            (Doing::Sector(_) | Doing::SectorEnd(_), _) => return self.lose(doing, Trouble::Unexpected, tries),
            (_, said) => {
                (self.losses, self.heard, self.refusals, self.is_new_there) = (0, None, 0, false);
                return said;
            }
        }
        Said::NotYet
    }

    fn open(&mut self) {
        (self.login, self.is_open, self.may_repeat) = (Login::Right, true, true);
    }

    fn prove(&mut self, theirs: &[u8]) {
        let (Some(Secret::Key { key, random }), Ok(theirs)) = (self.secret, theirs.try_into()) else { return };
        let tdes = Tdes::new(&key);
        let mut before = theirs;
        let mut number = [theirs];
        tdes.decrypt(&mut [0; 8], &mut number);
        number[0].rotate_left(1);
        let mut blocks = [random, number[0]];
        tdes.encrypt(&mut before, &mut blocks);
        self.doing = Doing::Proof(blocks);
    }

    fn check_proof(&mut self, mut before: [u8; 8], theirs: &[u8]) {
        let (Some(Secret::Key { key, mut random }), Ok(theirs)) = (self.secret, theirs.try_into()) else { return };
        let mut number = [theirs];
        Tdes::new(&key).decrypt(&mut before, &mut number);
        random.rotate_left(1);
        if number[0] == random {
            self.open();
        } else {
            // It says yes to every key.
            self.login = Login::Wrong;
            self.is_awake = false;
        }
    }

    fn lose<'a>(&mut self, doing: Doing, trouble: Trouble, tries: u8) -> Said<'a> {
        self.is_awake = false;
        self.losses += 1;
        if trouble != Trouble::Silent {
            self.heard = Some(trouble);
        }
        let is_login = matches!(doing, Doing::Password | Doing::Key | Doing::Proof(_)) && self.login != Login::Right;
        if self.losses < tries && (!is_login || self.may_repeat) {
            return Said::NotYet;
        }
        (self.losses, self.refusals) = (0, 0);
        let trouble = self.heard.take().unwrap_or(trouble);
        if is_login {
            self.login = Login::Unheard;
            return Said::NotYet;
        }
        Said::Lost(trouble)
    }
}

/// How the model of a tag is found out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Find {
    Version,
    /// Only an Ultralight C knows what a key is.
    HasKey,
    /// Of those without a version, an NTAG203 has more pages than an Ultralight.
    HasPage41,
}

impl Find {
    pub fn ask(self, question: &mut Frame) {
        match self {
            Self::Version => question.push(command::VERSION),
            Self::HasKey => question.extend(&command::KEY),
            Self::HasPage41 => question.extend(&[command::READ, 41]),
        }
    }

    /// The model with its version, or the next question.
    pub fn told(self, said: &Said<'_>, link: &mut Link) -> Result<(Model, [u8; 8]), Self> {
        match (self, said) {
            (_, Said::NotYet) => Err(self),
            (Self::Version, Said::Bytes(bytes)) => match (*bytes).try_into() {
                Ok(version) => Ok((Model::from_version(&version), version)),
                Err(_) => Err(Self::HasKey),
            },
            (Self::Version, _) => Err(Self::HasKey),
            (Self::HasKey, Said::Bytes([command::MORE, ..])) => {
                link.start_over();
                Ok((Model::UltralightC, [0; 8]))
            }
            (Self::HasKey, _) => Err(Self::HasPage41),
            (Self::HasPage41, Said::Bytes(_)) => Ok((Model::Ntag203, [0; 8])),
            (Self::HasPage41, _) => Ok((Model::Ultralight, [0; 8])),
        }
    }
}
