// SPDX-License-Identifier: GPL-3.0-only

use core::{array, cell::Cell};

use embassy_futures::select::select;
use embassy_usb::{
    Builder,
    class::cdc_acm::{LineCoding, ParityType, StopBits},
    control::{Recipient, Request, RequestType},
    driver::{Driver, EndpointIn, EndpointOut, EndpointType},
};
use oxiflipper_hid::Name;

use crate::{
    Device, Gone, Line, MANUFACTURER, Room, VENDOR,
    device::{Role, add_in, add_out, config, settle},
};

/// ST's for a serial port. Programs find the Flipper by it and by [`VENDOR`].
const PRODUCT: u16 = 0x5740;

const COMMUNICATIONS: u8 = 0x02;
const MODEM: u8 = 0x02;
const DATA: u8 = 0x0A;
/// The type of the class's own descriptors, of which the version comes first.
const FUNCTIONAL: u8 = 0x24;
const VERSION: [u8; 3] = [0x00, 0x10, 0x01];
/// The port says that it can do nothing beyond moving bytes. It takes the line's settings all the same, as Momentum's
/// does, and a break it does not.
const CAN: [u8; 2] = [0x02, 0x00];

const SET_LINE_CODING: u8 = 0x20;
const GET_LINE_CODING: u8 = 0x21;
const SET_SIGNALS: u8 = 0x22;

/// What moves in one packet, in either direction.
const PACKET: usize = 64;
/// For the news of a modem, of which there are none.
const NEWS_PACKET: u16 = 8;
const NEWS_INTERVAL: u8 = 255;

/// One serial port. Whoever has it can give its parts to jobs that go on at the same time.
pub struct Serial<'d, D: Driver<'d>> {
    pub reader: Reader<'d, D>,
    pub writer: Writer<'d, D>,
    pub signals: Signals<'d>,
}

pub struct Reader<'d, D: Driver<'d>> {
    endpoint: D::EndpointOut,
    line: &'d Line,
}

pub struct Writer<'d, D: Driver<'d>> {
    endpoint: D::EndpointIn,
    line: &'d Line,
}

/// What the program at the computer says about the line, next to what it sends.
#[derive(Clone, Copy)]
pub struct Signals<'d> {
    line: &'d Line,
    port: &'d Port,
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

pub struct SerialState<const PORTS: usize> {
    name: Name<16>,
    number: Name<16>,
    ports: [Port; PORTS],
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

impl<const PORTS: usize> Default for SerialState<PORTS> {
    fn default() -> Self {
        let coding = LineCoding::new(115_200, StopBits::One, ParityType::None, 8);
        let wanted = Wanted { coding, is_ready: false, asks_to_send: false };
        let ports = array::from_fn(|_| Port {
            wanted: Cell::new(wanted),
            visits: Cell::new(0),
            raised: Cell::new(([Raised::default(); _], 0)),
        });
        Self { name: Name::EMPTY, number: Name::EMPTY, ports }
    }
}

impl<'d, D: Driver<'d>> Serial<'d, D> {
    /// As many ports as the room has: one, or two of which the first is the command line. The name is the Flipper's.
    pub fn start<const PORTS: usize>(
        driver: D,
        room: &'d mut Room<'d, SerialState<PORTS>>,
        name: Option<&str>,
    ) -> (Device<'d, D>, [Self; PORTS]) {
        const { assert!(PORTS == 1 || PORTS == 2) };
        room.state.name = Name::new(name.unwrap_or("Flipper"));
        room.state.number = Name::new("flip_");
        room.state.number.push(name.unwrap_or(""));
        let (line, state) = (&room.line, &room.state);

        let mut config = config(VENDOR, PRODUCT);
        config.manufacturer = Some(MANUFACTURER);
        config.product = Some(state.name.as_str());
        config.serial_number = Some(state.number.as_str());
        let mut builder = room.pages.builder(driver, config);
        let ports = array::from_fn(|index| Self::add(&mut builder, line, &state.ports[index], index as u8));
        (Device::new(builder, line, &mut room.requests, Some(state)), ports)
    }

    /// The endpoints are numbered as there: 1 and 2 for the data of the first port, and 3 for its news.
    fn add(builder: &mut Builder<'d, D>, line: &'d Line, port: &'d Port, index: u8) -> Self {
        let (talk, data) = (index * 2, index * 2 + 1);
        let endpoint = index * 3 + 1;

        let mut function = builder.function(COMMUNICATIONS, MODEM, 0);
        let mut interface = function.interface();
        let mut it = interface.alt_setting(COMMUNICATIONS, MODEM, 0, None);
        it.descriptor(FUNCTIONAL, &VERSION);
        it.descriptor(FUNCTIONAL, &[0x01, 0x00, data]);
        it.descriptor(FUNCTIONAL, &CAN);
        it.descriptor(FUNCTIONAL, &[0x06, talk, data]);
        add_in(&mut it, endpoint + 2, EndpointType::Interrupt, NEWS_PACKET, NEWS_INTERVAL);

        let mut interface = function.interface();
        let mut it = interface.alt_setting(DATA, 0, 0, None);
        let from_computer = add_out(&mut it, endpoint, EndpointType::Bulk, PACKET as u16, 1);
        let to_computer = add_in(&mut it, endpoint + 1, EndpointType::Bulk, PACKET as u16, 1);
        Self {
            reader: Reader { endpoint: from_computer, line },
            writer: Writer { endpoint: to_computer, line },
            signals: Signals { line, port },
        }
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

impl<const PORTS: usize> SerialState<PORTS> {
    /// The port whose first interface this is for.
    fn port(&self, request: Request) -> Option<&Port> {
        if (request.request_type, request.recipient) != (RequestType::Class, Recipient::Interface)
            || !request.index.is_multiple_of(2)
        {
            return None;
        }
        self.ports.get(usize::from(request.index / 2))
    }
}

impl<const PORTS: usize> Role for SerialState<PORTS> {
    fn reset(&self) {
        for port in &self.ports {
            port.signal(0);
        }
    }

    fn told(&self, line: &Line, request: Request, data: &[u8]) -> Option<()> {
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

    fn asked<'a>(&'a self, request: Request, room: &'a mut [u8]) -> Option<&'a [u8]> {
        let port = self.port(request)?;
        if request.request != GET_LINE_CODING {
            return None;
        }
        let room = room.first_chunk_mut()?;
        *room = port.wanted.get().coding.to_bytes();
        Some(room)
    }
}

impl Port {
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

impl<'d, D: Driver<'d>> Reader<'d, D> {
    /// What came in one packet, which is never nothing. Dropped before it ends, it leaves the packet for the next.
    pub async fn read(&mut self, buffer: &mut [u8; PACKET]) -> Result<usize, Gone> {
        loop {
            let length = self.line.while_here(self.endpoint.read_transfer(buffer)).await?;
            if length > 0 {
                return Ok(length);
            }
        }
    }
}

impl<'d, D: Driver<'d>> Writer<'d, D> {
    /// Ends when the last packet has a place in the hardware. The computer gets all of it without waiting for more, unless
    /// the port goes away first: see [`settle`](Self::settle).
    pub async fn write(&mut self, bytes: &[u8]) -> Result<(), Gone> {
        if bytes.is_empty() {
            return Ok(());
        }
        self.line.while_here(self.endpoint.write_transfer(bytes, true)).await
    }

    /// Ends when the computer has taken all that was written, so do it before the port goes away. When nobody listens it
    /// may never end.
    pub async fn settle(&mut self) -> Result<(), Gone> {
        settle(self.line, &mut self.endpoint).await
    }
}

impl<'d> Signals<'d> {
    pub(crate) const fn line(&self) -> &'d Line {
        self.line
    }

    pub fn wanted(&self) -> Wanted {
        self.port.wanted.get()
    }

    /// Waits for the program to want something else.
    pub async fn other_than(&self, known: Wanted) -> Wanted {
        self.line.until(|| Some(self.wanted()).filter(|wanted| *wanted != known)).await
    }

    /// Every time that the program raises a line or lets it fall, in their order, for one who follows them. The first is
    /// how they are now, and forgets what was before.
    pub async fn follow_raised(&self, mut follow: impl FnMut(Raised)) -> ! {
        while self.port.take_raised().is_some() {}
        follow(self.wanted().raised());
        loop {
            follow(self.line.until(|| self.port.take_raised()).await);
        }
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
