// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::RefCell,
    future::poll_fn,
    mem::discriminant,
    task::{Context, Poll},
};

use embassy_sync::waitqueue::WakerRegistration;
use oxiflipper_hid::{Lamps, Report};
use oxiflipper_kit::Way;

use crate::{Computer, End, Keyboard, Line, Serial, Wanted, Wires, line::PACKET};

/// What a computer sends along with one request, or gets as the answer to it, is no longer than this.
pub const LONGEST_REQUEST: usize = 512;
/// The most that [`Desk::poll_heard`] gives in one go.
pub const PIECE: usize = 512;

/// For all that waits in either direction, shared out evenly among the channels.
const POOL: usize = 2048;
/// Two ways for each of the seven numbers that an endpoint can have.
const LANES: usize = 14;
/// The longest packet, and its length before it.
const LONGEST_FRAME: usize = 1 + PACKET;

const _: () = assert!(POOL / LANES >= 2 * LONGEST_FRAME);

/// Between an app, which asks and is told and never waits, and the role that it has at the cable, which waits for the
/// computer. What one side leaves here the other takes.
///
/// Everybody who has a reference to it runs on one executor.
pub struct Desk(RefCell<Table>);

/// What an app hears of the computer.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Heard {
    IsThere(bool),
    IsAsleep(bool),
    /// So many bytes are in the piece. From an endpoint they are one packet.
    Bytes {
        channel: u8,
        length: usize,
    },
    /// There is room again, after a [`send`](Desk::send) that did not take all.
    Room(u8),
    /// The eight bytes as they came, and how many are in the piece that came along.
    Request {
        setup: [u8; 8],
        length: usize,
    },
    Lamps(Lamps),
    Port(u8, Wanted),
}

struct Table {
    pool: [u8; POOL],
    lanes: [Lane; LANES],
    /// Which one is looked at first, so that a busy one does not hide the others.
    turn: usize,
    computer: Computer,
    /// Which time it is that a computer set the device up, and the one that the app heard of.
    visit: u32,
    told: Option<(u32, Computer)>,
    reports: Reports,
    lamps: Option<Lamps>,
    ports: [Option<Wanted>; 2],
    slot: Slot,
    /// What came with the request, and then the answer. Which of them it is says the slot.
    control: [u8; LONGEST_REQUEST],
    app: WakerRegistration,
    role: WakerRegistration,
}

/// The bytes of one channel in one direction, which go round in their part of the pool.
#[derive(Clone, Copy)]
struct Lane {
    channel: u8,
    end: End,
    /// How long a packet is. Then each one has its length in front of it, and otherwise the bytes just follow each other.
    packet: Option<u8>,
    start: usize,
    size: usize,
    first: usize,
    length: usize,
    /// The app heard that there was no room for all.
    is_short: bool,
    /// The last packet was full, so the computer waits for more of it.
    is_open: bool,
}

/// One request of the computer, which waits for its answer before it asks another.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Slot {
    Free,
    Asked {
        setup: [u8; 8],
        length: usize,
    },
    /// The app has it.
    Told,
    /// None when the app does not know it.
    Answered(Option<usize>),
}

/// What was pressed and is not on its way yet.
struct Reports {
    waiting: [Option<Report>; Self::MOST + 2],
    count: usize,
}

impl Default for Desk {
    fn default() -> Self {
        Self::new()
    }
}

impl Desk {
    pub const fn new() -> Self {
        let table = Table {
            pool: [0; _],
            lanes: [Lane::NONE; _],
            turn: 0,
            computer: Computer::Nobody,
            visit: 0,
            told: None,
            reports: Reports::NONE,
            lamps: None,
            ports: [None; 2],
            slot: Slot::Free,
            control: [0; _],
            app: WakerRegistration::new(),
            role: WakerRegistration::new(),
        };
        Self(RefCell::new(table))
    }

    fn change<T>(&self, change: impl FnOnce(&mut Table) -> T) -> T {
        let mut table = self.0.borrow_mut();
        let result = change(&mut table);
        table.app.wake();
        table.role.wake();
        result
    }
}

/// The side of the app.
impl Desk {
    /// Gives this to the computer, and says how much of it there was room for. An endpoint gets it in packets of its own:
    /// the last one is short, and nothing at all is an empty one. None when there is no such channel.
    pub fn send(&self, channel: u8, bytes: &[u8]) -> Option<usize> {
        self.change(|Table { lanes, pool, .. }| {
            let lane = lane(lanes, channel, Way::ToComputer)?;
            let count = lane.put(pool, bytes);
            lane.is_short |= count < bytes.len();
            Some(count)
        })
    }

    pub fn press(&self, report: Report) {
        self.change(|table| table.reports.push(report));
    }

    /// How the last [`Heard::Request`] goes: what the computer asked for, or that it was only told something, or that
    /// nobody knows it. False when it is too long. When the computer does not wait for it any more nothing comes of this.
    pub fn answer(&self, answer: Option<&[u8]>) -> bool {
        let fits = answer.is_none_or(|answer| answer.len() <= LONGEST_REQUEST);
        self.change(|table| {
            if table.slot == Slot::Told && fits {
                for (place, byte) in table.control.iter_mut().zip(answer.unwrap_or_default()) {
                    *place = *byte;
                }
                table.slot = Slot::Answered(answer.map(<[u8]>::len));
            }
        });
        fits
    }

    /// What the app hears next. It is told one after the other, and everything that came before somebody left comes before
    /// that.
    pub fn poll_heard(&self, cx: &mut Context<'_>, piece: &mut [u8; PIECE]) -> Poll<Heard> {
        let mut table = self.0.borrow_mut();
        match table.heard(piece) {
            Some(heard) => Poll::Ready(heard),
            None => {
                table.app.register(cx.waker());
                Poll::Pending
            }
        }
    }
}

impl Table {
    fn heard(&mut self, piece: &mut [u8; PIECE]) -> Option<Heard> {
        match self.told {
            None if self.computer != Computer::Nobody => {
                self.told = Some((self.visit, Computer::Here));
                return Some(Heard::IsThere(true));
            }
            // Another one came, or the same again, and all that waits is of that one.
            Some((visit, _)) if visit != self.visit => {
                self.told = None;
                return Some(Heard::IsThere(false));
            }
            _ => {}
        }
        if let Slot::Asked { setup, length } = self.slot {
            self.slot = Slot::Told;
            for (place, byte) in piece.iter_mut().zip(&self.control).take(length) {
                *place = *byte;
            }
            return Some(Heard::Request { setup, length });
        }
        if let Some(lamps) = self.lamps.take() {
            return Some(Heard::Lamps(lamps));
        }
        if let Some((channel, wanted)) = (0..).zip(&mut self.ports).find_map(|(at, port)| Some((at, port.take()?))) {
            return Some(Heard::Port(channel, wanted));
        }
        for turn in self.turn..self.turn + LANES {
            let Some(lane) = self.lanes.get_mut(turn % LANES) else { continue };
            if !lane.end.is_to_computer()
                && let Some(length) = lane.take(&self.pool, piece)
            {
                self.turn = (turn + 1) % LANES;
                // The role may wait for the room.
                self.role.wake();
                return Some(Heard::Bytes { channel: lane.channel, length });
            }
        }
        if let Some(lane) = self.lanes.iter_mut().find(|lane| lane.is_short && lane.free() >= lane.size / 2) {
            lane.is_short = false;
            return Some(Heard::Room(lane.channel));
        }
        let (visit, told) = self.told?;
        if told == self.computer {
            return None;
        }
        self.told = (self.computer != Computer::Nobody).then_some((visit, self.computer));
        Some(match self.computer {
            Computer::Nobody => Heard::IsThere(false),
            Computer::Here => Heard::IsAsleep(false),
            Computer::Asleep => Heard::IsAsleep(true),
        })
    }
}

/// What else a role does each time.
type Look<'l> = &'l mut dyn FnMut(&mut Table, &mut Context<'_>);

/// The side of the role. All of it is in one task.
impl Desk {
    /// These are the channels from now on, and nothing waits on them. A packet has its length.
    pub(crate) fn lay_out(&self, channels: impl Iterator<Item = (u8, End, Option<u8>)> + Clone) {
        self.change(|table| {
            table.lanes = [Lane::NONE; _];
            let size = POOL / channels.clone().count().max(1);
            let starts = (0..).step_by(size);
            for ((lane, start), (channel, end, packet)) in table.lanes.iter_mut().zip(starts).zip(channels) {
                *lane = Lane { channel, end, packet, start, size, ..Lane::NONE };
            }
        });
    }

    /// Moves what waits on the channels for as long as it runs.
    pub(crate) async fn serve_channels(&self, line: &Line<'_>) -> ! {
        self.serve(line, &mut |_, _| {}).await
    }

    /// The same, and it tells the app how the computer is. `look` is for what else the computer says, and gets every
    /// change of it.
    async fn serve(&self, line: &Line<'_>, look: Look<'_>) -> ! {
        let _end = Leaves(self);
        poll_fn(|cx| self.move_all(cx, line, look)).await
    }

    fn move_all(&self, cx: &mut Context<'_>, line: &Line<'_>, look: Look<'_>) -> Poll<!> {
        line.hears_news(cx);
        let table = &mut *self.0.borrow_mut();
        table.role.register(cx.waker());
        // All that waits for a computer goes with it when another one comes.
        let mut has_news = table.meet(line);
        look(table, cx);
        for lane in &mut table.lanes {
            while line.computer() != Computer::Nobody && lane.goes_on(&mut table.pool, line.wires, cx) {
                has_news = true;
            }
        }
        if has_news {
            table.app.wake();
        }
        Poll::Pending
    }

    /// The device is a keyboard, a mouse and media keys for as long as this runs, with what the app presses.
    pub async fn serve_keyboard(&self, keyboard: &mut Keyboard<'_>) -> ! {
        self.lay_out([].into_iter());
        let mut known = None;
        self.serve(keyboard.line(), &mut |table, cx| {
            let lamps = keyboard.lamps();
            if lamps != known {
                known = lamps;
                table.lamps = lamps;
                table.app.wake();
            }
            while let Some(report) = table.reports.first()
                && keyboard.poll_press(cx, report).is_ready()
            {
                table.reports.drop_first();
            }
        })
        .await
    }

    /// The ports of the app are these, for as long as this runs. The channels are their places in it.
    pub async fn serve_ports(&self, ports: &mut [Serial<'_>]) -> ! {
        let Some(line) = ports.first().map(|port| port.signals.line()) else { core::future::pending().await };
        let ends = ports.iter().map(Serial::ends);
        self.lay_out((0..).zip(ends).flat_map(|(channel, ends)| ends.map(|end| (channel, end, None))));
        let mut known = [None; 2];
        self.serve(line, &mut |table, _| {
            for ((known, port), news) in known.iter_mut().zip(&*ports).zip(&mut table.ports) {
                let wanted = Some(port.signals.wanted());
                if known.is_some() && *known != wanted {
                    *news = wanted;
                    table.app.wake();
                }
                *known = wanted;
            }
        })
        .await
    }
}

/// The side of the device, for what only the app knows.
impl Desk {
    /// This came along with a request, and goes there. It has to fit.
    pub(crate) fn hear_request(&self, at: usize, bytes: &[u8]) {
        let mut table = self.0.borrow_mut();
        if let Some(room) = table.control.get_mut(at..at + bytes.len()) {
            room.copy_from_slice(bytes);
        }
    }

    /// Asks the app this, with so much of what [came along](Self::hear_request).
    pub(crate) fn ask(&self, setup: [u8; 8], length: usize) {
        self.change(|table| table.slot = Slot::Asked { setup, length });
    }

    /// How long the answer is. None is that the app does not know what this is.
    pub(crate) fn poll_answer(&self, cx: &mut Context<'_>) -> Poll<Option<usize>> {
        let mut table = self.0.borrow_mut();
        if let Slot::Answered(length) = table.slot {
            return Poll::Ready(length);
        }
        table.role.register(cx.waker());
        Poll::Pending
    }

    /// The answer from there on, as much as there is room for, and how long all of it is.
    pub(crate) fn read_answer(&self, from: usize, room: &mut [u8]) -> usize {
        let table = self.0.borrow();
        for (place, byte) in room.iter_mut().zip(table.control.iter().skip(from)) {
            *place = *byte;
        }
        if let Slot::Answered(Some(length)) = table.slot { length } else { 0 }
    }

    /// The computer does not wait for it any more.
    pub(crate) fn forget_request(&self) {
        self.0.borrow_mut().slot = Slot::Free;
    }
}

impl Table {
    /// Whether the computer is another than it was, or otherwise.
    fn meet(&mut self, line: &Line<'_>) -> bool {
        let (visit, computer) = (line.visit(), line.computer());
        if (visit, computer) == (self.visit, self.computer) {
            return false;
        }
        if computer != Computer::Nobody && self.visit != visit {
            self.starts_over();
            self.visit = visit;
        }
        self.computer = computer;
        true
    }

    fn starts_over(&mut self) {
        for lane in &mut self.lanes {
            (lane.first, lane.length, lane.is_short, lane.is_open) = (0, 0, false, false);
        }
        self.reports = Reports::NONE;
        self.lamps = None;
        self.ports = [None; 2];
    }
}

/// The role is over, wherever it was.
struct Leaves<'d>(&'d Desk);

impl Drop for Leaves<'_> {
    fn drop(&mut self) {
        self.0.change(|table| {
            table.computer = Computer::Nobody;
            table.slot = Slot::Free;
        });
    }
}

fn lane(lanes: &mut [Lane; LANES], channel: u8, way: Way) -> Option<&mut Lane> {
    let is_it = |lane: &Lane| (lane.channel, lane.end.is_to_computer()) == (channel, way == Way::ToComputer);
    lanes.iter_mut().find(|lane| lane.size > 0 && is_it(lane))
}

impl Lane {
    const NONE: Self = Self {
        channel: 0,
        end: End::to_computer(0),
        packet: None,
        start: 0,
        size: 0,
        first: 0,
        length: 0,
        is_short: false,
        is_open: false,
    };

    const fn free(&self) -> usize {
        self.size - self.length
    }

    /// As much as there is room for: whole packets, or any number of bytes.
    fn put(&mut self, pool: &mut [u8; POOL], bytes: &[u8]) -> usize {
        let Some(size) = self.packet else {
            let count = bytes.len().min(self.free());
            self.push(pool, &bytes[..count]);
            return count;
        };
        if bytes.is_empty() && self.free() > 0 {
            self.push(pool, &[0]);
        }
        let mut count = 0;
        for packet in bytes.chunks(size.into()) {
            if self.free() <= packet.len() {
                break;
            }
            self.push(pool, &[packet.len() as u8]);
            self.push(pool, packet);
            count += packet.len();
        }
        count
    }

    /// Moves one packet between this and its endpoint, if both are ready.
    fn goes_on(&mut self, pool: &mut [u8; POOL], wires: &dyn Wires, cx: &mut Context<'_>) -> bool {
        let mut packet = [0; PACKET];
        if self.size == 0 {
            return false;
        }
        if !self.end.is_to_computer() {
            if self.free() <= self.packet.unwrap_or(PACKET as u8).into() {
                return false;
            }
            let Poll::Ready(Ok(length)) = wires.poll_read(cx, self.end, &mut packet) else { return false };
            self.put(pool, packet.get(..length).unwrap_or(&packet));
            return true;
        }
        // It stays here until the endpoint has it.
        let mut after = *self;
        let length = match after.take(pool, &mut packet) {
            Some(length) => length,
            // What a port says has no ends of its own, and the computer has to hear that this was all.
            None if self.is_open => 0,
            None => return false,
        };
        let Poll::Ready(Ok(())) = wires.poll_write(cx, self.end, &packet[..length]) else { return false };
        after.is_open = self.packet.is_none() && length == PACKET;
        *self = after;
        true
    }

    /// One packet, or as many bytes as there are. None when nothing waits.
    fn take(&mut self, pool: &[u8; POOL], into: &mut [u8]) -> Option<usize> {
        if self.length == 0 {
            return None;
        }
        if self.packet.is_none() {
            return Some(self.pop(pool, into));
        }
        let mut length = [0];
        self.pop(pool, &mut length);
        let length = usize::from(length[0]).min(into.len());
        Some(self.pop(pool, &mut into[..length]))
    }

    /// There has to be room for it.
    fn push(&mut self, pool: &mut [u8; POOL], bytes: &[u8]) {
        for byte in bytes {
            if let Some(place) = pool.get_mut(self.start + (self.first + self.length) % self.size) {
                *place = *byte;
            }
            self.length += 1;
        }
    }

    fn pop(&mut self, pool: &[u8; POOL], into: &mut [u8]) -> usize {
        let count = into.len().min(self.length);
        for place in into.iter_mut().take(count) {
            *place = pool.get(self.start + self.first).copied().unwrap_or_default();
            self.first = (self.first + 1) % self.size;
            self.length -= 1;
        }
        count
    }
}

impl Reports {
    /// From then on the last one of its kind is replaced, so what a key does last always gets there. There are three
    /// kinds, so the other two always have a place.
    const MOST: usize = 16;
    const NONE: Self = Self { waiting: [None; _], count: 0 };

    fn push(&mut self, report: Report) {
        let is_same = |other: &Option<Report>| other.is_some_and(|other| discriminant(&other) == discriminant(&report));
        let last = self.waiting.iter().rposition(is_same).filter(|_| self.count >= Self::MOST);
        let at = last.unwrap_or(self.count);
        if let Some(room) = self.waiting.get_mut(at) {
            *room = Some(report);
            self.count = self.count.max(at + 1);
        }
    }

    const fn first(&self) -> Option<Report> {
        self.waiting[0]
    }

    fn drop_first(&mut self) {
        self.waiting.copy_within(1.., 0);
        self.waiting[Self::MOST + 1] = None;
        self.count = self.count.saturating_sub(1);
    }
}
