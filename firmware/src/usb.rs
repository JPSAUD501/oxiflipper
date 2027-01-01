// SPDX-License-Identifier: GPL-3.0-only

//! The wires of the cable. What the device can be on them is in `oxiflipper-usb`, and who gets them is up to
//! `platform/cable.rs`.
//!
//! The chip has eight endpoints, and 1 KB of memory for their packets that it shares with us. Where each packet lies says a
//! table at the start of that memory. How the registers want to be written comes from the reference manual (RM0434), and
//! from the driver of Embassy, which this follows.

use core::{
    cell::Cell,
    future::poll_fn,
    pin::{Pin, pin},
    sync::atomic::{AtomicU8, Ordering},
    task::{Context, Poll, ready},
};

use cortex_m::interrupt::free;
use embassy_futures::select::{Either3, select, select3};
use embassy_stm32::{
    Peri, interrupt,
    interrupt::InterruptExt,
    pac::{
        GPIOA, PWR, USB as REGISTERS, USBRAM,
        gpio::vals::{Moder, Ospeedr},
        usb::{
            regs::{Daddr, Epr, Istr},
            vals::{EpType, Stat},
        },
    },
    peripherals::{PA11, PA12, USB},
    rcc,
};
use embassy_sync::waitqueue::AtomicWaker;
use embassy_time::{Instant, Timer};
use oxiflipper_usb::{
    CONTROL_PACKET, Control, Device, End, Event, GAP, Gone, Guest, Kind, LAST_WORDS, Role as Plays, Room, Serial,
    SerialState, Users,
};

use crate::{
    sleep,
    turns::{Rest, Turns, reset_shared},
};

/// The wires. Only the owner has a turn, and everybody else is one of the [`Users`].
pub type Cable = Turns<Wires>;

/// What a role is played with.
pub struct Stage<'s, Role: Copy> {
    pub wires: &'s Wires,
    pub users: &'s Users<Role>,
}

pub struct Wires {
    port: Peri<'static, USB>,
    _pins: (Peri<'static, PA11>, Peri<'static, PA12>),
    /// Since when the computer sees nothing. None while it may see something.
    quiet_since: Cell<Option<Instant>>,
    /// The first byte of the memory for packets that nobody has.
    free: Cell<u16>,
    ends: [Cell<Shape>; ENDS],
}

/// What a number is for, in both of its ways.
#[derive(Clone, Copy)]
struct Shape {
    register: Epr,
    to_computer: bool,
    from_computer: bool,
}

impl Shape {
    const NONE: Self = Self { register: Epr(0), to_computer: false, from_computer: false };
}

const ENDS: usize = 8;
/// The size of that memory, and of the table.
const MEMORY: u16 = 1024;
const TABLE: u16 = ENDS as u16 * 8;
/// Where the packets of the control channel are, which comes first.
const CONTROL: u16 = TABLE;

/// Whoever has the cable is one task.
static WAKER: AtomicWaker = AtomicWaker::new();

/// What happened since that task looked.
static NEWS: AtomicU8 = AtomicU8::new(0);
const AWAKE: u8 = 1;
const RESET: u8 = 1 << 1;
const ASLEEP: u8 = 1 << 2;
const SETUP: u8 = 1 << 3;
const CAME: u8 = 1 << 4;
const TAKEN: u8 = 1 << 5;
const OF_CONTROL: u8 = SETUP | CAME | TAKEN;

/// Of each endpoint with two places: whether the place that is ours holds a packet, which is one that the chip did not get
/// yet, or one that nobody read. It changes only with the interrupts off.
static FULL: AtomicU8 = AtomicU8::new(0);

/// It says of everything that it happened only after the register is ready for the next.
#[interrupt]
fn USB_LP() {
    let what = REGISTERS.istr().read();
    // Each is taken back by a 0.
    let forget = |one: fn(&mut Istr, bool)| {
        let mut all = Istr(!0);
        one(&mut all, false);
        REGISTERS.istr().write_value(all);
    };
    if what.susp() {
        // With both at once the chip would wake at once. The first works after two bits of the cable.
        REGISTERS.cntr().modify(|w| w.set_fsusp(true));
        cortex_m::asm::delay(MICROSECOND);
        REGISTERS.cntr().modify(|w| w.set_lpmode(true));
        forget(Istr::set_susp);
        NEWS.fetch_or(ASLEEP, Ordering::Relaxed);
    }
    if what.wkup() {
        REGISTERS.cntr().modify(|w| {
            w.set_fsusp(false);
            w.set_lpmode(false);
        });
        forget(Istr::set_wkup);
        NEWS.fetch_and(!ASLEEP, Ordering::Relaxed);
        NEWS.fetch_or(AWAKE, Ordering::Relaxed);
    }
    if what.reset() {
        forget(Istr::set_reset);
        // What was before it counts no more.
        NEWS.store(RESET, Ordering::Relaxed);
    }
    if what.ctr() {
        let index = usize::from(what.ep_id());
        let end = REGISTERS.epr(index).read();
        let mut seen = untouched(end);
        seen.set_ctr_rx(!end.ctr_rx());
        seen.set_ctr_tx(!end.ctr_tx());
        REGISTERS.epr(index).write_value(seen);
        if index == 0 {
            if end.ctr_rx() && end.setup() {
                NEWS.fetch_and(!OF_CONTROL, Ordering::Relaxed);
                NEWS.fetch_or(SETUP, Ordering::Relaxed);
            } else {
                let news = if end.ctr_rx() { CAME } else { 0 } | if end.ctr_tx() { TAKEN } else { 0 };
                NEWS.fetch_or(news, Ordering::Relaxed);
            }
        } else if has_two_places(end) {
            pass_on(index, end.ctr_tx());
        }
    }
    WAKER.wake();
}

/// At 64 MHz, and longer on a slower clock.
const MICROSECOND: u32 = 64;

/// Writing this changes nothing: some bits are cleared by a 0, and others turned over by a 1.
fn untouched(mut end: Epr) -> Epr {
    end.set_ctr_rx(true);
    end.set_ctr_tx(true);
    end.set_dtog_rx(false);
    end.set_dtog_tx(false);
    end.set_stat_rx(Stat::from_bits(0));
    end.set_stat_tx(Stat::from_bits(0));
    end
}

fn has_two_places(end: Epr) -> bool {
    end.ep_type() == EpType::Bulk && end.ep_kind()
}

/// One way of an endpoint: how it answers, which of its two packets the next is, and which place is ours when it has two.
/// Such a one has only one way, and for the last it uses the bit of the other.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Half {
    answers: Stat,
    turn: bool,
    ours: bool,
}

impl Half {
    fn of(end: Epr, is_to_computer: bool) -> Self {
        if is_to_computer {
            Self { answers: end.stat_tx(), turn: end.dtog_tx(), ours: end.dtog_rx() }
        } else {
            Self { answers: end.stat_rx(), turn: end.dtog_rx(), ours: end.dtog_tx() }
        }
    }
}

/// Only for a half that the chip leaves alone, or what it does in between turns a bit over the wrong way. That is one that
/// does not answer with [`Stat::Valid`], or one of two places that is [waiting](pass_on).
fn change(index: usize, is_to_computer: bool, to: impl Fn(Half) -> Half) {
    let register = REGISTERS.epr(index);
    let end = register.read();
    let is = Half::of(end, is_to_computer);
    let wanted = to(is);
    let answers = Stat::from_bits(is.answers.to_bits() ^ wanted.answers.to_bits());
    let (turn, ours) = (is.turn != wanted.turn, is.ours != wanted.ours);
    let mut next = untouched(end);
    if is_to_computer {
        next.set_stat_tx(answers);
        next.set_dtog_tx(turn);
        next.set_dtog_rx(ours);
    } else {
        next.set_stat_rx(answers);
        next.set_dtog_rx(turn);
        next.set_dtog_tx(ours);
    }
    register.write_value(next);
}

/// What was on its way may still get there, and then this has to ask again.
fn turn_off(index: usize, is_to_computer: bool) {
    while Half::of(REGISTERS.epr(index).read(), is_to_computer).answers != Stat::Disabled {
        change(index, is_to_computer, |half| Half { answers: Stat::Disabled, ..half });
    }
}

/// The chip said that it waits, and now it goes on.
fn go_on(index: usize, is_to_computer: bool) {
    change(index, is_to_computer, |half| match half.answers {
        Stat::Nak => Half { answers: Stat::Valid, ..half },
        _ => half,
    });
}

/// Of an endpoint with two places: gives ours to the chip and takes the other, if the chip is done with that and ours is
/// ready for it. Only with the interrupts off.
///
/// The chip has the place that `turn` says, and waits while that is ours too. So ours may not change before the chip is
/// done, or it would look as if it was.
fn pass_on(index: usize, is_to_computer: bool) {
    let bit = 1 << index;
    let is_full = FULL.load(Ordering::Relaxed) & bit != 0;
    let half = Half::of(REGISTERS.epr(index).read(), is_to_computer);
    if half.turn != half.ours || is_full != is_to_computer {
        return;
    }
    change(index, is_to_computer, |now| Half { ours: !half.ours, ..now });
    FULL.fetch_xor(bit, Ordering::Relaxed);
    // It waits also when it was just turned on, and after the first packet.
    go_on(index, is_to_computer);
}

/// How one that is on answers while nothing waits: what goes to the computer is not there, and what comes has a place.
fn at_rest(is_to_computer: bool) -> Stat {
    if is_to_computer { Stat::Nak } else { Stat::Valid }
}

/// The table has for each place where it is, and how long the packet is. The first place of a number is also the only one
/// of what goes to the computer, and the second the only one of what comes.
fn place_at(index: usize, second: bool) -> usize {
    index * 4 + usize::from(second) * 2
}

fn put_packet(index: usize, second: bool, packet: &[u8]) {
    let at = place_at(index, second);
    let start = usize::from(USBRAM.mem(at).read() / 2);
    for (place, pair) in (start..).zip(packet.chunks(2)) {
        let pair = [pair[0], pair.get(1).copied().unwrap_or_default()];
        USBRAM.mem(place).write_value(u16::from_le_bytes(pair));
    }
    USBRAM.mem(at + 1).write_value(packet.len() as u16);
}

/// As much as there is room for, and how long it is.
fn take_packet(index: usize, second: bool, room: &mut [u8]) -> usize {
    let at = place_at(index, second);
    let start = usize::from(USBRAM.mem(at).read() / 2);
    let length = usize::from(USBRAM.mem(at + 1).read() & 0x3FF);
    for (place, pair) in (start..).zip(room[..].chunks_mut(2)).take(length.div_ceil(2)) {
        for (to, byte) in pair.iter_mut().zip(USBRAM.mem(place).read().to_le_bytes()) {
            *to = byte;
        }
    }
    length
}

/// How the chip wants to know the size of a place: in pairs of bytes, and from 64 on in groups of 32 bytes.
const fn room_for(size: u16) -> u16 {
    if size > 60 { (size.div_ceil(32) - 1) << 10 | 0x8000 } else { size.div_ceil(2) << 10 }
}

impl Wires {
    pub fn new(port: Peri<'static, USB>, minus: Peri<'static, PA11>, plus: Peri<'static, PA12>) -> Self {
        Self {
            port,
            _pins: (minus, plus),
            quiet_since: Cell::new(Some(Instant::now())),
            free: Cell::new(0),
            ends: [const { Cell::new(Shape::NONE) }; _],
        }
    }

    /// When the computer may see the next role.
    pub fn free_at(&self) -> Instant {
        self.quiet_since.get().unwrap_or_else(Instant::now) + GAP
    }

    /// From then on it answers like this, and what it held is gone.
    fn empty(&self, index: usize, is_to_computer: bool, answers: Stat) {
        free(|_| {
            turn_off(index, is_to_computer);
            let has_two = has_two_places(REGISTERS.epr(index).read());
            change(index, is_to_computer, |half| {
                let ours = if has_two { !is_to_computer } else { half.ours };
                Half { answers, turn: false, ours }
            });
            FULL.fetch_and(!(1 << index), Ordering::Relaxed);
        });
    }

    /// Nothing when a new request came, because what this is for is over. The chip has both ways wait then.
    fn answer_control(&self, says: Stat, hears: Stat, is_end: bool) {
        free(|_| {
            let end = REGISTERS.epr(0).read();
            if end.ctr_rx() && end.setup() || NEWS.load(Ordering::Relaxed) & (SETUP | RESET) != 0 {
                return;
            }
            let mut next = untouched(end);
            // Then only an empty packet counts as the end.
            next.set_ep_kind(is_end);
            next.set_stat_tx(Stat::from_bits(end.stat_tx().to_bits() ^ says.to_bits()));
            next.set_stat_rx(Stat::from_bits(end.stat_rx().to_bits() ^ hears.to_bits()));
            REGISTERS.epr(0).write_value(next);
        });
    }

    /// The computer starts over, and the chip has forgotten all of its endpoints.
    fn start_over(&self) {
        let mut address = Daddr(0);
        address.set_ef(true);
        REGISTERS.daddr().write_value(address);
        let now = REGISTERS.epr(0).read();
        let mut control = untouched(Epr(0));
        control.set_ep_type(EpType::Control);
        control.set_stat_rx(Stat::from_bits(now.stat_rx().to_bits() ^ Stat::Nak.to_bits()));
        control.set_stat_tx(Stat::from_bits(now.stat_tx().to_bits() ^ Stat::Nak.to_bits()));
        REGISTERS.epr(0).write_value(control);
        for (index, shape) in self.ends.iter().enumerate().skip(1) {
            REGISTERS.epr(index).write_value(shape.get().register);
        }
    }

    /// Ready when a place is ours: one with a packet that came, or a free one for the next that goes.
    fn poll_place(&self, cx: &mut Context<'_>, end: End) -> Poll<Result<Place, Gone>> {
        WAKER.register(cx.waker());
        let (index, is_to_computer) = (end.number(), end.is_to_computer());
        // First, because an interrupt gives another place only when this says that ours is done with.
        let is_full = FULL.load(Ordering::Acquire) & 1 << index != 0;
        let register = REGISTERS.epr(index).read();
        let half = Half::of(register, is_to_computer);
        let has_two = has_two_places(register);
        match half.answers {
            Stat::Disabled => Poll::Ready(Err(Gone)),
            Stat::Nak if !has_two => {
                Poll::Ready(Ok(Place { index, is_second: !is_to_computer, has_two, is_last: true }))
            }
            Stat::Nak | Stat::Valid if has_two && is_full != is_to_computer => {
                Poll::Ready(Ok(Place { index, is_second: half.ours, has_two, is_last: half.turn == half.ours }))
            }
            _ => Poll::Pending,
        }
    }
}

/// Where a packet is, or can be.
struct Place {
    index: usize,
    is_second: bool,
    has_two: bool,
    /// The chip has none.
    is_last: bool,
}

impl oxiflipper_usb::Wires for Wires {
    fn attach(&self, is_attached: bool) {
        if !is_attached {
            if self.quiet_since.get().is_none() {
                interrupt::USB_LP.disable();
                // With the registers goes the resistor by which the computer knows that something is there.
                reset_shared(&self.port);
                interrupt::USB_LP.unpend();
                self.quiet_since.set(Some(Instant::now()));
            }
            return;
        }
        self.quiet_since.set(None);
        rcc::enable_and_reset::<USB>();
        free(|_| {
            PWR.cr2().modify(|w| w.set_usv(true));
            for pin in [11, 12] {
                GPIOA.afr(1).modify(|w| w.set_afr(pin % 8, FUNCTION));
                GPIOA.ospeedr().modify(|w| w.set_ospeedr(pin, Ospeedr::VeryHighSpeed));
                GPIOA.moder().modify(|w| w.set_moder(pin, Moder::Alternate));
            }
        });
        REGISTERS.cntr().write(|w| w.set_fres(true));
        cortex_m::asm::delay(MICROSECOND);
        REGISTERS.btable().write(|w| w.set_btable(0));
        for (at, value) in (0..).zip([CONTROL, 0, CONTROL + CONTROL_PACKET as u16, room_for(CONTROL_PACKET as u16)]) {
            USBRAM.mem(at).write_value(value);
        }
        self.free.set(CONTROL + 2 * CONTROL_PACKET as u16);
        for shape in &self.ends {
            shape.set(Shape::NONE);
        }
        NEWS.store(0, Ordering::Relaxed);
        FULL.store(0, Ordering::Relaxed);
        REGISTERS.cntr().write(|w| {
            w.set_resetm(true);
            w.set_suspm(true);
            w.set_wkupm(true);
            w.set_ctrm(true);
        });
        REGISTERS.istr().write_value(Istr(0));
        interrupt::USB_LP.unpend();
        // SAFETY: its handler is above, and nothing counts on that it does not run.
        unsafe { interrupt::USB_LP.enable() };
        REGISTERS.bcdr().write(|w| w.set_dppu(true));
    }

    fn poll_event(&self, cx: &mut Context<'_>) -> Poll<Event> {
        WAKER.register(cx.waker());
        let news = NEWS.load(Ordering::Relaxed);
        // One that starts over, or sleeps, asks nothing any more.
        let Some(first) = [AWAKE, RESET, ASLEEP, SETUP, CAME, TAKEN].into_iter().find(|one| news & one != 0) else {
            return Poll::Pending;
        };
        NEWS.fetch_and(!first, Ordering::Relaxed);
        Poll::Ready(match first {
            AWAKE => Event::Awake,
            RESET => {
                self.start_over();
                Event::Reset
            }
            ASLEEP => Event::Asleep,
            SETUP => {
                let mut request = [0; _];
                take_packet(0, true, &mut request);
                Event::Setup(request)
            }
            CAME => Event::Came,
            _ => Event::Taken,
        })
    }

    fn control(&self, next: Control<'_>) {
        // What the computer does too early, such as to end before it has all, is refused.
        match next {
            Control::Send { packet, is_last } => {
                put_packet(0, false, packet);
                self.answer_control(Stat::Valid, if is_last { Stat::Valid } else { Stat::Stall }, is_last);
            }
            Control::Receive { is_last } => {
                self.answer_control(if is_last { Stat::Nak } else { Stat::Stall }, Stat::Valid, false);
            }
            Control::Accept => {
                put_packet(0, false, &[]);
                self.answer_control(Stat::Valid, Stat::Stall, false);
            }
            Control::Refuse => self.answer_control(Stat::Stall, Stat::Stall, false),
        }
    }

    fn received(&self, packet: &mut [u8; CONTROL_PACKET]) -> usize {
        take_packet(0, true, packet)
    }

    fn take_address(&self, address: u8) {
        REGISTERS.daddr().write(|w| {
            w.set_ef(true);
            w.set_add(address);
        });
    }

    fn open(&self, end: End, kind: Kind, size: u16, places: u8) {
        let (index, is_to_computer) = (end.number(), end.is_to_computer());
        let Some(shape) = self.ends.get(index) else { return };
        let (start, has_two) = (self.free.get(), places > 1);
        let long = if size > 60 { size.next_multiple_of(32) } else { size.next_multiple_of(2) };
        let after = start + if has_two { 2 * long } else { long };
        if after > MEMORY {
            return;
        }
        self.free.set(after);
        let count = if is_to_computer { 0 } else { room_for(size) };
        let first = place_at(index, !is_to_computer && !has_two);
        for (at, start) in [(first, start), (place_at(index, true), start + long)].into_iter().take(places.into()) {
            USBRAM.mem(at).write_value(start);
            USBRAM.mem(at + 1).write_value(count);
        }
        let mut now = shape.get();
        now.register.set_ea(index as u8);
        now.register.set_ep_type(if kind == Kind::Bulk { EpType::Bulk } else { EpType::Interrupt });
        now.register.set_ep_kind(has_two);
        now.to_computer |= is_to_computer;
        now.from_computer |= !is_to_computer;
        shape.set(now);
    }

    fn turn_on(&self, is_on: bool) {
        for (index, shape) in self.ends.iter().enumerate() {
            let Shape { to_computer, from_computer, .. } = shape.get();
            for (is_there, is_to_computer) in [(to_computer, true), (from_computer, false)] {
                if is_there && is_on {
                    self.empty(index, is_to_computer, at_rest(is_to_computer));
                } else if is_there {
                    turn_off(index, is_to_computer);
                }
            }
        }
    }

    fn halt(&self, end: End, is_halted: bool) {
        if self.is_halted(end).is_some() {
            let is_to_computer = end.is_to_computer();
            self.empty(end.number(), is_to_computer, if is_halted { Stat::Stall } else { at_rest(is_to_computer) });
        }
    }

    fn is_halted(&self, end: End) -> Option<bool> {
        let half = Half::of(REGISTERS.epr(end.number()).read(), end.is_to_computer());
        (half.answers != Stat::Disabled).then_some(half.answers == Stat::Stall)
    }

    fn poll_read(&self, cx: &mut Context<'_>, end: End, room: &mut [u8]) -> Poll<Result<usize, Gone>> {
        let Place { index, is_second, has_two, .. } = ready!(self.poll_place(cx, end))?;
        let length = take_packet(index, is_second, room);
        if has_two {
            free(|_| {
                FULL.fetch_and(!(1 << index), Ordering::Relaxed);
                pass_on(index, false);
            });
        } else {
            go_on(index, false);
        }
        Poll::Ready(Ok(length))
    }

    fn poll_write(&self, cx: &mut Context<'_>, end: End, packet: &[u8]) -> Poll<Result<(), Gone>> {
        let Place { index, is_second, has_two, .. } = ready!(self.poll_place(cx, end))?;
        put_packet(index, is_second, packet);
        if has_two {
            free(|_| {
                FULL.fetch_or(1 << index, Ordering::Relaxed);
                pass_on(index, true);
            });
        } else {
            go_on(index, true);
        }
        Poll::Ready(Ok(()))
    }

    fn poll_taken(&self, cx: &mut Context<'_>, end: End) -> Poll<Result<(), Gone>> {
        if ready!(self.poll_place(cx, end))?.is_last { Poll::Ready(Ok(())) } else { Poll::Pending }
    }

    fn wake(&self, is_signalling: bool) {
        REGISTERS.cntr().modify(|w| {
            w.set_lpmode(false);
            w.set_resume(is_signalling);
            // Otherwise the chip would miss what the computer says to it.
            w.set_fsusp(is_signalling);
        });
    }
}

/// The function of both pins (the data sheet, table 17).
const FUNCTION: u8 = 10;

impl Rest for Wires {
    fn rest(&mut self) {
        oxiflipper_usb::Wires::attach(self, false);
    }
}

/// Nobody is seen when this is over, wherever it was.
struct Unseen<'u, Role: Copy>(&'u Users<Role>);

impl<Role: Copy> Drop for Unseen<'_, Role> {
    fn drop(&mut self) {
        self.0.seen(false);
    }
}

impl<'s, Role: Copy> Stage<'s, Role> {
    /// Where a role lives while it is [played](Self::play).
    pub const fn room<R>(&self, role: R) -> Room<'s, R> {
        Room::new(self.wires, role)
    }

    /// The device is this role until the job ends. A job that is dropped, wherever it is, takes the device away from the
    /// computer too.
    pub async fn play<'r>(&self, room: &'r Room<'r, dyn Plays + 'r>, mut job: Pin<&mut dyn Future<Output = ()>>) {
        let _awake = sleep::stay_awake();
        Timer::at(self.wires.free_at()).await;
        let _unseen = Unseen(self.users);
        let (line, mut device) = (room.line(), Device::new(room));
        let mut is_seen = false;
        poll_fn(|cx| {
            let Poll::Pending = device.poll(cx);
            if line.is_here() != is_seen {
                is_seen = line.is_here();
                self.users.seen(is_seen);
            }
            job.as_mut().poll(cx)
        })
        .await;
    }
}

/// The usual role: one serial port for the command line and for agents, with a session for each program that opens it, as
/// [`Serial::serve`] says. The computer goes on seeing the device between two sessions.
///
/// When it is recalled, the session hears of it from its [`Guest`] and is dropped soon after. What it had written still
/// arrives, so it can answer and then start a job that wants the cable.
pub async fn command_line<Role: Copy>(
    stage: Stage<'_, Role>,
    name: Option<&str>,
    session: impl AsyncFn(&mut Serial<'_>, &Guest<'_, Role>),
) {
    let (room, users) = (stage.room(SerialState::new(name, false)), stage.users);
    let mut port = Serial::first(&room);
    let sessions = async {
        let session = async |port: &mut Serial<'_>| session(port, &users.guest()).await;
        select(port.serve(session), users.dismissed()).await;
        settle(core::slice::from_mut(&mut port)).await;
    };
    stage.play(&room, pin!(sessions)).await;
}

/// Until the role is recalled. When it has the command line on a port beside its own, that is there for so long, but not
/// while the device is locked, if the person did not allow it then. Its session ends as at [`command_line`].
pub async fn beside<Role: Copy>(
    users: &Users<Role>,
    port: Option<&mut Serial<'_>>,
    session: impl AsyncFn(&mut Serial<'_>, &Guest<'_, Role>),
) {
    let Some(port) = port else { return users.recalled().await };
    loop {
        let session = async |port: &mut Serial<'_>| session(port, &users.guest()).await;
        select(port.serve(session), users.dismissed()).await;
        // What is said to it meanwhile is not there any more when it opens.
        let refuse = async {
            let mut packet = [0; _];
            loop {
                if let Err(Gone) = port.reader.read(&mut packet).await {
                    port.signals.here().await;
                }
            }
        };
        if let Either3::First(()) = select3(users.recalled(), users.opened(), refuse).await {
            return;
        }
    }
}

/// Until the computer has what was written last, if it listens.
pub async fn settle(ports: &mut [Serial<'_>]) {
    let all = async {
        for port in ports {
            _ = port.writer.settle().await;
        }
    };
    select(all, Timer::after(LAST_WORDS)).await;
}
