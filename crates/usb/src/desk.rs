// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::RefCell,
    future::poll_fn,
    mem::discriminant,
    task::{Context, Poll},
};

use embassy_futures::join::join;
use embassy_sync::waitqueue::WakerRegistration;
use embassy_usb::driver::Driver;
use oxiflipper_hid::{Lamps, Report};
use oxiflipper_kit::Way;

use crate::{Computer, Keyboard, Line, Serial, Unsent, Wanted};

/// What a computer sends along with one request, or gets as the answer to it, is no longer than this.
pub const LONGEST_REQUEST: usize = 512;
/// The most that [`Desk::poll_heard`] gives in one go.
pub const PIECE: usize = 512;

/// For all that waits in either direction, shared out evenly among the channels.
const POOL: usize = 2048;
/// Two ways for each of the seven numbers that an endpoint can have.
const LANES: usize = 14;
/// The longest packet, and its length before it.
const LONGEST_FRAME: usize = 1 + 64;
/// What goes to a port in one go. After each the computer gets an empty packet when the last one was full.
const RUN: usize = 128;

const _: () = assert!(POOL / LANES >= 2 * LONGEST_FRAME);

/// Between an app, which asks and is told and never waits, and the role that it has at the cable, which waits for the
/// computer. What one side leaves here the other takes.
///
/// Everybody who has a reference to it runs on one executor.
pub struct Desk {
    table: RefCell<Table>,
    /// What came with the request, and then the answer. Whose it is says [`Slot`].
    control: RefCell<[u8; LONGEST_REQUEST]>,
}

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
    app: WakerRegistration,
    role: WakerRegistration,
}

/// The bytes of one channel in one direction, which go round in their part of the pool.
#[derive(Clone, Copy)]
struct Lane {
    channel: u8,
    way: Way,
    /// How long a packet is. Then each one has its length in front of it, and otherwise the bytes just follow each other.
    packet: Option<u8>,
    start: usize,
    size: usize,
    first: usize,
    length: usize,
    /// The app heard that there was no room for all.
    is_short: bool,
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
            app: WakerRegistration::new(),
            role: WakerRegistration::new(),
        };
        Self { table: RefCell::new(table), control: RefCell::new([0; _]) }
    }

    fn change<T>(&self, change: impl FnOnce(&mut Table) -> T) -> T {
        let mut table = self.table.borrow_mut();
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
        let answer = answer.map(|bytes| (bytes, self.control.try_borrow_mut()));
        let length = match answer {
            None => None,
            Some((bytes, Ok(mut room))) => {
                let Some(room) = room.get_mut(..bytes.len()) else { return false };
                if self.table.borrow().slot == Slot::Told {
                    room.copy_from_slice(bytes);
                }
                Some(bytes.len())
            }
            // The one before it is still on its way, so the app has none to answer.
            Some((_, Err(_))) => return true,
        };
        self.change(|table| {
            if table.slot == Slot::Told {
                table.slot = Slot::Answered(length);
            }
        });
        true
    }

    /// What the app hears next. It is told one after the other, and everything that came before somebody left comes before
    /// that.
    pub fn poll_heard(&self, cx: &mut Context<'_>, piece: &mut [u8; PIECE]) -> Poll<Heard> {
        let mut table = self.table.borrow_mut();
        match table.heard(&self.control, piece) {
            Some(heard) => Poll::Ready(heard),
            None => {
                table.app.register(cx.waker());
                Poll::Pending
            }
        }
    }
}

impl Table {
    fn heard(&mut self, control: &RefCell<[u8; LONGEST_REQUEST]>, piece: &mut [u8; PIECE]) -> Option<Heard> {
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
            let sent = control.try_borrow().ok();
            for (place, byte) in piece.iter_mut().zip(sent.iter().flat_map(|sent| &sent[..])).take(length) {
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
            if lane.way == Way::FromComputer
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

/// The side of the role.
impl Desk {
    /// These are the channels from now on, and nothing waits on them. A packet has its length.
    pub(crate) fn lay_out(&self, channels: impl Iterator<Item = (u8, Way, Option<u8>)> + Clone) {
        self.change(|table| {
            table.lanes = [Lane::NONE; _];
            let size = POOL / channels.clone().count().max(1);
            let starts = (0..).step_by(size);
            for ((lane, start), (channel, way, packet)) in table.lanes.iter_mut().zip(starts).zip(channels) {
                *lane = Lane { channel, way, packet, start, size, ..Lane::NONE };
            }
        });
    }

    /// Says how the computer is for as long as it runs. It has to run before whatever else moves something here, because
    /// all that waits for a computer goes with it when another one comes.
    pub(crate) async fn watch(&self, line: &Line) -> ! {
        let _end = Leaves(self);
        let mut known = None;
        loop {
            let now = line.until(|| Some((line.visit(), line.computer())).filter(|now| Some(*now) != known)).await;
            known = Some(now);
            self.change(|table| {
                let (visit, computer) = now;
                if computer != Computer::Nobody && table.visit != visit {
                    table.starts_over();
                    table.visit = visit;
                }
                table.computer = computer;
            });
        }
    }

    pub(crate) async fn until<T>(&self, mut look: impl FnMut(&mut Lanes<'_>) -> Option<T>) -> T {
        poll_fn(|cx| {
            let table = &mut *self.table.borrow_mut();
            if let Some(found) = look(&mut Lanes { lanes: &mut table.lanes, pool: &mut table.pool }) {
                table.app.wake();
                return Poll::Ready(found);
            }
            table.role.register(cx.waker());
            Poll::Pending
        })
        .await
    }

    async fn report(&self) -> Report {
        poll_fn(|cx| {
            let mut table = self.table.borrow_mut();
            if let Some(report) = table.reports.first() {
                table.reports.drop_first();
                return Poll::Ready(report);
            }
            table.role.register(cx.waker());
            Poll::Pending
        })
        .await
    }

    /// Something came on this channel, which [has room](Lanes::has_room) for it.
    pub(crate) fn put(&self, channel: u8, bytes: &[u8]) {
        self.change(|table| table.lanes().put(channel, bytes));
    }

    /// Reads what comes along with a request. None when that is too long, or did not come.
    #[expect(clippy::await_holding_refcell_ref, reason = "an app only looks at it once it was asked")]
    pub(crate) async fn hear_request(
        &self,
        length: usize,
        read: impl AsyncFnOnce(&mut [u8]) -> Option<usize>,
    ) -> Option<usize> {
        let mut room = self.control.try_borrow_mut().ok()?;
        read(room.get_mut(..length)?).await
    }

    /// Asks the app this, with so much of what [came along](Self::hear_request).
    pub(crate) fn ask(&self, setup: [u8; 8], length: usize) -> Question<'_> {
        self.change(|table| table.slot = Slot::Asked { setup, length });
        Question(self)
    }

    /// Sends the start of what the app answered.
    #[expect(clippy::await_holding_refcell_ref, reason = "an app that answered has nothing more to say")]
    pub(crate) async fn give_answer(&self, length: usize, write: impl AsyncFnOnce(&[u8])) {
        if let Ok(answer) = self.control.try_borrow() {
            write(answer.get(..length).unwrap_or_default()).await;
        }
    }

    /// The device is a keyboard, a mouse and media keys for as long as this runs, with what the app presses.
    pub async fn serve_keyboard<'d, D: Driver<'d>>(&self, keyboard: &mut Keyboard<'d, D>) -> ! {
        self.lay_out([].into_iter());
        let line = keyboard.line();
        let signals = keyboard.lights();
        let typing = async {
            let mut known = Lamps::default();
            let lamps = async {
                loop {
                    known = signals.other_than(known).await;
                    self.change(|table| table.lamps = Some(known));
                }
            };
            let pressing = async {
                loop {
                    let report = self.report().await;
                    // What is pressed wakes a computer that lets it. One that does not never hears of it.
                    if line.computer() == Computer::Asleep && keyboard.wake().await.is_ok() {
                        let visit = line.visit();
                        line.here().await;
                        if line.visit() != visit {
                            continue;
                        }
                    }
                    // A setup screen knows only keys, and when nobody is there nobody hears it.
                    let (Ok(()) | Err(Unsent::Gone | Unsent::OnlyKeys)) = keyboard.send(report).await;
                }
            };
            join(lamps, pressing).await
        };
        join(self.watch(line), typing).await.0
    }

    /// The ports of the app are these, for as long as this runs. The channels are their places in it.
    pub async fn serve_ports<'d, D: Driver<'d>, const PORTS: usize>(&self, ports: &mut [Serial<'d, D>; PORTS]) -> ! {
        let ways = [Way::FromComputer, Way::ToComputer];
        self.lay_out((0..PORTS as u8).flat_map(move |port| ways.map(|way| (port, way, None))));
        let Some(line) = ports.first().map(|port| port.signals.line()) else { core::future::pending().await };
        let mut channel = 0..;
        let serving = ports.each_mut().map(|port| self.serve_port(channel.next().unwrap_or_default(), port));
        join(self.watch(line), embassy_futures::join::join_array(serving)).await.0
    }

    async fn serve_port<'d, D: Driver<'d>>(&self, channel: u8, port: &mut Serial<'d, D>) {
        let Serial { reader, writer, signals } = port;
        let line = signals.line();
        let from_computer = async {
            let mut packet = [0; _];
            loop {
                line.here().await;
                self.until(|lanes| lanes.has_room(channel, packet.len())).await;
                if let Ok(length) = reader.read(&mut packet).await {
                    self.put(channel, &packet[..length]);
                }
            }
        };
        let to_computer = async {
            let mut bytes = [0; RUN];
            loop {
                line.here().await;
                let length = self.until(|lanes| lanes.take(channel, &mut bytes)).await;
                // What did not get there was for one who is gone.
                _ = writer.write(&bytes[..length]).await;
            }
        };
        let set = async {
            let mut known = signals.wanted();
            loop {
                known = signals.other_than(known).await;
                self.change(|table| table.ports.get_mut(usize::from(channel)).map(|port| *port = Some(known)));
            }
        };
        let _: ((), (), ()) = embassy_futures::join::join3(from_computer, to_computer, set).await;
    }
}

/// The channels, for the role.
pub(crate) struct Lanes<'t> {
    lanes: &'t mut [Lane; LANES],
    pool: &'t mut [u8; POOL],
}

impl Lanes<'_> {
    pub fn has_room(&mut self, channel: u8, length: usize) -> Option<()> {
        lane(self.lanes, channel, Way::FromComputer).filter(|lane| lane.free() > length).map(|_| ())
    }

    pub fn put(&mut self, channel: u8, bytes: &[u8]) {
        if let Some(lane) = lane(self.lanes, channel, Way::FromComputer) {
            lane.put(self.pool, bytes);
        }
    }

    pub fn take(&mut self, channel: u8, into: &mut [u8]) -> Option<usize> {
        lane(self.lanes, channel, Way::ToComputer)?.take(self.pool, into)
    }
}

impl Table {
    const fn lanes(&mut self) -> Lanes<'_> {
        Lanes { lanes: &mut self.lanes, pool: &mut self.pool }
    }

    fn starts_over(&mut self) {
        for lane in &mut self.lanes {
            (lane.first, lane.length, lane.is_short) = (0, 0, false);
        }
        self.reports = Reports::NONE;
        self.lamps = None;
        self.ports = [None; 2];
    }
}

/// A request that the app has, until this is dropped.
pub(crate) struct Question<'d>(&'d Desk);

impl Question<'_> {
    /// How long the answer is. None is that the app does not know what this is.
    pub async fn answered(&self) -> Option<usize> {
        poll_fn(|cx| {
            let mut table = self.0.table.borrow_mut();
            if let Slot::Answered(length) = table.slot {
                return Poll::Ready(length);
            }
            table.role.register(cx.waker());
            Poll::Pending
        })
        .await
    }
}

impl Drop for Question<'_> {
    fn drop(&mut self) {
        self.0.table.borrow_mut().slot = Slot::Free;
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
    lanes.iter_mut().find(|lane| lane.size > 0 && (lane.channel, lane.way) == (channel, way))
}

impl Lane {
    const NONE: Self = Self {
        channel: 0,
        way: Way::ToComputer,
        packet: None,
        start: 0,
        size: 0,
        first: 0,
        length: 0,
        is_short: false,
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
