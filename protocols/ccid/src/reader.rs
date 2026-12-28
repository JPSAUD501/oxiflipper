// SPDX-License-Identifier: GPL-3.0-only

use core::mem;

use crate::apdu::{Command, Outline, Reply, Status};
use crate::atr::{Atr, Parameters, Protocol};
use crate::descriptor::{Commands, PACKET};
use crate::message::{Fault, HEAD, Head, LONGEST, Message, Went, asks, tells};

/// With this bit in its class, more of a command follows. Only the classes of ISO 7816-4 have it, which are those without
/// the highest bit.
const MORE_FOLLOWS: u8 = 1 << 4;
const NOT_OF_ISO: u8 = 1 << 7;
const GET_RESPONSE: u8 = 0xC0;

/// A block for the card: the whole command, or its start, its end, or something between them. An answer in blocks has the
/// same numbers.
const WHOLE: u16 = 0;
const START: u16 = 1;
const END: u16 = 2;
const MIDDLE: u16 = 3;
/// An empty block that asks for the next one of the other side.
const NEXT: u16 = 0x10;

/// A reader with one slot, and what the card in it was asked.
///
/// `command` takes what the computer sends for the card, and 261 bytes are enough for any that is short and comes in one
/// piece. `answer` takes what the card says without its status. A command that has no room is refused, and what the card
/// says has to fit.
pub struct Reader<'b> {
    commands: Commands,
    command: &'b mut [u8],
    answer: &'b mut [u8],
    card: Card,
    has_news: bool,
    atr: Atr,
    parameters: Parameters,
    arriving: Arriving,
    abort: Option<Abort>,
    doing: Doing,
    chain: Option<Chain>,
    rest: Option<Rest>,
}

/// What to do after a packet.
#[must_use]
pub enum Step<'r> {
    /// More has to come, or the computer waits for no answer.
    Nothing,
    /// The computer turned the card on, or started it over, and it has to forget all that it knew. It says hello with
    /// [`Reader::hello`], now or later.
    Reset,
    /// The card has a command, for [`Reader::answer`], now or later. [`Reader::command`] shows it, and shows none any more
    /// when the computer stopped it.
    Command,
    /// This goes to the computer.
    Answer(Message<'r>),
}

/// As the computer hears of it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Card {
    On = 0,
    Off = 1,
    None = 2,
}

/// A message of the computer, of which all that is too much is only counted.
struct Arriving {
    head: [u8; HEAD],
    /// What follows the head, as far as a message that is not for the card needs it.
    data: [u8; 7],
    count: usize,
    /// Where in the room for commands the rest of it goes, when it is for the card.
    place: Option<usize>,
}

/// The computer stops a command in two ways at once, a request and a message with the same number. One of them came.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Abort {
    Requested(u8),
    Told(u8),
}

#[derive(Clone, Copy)]
enum Doing {
    Nothing,
    /// It has the first blocks of a command, which have so many bytes.
    Gathering {
        length: usize,
    },
    /// The card has to say hello, to the message with this number.
    Resetting {
        number: u8,
    },
    Working {
        number: u8,
        command: Outline,
    },
    /// The computer has the first blocks of an answer.
    Telling(Told),
}

/// An answer of the card: a piece of the room, and then its status.
#[derive(Clone, Copy)]
struct Told {
    from: usize,
    to: usize,
    status: Status,
    sent: usize,
}

/// The commands of a chain so far. Their data is at the start of the room.
#[derive(Clone, Copy)]
struct Chain {
    class: u8,
    instruction: u8,
    parameters: [u8; 2],
    length: usize,
}

/// What of an answer waits for GET RESPONSE.
#[derive(Clone, Copy)]
struct Rest {
    class: u8,
    from: usize,
    to: usize,
    status: Status,
}

/// What came of a message.
enum Did {
    Nothing,
    Reset,
    Command,
    State,
    Parameters,
    /// The computer may send the next block.
    AskNext,
    Tell(Told),
}

impl<'b> Reader<'b> {
    /// The slot is empty at first.
    pub fn new(commands: Commands, command: &'b mut [u8], answer: &'b mut [u8]) -> Self {
        let atr = Atr::SHORTEST;
        Self {
            commands,
            command,
            answer,
            card: Card::None,
            has_news: false,
            atr,
            parameters: atr.parameters(),
            arriving: Arriving::NOTHING,
            abort: None,
            doing: Doing::Nothing,
            chain: None,
            rest: None,
        }
    }

    /// Puts a card in that nobody spoke to yet. The reader turns it on by itself. It does nothing when one is there.
    pub fn insert(&mut self) {
        if self.card == Card::None {
            self.start_over(Card::On);
            self.has_news = true;
        }
    }

    /// Takes the card out. A command that it had fails, and the computer has to hear that.
    pub fn remove(&mut self) -> Option<Message<'_>> {
        if self.card == Card::None {
            return None;
        }
        let asked = self.asked();
        self.start_over(Card::None);
        self.has_news = true;
        asked.map(|number| self.refuse(tells::DATA, 0, number, Fault::NoAnswer))
    }

    /// A computer is there that knows nothing of what was before. The card starts over too, so it has to forget all that
    /// it knew.
    pub fn reset(&mut self) {
        self.arriving = Arriving::NOTHING;
        self.abort = None;
        let card = if self.card == Card::None { Card::None } else { Card::On };
        self.start_over(card);
        self.has_news = card == Card::On;
    }

    /// What the endpoint for news has to say, once.
    pub fn news(&mut self) -> Option<[u8; 2]> {
        const IS_THERE: u8 = 1 << 0;
        const HAS_CHANGED: u8 = 1 << 1;
        mem::take(&mut self.has_news)
            .then(|| [tells::SLOT_CHANGED, HAS_CHANGED | if self.card == Card::None { 0 } else { IS_THERE }])
    }

    /// Takes one packet of the computer. A message ends with a packet that is not full, or when it is as long as it says.
    pub fn hear(&mut self, packet: &[u8]) -> Step<'_> {
        let data = if self.arriving.count > 0 {
            packet
        } else if let Some((head, data)) = packet.split_first_chunk() {
            self.arriving = Arriving { head: *head, count: HEAD, place: self.place_of(head), ..Arriving::NOTHING };
            data
        } else {
            // Not even a head, so there is no telling what to answer.
            return Step::Nothing;
        };
        self.arriving.push(data, self.command);
        if packet.len() >= PACKET && self.arriving.count < self.arriving.told_length() {
            return Step::Nothing;
        }
        let message = mem::replace(&mut self.arriving, Arriving::NOTHING);
        let [kind, _, _, _, _, slot, number, ..] = message.head;
        match self.obey(&message) {
            Ok(Did::Nothing) => Step::Nothing,
            Ok(Did::Reset) => Step::Reset,
            Ok(Did::Command) => Step::Command,
            Ok(Did::State) => Step::Answer(Message::new(self.head(tells::STATE, number, 0), &[])),
            Ok(Did::Parameters) => {
                let head = self.head(tells::PARAMETERS, number, self.parameters.protocol.number());
                Step::Answer(Message::new(head, self.parameters.bytes()))
            }
            Ok(Did::AskNext) => Step::Answer(Message::new(self.head(tells::DATA, number, NEXT as u8), &[])),
            Ok(Did::Tell(told)) => Step::Answer(self.next_block(number, told)),
            Err(fault) => Step::Answer(self.refuse(answer_to(kind), slot, number, fault)),
        }
    }

    /// The card says hello. None is when nobody waits for that any more.
    pub fn hello(&mut self, atr: Atr) -> Option<Message<'_>> {
        let Doing::Resetting { number } = self.doing else {
            return None;
        };
        self.doing = Doing::Nothing;
        self.card = Card::On;
        self.atr = atr;
        self.parameters = atr.parameters();
        Some(Message::new(self.head(tells::DATA, number, 0), self.atr.bytes()))
    }

    /// What the card has to answer.
    pub fn command(&self) -> Option<Command<'_>> {
        match &self.doing {
            Doing::Working { command, .. } => Some(command.of(self.command)),
            _ => None,
        }
    }

    /// Lets the card answer its command. None is when it has none any more, and then the card is not asked.
    pub fn answer(&mut self, card: impl FnOnce(Command<'_>, &mut Reply<'_>) -> Status) -> Option<Message<'_>> {
        let Doing::Working { number, command } = self.doing else {
            return None;
        };
        let mut reply = Reply::new(self.answer);
        let status = card(command.of(self.command), &mut reply);
        let rest = Rest { class: command.class, from: 0, to: reply.length(), status };
        let told = self.tell(rest, command.expects);
        Some(self.next_block(number, told))
    }

    /// Asks the computer for more time, while the card has a command or has to say hello.
    pub fn still_working(&self) -> Option<Message<'_>> {
        let number = self.asked()?;
        Some(Message::new(Head { went: Went::On, ..self.head(tells::DATA, number, 0) }, &[]))
    }

    /// The computer stops what the card does, with the request [`ABORT`](crate::ABORT) and its value. None is when the
    /// request has to be refused.
    pub fn abort(&mut self, value: u16) -> Option<Step<'_>> {
        let [slot, number] = value.to_le_bytes();
        if slot != 0 {
            return None;
        }
        self.arriving = Arriving::NOTHING;
        self.forget();
        if self.abort == Some(Abort::Told(number)) {
            self.abort = None;
            return Some(Step::Answer(Message::new(self.head(tells::STATE, number, 0), &[])));
        }
        self.abort = Some(Abort::Requested(number));
        Some(Step::Nothing)
    }

    /// The number of the message that waits for the card.
    const fn asked(&self) -> Option<u8> {
        match self.doing {
            Doing::Resetting { number } | Doing::Working { number, .. } => Some(number),
            Doing::Nothing | Doing::Gathering { .. } | Doing::Telling(_) => None,
        }
    }

    const fn head(&self, kind: u8, number: u8, own: u8) -> Head {
        Head { kind, slot: 0, number, card: self.card as u8, went: Went::Well, own }
    }

    fn refuse(&self, kind: u8, slot: u8, number: u8, fault: Fault) -> Message<'_> {
        let card = if slot == 0 { self.card } else { Card::None };
        Message::new(Head { kind, slot, number, card: card as u8, went: Went::Wrong(fault), own: 0 }, &[])
    }

    fn forget(&mut self) {
        self.doing = Doing::Nothing;
        self.chain = None;
        self.rest = None;
    }

    fn start_over(&mut self, card: Card) {
        self.forget();
        self.card = card;
        self.atr = Atr::SHORTEST;
        self.parameters = self.atr.parameters();
    }

    /// Where the data of a message for the card goes. A command that the card works on is never written over.
    fn place_of(&self, head: &[u8; HEAD]) -> Option<usize> {
        let [kind, _, _, _, _, slot, _, _, level @ ..] = *head;
        if (kind, slot) != (asks::TRANSFER, 0) || self.asked().is_some() {
            return None;
        }
        let before = match (self.level(level), self.doing) {
            (END | MIDDLE, Doing::Gathering { length }) => length,
            _ => 0,
        };
        Some(self.start_of_command() + before)
    }

    /// Behind what a chain has so far.
    fn start_of_command(&self) -> usize {
        self.chain.map_or(0, |chain| chain.length)
    }

    /// A reader of short commands gets each of them whole, and what stands there says nothing.
    fn level(&self, level: [u8; 2]) -> u16 {
        match self.commands {
            Commands::Short => WHOLE,
            Commands::Long => u16::from_le_bytes(level),
        }
    }

    fn obey(&mut self, message: &Arriving) -> Result<Did, Fault> {
        let [kind, _, _, _, _, slot, number, protocol, level @ ..] = message.head;
        if slot != 0 {
            return Err(Fault::Slot);
        }
        if kind == asks::ABORT {
            return self.told_to_abort(number, message);
        }
        if matches!(self.abort, Some(Abort::Requested(_))) {
            return Err(Fault::Aborted);
        }
        self.abort = None;
        if self.asked().is_some() {
            return Err(Fault::Busy);
        }
        let length = message.length();
        match kind {
            asks::TRANSFER => self.transfer(number, self.level(level), length),
            asks::GET_STATE => only_a_head(length).map(|()| Did::State),
            asks::TURN_OFF => {
                only_a_head(length)?;
                self.forget();
                if self.card == Card::On {
                    self.card = Card::Off;
                }
                Ok(Did::State)
            }
            asks::TURN_ON => {
                only_a_head(length)?;
                self.is_there()?;
                self.forget();
                self.doing = Doing::Resetting { number };
                Ok(Did::Reset)
            }
            asks::GET_PARAMETERS => {
                only_a_head(length)?;
                self.is_there()?;
                Ok(Did::Parameters)
            }
            asks::RESET_PARAMETERS => {
                only_a_head(length)?;
                self.is_there()?;
                self.parameters = self.atr.parameters();
                Ok(Did::Parameters)
            }
            asks::SET_PARAMETERS => {
                self.is_there()?;
                let protocol = Protocol::numbered(protocol)
                    .filter(|protocol| *protocol == Protocol::T0 || self.commands == Commands::Long)
                    .ok_or(Fault::Protocol)?;
                if !self.atr.offers(protocol) {
                    return Err(Fault::ProtocolOfCard);
                }
                self.parameters =
                    Parameters::read(protocol, message.data, length.ok_or(Fault::Length)?).ok_or(Fault::Length)?;
                Ok(Did::Parameters)
            }
            _ => Err(Fault::NotSupported),
        }
    }

    fn told_to_abort(&mut self, number: u8, message: &Arriving) -> Result<Did, Fault> {
        only_a_head(message.length())?;
        match self.abort {
            Some(Abort::Requested(requested)) if requested == number => {
                self.abort = None;
                Ok(Did::State)
            }
            Some(Abort::Requested(_)) => Err(Fault::Aborted),
            // It is answered when the request comes too.
            Some(Abort::Told(_)) | None => {
                self.abort = Some(Abort::Told(number));
                Ok(Did::Nothing)
            }
        }
    }

    const fn is_there(&self) -> Result<(), Fault> {
        match self.card {
            Card::On | Card::Off => Ok(()),
            Card::None => Err(Fault::NoAnswer),
        }
    }

    /// A block for the card. A length of None is one that is not as it was told.
    fn transfer(&mut self, number: u8, level: u16, length: Option<usize>) -> Result<Did, Fault> {
        // Whatever comes instead of the block that was expected ends what was going on.
        let doing = mem::replace(&mut self.doing, Doing::Nothing);
        if self.card != Card::On {
            return Err(Fault::NoAnswer);
        }
        let before = match (level, doing) {
            (WHOLE | START, _) => 0,
            (MIDDLE | END, Doing::Gathering { length }) => length,
            (NEXT, Doing::Telling(told)) => {
                only_a_head(length)?;
                return Ok(Did::Tell(told));
            }
            _ => return Err(Fault::Level),
        };
        let length = length.filter(|length| *length <= self.commands.longest_block()).ok_or(Fault::Length)?;
        let length = before + length;
        let start = self.start_of_command();
        if start + length > self.command.len() {
            self.forget();
            // The card can say it itself, but not in the middle of a command.
            return if level == WHOLE { Ok(say(Status::WRONG_LENGTH)) } else { Err(Fault::Overrun) };
        }
        if matches!(level, START | MIDDLE) {
            self.doing = Doing::Gathering { length };
            return Ok(Did::AskNext);
        }
        let bytes = self.command.get(start..start + length).unwrap_or_default();
        Ok(match Outline::read(bytes, self.commands) {
            Some(command) => self.take(number, Outline { from: start + command.from, ..command }),
            None => {
                self.forget();
                say(Status::WRONG_LENGTH)
            }
        })
    }

    /// A command that is whole for the reader. For the card it may be a piece of a chain, or ask for the rest of an answer.
    fn take(&mut self, number: u8, command: Outline) -> Did {
        if let Some(rest) = self.rest.take_if(|rest| (rest.class, GET_RESPONSE) == (command.class, command.instruction))
        {
            if command.parameters != [0, 0] {
                self.rest = Some(rest);
                return say(Status::NO_SUCH_PARAMETERS);
            }
            return Did::Tell(self.tell(rest, command.expects));
        }
        self.rest = None;

        let Outline { class, instruction, parameters, from, length, .. } = command;
        let chain = self.chain.take();
        let is_more = class & (NOT_OF_ISO | MORE_FOLLOWS) == MORE_FOLLOWS;
        let is_same = |chain: Chain| {
            (chain.class, chain.instruction, chain.parameters) == (class & !MORE_FOLLOWS, instruction, parameters)
        };
        if chain.is_some_and(|chain| !is_same(chain)) {
            return say(Status::CHAIN_NOT_OVER);
        }
        if chain.is_none() && !is_more {
            self.doing = Doing::Working { number, command };
            return Did::Command;
        }
        // The data of each goes behind that of the one before, over its head.
        let before = chain.map_or(0, |chain| chain.length);
        self.command.copy_within(from..from + length, before);
        let length = before + length;
        if is_more {
            self.chain = Some(Chain { class: class & !MORE_FOLLOWS, instruction, parameters, length });
            return say(Status::DONE);
        }
        self.doing = Doing::Working { number, command: Outline { from: 0, length, ..command } };
        Did::Command
    }

    /// The answer has as much as the computer wants. What is over waits for GET RESPONSE.
    fn tell(&mut self, whole: Rest, expects: Option<u32>) -> Told {
        let Rest { from, to, .. } = whole;
        let end = to.min(from + expects.unwrap_or(0) as usize);
        self.rest = (end < to).then_some(Rest { from: end, ..whole });
        let status = if end < to { Status::more(to - end) } else { whole.status };
        Told { from, to: end, status, sent: 0 }
    }

    /// As much of the answer as goes in one message.
    fn next_block(&mut self, number: u8, told: Told) -> Message<'_> {
        let length = told.to - told.from;
        let end = (told.sent + LONGEST - HEAD).min(length + 2);
        let is_over = end == length + 2;
        let level = match (told.sent == 0, is_over) {
            (true, true) => WHOLE,
            (true, false) => START,
            (false, true) => END,
            (false, false) => MIDDLE,
        };
        self.doing = if is_over { Doing::Nothing } else { Doing::Telling(Told { sent: end, ..told }) };

        let data = told.from + told.sent.min(length)..told.from + end.min(length);
        let status = told.status.0.to_be_bytes();
        let status = status.get(told.sent.saturating_sub(length)..end.saturating_sub(length)).unwrap_or_default();
        let head = self.head(tells::DATA, number, level as u8);
        Message::with_status(head, self.answer.get(data).unwrap_or_default(), status)
    }
}

impl Arriving {
    const NOTHING: Self = Self { head: [0; HEAD], data: [0; 7], count: 0, place: None };

    fn push(&mut self, bytes: &[u8], command: &mut [u8]) {
        let at = self.count.saturating_sub(HEAD);
        copy_as_fits(bytes, self.data.get_mut(at..));
        if let Some(place) = self.place {
            copy_as_fits(bytes, command.get_mut(place.saturating_add(at)..));
        }
        self.count = self.count.saturating_add(bytes.len());
    }

    fn told_length(&self) -> usize {
        let [_, a, b, c, d, ..] = self.head;
        HEAD.saturating_add(u32::from_le_bytes([a, b, c, d]) as usize)
    }

    /// How much follows the head, if it is as much as the head says.
    fn length(&self) -> Option<usize> {
        (self.count == self.told_length()).then(|| self.count - HEAD)
    }
}

/// Answers for the card, with nothing but this.
const fn say(status: Status) -> Did {
    Did::Tell(Told { from: 0, to: 0, status, sent: 0 })
}

fn only_a_head(length: Option<usize>) -> Result<(), Fault> {
    if length == Some(0) { Ok(()) } else { Err(Fault::Length) }
}

fn copy_as_fits(bytes: &[u8], room: Option<&mut [u8]>) {
    for (place, byte) in room.into_iter().flatten().zip(bytes) {
        *place = *byte;
    }
}

/// The kind of message that answers this one, also when it is refused.
const fn answer_to(kind: u8) -> u8 {
    match kind {
        asks::TURN_ON | asks::TRANSFER | asks::SECURE => tells::DATA,
        asks::GET_PARAMETERS | asks::RESET_PARAMETERS | asks::SET_PARAMETERS => tells::PARAMETERS,
        asks::ESCAPE => tells::ESCAPE,
        asks::SET_SPEED => tells::SPEED,
        _ => tells::STATE,
    }
}
