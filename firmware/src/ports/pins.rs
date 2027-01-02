// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::{Cell, RefCell},
    future::poll_fn,
    hint::black_box,
    mem,
    ops::Deref,
    task::{Context, Poll, Waker, ready},
};

use embassy_stm32::{
    Peri,
    gpio::{self, Level},
    pac::{self, gpio::vals::Moder},
    peripherals::PA7,
};
use embassy_time::{Duration, Instant};
use oxiflipper_header::{Duty, Parts, Pin as Wired, Scale, State, Stays, Trace};
use oxiflipper_ports::{Drives, Holder, Pin, PinSet, Pins, Pull, Taken, Use};
use oxiflipper_services::log::Level as Matters;

use crate::{
    header::{
        self, Header, Loose, Refusal,
        converter::Converter,
        edges::{self, Edges, Line},
        five_volts,
        owner::{self, Ask, Brings, Loan, Wish},
        place,
        pulses::Beats,
    },
    held::Held,
    log,
    placed::{Share, Spot},
    power, sleep,
    turns::close,
};

/// How long a pin has to get to its level, before one that is not there is held by somebody else.
const SETTLES: Duration = Duration::from_millis(10);
/// Edges of one line between two looks. A line that has more closes until the next look, so that no wire can keep the
/// device busy. At ten looks a second that is a wave of 40 kHz, which takes about a sixth of the core by then (Assumed).
const MOST_EDGES: u16 = 8_000;
/// How many stays wait for somebody to take them.
const ROOM: usize = 128;

const EVERY: usize = Pin::ALL.len() + Pin::RESERVED.len();

pub(super) const fn wired(pin: Pin) -> Wired {
    match pin {
        Pin::A7 => Wired::A7,
        Pin::A6 => Wired::A6,
        Pin::A4 => Wired::A4,
        Pin::B3 => Wired::B3,
        Pin::B2 => Wired::B2,
        Pin::C3 => Wired::C3,
        Pin::C1 => Wired::C1,
        Pin::C0 => Wired::C0,
        Pin::A14 => Wired::Swc,
        Pin::A13 => Wired::Sio,
        Pin::B6 => Wired::Tx,
        Pin::B7 => Wired::Rx,
        Pin::B14 => Wired::OneWire,
        Pin::B8 => Wired::Speaker,
        Pin::B9 => Wired::Light,
    }
}

fn every() -> impl Iterator<Item = Pin> {
    Pin::ALL.into_iter().chain(Pin::RESERVED)
}

fn those(pins: PinSet) -> impl Iterator<Item = Pin> {
    every().filter(move |pin| pins & pin.bit() != 0)
}

/// The pins that one job has, until it lets go of them. `&Kept` is the port for that job. Beside it runs
/// [`keep`](Kept::keep), which lets go for whoever takes over, also while the job does nothing.
///
/// Whoever makes one says how many pins it can have at once, and from there on all are the same: one without a size.
pub struct Kept<'b, S: ?Sized = [Option<Taking<'b>>]> {
    by: Holder,
    brings: Cell<Option<Brings<'b>>>,
    now: RefCell<Now<S>>,
}

struct Now<S: ?Sized> {
    lent: Lent,
    /// What the job took of the header, to say who has it after.
    parts: Parts,
    /// Until then a level that is not there yet says nothing.
    settled_at: Instant,
    converter: Option<(Converter<'static>, Loan)>,
    /// The edges of A7 have the same line as those of RX, where somebody may wait for a module.
    line_7: Option<Line7>,
    /// Edges are told with their time, and that needs the clocks.
    awake: Option<Held>,
    keeper: Option<Waker>,
    /// The light of a module, which waits for A7 or has it.
    light: Option<Waker>,
    pins: S,
}

/// A pin that the job took.
pub struct Taking<'b> {
    pin: Pin,
    told: Told,
    does: Does<'b>,
}

enum Lent {
    Nothing,
    Comes(Wish),
    Here(Loan),
    /// Somebody else has them now, or had them when this noticed.
    TakenAway(Taken),
}

enum Line7 {
    Comes(Wish),
    Here { _loan: Loan },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Told {
    Nothing,
    Drives(Drives),
    Listens(Pull),
}

enum Does<'b> {
    Nothing,
    Holds(Loose<'b>),
    Beats(Beats<'b>),
    /// The [light](Kept::poll_light) has the pin.
    Shines,
    /// Without a line, the changes are the ones that somebody saw by looking.
    Listens {
        _wire: Loose<'b>,
        line: Option<Hears<'b>>,
        seen: Seen,
    },
}

#[derive(Clone, Copy)]
struct Seen {
    was_high: bool,
    changes: u32,
}

/// What the interrupts hear.
struct Ears {
    /// Of each line, and how many edges it may still have until the next look.
    lines: [Option<(Trace, u16)>; Parts::LINES.len()],
    /// Of the pin that somebody listened to last. The others are only counted.
    last: Option<Wired>,
    stays: Stays<ROOM>,
}

static EARS: Spot<Ears> = Spot::new();

/// For whoever starts an app. An interrupt writes to these, so they are in the firmware even where all that hears is in a
/// [piece](crate::piece).
#[allow(dead_code, reason = "only what drives the pins for an app comes in a piece")]
pub fn stays() {
    black_box(&EARS);
}

fn place_of(pin: Wired) -> Option<usize> {
    let line = pin.line()?;
    Parts::LINES.into_iter().position(|other| other == line)
}

/// What is heard of this pin, when somebody listens to it.
fn with_ear<R>(pin: Wired, act: impl FnOnce(&mut Trace, &mut u16) -> R) -> Option<R> {
    let place = place_of(pin)?;
    EARS.with(|ears| ears.lines.get_mut(place)?.as_mut().map(|(heard, left)| act(heard, left))).flatten()
}

/// Runs in the interrupt of the line.
fn on_edge(pin: Wired, is_high: bool) {
    let (now, place) = (edges::now(), place_of(pin));
    EARS.with(|Ears { lines, last, stays }| {
        if let Some(Some((heard, left))) = place.and_then(|place| lines.get_mut(place)) {
            heard.edge(is_high, now, |is_high, stay| {
                if *last == Some(pin) {
                    stays.add(is_high, stay);
                }
            });
            *left = left.saturating_sub(1);
            if *left == 0 {
                close(pin.line().map(usize::from));
            }
        }
    });
}

/// The edges of a pin that has a line, until this is dropped.
struct Hears<'b> {
    line: Line<'b>,
    _ears: Share<Ears>,
}

impl<'b> Hears<'b> {
    fn new(header: &Header<'b>, pin: Wired) -> Result<Self, Refusal> {
        let none = || Ears { lines: [None; _], last: None, stays: Stays::new(false) };
        let ears = EARS.share(none).ok_or(Refusal::NoRoom)?;
        let line = Line::new(header, pin, Edges::Both, on_edge)?;
        EARS.with(|ears| {
            let is_high = edges::is_high(pin);
            if let Some(slot) = place_of(pin).and_then(|place| ears.lines.get_mut(place)) {
                *slot = Some((Trace::new(is_high, edges::now()), MOST_EDGES));
            }
            (ears.last, ears.stays) = (Some(pin), Stays::new(is_high));
        });
        Ok(Self { line, _ears: ears })
    }
}

impl<'b> Kept<'b, [Option<Taking<'b>>; EVERY]> {
    /// For a job with this name. Pin 17 and the infrared light are only for one that brings the bench, and so are waves on
    /// A7. The speaker is for one that brings it.
    pub fn new(by: &str, brings: Option<Brings<'b>>) -> Self {
        Self::with_room(by, brings)
    }
}

impl<'b> Kept<'b, [Option<Taking<'b>>; 1]> {
    /// For a job that has one pin at a time, and brings nothing.
    pub fn of_one(by: &str) -> Self {
        Self::with_room(by, None)
    }
}

impl<'b, const PINS: usize> Kept<'b, [Option<Taking<'b>>; PINS]> {
    fn with_room(by: &str, brings: Option<Brings<'b>>) -> Self {
        let now = Now {
            lent: Lent::Nothing,
            parts: Parts::NOTHING,
            settled_at: Instant::MIN,
            converter: None,
            line_7: None,
            awake: None,
            keeper: None,
            light: None,
            pins: [const { None }; PINS],
        };
        Self { by: Holder::of(by), brings: Cell::new(brings), now: RefCell::new(now) }
    }
}

impl<'b, const PINS: usize> Deref for Kept<'b, [Option<Taking<'b>>; PINS]> {
    type Target = Kept<'b>;

    fn deref(&self) -> &Self::Target {
        self
    }
}

impl<'b> Kept<'b> {
    /// Goes on forever. Without it the job lets go only when it asks for something.
    pub async fn keep(&self) {
        poll_fn(|context| {
            self.now.borrow_mut().keeper = Some(context.waker().clone());
            self.with(|_| {});
            Poll::Pending
        })
        .await
    }

    /// A7 for the infrared light, out of what the job has. It is there as soon as whoever had it before made room, and there
    /// is none when the job has not taken it, or lost it. What the job said of the pin holds again once this is dropped.
    pub fn poll_light<'k>(&'k self, cx: &Context<'_>) -> Poll<Option<Shining<'k, 'b>>> {
        self.with(|now| {
            let loan = match &now.lent {
                Lent::Here(loan) => loan,
                Lent::Comes(_) => {
                    now.light = Some(cx.waker().clone());
                    return Poll::Pending;
                }
                Lent::Nothing | Lent::TakenAway(_) => return Poll::Ready(None),
            };
            let Some(taking) = find(&mut now.pins, Pin::A7) else { return Poll::Ready(None) };
            taking.does = Does::Nothing;
            let pin = loan.lend::<PA7>().ok();
            if pin.is_some() {
                taking.does = Does::Shines;
            }
            Poll::Ready(pin.map(|pin| Shining { pin: Some(pin), kept: self }))
        })
    }

    /// With all that came or went since the last time.
    fn with<R>(&self, act: impl FnOnce(&mut Now<[Option<Taking<'b>>]>) -> R) -> R {
        let now = &mut *self.now.borrow_mut();
        now.look(self);
        act(now)
    }
}

impl<'b> Now<[Option<Taking<'b>>]> {
    fn look(&mut self, kept: &Kept<'b>) {
        let waker = self.keeper.as_ref();
        match &mut self.lent {
            Lent::Nothing | Lent::TakenAway(_) => return,
            Lent::Comes(wish) => match wish.look(waker) {
                Poll::Pending => return,
                Poll::Ready(Err(_)) => return self.lose(),
                Poll::Ready(Ok(loan)) => {
                    self.lent = Lent::Here(loan);
                    self.settled_at = Instant::now() + SETTLES;
                    for pin in every() {
                        self.act(pin, kept);
                    }
                    self.light.take().into_iter().for_each(Waker::wake);
                }
            },
            Lent::Here(loan) => {
                if loan.look(waker).is_ready() {
                    return self.lose();
                }
            }
        }
        if let Some(Line7::Comes(wish)) = &mut self.line_7
            && let Poll::Ready(Ok(loan)) = wish.look(self.keeper.as_ref())
        {
            if let Some(Taking { does: Does::Listens { line, .. }, .. }) = find(&mut self.pins, Pin::A7) {
                *line = Hears::new(&loan, Wired::A7).ok();
            }
            self.line_7 = Some(Line7::Here { _loan: loan });
        }
        for Taking { pin, does, .. } in self.pins.iter_mut().flatten() {
            let Does::Listens { line, seen, .. } = does else { continue };
            let pin = wired(*pin);
            let Some(line) = line else {
                let is_high = edges::is_high(pin);
                seen.changes = seen.changes.wrapping_add((is_high != seen.was_high).into());
                seen.was_high = is_high;
                continue;
            };
            let was_closed = with_ear(pin, |heard, left| {
                let was_closed = mem::replace(left, MOST_EDGES) == 0;
                if was_closed {
                    heard.look(edges::is_high(pin));
                }
                was_closed
            });
            if was_closed == Some(true) {
                line.line.open();
            }
        }
    }

    /// Somebody else has the pins from here on.
    fn lose(&mut self) {
        self.let_go();
        let by = owner::user(self.parts).unwrap_or_default();
        self.lent = Lent::TakenAway(Taken { by, is_cable: false });
    }

    fn let_go(&mut self) {
        self.pins.iter_mut().flatten().for_each(|taking| taking.does = Does::Nothing);
        (self.converter, self.line_7, self.awake) = (None, None, None);
        self.lent = Lent::Nothing;
        self.light.take().into_iter().for_each(Waker::wake);
    }

    /// Does with the pin what the job said.
    fn act(&mut self, pin: Pin, kept: &Kept<'b>) {
        let Lent::Here(loan) = &self.lent else { return };
        let header = kept.brings.get().map_or(**loan, |brings| loan.with(brings));
        let Some(Taking { told, does, .. }) = find(&mut self.pins, pin) else { return };
        if pin == Pin::A7 {
            self.line_7 = None;
        }
        // What is there may only have to change.
        match (*told, &mut *does) {
            (_, Does::Shines) => return,
            (Told::Drives(Drives::Wave { hertz, pulse }), Does::Beats(beats)) => {
                if Duty::percent(pulse).is_some_and(|duty| beats.change(hertz, duty).is_ok()) {
                    return;
                }
                *does = Does::Nothing;
            }
            (Told::Drives(to @ (Drives::High | Drives::Low)), Does::Holds(wire)) => return wire.drive(level(to)),
            _ => *does = Does::Nothing,
        }
        let pin_of = wired(pin);
        let done = match *told {
            Told::Nothing => Ok(Does::Nothing),
            Told::Drives(Drives::Wave { hertz, pulse }) => Duty::percent(pulse)
                .ok_or(Refusal::Unable)
                .and_then(|duty| Beats::new(&header, pin_of, hertz, duty))
                .map(Does::Beats),
            Told::Drives(to) => header.pin(pin_of).map(|mut wire| {
                wire.drive(level(to));
                Does::Holds(wire)
            }),
            Told::Listens(pull) => listen(&header, pin_of, pull),
        };
        if let Err(why) = &done {
            log::say!(Matters::Error, "header", "pin {} does not do that: {why:?}", pin.number());
        }
        *does = done.unwrap_or(Does::Nothing);
        if pin == Pin::A7 && matches!(does, Does::Listens { line: None, .. }) {
            let ask = Ask::new(kept.by.as_str(), Parts::line(7)).asleep();
            self.line_7 = ask.lend().ok().map(Line7::Comes);
        }
        let listens = self.pins.iter().flatten().any(|taking| matches!(taking.does, Does::Listens { .. }));
        if listens != self.awake.is_some() {
            self.awake = listens.then(sleep::stay_awake);
        }
    }
}

#[inline(never)] // Many look for one.
fn find<'p, 'b>(pins: &'p mut [Option<Taking<'b>>], pin: Pin) -> Option<&'p mut Taking<'b>> {
    pins.iter_mut().flatten().find(|taking| taking.pin == pin)
}

fn level(to: Drives) -> Level {
    if to == Drives::High { Level::High } else { Level::Low }
}

fn listen<'b>(header: &Header<'b>, pin: Wired, pull: Pull) -> Result<Does<'b>, Refusal> {
    let mut wire = header.pin(pin)?;
    wire.hear(match pull {
        Pull::None => gpio::Pull::None,
        Pull::Up => gpio::Pull::Up,
        Pull::Down => gpio::Pull::Down,
    });
    // The pull needs a moment for a wire of a meter, and what that does is no change.
    cortex_m::asm::delay(64 * 10);
    let seen = Seen { was_high: edges::is_high(pin), changes: 0 };
    Ok(Does::Listens { _wire: wire, line: Hears::new(header, pin).ok(), seen })
}

/// What everybody can see of a pin that somebody has.
fn sees(pin: Wired) -> Use {
    let place = usize::from(place(pin));
    let port = [pac::GPIOA, pac::GPIOB, pac::GPIOC][place / 16];
    match (port.moder().read().moder(place % 16), pin) {
        (Moder::Output, _) if port.odr().read().0 & 1 << (place % 16) != 0 => Use::High,
        (Moder::Output, _) => Use::Low,
        // As a module or a chip on SPI, A7 is of another part than the timer.
        (Moder::Alternate, Wired::A7) if is_function(pin, 1) => Use::Wave,
        (Moder::Alternate, Wired::A4) if is_function(pin, 14) => Use::Wave,
        _ => Use::InUse,
    }
}

fn is_function(pin: Wired, function: u8) -> bool {
    let place = usize::from(place(pin)) % 16;
    pac::GPIOA.afr(place / 8).read().afr(place % 8) == function
}

impl Pins for &Kept<'_> {
    fn uses(&self) -> [Use; Pin::PLACES] {
        self.with(|_| {});
        let mut uses = [Use::Free; Pin::PLACES];
        let mut say = |number: usize, what| {
            if let Some(place) = uses.get_mut(number - 1) {
                *place = what;
            }
        };
        let is_on = |is_on| if is_on { Use::On } else { Use::Off };
        // A cable has its 5 V on this pin, whether somebody asked for them or not.
        say(1, is_on(power::known().has_cable || matches!(five_volts::supply(), State::FromBattery)));
        say(9, is_on(pac::GPIOA.odr().read().odr(3) == pac::gpio::vals::Odr::High));
        for number in [8, 11, 18] {
            say(number, Use::Ground);
        }
        for pin in every().filter(|pin| owner::user(Parts::pin(wired(*pin))).is_some()) {
            say(pin.number().into(), sees(wired(pin)));
        }
        uses
    }

    fn user(&self) -> Option<Holder> {
        // Those that are free for anybody come first.
        every().find_map(|pin| owner::user(Parts::pin(wired(pin))))
    }

    fn take(&mut self, pins: PinSet, takes_over: bool) -> Result<(), Taken> {
        self.rest();
        let mut parts = Parts::NOTHING;
        for pin in those(pins) {
            let pin = wired(pin);
            parts = parts.and(Parts::pin(pin));
            // A7 has the line of RX, and asks for it only when somebody listens.
            if let Some(line) = pin.line().filter(|_| pin != Wired::A7) {
                parts = parts.and(Parts::line(line).without(Parts::BROUGHT));
            }
            if pin == Wired::A4 {
                parts = parts.and(Parts::LOW_POWER_TIMER_2);
            }
        }
        let brings = self.brings.get().map_or(Parts::NOTHING, Brings::parts);
        if !brings.has(parts.both(Parts::BROUGHT)) || pins.count_ones() as usize > self.now.borrow().pins.len() {
            return Err(Taken::default());
        }
        let ask = Ask::new(self.by.as_str(), parts).taking_over(takes_over).asleep();
        let wish = ask.lend()?;
        let keeper = {
            let mut now = self.now.borrow_mut();
            (now.lent, now.parts) = (Lent::Comes(wish), parts);
            for (place, pin) in now.pins.iter_mut().zip(those(pins)) {
                *place = Some(Taking { pin, told: Told::Nothing, does: Does::Nothing });
            }
            now.keeper.clone()
        };
        self.with(|_| {});
        // It waits for others from here on.
        if let Some(keeper) = keeper {
            keeper.wake();
        }
        Ok(())
    }

    fn drive(&mut self, pin: Pin, to: Drives) {
        self.tell(pin, Told::Drives(to));
    }

    fn listen(&mut self, pin: Pin, pull: Pull) {
        self.tell(pin, Told::Listens(pull));
    }

    fn is_high(&self, pin: Pin) -> bool {
        self.with(|now| {
            let told = find(&mut now.pins, pin).and_then(|taking| match taking.told {
                Told::Drives(Drives::High) => Some(true),
                Told::Drives(Drives::Low) => Some(false),
                _ => None,
            });
            match (told, &now.lent) {
                (Some(told), Lent::Comes(_)) => told,
                (Some(told), _) if Instant::now() < now.settled_at => told,
                _ => edges::is_high(wired(pin)),
            }
        })
    }

    fn changes(&self, pin: Pin) -> u32 {
        self.with(|now| {
            let Some(Taking { does: Does::Listens { line, seen, .. }, .. }) = find(&mut now.pins, pin) else {
                return 0;
            };
            let heard = line.as_ref().and_then(|_| with_ear(wired(pin), |heard, _| heard.changes()));
            seen.changes.wrapping_add(heard.unwrap_or(0))
        })
    }

    fn stays(&mut self, pin: Pin, into: &mut [u32]) -> usize {
        self.with(|now| {
            let Some(Taking { does: Does::Listens { line: Some(_), .. }, .. }) = find(&mut now.pins, pin) else {
                return 0;
            };
            let of = Some(wired(pin));
            EARS.with(|ears| if ears.last == of { ears.stays.take(into) } else { 0 }).unwrap_or(0)
        })
    }

    fn poll_volts(&mut self, cx: &mut Context<'_>, pin: Pin) -> Poll<Option<u16>> {
        let Some(channel) = wired(pin).channel() else { return Poll::Ready(None) };
        self.with(|now| {
            if !matches!(now.lent, Lent::Here(_)) {
                return Poll::Ready(None);
            }
            if now.converter.is_none() {
                let wish = Ask::new(self.by.as_str(), Parts::CONVERTER).asleep().lend().ok();
                now.converter = wish.and_then(|mut wish| {
                    let Poll::Ready(Ok(loan)) = wish.look(None) else { return None };
                    Some((Converter::begin(&loan, Scale::Wide).ok()?, loan))
                });
            }
            // Somebody else measures.
            let Some((converter, _)) = &mut now.converter else { return Poll::Ready(None) };
            if ready!(converter.poll_ready(cx)).is_err() {
                now.converter = None;
                return Poll::Ready(None);
            }
            let steps = ready!(converter.poll_channel(cx, channel));
            Poll::Ready(Some(Scale::Wide.millivolts(steps) / 10))
        })
    }

    fn lost(&self) -> Option<Taken> {
        self.with(|now| if let Lent::TakenAway(taken) = &now.lent { Some(taken.clone()) } else { None })
    }

    fn rest(&mut self) {
        let now = &mut *self.now.borrow_mut();
        now.let_go();
        now.pins.fill_with(|| None);
    }
}

/// A7 while the light of a module has it.
pub struct Shining<'k, 'b> {
    pin: Option<header::Lent<'static, PA7>>,
    kept: &'k Kept<'b>,
}

impl Shining<'_, '_> {
    pub fn pin(&mut self) -> Option<Peri<'_, PA7>> {
        self.pin.as_mut().map(header::Lent::pin)
    }

    /// Whether the job has the pin no more, so the light has to go out. If not, the task is woken when that changes.
    pub fn is_over(&self, cx: &Context<'_>) -> bool {
        self.kept.with(|now| {
            now.light = Some(cx.waker().clone());
            !matches!(find(&mut now.pins, Pin::A7), Some(Taking { does: Does::Shines, .. }))
        })
    }
}

impl Drop for Shining<'_, '_> {
    fn drop(&mut self) {
        self.pin = None;
        self.kept.with(|now| {
            now.light = None;
            if let Some(Taking { does: does @ Does::Shines, .. }) = find(&mut now.pins, Pin::A7) {
                *does = Does::Nothing;
                now.act(Pin::A7, self.kept);
            }
        });
    }
}

impl Kept<'_> {
    fn tell(&self, pin: Pin, what: Told) {
        self.with(|now| {
            if let Some(taking) = find(&mut now.pins, pin) {
                taking.told = what;
                now.act(pin, self);
            }
        });
    }
}
