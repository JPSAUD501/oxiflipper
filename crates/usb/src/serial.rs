// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::Cell,
    future::poll_fn,
    task::{Context, Poll},
};

use embassy_futures::select::select;
use oxiflipper_hid::Name;

use crate::{
    End, Gone, Kind, Line, MANUFACTURER, RELEASE, Room, VENDOR,
    device::{Looks, Request, Role},
    line::PACKET,
    page::Page,
};

/// ST's for a serial port. Programs find the Flipper by it and by [`VENDOR`].
const PRODUCT: u16 = 0x5740;

const COMMUNICATIONS: [u8; 3] = [0x02, 0x02, 0];
const DATA: [u8; 3] = [0x0A, 0, 0];
/// For the news of a modem, of which there are none.
const NEWS_PACKET: u16 = 8;
const NEWS_INTERVAL: u8 = 255;
/// A bulk endpoint has two, so that one goes while the other is made.
const PLACES: u8 = 2;

const SET_LINE_CODING: u8 = 0x20;
const GET_LINE_CODING: u8 = 0x21;
const SET_SIGNALS: u8 = 0x22;

/// One serial port. Whoever has it can give its parts to jobs that go on at the same time.
pub struct Serial<'d> {
    pub reader: Reader<'d>,
    pub writer: Writer<'d>,
    pub signals: Signals<'d>,
}

pub struct Reader<'d> {
    line: &'d Line<'d>,
    end: End,
}

pub struct Writer<'d> {
    line: &'d Line<'d>,
    end: End,
}

/// What the program at the computer says about the line, next to what it sends.
#[derive(Clone, Copy)]
pub struct Signals<'d> {
    line: &'d Line<'d>,
    port: &'d Port,
}

/// How the bytes are on a line, as the program chose it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LineCoding {
    /// In bits of each second.
    pub speed: u32,
    pub stop_bits: StopBits,
    pub parity: ParityType,
    pub data_bits: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StopBits {
    One,
    OnePointFive,
    Two,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ParityType {
    None,
    Odd,
    Even,
    Mark,
    Space,
}

/// How the program wants the line to be, for a UART behind the port.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Wanted {
    pub coding: LineCoding,
    /// DTR, which means that the program has the port open.
    pub is_ready: bool,
    /// RTS.
    pub asks_to_send: bool,
}

/// Two lines that the program raises and lets fall by hand. Behind an adapter they are pins, and what is plugged in there
/// may start over by the order in which they change.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Raised {
    /// DTR.
    pub is_ready: bool,
    /// RTS.
    pub asks_to_send: bool,
}

/// From when a program opens the port to when it closes it.
pub struct Visit<'d> {
    signals: Signals<'d>,
    number: u32,
}

pub struct SerialState {
    name: Name<16>,
    number: Name<16>,
    ports: [Port; 2],
    count: u8,
}

struct Port {
    wanted: Cell<Wanted>,
    /// How many times a program opened it, so that nobody misses that one left and another came.
    visits: Cell<u32>,
    /// What was raised, one after the other, until somebody takes it. The oldest is first.
    raised: Cell<([Raised; CHANGES], usize)>,
}

/// The computer asks for the next change once it heard that the one before is done. So more than one waits only when
/// nobody follows them, and then the last is what counts.
const CHANGES: usize = 4;

impl Default for LineCoding {
    fn default() -> Self {
        Self { speed: 115_200, stop_bits: StopBits::One, parity: ParityType::None, data_bits: 8 }
    }
}

impl LineCoding {
    /// As it comes from the computer. What no line has is taken for the usual.
    pub const fn from_bytes([a, b, c, d, stop, parity, data_bits]: [u8; 7]) -> Self {
        let stop_bits = match stop {
            1 => StopBits::OnePointFive,
            2 => StopBits::Two,
            _ => StopBits::One,
        };
        let parity = match parity {
            1 => ParityType::Odd,
            2 => ParityType::Even,
            3 => ParityType::Mark,
            4 => ParityType::Space,
            _ => ParityType::None,
        };
        Self { speed: u32::from_le_bytes([a, b, c, d]), stop_bits, parity, data_bits }
    }

    pub const fn to_bytes(self) -> [u8; 7] {
        let [a, b, c, d] = self.speed.to_le_bytes();
        [a, b, c, d, self.stop_bits as u8, self.parity as u8, self.data_bits]
    }
}

impl SerialState {
    /// One port, or two of which the first is the command line. The name is the Flipper's.
    pub fn new(name: Option<&str>, has_two: bool) -> Self {
        let mut number = Name::new("flip_");
        number.push(name.unwrap_or(""));
        Self {
            name: Name::new(name.unwrap_or("Flipper")),
            number,
            ports: [const { Port::new() }; _],
            count: 1 + has_two as u8,
        }
    }

    /// The port whose first interface this is for.
    fn port(&self, request: Request) -> Option<&Port> {
        if !request.is_of_class(request.index) || !request.index.is_multiple_of(2) {
            return None;
        }
        self.ports.iter().take(self.count.into()).nth(usize::from(request.index / 2))
    }
}

impl<'d> Serial<'d> {
    pub fn first(room: &'d Room<'d, SerialState>) -> Self {
        let [port, _] = Self::both(room);
        port
    }

    /// The second moves nothing when the room has only one.
    ///
    /// The endpoints are numbered as there: 1 and 2 for the data of the first port, and 3 for its news.
    pub fn both(room: &'d Room<'d, SerialState>) -> [Self; 2] {
        let line = &room.line;
        let [first, second] = &room.role.ports;
        [(first, 1), (second, 4)].map(|(port, number)| Self {
            reader: Reader { line, end: End::from_computer(number) },
            writer: Writer { line, end: End::to_computer(number + 1) },
            signals: Signals { line, port },
        })
    }

    pub(crate) const fn ends(&self) -> [End; 2] {
        [self.reader.end, self.writer.end]
    }

    /// Gives each program that opens the port one session, which is dropped when the program closes it. A program that is
    /// still there after its session ended gets no other until it opens the port again.
    ///
    /// A computer that sleeps closes the port, so when it wakes the same program gets a new session.
    pub async fn serve(&mut self, session: impl AsyncFn(&mut Self)) -> ! {
        loop {
            let visit = self.signals.opened().await;
            select(session(self), visit.closed()).await;
            visit.closed().await;
        }
    }
}

impl Role for SerialState {
    fn looks(&self) -> Looks<'_> {
        Looks {
            vendor: VENDOR,
            product: PRODUCT,
            release: RELEASE,
            class: Looks::IN_GROUPS,
            texts: [MANUFACTURER, self.name.as_str(), self.number.as_str()],
            power: 500,
            can_wake: false,
            is_for_windows: false,
        }
    }

    fn parts(&self, page: &mut Page<'_>) {
        for port in 0..self.count {
            let (talk, data, number) = (port * 2, port * 2 + 1, port * 3 + 1);
            page.group(2, COMMUNICATIONS);
            page.interface(COMMUNICATIONS, 1, 0);
            page.put(&[5, 0x24, 0x00, 0x10, 0x01]);
            page.put(&[5, 0x24, 0x01, 0x00, data]);
            // The port says that it can do nothing beyond moving bytes. It takes the line's settings all the same, as
            // Momentum's does, and a break it does not.
            page.put(&[4, 0x24, 0x02, 0x00]);
            page.put(&[5, 0x24, 0x06, talk, data]);
            page.end(End::to_computer(number + 2), Kind::Interrupt, NEWS_PACKET, NEWS_INTERVAL, 1);
            page.interface(DATA, 2, 0);
            page.end(End::from_computer(number), Kind::Bulk, PACKET as u16, 1, PLACES);
            page.end(End::to_computer(number + 1), Kind::Bulk, PACKET as u16, 1, PLACES);
        }
    }

    fn reset(&self) {
        for port in &self.ports {
            port.signal(0);
        }
    }

    fn told(&self, line: &Line<'_>, request: Request, data: &[u8]) -> Option<()> {
        let port = self.port(request)?;
        match request.request {
            SET_LINE_CODING => {
                let coding = LineCoding::from_bytes(*data.first_chunk()?);
                port.wanted.set(Wanted { coding, ..port.wanted.get() });
            }
            SET_SIGNALS => port.signal(request.value),
            _ => return None,
        }
        line.ring();
        Some(())
    }

    fn asked(&self, request: Request, page: &mut Page<'_>) -> Option<()> {
        let port = self.port(request).filter(|_| request.request == GET_LINE_CODING)?;
        page.put(&port.wanted.get().coding.to_bytes());
        Some(())
    }
}

impl Port {
    const fn new() -> Self {
        let coding = LineCoding { speed: 115_200, stop_bits: StopBits::One, parity: ParityType::None, data_bits: 8 };
        let raised = Raised { is_ready: false, asks_to_send: false };
        Self {
            wanted: Cell::new(Wanted { coding, is_ready: false, asks_to_send: false }),
            visits: Cell::new(0),
            raised: Cell::new(([raised; _], 0)),
        }
    }

    fn signal(&self, bits: u16) {
        let before = self.wanted.get();
        let now = Wanted { is_ready: bits & 1 != 0, asks_to_send: bits & 2 != 0, ..before };
        if now.is_ready && !before.is_ready {
            self.visits.set(self.visits.get().wrapping_add(1));
        }
        self.wanted.set(now);
        let (mut changes, count) = self.raised.get();
        changes[count.min(CHANGES - 1)] = now.raised();
        self.raised.set((changes, CHANGES.min(count + 1)));
    }

    fn take_raised(&self) -> Option<Raised> {
        let (mut changes, count) = self.raised.get();
        let left = count.checked_sub(1)?;
        let first = changes[0];
        changes.rotate_left(1);
        self.raised.set((changes, left));
        Some(first)
    }
}

impl Wanted {
    const fn raised(self) -> Raised {
        Raised { is_ready: self.is_ready, asks_to_send: self.asks_to_send }
    }
}

impl Reader<'_> {
    /// What came in one packet, which is never nothing. Dropped before it ends, it leaves the packet for the next.
    pub async fn read(&mut self, buffer: &mut [u8; PACKET]) -> Result<usize, Gone> {
        poll_fn(|cx| self.poll_read(cx, buffer)).await
    }

    /// The same for who is no future. When the port is not there it is asked again once it is.
    pub fn poll_read(&mut self, cx: &mut Context<'_>, buffer: &mut [u8; PACKET]) -> Poll<Result<usize, Gone>> {
        loop {
            match self.line.poll_read(cx, self.end, buffer) {
                Poll::Ready(Ok(0)) => {}
                other => return other,
            }
        }
    }
}

impl Writer<'_> {
    /// Ends when the last packet has a place in the hardware. The computer gets all of it without waiting for more, unless
    /// the port goes away first: see [`settle`](Self::settle).
    pub async fn write(&mut self, bytes: &[u8]) -> Result<(), Gone> {
        if bytes.is_empty() {
            return Ok(());
        }
        self.line.write(self.end, bytes).await?;
        if bytes.len().is_multiple_of(PACKET) {
            self.line.write(self.end, &[]).await?;
        }
        Ok(())
    }

    /// [`write`](Self::write) for who is no future, and for less than a whole packet.
    pub fn poll_write(&mut self, cx: &mut Context<'_>, bytes: &[u8]) -> Poll<Result<(), Gone>> {
        debug_assert!((1..PACKET).contains(&bytes.len()));
        self.line.poll_write(cx, self.end, bytes)
    }

    /// Ends when the computer has taken all that was written, so do it before the port goes away. When nobody listens it
    /// may never end.
    pub async fn settle(&mut self) -> Result<(), Gone> {
        self.line.settle(self.end).await
    }
}

impl<'d> Signals<'d> {
    pub(crate) const fn line(&self) -> &'d Line<'d> {
        self.line
    }

    pub fn wanted(&self) -> Wanted {
        self.port.wanted.get()
    }

    /// Waits for the program to want something else.
    pub async fn other_than(&self, known: Wanted) -> Wanted {
        self.line.until(|| Some(self.wanted()).filter(|wanted| *wanted != known)).await
    }

    /// Every time that the program raises a line or lets it fall, in their order, for one who follows them. Until the next
    /// one, this is asked again after each thing that the computer does.
    pub fn poll_raised(&self, cx: &mut Context<'_>) -> Poll<Raised> {
        self.line.hears_news(cx);
        self.port.take_raised().map_or(Poll::Pending, Poll::Ready)
    }

    /// How they are now. What was before is forgotten.
    pub fn raised(&self) -> Raised {
        while self.port.take_raised().is_some() {}
        self.wanted().raised()
    }

    /// Waits until the computer is there, and awake.
    pub async fn here(&self) {
        self.line.here().await;
    }

    /// Whether anybody listens: a program has the port open, and the computer is awake.
    pub fn is_open(&self) -> bool {
        self.line.is_here() && self.wanted().is_ready
    }

    pub async fn opened(&self) -> Visit<'d> {
        self.line.until(|| self.is_open().then_some(())).await;
        Visit { signals: *self, number: self.port.visits.get() }
    }
}

impl Visit<'_> {
    /// Also ends when another program came in the meantime.
    pub async fn closed(&self) {
        let Self { signals, number } = self;
        signals.line.until(|| (!signals.is_open() || signals.port.visits.get() != *number).then_some(())).await;
    }
}
