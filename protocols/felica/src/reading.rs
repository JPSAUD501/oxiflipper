// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::{Ask, Dialog, Frame, Question, Told};

use crate::command::{ANY_SYSTEM, LITE_READ, POLL, READ, REQUEST_SYSTEMS, SEARCH, answered, blocks, read, say};
use crate::identity::{PATIENCE, Work};
use crate::login::{Entering, TRIES};
use crate::records::{Area, LENGTH_OF_SERVICE, Record, Service, StoredBlock};
use crate::{Card, Identity, Kind, LiteBlock, Login, Trust};

/// Asks a card for the code of the system that answers a search.
const WITH_SYSTEM: u8 = 1;
/// What a card says after the last area and service of a system.
const NO_MORE: u16 = 0xFFFF;

/// Reads all that a card gives, into the memory for it.
///
/// A Lite gives its blocks one by one, and says why it does not give one. With a [`Login`] it gives more. A Standard says
/// which systems it has, then the areas and services of each, and then gives the blocks of the services that need no key.
/// Whatever does not come through is asked for again, and the card is chosen once more before that is given up.
/// [`Card::is_whole`] says whether something is missing, also when the card left halfway.
#[derive(Debug)]
pub struct Reading<'a> {
    card: &'a mut Card,
    entering: Entering,
    stage: Stage,
    tries: u8,
    /// Something came since the last answer, and it was none.
    was_heard: bool,
    /// It was turned off and on again since it last said something.
    has_woken: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Start,
    /// By the place of a block in a file.
    Lite(usize),
    Systems,
    /// A card that does not know the question for them says at least which one answers a search.
    OnlySystem,
    Nodes(Nodes),
    Blocks {
        system: u8,
        /// Where the record of the service is.
        at: usize,
        service: u16,
        number: u8,
    },
    Over,
}

/// How far the list of areas and services is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Nodes {
    system: u8,
    /// Where the records of the system start.
    start: usize,
    cursor: u16,
    services: u16,
    /// The last area, and where its record is.
    area: Option<(usize, Area)>,
}

impl<'a> Reading<'a> {
    pub fn new(card: &'a mut Card) -> Self {
        Self::with(card, None)
    }

    /// Logs in to a Lite first. The key is part of what is read, once the card proved that it is the right one.
    pub fn with(card: &'a mut Card, login: Option<Login>) -> Self {
        Self { card, entering: Entering::new(login), stage: Stage::Start, tries: 0, was_heard: false, has_woken: false }
    }

    pub fn card(&self) -> &Card {
        self.card
    }

    pub fn trust(&self) -> Trust {
        self.entering.trust()
    }

    pub fn into_card(self) -> &'a mut Card {
        self.card
    }

    fn is_entering(&self) -> bool {
        matches!(self.stage, Stage::Lite(_)) && !self.entering.is_over()
    }

    fn system(&mut self, system: u8) -> Stage {
        let start = self.card.add(Record::System { is_listed: false });
        match (self.card.system(system.into()), start) {
            (Some(_), Some(start)) => Stage::Nodes(Nodes { system, start, cursor: 0, services: 0, area: None }),
            _ => Stage::Over,
        }
    }

    /// The first service from this place on that can be read, or the next system.
    fn service(&mut self, system: u8, from: usize) -> Stage {
        match self.card.next_public_service(from) {
            Some((at, service)) => Stage::Blocks { system, at, service, number: 0 },
            None => self.system(system + 1),
        }
    }

    /// Goes on behind this block of a Lite.
    fn after(&mut self, at: usize) -> Stage {
        // The card never gives its key, but it proved that this is the one.
        if let Some(key) = self.entering.proven_key().filter(|_| at == LiteBlock::Ck.position()) {
            self.card.write(LiteBlock::Ck, [0; 2], &key);
        }
        if at + 1 < LiteBlock::COUNT { Stage::Lite(at + 1) } else { Stage::Over }
    }

    /// Whether this is an answer to the question, and goes on if it is.
    fn take(&mut self, rest: &[u8]) -> bool {
        self.stage = match self.stage {
            Stage::Lite(at) => {
                let Some(block) = LiteBlock::at(at) else { return false };
                match blocks(rest) {
                    Some(Ok([data])) => {
                        self.card.write(block, [0, rest[1]], data);
                        // Without the key, the zeros that the card gives for it are nothing that was read.
                        let is_read = block != LiteBlock::Ck || self.entering.proven_key().is_some();
                        self.card.read += u8::from(is_read);
                    }
                    // Whoever is logged in may get it, so nothing is known of it.
                    Some(Err(_)) if self.entering.was_lost() => {}
                    Some(Err(status)) => self.card.write(block, status, &[0; 16]),
                    _ => return false,
                }
                self.after(at)
            }
            Stage::Systems => {
                let Some((count, codes)) = rest.split_first() else { return false };
                let (codes, more) = codes.as_chunks();
                if codes.is_empty() || codes.len() != usize::from(*count) || !more.is_empty() {
                    return false;
                }
                codes.iter().for_each(|code| {
                    self.card.add_system(u16::from_be_bytes(*code));
                });
                self.system(0)
            }
            Stage::OnlySystem => {
                let &[_, _, _, _, _, _, _, _, high, low] = rest else { return false };
                self.card.add_system(u16::from_be_bytes([high, low]));
                self.system(0)
            }
            Stage::Nodes(nodes) => {
                let Some(next) = self.take_node(nodes, rest) else { return false };
                next
            }
            Stage::Blocks { system, at, service, number } => {
                let data = match blocks(rest) {
                    Some(Ok([data])) => Some(data),
                    Some(Err(_)) => None,
                    _ => return false,
                };
                let is_kept = data
                    .is_none_or(|data| self.card.add(Record::Block(StoredBlock { service, number, data })).is_some());
                match (is_kept, data.and(number.checked_add(1))) {
                    (true, Some(number)) => Stage::Blocks { system, at, service, number },
                    (true, None) => {
                        // Behind the last block that a file has a number for there can be more.
                        let is_read = data.is_none();
                        self.card.change(at, Record::Service(Service { code: service, is_read }));
                        self.service(system, at + LENGTH_OF_SERVICE)
                    }
                    // The other blocks do not fit either.
                    (false, _) => Stage::Over,
                }
            }
            over @ (Stage::Start | Stage::Over) => over,
        };
        true
    }

    /// Takes one area or service of the list.
    fn take_node(&mut self, mut nodes: Nodes, rest: &[u8]) -> Option<Stage> {
        let is_kept = match *rest {
            [low, high] if u16::from_le_bytes([low, high]) == NO_MORE => {
                self.card.change(nodes.start, Record::System { is_listed: true });
                return Some(self.service(nodes.system, nodes.start));
            }
            [low, high] => {
                let code = u16::from_le_bytes([low, high]);
                if let Some((at, area)) = &mut nodes.area {
                    area.last = nodes.services;
                    self.card.change(*at, Record::Area(*area));
                }
                nodes.services += 1;
                self.card.add(Record::Service(Service { code, is_read: false })).is_some()
            }
            // The last code that can be in it comes too, and no file has a place for that.
            [low, high, _, _] => {
                let area = Area { code: u16::from_le_bytes([low, high]), first: nodes.services, last: 0 };
                let at = self.card.add(Record::Area(area));
                nodes.area = at.map(|at| (at, area));
                at.is_some()
            }
            _ => return None,
        };
        nodes.cursor += 1;
        Some(if is_kept && nodes.cursor < NO_MORE {
            Stage::Nodes(nodes)
        } else {
            self.service(nodes.system, nodes.start)
        })
    }

    /// Goes on without what was asked.
    fn give_up(&mut self) {
        self.tries = 0;
        if self.is_entering() {
            return self.entering.give_up();
        }
        self.stage = match self.stage {
            Stage::Lite(at) => self.after(at),
            Stage::Systems => {
                // A card that does not know the question is silent. Noise is an answer that got lost.
                self.card.has_more_systems = self.was_heard;
                Stage::OnlySystem
            }
            Stage::Nodes(nodes) => self.service(nodes.system, nodes.start),
            Stage::Blocks { system, at, .. } => self.service(system, at + LENGTH_OF_SERVICE),
            Stage::Start | Stage::OnlySystem | Stage::Over => Stage::Over,
        };
    }
}

impl Dialog<Identity> for Reading<'_> {
    fn chosen(&mut self, card: &Identity) {
        if self.stage == Stage::Start {
            self.card.clear(*card, card.kind());
            self.stage = match card.kind() {
                Kind::Lite => Stage::Lite(0),
                Kind::Standard => Stage::Systems,
                Kind::Other => Stage::Over,
            };
        }
        self.entering.start();
        self.tries = 0;
    }

    fn ask(&mut self, question: &mut Frame) -> Ask {
        if self.tries == TRIES {
            if !self.has_woken {
                self.has_woken = true;
                return Ask::Wake { turns_off: true };
            }
            self.give_up();
        }
        let card = self.card.identity;
        if self.is_entering() {
            return Ask::Send(self.entering.ask(&card, question));
        }
        let within = match self.stage {
            Stage::Start | Stage::Over => return Ask::Over,
            Stage::Lite(at) => {
                let number = LiteBlock::at(at).map_or(0, LiteBlock::number);
                read(question, card.idm, LITE_READ, &[number]);
                card.wait(Work::Read, 1)
            }
            Stage::Systems => {
                say(question, REQUEST_SYSTEMS, card.idm, &[]);
                card.wait(Work::Other, 0)
            }
            Stage::OnlySystem => {
                question.extend(&[6, POLL, ANY_SYSTEM, ANY_SYSTEM, WITH_SYSTEM, 0]);
                PATIENCE
            }
            Stage::Nodes(Nodes { system, cursor, .. }) => {
                say(question, SEARCH, card.for_system(system), &[&cursor.to_le_bytes()]);
                card.wait(Work::Other, 1)
            }
            Stage::Blocks { system, service, number, .. } => {
                read(question, card.for_system(system), service, &[number]);
                card.wait(Work::Read, 1)
            }
        };
        Ask::Send(Question::new(within))
    }

    fn told(&mut self, told: Told<'_>) {
        let card = self.card.identity;
        self.was_heard |= !matches!(told, Told::Silence);
        let is_entering = self.is_entering();
        let is_taken = if is_entering {
            self.entering.told(&card, told)
        } else {
            let (command, system) = match self.stage {
                Stage::Systems => (REQUEST_SYSTEMS, None),
                Stage::OnlySystem => (POLL, None),
                Stage::Nodes(Nodes { system, .. }) => (SEARCH, Some(system)),
                Stage::Blocks { system, .. } => (READ, Some(system)),
                Stage::Lite(_) | Stage::Start | Stage::Over => (READ, None),
            };
            let idm = system.map_or(card.idm, |system| card.for_system(system));
            answered(told, command, idm).is_some_and(|rest| self.take(rest))
        };
        if is_taken {
            (self.tries, self.was_heard) = (0, false);
            // To wake the card undoes what the login came to, so that is no reason to do it again.
            self.has_woken &= is_entering;
        } else {
            self.tries += 1;
        }
    }
}
