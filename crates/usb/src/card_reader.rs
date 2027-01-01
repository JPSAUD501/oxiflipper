// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::RefCell,
    future::poll_fn,
    task::{Context, Poll},
};

use embassy_sync::waitqueue::WakerRegistration;
use embassy_time::{Duration, Instant};
use oxiflipper_ccid::{
    ABORT, Atr, CLASS, Command, Commands, FROM_COMPUTER, Message, NEWS, NEWS_MS, PACKET, Reader, Status, Step,
    TO_COMPUTER, asked,
};
use oxiflipper_hid::{Name, UsbIdentity};
use oxiflipper_ports::{
    Permit, WakerSlot,
    bench::{self, Refused},
};

use crate::{
    By, Claim, Computer, End, Kind, Line, RELEASE, Room, Users,
    device::{Looks, Request, Role},
    has_passed,
    page::Page,
};

const INTERVAL: u8 = 5;
/// How often the computer hears that the card is still at work. It gives up on one that is silent for a few seconds.
const ASKS_FOR_TIME: Duration = Duration::from_secs(1);

/// Who the reader says it is when nobody chose. The numbers are made up, as there. A computer with a list of the readers
/// that it takes needs the numbers of one of those.
pub const READER: UsbIdentity =
    UsbIdentity { vendor: 0x1234, product: 0xABCD, manufacturer: Name::EMPTY, name: Name::EMPTY };

/// One that the drivers of all computers know: the "OMNIKEY 3x21", as the test app of Momentum has it.
pub const KNOWN_READER: UsbIdentity = UsbIdentity { vendor: 0x076B, product: 0x3A21, ..READER };

/// A reader of smart cards with one slot, for a card that is a program. What is in the slot is up to the [`Cards`].
pub struct CardReader<'d> {
    line: &'d Line<'d>,
    cards: &'d Cards,
}

/// Who the reader is for the computer.
pub struct CardReaderState<'d> {
    identity: &'d UsbIdentity,
    cards: &'d Cards,
}

/// The slot of the reader, between a card that is a program and the role. It is there also while the reader is not.
///
/// Everybody who has a reference to it runs on one executor.
pub struct Cards {
    commands: Commands,
    table: RefCell<Table>,
    /// The card, which waits for a command.
    card: WakerSlot,
}

/// Room for one command, for its answer, and for a message on its way to the computer. These are for short commands.
pub struct CardRooms<const COMMAND: usize = 261, const ANSWER: usize = 256, const MESSAGE: usize = 268> {
    command: [u8; COMMAND],
    answer: [u8; ANSWER],
    message: [u8; MESSAGE],
}

struct Table {
    reader: Reader<'static>,
    hello: Atr,
    /// The card has the command that the reader has.
    is_told: bool,
    /// It was turned on, or started over, and does not know it yet.
    was_turned_on: bool,
    outbox: Outbox,
    role: WakerRegistration,
}

/// What a card hears of the computer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CardHeard<'a> {
    /// It got power, or starts over.
    TurnedOn,
    /// It has to [answer](Cards::answer_with) this.
    Asked(Command<'a>),
}

/// What the computer has to take next.
struct Outbox {
    message: &'static mut [u8],
    length: usize,
    /// How much of it went. None when all did.
    sent: Option<usize>,
}

/// The port of a card. The role is the one that plays these [`Cards`].
pub struct CardPort<'u, R: Copy> {
    users: &'u Users<R>,
    role: R,
    cards: &'u Cards,
    who: &'static str,
    claim: Option<Claim<'u, R>>,
}

impl<const COMMAND: usize, const ANSWER: usize, const MESSAGE: usize> CardRooms<COMMAND, ANSWER, MESSAGE> {
    pub const fn new() -> Self {
        Self { command: [0; _], answer: [0; _], message: [0; _] }
    }
}

impl<const COMMAND: usize, const ANSWER: usize, const MESSAGE: usize> Default for CardRooms<COMMAND, ANSWER, MESSAGE> {
    fn default() -> Self {
        Self::new()
    }
}

impl Cards {
    /// The slot is empty at first.
    pub fn new<const COMMAND: usize, const ANSWER: usize, const MESSAGE: usize>(
        commands: Commands,
        rooms: &'static mut CardRooms<COMMAND, ANSWER, MESSAGE>,
    ) -> Self {
        let table = Table {
            reader: Reader::new(commands, &mut rooms.command, &mut rooms.answer),
            hello: Atr::SHORTEST,
            is_told: false,
            was_turned_on: false,
            outbox: Outbox { message: &mut rooms.message, length: 0, sent: None },
            role: WakerRegistration::new(),
        };
        Self { commands, table: RefCell::new(table), card: WakerSlot::new() }
    }

    /// Puts a card in that says this when it gets power.
    pub fn insert(&self, hello: Atr) {
        self.change(|table| {
            table.hello = hello;
            table.reader.insert();
        });
    }

    /// The same card once more, or none. The computer hears of it.
    pub fn put(&self, is_in: bool) {
        if is_in {
            self.change(|table| table.reader.insert());
        } else {
            self.remove();
        }
    }

    /// The command that it had fails.
    pub fn remove(&self) {
        self.change(|Table { reader, outbox, .. }| outbox.put(reader.remove()));
    }

    /// Ready when the card has a command that it does not know yet. It is as ISO 7816-4 has it, whole, whatever way it
    /// came. Gives its length, and as much of it as there is room for.
    pub fn poll_command(&self, cx: &mut Context<'_>, into: &mut [u8]) -> Poll<usize> {
        let table = &mut *self.table.borrow_mut();
        let Some(command) = table.reader.command().filter(|_| !table.is_told) else {
            self.card.register(cx.waker());
            return Poll::Pending;
        };
        let mut length = 0;
        for byte in command.bytes() {
            if let Some(place) = into.get_mut(length) {
                *place = byte;
            }
            length += 1;
        }
        table.is_told = true;
        Poll::Ready(length)
    }

    /// The same for a card that also wants to know when it is turned on. What came with a command is in the room, as much
    /// as fits.
    pub fn poll_heard<'b>(&self, cx: &mut Context<'_>, room: &'b mut [u8]) -> Poll<CardHeard<'b>> {
        let table = &mut *self.table.borrow_mut();
        if core::mem::take(&mut table.was_turned_on) {
            return Poll::Ready(CardHeard::TurnedOn);
        }
        let Some(command) = table.reader.command().filter(|_| !table.is_told) else {
            self.card.register(cx.waker());
            return Poll::Pending;
        };
        let length = command.data.len().min(room.len());
        let (data, _) = room.split_at_mut(length);
        data.copy_from_slice(&command.data[..length]);
        table.is_told = true;
        Poll::Ready(CardHeard::Asked(Command { data, ..command }))
    }

    /// The computer waits for what the card says to a command that it has.
    pub fn is_waiting(&self) -> bool {
        let table = self.table.borrow();
        table.is_told && table.reader.command().is_some()
    }

    /// The answer to that command, with the two bytes at its end that say how it went. When the computer does not wait for
    /// it any more nothing comes of this.
    pub fn answer(&self, answer: &[u8]) {
        match answer.split_last_chunk() {
            Some((data, status)) => self.answer_with(data, Status(u16::from_be_bytes(*status))),
            None => self.answer_with(&[], Status::BROKEN),
        }
    }

    pub fn answer_with(&self, data: &[u8], status: Status) {
        self.change(|Table { reader, outbox, is_told, .. }| {
            if *is_told {
                outbox.put(reader.answer(|_, reply| reply.push(data).map_or(Status::BROKEN, |()| status)));
            }
        });
    }

    fn change<T>(&self, change: impl FnOnce(&mut Table) -> T) -> T {
        let table = &mut *self.table.borrow_mut();
        let result = change(table);
        table.role.wake();
        self.card.wake();
        result
    }

    fn hear(&self, packet: &[u8]) {
        self.change(|Table { reader, hello, is_told, was_turned_on, outbox, .. }| {
            let message = match reader.hear(packet) {
                Step::Nothing => None,
                Step::Reset => {
                    *was_turned_on = true;
                    reader.hello(*hello)
                }
                Step::Command => {
                    *is_told = false;
                    None
                }
                Step::Answer(message) => Some(message),
            };
            outbox.put(message);
        });
    }

    fn asks_for_time(&self) {
        self.change(|Table { reader, outbox, .. }| outbox.put(reader.still_working()));
    }

    /// Nobody waits for an answer any more.
    fn starts_over(&self) {
        self.change(|table| {
            table.reader.reset();
            table.outbox.sent = None;
        });
    }
}

impl Outbox {
    /// Whatever was here is not wanted any more: the reader has one answer at a time, and at most it had said that the card
    /// is still at work.
    fn put(&mut self, message: Option<Message<'_>>) {
        let Some(message) = message else { return };
        self.length = 0;
        for packet in message.packets() {
            let end = self.length + packet.len();
            if let Some(room) = self.message.get_mut(self.length..end) {
                room.copy_from_slice(&packet);
                self.length = end;
            }
        }
        self.sent = Some(0);
    }

    /// The next packet. A message ends with one that is not full, and that one can be empty.
    fn take(&mut self, packet: &mut [u8; PACKET]) -> Option<usize> {
        let sent = self.sent?;
        let rest = self.message.get(sent..self.length).unwrap_or_default();
        let length = rest.len().min(PACKET);
        for (place, byte) in packet.iter_mut().zip(rest) {
            *place = *byte;
        }
        self.sent = (length == PACKET).then_some(sent + PACKET);
        Some(length)
    }
}

impl<'d> CardReader<'d> {
    pub const fn new(room: &'d Room<'d, CardReaderState<'d>>) -> Self {
        Self { line: &room.line, cards: room.role.cards }
    }

    pub const fn line(&self) -> &'d Line<'d> {
        self.line
    }

    /// Answers the computer whenever it is there. When this is dropped, a command that the card had is over.
    pub async fn serve(&mut self) -> ! {
        let _end = Quits(self.cards);
        let mut talk = Talk::NEW;
        poll_fn(|cx| self.poll_serve(cx, &mut talk)).await
    }

    fn poll_serve(&self, cx: &mut Context<'_>, talk: &mut Talk) -> Poll<!> {
        let Self { line, cards } = self;
        loop {
            if line.watch(cx) != Computer::Here {
                *talk = Talk::NEW;
                return Poll::Pending;
            }
            if talk.going.is_none() {
                // An answer goes out before the next message comes in, so there is never more than one.
                talk.going = cards.table.borrow_mut().outbox.take(&mut talk.packet);
            }
            if let Some(length) = talk.going {
                if line.poll_write(cx, End::to_computer(TO_COMPUTER), &talk.packet[..length]).is_ready() {
                    (talk.going, talk.asks_at) = (None, None);
                    continue;
                }
            } else if let Poll::Ready(Ok(length)) =
                line.poll_read(cx, End::from_computer(FROM_COMPUTER), &mut talk.packet)
            {
                cards.hear(&talk.packet[..length]);
                talk.asks_at = None;
                continue;
            } else if has_passed(cx, *talk.asks_at.get_or_insert_with(|| Instant::now() + ASKS_FOR_TIME)) {
                cards.asks_for_time();
                talk.asks_at = None;
                continue;
            }
            let mut table = cards.table.borrow_mut();
            talk.news = talk.news.take().or_else(|| table.reader.news());
            if let Some(news) = &talk.news
                && line.poll_write(cx, End::to_computer(NEWS), news).is_ready()
            {
                talk.news = None;
                continue;
            }
            table.role.register(cx.waker());
            return Poll::Pending;
        }
    }
}

/// What moves while a computer is there.
struct Talk {
    packet: [u8; PACKET],
    /// So much of it is on its way to the computer.
    going: Option<usize>,
    /// Whether a card is in, on its way too.
    news: Option<[u8; 2]>,
    /// The computer said nothing since a while, and then it hears that the card is still at work.
    asks_at: Option<Instant>,
}

impl Talk {
    const NEW: Self = Self { packet: [0; _], going: None, news: None, asks_at: None };
}

struct Quits<'d>(&'d Cards);

impl Drop for Quits<'_> {
    fn drop(&mut self) {
        self.0.starts_over();
    }
}

impl<'d> CardReaderState<'d> {
    pub const fn new(identity: &'d UsbIdentity, cards: &'d Cards) -> Self {
        Self { identity, cards }
    }
}

impl Role for CardReaderState<'_> {
    fn looks(&self) -> Looks<'_> {
        let UsbIdentity { vendor, product, manufacturer, name } = self.identity;
        Looks {
            vendor: *vendor,
            product: *product,
            release: RELEASE,
            class: [0; 3],
            texts: [manufacturer.as_str(), name.as_str(), ""],
            power: 500,
            can_wake: false,
            is_for_windows: false,
        }
    }

    fn parts(&self, page: &mut Page<'_>) {
        page.interface(CLASS, 3, 0);
        page.put(&self.cards.commands.descriptor());
        page.end(End::to_computer(TO_COMPUTER), Kind::Bulk, PACKET as u16, INTERVAL, 2);
        page.end(End::from_computer(FROM_COMPUTER), Kind::Bulk, PACKET as u16, INTERVAL, 2);
        page.end(End::to_computer(NEWS), Kind::Interrupt, 8, NEWS_MS, 1);
    }

    fn begins(&self) {
        self.cards.starts_over();
    }

    fn told(&self, _: &Line<'_>, request: Request, _: &[u8]) -> Option<()> {
        if !request.is_of_class(0) || request.request != ABORT {
            return None;
        }
        self.cards.change(|Table { reader, outbox, .. }| {
            // The answer is on its way, so there is nothing to stop any more.
            if outbox.sent.is_some_and(|sent| sent > 0) {
                return None;
            }
            match reader.abort(request.value)? {
                Step::Answer(message) => outbox.put(Some(message)),
                Step::Nothing | Step::Reset | Step::Command => outbox.sent = None,
            }
            Some(())
        })
    }

    fn asked(&self, request: Request, page: &mut Page<'_>) -> Option<()> {
        if !request.is_of_class(0) {
            return None;
        }
        page.put(&asked(request.request)?);
        Some(())
    }
}

impl<'u, R: Copy> CardPort<'u, R> {
    /// `who` is the name that others hear when they want the cable.
    pub const fn new(users: &'u Users<R>, role: R, cards: &'u Cards, who: &'static str) -> Self {
        Self { users, role, cards, who, claim: None }
    }
}

impl<R: Copy> bench::Reader for CardPort<'_, R> {
    /// The person opened this, so the cable is theirs.
    fn insert(&mut self, answer_to_reset: &'static [u8], _: &dyn Permit) -> Result<(), Refused> {
        let hello = Atr::read(answer_to_reset).map_err(|_| Refused::Unsupported)?;
        let claim = self.users.claim(self.who, By::Person, self.role).map_err(|user| Refused::Busy(user.name()))?;
        self.claim = Some(claim);
        self.cards.insert(hello);
        Ok(())
    }

    fn poll_command(&mut self, cx: &mut Context<'_>, into: &mut [u8]) -> Poll<usize> {
        self.cards.poll_command(cx, into)
    }

    fn answer(&mut self, answer: &[u8]) {
        self.cards.answer(answer);
    }

    fn rest(&mut self) {
        self.cards.remove();
        self.claim = None;
    }
}
