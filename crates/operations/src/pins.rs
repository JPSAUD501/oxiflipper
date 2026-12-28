// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::Cell,
    future::poll_fn,
    ops::{Deref, DerefMut},
    task::{Context, Poll},
};

use oxiflipper_app::{Loan, Needs, Runners};
use oxiflipper_area_pins::{Does as Task, Found as Its, Held as Registers, Until, WiredParts, Work, perform_wired};
use oxiflipper_console::Effect;
use oxiflipper_device::pins::{self as device, Bus, NotSet, PinCommands, PinMode, Pins, Run};
use oxiflipper_ports::{
    self as ports, Card, Clock, DoorReader, Drives, Files, Pin, PinSet, Power, Pull, SerialBridge, SerialEar, Supply,
    WakerSlot, Wires,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{App, Beside, Permit, Shell, Spot};

use crate::{
    Calls, Takes, Turns, ended,
    station::{self, Came},
};

/// The command line, and the programs that can be connected at a time.
const DOORS: usize = 4;
/// How often the pins that somebody has are looked at, in milliseconds.
const NEXT_LOOK: u64 = 100;
/// The same for 5 V that somebody waits for.
const NEXT_LOOK_AT_POWER: u64 = 20;
/// How long an output has to get to its level, in milliseconds, before something else holds it. As in the area.
const SETTLES: u64 = 10;

/// With the name of each on the chip, in the order in which the command line lists them.
const PINS: [(&str, Pin, Needs); EVERY] = [
    ("PA7", Pin::A7, Needs::PIN_A7),
    ("PA6", Pin::A6, Needs::PIN_A6),
    ("PA4", Pin::A4, Needs::PIN_A4),
    ("PB3", Pin::B3, Needs::PIN_B3),
    ("PB2", Pin::B2, Needs::PIN_B2),
    ("PC3", Pin::C3, Needs::PIN_C3),
    ("PA14", Pin::A14, Needs::NOTHING),
    ("PA13", Pin::A13, Needs::NOTHING),
    ("PB6", Pin::B6, Needs::PIN_TX),
    ("PB7", Pin::B7, Needs::PIN_RX),
    ("PC1", Pin::C1, Needs::PIN_C1),
    ("PC0", Pin::C0, Needs::PIN_C0),
    ("PB14", Pin::B14, Needs::IBUTTON),
    ("PB8", Pin::B8, Needs::SPEAKER),
    ("PB9", Pin::B9, Needs::INFRARED),
];
const EVERY: usize = Pin::ALL.len() + Pin::RESERVED.len();

#[derive(Clone, Copy, PartialEq, Eq)]
enum Does {
    Drives { is_high: bool },
    Reads(Pull),
}

impl Does {
    const fn effect(self) -> Effect {
        match self {
            Self::Drives { .. } => Effect::Sends,
            Self::Reads(_) => Effect::Listens,
        }
    }
}

/// What a pin is to do, and for whom.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Kept {
    door: usize,
    does: Does,
}

/// A pin by its place in [`PINS`].
#[derive(Clone, Copy)]
enum Ask {
    Set(usize, Does),
    Read(usize),
    Power { is_on: bool },
    HasPower,
}

#[derive(Clone, Copy)]
enum Step {
    Idle,
    /// The person and the rest of the device have a say in it.
    Asked(Ask),
    /// Who has the drivers does it.
    Allowed(Ask),
    Done(Result<bool, NotSet>),
}

struct Door {
    is_open: Cell<bool>,
    step: Cell<Step>,
    waker: WakerSlot,
}

impl Door {
    fn go_to(&self, step: Step) {
        self.step.set(step);
        self.waker.wake();
    }
}

/// The pins of the header that the command line and the programs have. They stay so from one request to the next, beside
/// the command that runs, and what is here is what they are to do. [`Turns::keep_pins`] makes it so.
pub(crate) struct Board {
    kept: Cell<[Option<Kept>; EVERY]>,
    /// What the drivers have now, as [`Pin::bit`].
    taken: Cell<PinSet>,
    permit: Cell<Option<Permit>>,
    doors: [Door; DOORS],
    keeper: WakerSlot,
}

impl Board {
    pub(crate) const fn new() -> Self {
        Self {
            kept: Cell::new([None; EVERY]),
            taken: Cell::new(0),
            permit: Cell::new(None),
            doors: [const { Door { is_open: Cell::new(false), step: Cell::new(Step::Idle), waker: WakerSlot::new() } };
                DOORS],
            keeper: WakerSlot::new(),
        }
    }

    fn of(&self, place: usize) -> Option<Kept> {
        self.kept.get().get(place).copied().flatten()
    }

    fn keep(&self, place: usize, what: Option<Kept>) {
        let mut kept = self.kept.get();
        if let Some(slot) = kept.get_mut(place) {
            *slot = what;
        }
        self.kept.set(kept);
    }

    fn steps(&self) -> impl Iterator<Item = (usize, &Door, Step)> {
        self.doors.iter().enumerate().map(|(number, door)| (number, door, door.step.get()))
    }

    /// The strongest thing that goes on here, for the display to show.
    pub(crate) fn effect(&self) -> Option<Effect> {
        let waits_for_power = self.steps().any(|(.., step)| matches!(step, Step::Allowed(Ask::Power { .. })));
        let pins = self.kept.get().into_iter().flatten().map(|kept| kept.does.effect()).max();
        pins.max(waits_for_power.then_some(Effect::Sends))
    }

    /// Whether somebody waits for the device to say yes, or a pin is free again and has to go back.
    pub(crate) fn wants_the_host(&self, loans: &Loans<'_>) -> bool {
        self.steps().any(|(.., step)| matches!(step, Step::Asked(_)))
            || loans.iter().enumerate().any(|(place, loan)| loan.is_some() && self.is_free(place))
    }

    fn is_free(&self, place: usize) -> bool {
        self.of(place).is_none() && PINS.get(place).is_some_and(|(_, pin, _)| self.taken.get() & pin.bit() == 0)
    }

    /// Nobody has anything any more, for this reason.
    pub(crate) fn stop(&self, why: ProblemCode) {
        self.kept.set([None; EVERY]);
        for (_, door, step) in self.steps() {
            if let Step::Asked(_) | Step::Allowed(_) = step {
                door.go_to(Step::Done(Err(not_set(why))));
            }
        }
        self.keeper.wake();
    }

    /// Whether this one may have it without another yes, since it has the pin and does as much with it already.
    fn has(&self, door: usize, ask: Ask) -> bool {
        let is_kept =
            |place, effect| self.of(place).is_some_and(|kept: Kept| kept.door == door && kept.does.effect() >= effect);
        match ask {
            Ask::Set(place, does) => is_kept(place, does.effect()),
            Ask::Read(_) | Ask::HasPower => true,
            Ask::Power { .. } => false,
        }
    }
}

const fn not_set(why: ProblemCode) -> NotSet {
    match why {
        ProblemCode::Locked => NotSet::Locked,
        ProblemCode::StoppedByPerson => NotSet::Stopped,
        _ => NotSet::InUse,
    }
}

/// What each pin that somebody has takes of the device.
pub(crate) type Loans<'r> = [Option<Loan<'r>>; EVERY];

/// The side of the shell: it says whether somebody may have a pin or 5 V, and shows what comes of it.
pub(crate) fn look<'r, A: App, W, F, const FACTS: usize, const SIDES: usize>(
    turns: &Turns,
    runners: &'r Runners<W, F, FACTS, SIDES>,
    loans: &mut Loans<'r>,
    shell: &mut Shell<A>,
) {
    let board = &turns.pins;
    for (place, loan) in loans.iter_mut().enumerate() {
        loan.take_if(|_| board.is_free(place));
    }
    for (number, door, step) in board.steps() {
        match step {
            Step::Asked(Ask::Power { is_on }) => {
                let turned = shell.terminal(is_on.then_some(Effect::Sends).max(board.effect()));
                door.go_to(match turned.and_then(|()| shell.turn_typed(Beside::FiveVolts, is_on)) {
                    Ok(()) if is_on => Step::Allowed(Ask::Power { is_on }),
                    Ok(()) => Step::Done(Ok(true)),
                    Err(ProblemCode::Unsupported) => Step::Done(Err(NotSet::NoPower)),
                    Err(why) => Step::Done(Err(not_set(why))),
                });
            }
            // It gave up, and the display says why.
            Step::Allowed(Ask::Power { .. }) if !shell.goes_on(Beside::FiveVolts) => {
                door.go_to(Step::Done(Err(NotSet::NoPower)));
            }
            Step::Asked(Ask::Set(place, does)) => {
                door.go_to(match lend(turns, runners, loans, shell, Kept { door: number, does }, place) {
                    Ok(()) => Step::Allowed(Ask::Set(place, does)),
                    Err(why) => Step::Done(Err(why)),
                });
            }
            Step::Asked(ask) => door.go_to(Step::Allowed(ask)),
            Step::Idle | Step::Allowed(_) | Step::Done(_) => continue,
        }
        board.keeper.wake();
    }
}

fn lend<'r, A: App, W, F, const FACTS: usize, const SIDES: usize>(
    turns: &Turns,
    runners: &'r Runners<W, F, FACTS, SIDES>,
    loans: &mut Loans<'r>,
    shell: &mut Shell<A>,
    kept: Kept,
    place: usize,
) -> Result<(), NotSet> {
    let board = &turns.pins;
    let (Some((_, pin, needs)), Some(loan)) = (PINS.get(place), loans.get_mut(place)) else {
        return Err(NotSet::InUse);
    };
    if board.of(place).is_some_and(|other| other.door != kept.door) {
        return Err(NotSet::InUse);
    }
    let new = match loan {
        Some(_) => None,
        None => Some(runners.lend(*needs).map_err(|_| NotSet::InUse)?),
    };
    let before = board.effect();
    let effect = kept.does.effect();
    shell.terminal(before.max(Some(effect))).map_err(not_set)?;
    if new.is_some() {
        *loan = new;
    }
    if effect == Effect::Sends {
        board.permit.set(shell.permit_terminal());
    }
    board.keep(place, Some(kept));
    if effect == Effect::Sends && before != Some(Effect::Sends) {
        // The list says of each pin whether it is high or low. When something is in its way, the edge of the display still
        // says that a program acts.
        let _ = shell.show_typed(&Spot::new("pins.header").on_row(usize::from(pin.number()) - 1));
    }
    Ok(())
}

/// One of the drivers, and the pin that it has.
struct Hand<'p, P: ports::Pins> {
    pins: &'p mut P,
    has: Option<Has>,
}

#[derive(Clone, Copy)]
struct Has {
    place: usize,
    pin: Pin,
    does: Does,
    /// When it began to do that.
    since: u64,
}

impl<P: ports::Pins> Hand<'_, P> {
    fn rest(&mut self) {
        if self.has.take().is_some() {
            self.pins.rest();
        }
    }

    /// Whether something outside holds the pin at the other level.
    fn is_shorted(&self, now: u64) -> bool {
        self.has.is_some_and(|has| match has.does {
            Does::Drives { is_high } => now >= has.since + SETTLES && self.pins.is_high(has.pin) != is_high,
            Does::Reads(_) => false,
        })
    }

    fn set(&mut self, place: usize, pin: Pin, does: Does, permit: Option<&Permit>, now: u64) -> Result<(), NotSet> {
        if self.has.is_some_and(|has| has.does == does) {
            return Ok(());
        }
        if does.effect() > Effect::Listens && permit.is_none() {
            return Err(NotSet::Stopped);
        }
        if self.has.is_none() {
            self.pins.take(pin.bit(), false).map_err(|_| NotSet::InUse)?;
        }
        self.has = Some(Has { place, pin, does, since: now });
        match does {
            Does::Drives { is_high } => self.pins.drive(pin, if is_high { Drives::High } else { Drives::Low }),
            Does::Reads(pull) => self.pins.listen(pin, pull),
        }
        Ok(())
    }
}

impl<P: ports::Pins> Drop for Hand<'_, P> {
    fn drop(&mut self) {
        self.rest();
    }
}

impl Turns {
    /// Keeps the pins as the command line and the programs want them. It goes on forever, in a task of its own beside the
    /// one that keeps the commands, because a pin stays as it is while other commands come and go.
    ///
    /// Each of `hands` is a driver of its own, and has one pin at most. So another pin changes nothing about those that are
    /// driven already. With fewer than there are pins, whoever wants one more hears that it is in use.
    pub async fn keep_pins<P: ports::Pins>(&self, hands: &mut [P], power: &dyn Power, clock: &dyn Clock) {
        let board = &self.pins;
        // One for each pin is the most that there can be.
        let mut own: [Option<Hand<'_, P>>; EVERY] = [const { None }; EVERY];
        for (place, pins) in own.iter_mut().zip(hands) {
            *place = Some(Hand { pins, has: None });
        }
        let mut permit = None;
        loop {
            let now = clock.now();
            if let Some(new) = board.permit.take() {
                permit = Some(new);
            }
            for hand in own.iter_mut().flatten() {
                let Some(has) = hand.has else { continue };
                if hand.pins.lost().is_some() || hand.is_shorted(now) {
                    board.keep(has.place, None);
                }
                if board.of(has.place).is_none() {
                    hand.rest();
                }
            }
            for (place, (_, pin, _)) in PINS.iter().enumerate() {
                let Some(Kept { does, .. }) = board.of(place) else { continue };
                let is_its = |hand: &&mut Hand<'_, P>| hand.has.is_some_and(|has| has.place == place);
                let is_free = |hand: &&mut Hand<'_, P>| hand.has.is_none();
                let hand = match own.iter_mut().flatten().find(is_its) {
                    Some(hand) => Some(hand),
                    None => own.iter_mut().flatten().find(is_free),
                };
                let set = hand.map_or(Err(NotSet::InUse), |hand| hand.set(place, *pin, does, permit.as_ref(), now));
                if set.is_err() {
                    board.keep(place, None);
                }
            }
            if board.effect() != Some(Effect::Sends) {
                // The next one who drives a pin asks for a yes of its own.
                permit = None;
            }
            let has = own.iter().flatten().filter_map(|hand| hand.has).fold(0, |all, has| all | has.pin.bit());
            if board.taken.replace(has) & !has != 0 {
                self.wake_host();
            }

            let mut next = (has != 0).then_some(NEXT_LOOK);
            for (number, door, step) in board.steps() {
                let Step::Allowed(ask) = step else { continue };
                let is_kept = |place| board.of(place).is_some_and(|kept| kept.door == number);
                door.go_to(Step::Done(match ask {
                    Ask::Set(place, _) if is_kept(place) => Ok(true),
                    Ask::Read(place) if is_kept(place) => {
                        let mut hands = own.iter().flatten();
                        let hand = hands.find(|hand| hand.has.is_some_and(|has| has.place == place));
                        let is_high = hand.and_then(|hand| Some(hand.pins.is_high(hand.has?.pin)));
                        is_high.ok_or(NotSet::InUse)
                    }
                    Ask::Set(..) | Ask::Read(_) => Err(NotSet::InUse),
                    Ask::HasPower => Ok(power.supply() == Supply::On),
                    Ask::Power { .. } if power.supply() == Supply::On => Ok(true),
                    // The shell turns them on, and sees it when they fail.
                    Ask::Power { .. } => {
                        next = Some(NEXT_LOOK_AT_POWER);
                        continue;
                    }
                }));
            }
            let mut is_called = false;
            poll_fn(|cx: &mut Context<'_>| {
                if core::mem::replace(&mut is_called, true) {
                    return Poll::Ready(());
                }
                board.keeper.register(cx.waker());
                next.map_or(Poll::Pending, |after| clock.poll_until(cx, now + after))
            })
            .await;
        }
    }
}

/// The pins of the header, for the command line or for one program. What it has is let go when this is dropped, so whoever
/// has the session of a program has this with it.
pub struct PinsDoor<'t>(HeldPins<'t>);

/// What stands behind one door, for whoever only comes by.
#[derive(Clone, Copy)]
pub struct HeldPins<'t> {
    turns: &'t Turns,
    number: usize,
}

impl<'t> PinsDoor<'t> {
    /// There is none when the command line and three programs have one each.
    pub fn open(turns: &'t Turns) -> Option<Self> {
        let number = turns.pins.doors.iter().position(|door| !door.is_open.replace(true))?;
        Some(Self(HeldPins { turns, number }))
    }

    pub(crate) const fn number(&self) -> usize {
        self.0.number
    }
}

impl<'t> Deref for PinsDoor<'t> {
    type Target = HeldPins<'t>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for PinsDoor<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl HeldPins<'_> {
    fn door(&self) -> Option<&Door> {
        self.turns.pins.doors.get(self.number)
    }

    async fn ask(&self, ask: Ask) -> Result<bool, NotSet> {
        let board = &self.turns.pins;
        let Some(door) = self.door() else { return Err(NotSet::InUse) };
        // Nobody waits for an answer that is late.
        let _asking = Asking(door);
        if board.has(self.number, ask) {
            if let Ask::Set(place, does) = ask {
                board.keep(place, Some(Kept { door: self.number, does }));
            }
            door.step.set(Step::Allowed(ask));
            board.keeper.wake();
        } else {
            door.step.set(Step::Asked(ask));
            self.turns.wake_host();
        }
        poll_fn(|cx| match door.step.get() {
            Step::Done(answer) => Poll::Ready(answer),
            Step::Idle | Step::Asked(_) | Step::Allowed(_) => {
                door.waker.register(cx.waker());
                Poll::Pending
            }
        })
        .await
    }

    fn does(&self, number: usize) -> Option<Does> {
        self.turns.pins.of(number).filter(|kept| kept.door == self.number).map(|kept| kept.does)
    }
}

struct Asking<'d>(&'d Door);

impl Drop for Asking<'_> {
    fn drop(&mut self) {
        self.0.step.set(Step::Idle);
    }
}

impl Drop for PinsDoor<'_> {
    fn drop(&mut self) {
        self.let_go();
        if let Some(door) = self.door() {
            door.is_open.set(false);
        }
    }
}

impl Pins for HeldPins<'_> {
    fn is_debug(&self) -> bool {
        self.turns.settings().is_debug
    }

    fn pin(&self, number: usize) -> Option<device::Pin> {
        PINS.get(number).map(|(name, pin, _)| device::Pin { name, is_risky: pin.is_reserved() })
    }

    fn mode(&self, number: usize) -> PinMode {
        match self.does(number) {
            Some(Does::Drives { .. }) => PinMode::Output,
            Some(Does::Reads(_)) => PinMode::Input,
            None => PinMode::Other,
        }
    }

    async fn set_mode(&mut self, number: usize, mode: PinMode) -> Result<(), NotSet> {
        let does = if mode == PinMode::Output { Does::Drives { is_high: false } } else { Does::Reads(Pull::None) };
        self.ask(Ask::Set(number, does)).await.map(|_| ())
    }

    async fn set_pull(&mut self, number: usize, pull: device::Pull) -> Result<(), NotSet> {
        let pull = match pull {
            device::Pull::None => Pull::None,
            device::Pull::Up => Pull::Up,
            device::Pull::Down => Pull::Down,
        };
        self.ask(Ask::Set(number, Does::Reads(pull))).await.map(|_| ())
    }

    async fn is_high(&mut self, number: usize) -> Result<bool, NotSet> {
        self.ask(Ask::Read(number)).await
    }

    async fn set_high(&mut self, number: usize, is_high: bool) -> Result<(), NotSet> {
        self.ask(Ask::Set(number, Does::Drives { is_high })).await.map(|_| ())
    }

    async fn has_power(&mut self) -> bool {
        self.ask(Ask::HasPower).await == Ok(true)
    }

    async fn set_power(&mut self, is_on: bool) -> Result<(), NotSet> {
        self.ask(Ask::Power { is_on }).await.map(|_| ())
    }

    fn let_go(&mut self) {
        let board = &self.turns.pins;
        for place in 0..EVERY {
            if self.does(place).is_some() {
                board.keep(place, None);
            }
        }
        board.keeper.wake();
        self.turns.wake_host();
    }
}

type Station<'s> = station::Station<'s, Work, Its>;

/// What a job of these commands gets from the device.
pub struct PinsDrivers<'d> {
    pub card: &'d dyn Card,
    pub power: &'d mut dyn Power,
    pub wires: &'d mut dyn Wires,
    pub bridge: &'d mut dyn SerialBridge,
    pub ear: &'d mut dyn SerialEar,
    pub reader: &'d mut dyn DoorReader,
    pub clock: &'d dyn Clock,
}

/// The commands of the pins, for as long as this is there. Without drivers they do all but look for chips: the pins
/// themselves are with whoever [keeps](Turns::keep_pins) them.
pub async fn serve_pins(calls: &Calls, mut drivers: Option<PinsDrivers<'_>>) -> ! {
    let mut held = Registers::default();
    let station = Station::new(&calls.turns);
    let does = async |doing: station::Doing<'_, Work, Its>| {
        let Some(PinsDrivers { card, power, wires, bridge, ear, reader, clock }) = &mut drivers else { return };
        let parts = WiredParts {
            power: &mut **power,
            wires: &mut **wires,
            bridge: &mut **bridge,
            ear: &mut **ear,
            reader: &mut **reader,
            files: Files::new(*card),
            clock: *clock,
            change: &|| None,
        };
        let permit = doing.permit().map(|permit| permit as &dyn ports::Permit);
        let (stop, tell) = (doing.stop(), &doing.tell());
        doing
            .go(*clock, || async { ended(perform_wired(&doing.work, parts, &mut held, permit, stop, tell).await) })
            .await;
    };
    let pins = HeldPins { turns: &calls.turns, number: calls.pins.get() };
    station.serve(calls, PinCommands::new(pins, Chips(&station)), does).await
}

/// The wires of a bus, as a command asks for them.
struct Chips<'s>(&'s Station<'s>);

impl Bus for Chips<'_> {
    async fn find_chips(&mut self) -> Option<u128> {
        self.0.start(Work { does: Task::FindChips, takes_over: false, until: Until::Once });
        let mut chips = Some(0);
        loop {
            match self.0.news().await {
                Came::Fact(Its::Chips(found)) => chips = Some(found),
                Came::Fact(Its::LinesLow) => chips = None,
                Came::Fact(_) | Came::Progress(_) => {}
                Came::Over(ending) => {
                    self.0.failed(ending);
                    return chips;
                }
            }
        }
    }
}

impl<P: Pins, B: Bus> Takes for PinCommands<P, B> {
    /// A pin stays after its command, so it is not lent for as long as that runs.
    fn needs(run: &Run) -> Option<Needs> {
        matches!(run, Run::Bus { .. }).then_some(Needs::I2C)
    }
}
