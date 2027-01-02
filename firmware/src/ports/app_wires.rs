// SPDX-License-Identifier: GPL-3.0-only

//! The pins on top and the buses on them for an app, which gets here only what [`oxiflipper_sandbox`] lets through. Who
//! has which pin is for `header::owner` to know, and the app hears it as it is.
//!
//! [`AppWires`] is all that the app has there. Three work with it, in one task: [`Hand`] does what the app asks for,
//! [`keep`](AppWires::keep) goes on with what works by itself and lets go for whoever needs a pin more, and
//! [`next`](AppWires::next) says what the app hears of it. When the `Hand` is dropped, all of it is over, wherever a transfer was.

use core::{
    cell::RefCell,
    convert::Infallible,
    future::{Future, poll_fn},
    pin::{Pin, pin},
    task::{Context, Poll},
};

use embassy_futures::select::{Either, Either3, select, select3};
use embassy_stm32::gpio::Level;
use embassy_time::{Duration, Instant, with_timeout};
use oxiflipper_calls::{REQUEST, Wired, Writer, put_pin_news};
use oxiflipper_header::{Hearing, Moment, Pin as Wire, State as Supply, Why};
use oxiflipper_kit::{By, Ending, Missing, News, OnBus, Part, Pin as KitPin, Refusal, SerialPort, signal};
use oxiflipper_ports::{Holder, Taken};
use oxiflipper_sandbox::{Act, Can, Drivers, Window, serve};
use oxiflipper_signal::Pulse;

use crate::{
    arena::Arena,
    header::{
        self, Header, Loose,
        edges::{self, is_high},
        five_volts,
        heard::{self, Looks},
        modules,
        owner::{Ask, HeldBench, Loan, Lost, Parts, Wish},
        row::Now,
        wires::Words,
    },
    power,
    shared::Shared,
};

mod buses;
mod pins;
mod volts;

use buses::{OnI2c, OnSpi, Serial};
use pins::{Does, Gather, Own, Playing, Sampling};
use volts::Volts;

/// How long to wait for whoever lets go of a pin. It does so at once, so one that does not is stuck.
const PATIENCE: Duration = Duration::from_millis(500);
/// For how long what comes is gathered, so that the app is not told of each edge and each byte apart.
const GATHER: Duration = Duration::from_millis(5);

/// Two pins share it.
const LINE_7: Parts = Parts::line(7);

/// It is somebody's who is no app and no module.
const OTHER: Refusal = Refusal::InUse(By::Other);

/// All that one app has on the pins.
pub struct AppWires {
    name: Holder,
    shared: &'static Shared,
    arena: &'static Arena,
    state: RefCell<State>,
}

/// What does the app's work. There is one at a time.
pub struct Hand<'a> {
    wires: &'a AppWires,
    /// What a transfer sends and gets.
    words: Words,
}

/// Where [`AppWires::next`] puts what is longer than a few bytes.
pub enum Room {
    Empty,
    Bytes([u8; 512]),
    Pulses([Pulse; 128]),
    Samples([u16; 256]),
    OnBus([OnBus; 256]),
}

/// What the app hears next. The longer ones are in the [`Room`], and this is how many.
enum Fresh {
    Small(News<'static>),
    Bytes(u8, usize),
    Pulses(KitPin, usize),
    Samples(usize),
    OnBus(usize),
}

struct State {
    pins: [Option<Own>; KitPin::ALL.len()],
    /// The one line that two pins of the header share while nobody has the bench, with the pin that it is for.
    line_7: Option<Loan>,
    row: Option<Playing>,
    /// Pulses or bits of which not all came yet.
    gather: Option<Gather>,
    samples: Option<Sampling>,
    /// It is only on for a question, and stays on for the next one.
    converter: Option<(header::converter::Converter<'static>, Loan)>,
    looks: Option<Looks<'static>>,
    i2c: Option<OnI2c>,
    spi: Option<OnSpi>,
    serial: [Option<Serial>; 2],
    /// For what is asked now, until that has it: a bus, a pin to measure, or the line of a pin.
    lent: Option<Loan>,
    volts: Volts,
    /// After all that can have something of it.
    bench: Option<HeldBench>,

    is_locked: bool,
    /// What the app was not told yet: what is over, and where something was lost, by the number of the pin in its list.
    ended: [Option<News<'static>>; PARTS.len()],
    over: u16,
    broken: u16,
    bus_broken: bool,
    sent: [bool; 2],
    /// Where to begin to look for news, so that each has its turn.
    turn: usize,
    /// The start of the clock that the app gets.
    start: Moment,
}

/// What an app has to be lent before something can be done. Until then these pins of it are at rest, as [`Does::Nothing`].
#[derive(Default)]
struct Needs {
    /// See [`bit`].
    pins: u16,
    more: Option<Parts>,
}

const PARTS: [Part; 5] = [Part::Pins, Part::I2c, Part::Spi, Part::Serial, Part::Power];
/// What can have news: the edges, their silences, the converter, the bus that is overheard, and two ports.
const SOURCES: usize = 6;

impl AppWires {
    /// `name` is what a person reads who wants a pin that the app has.
    pub fn new(name: &str, shared: &'static Shared, arena: &'static Arena) -> Self {
        Self { name: Holder::of(name), shared, arena, state: RefCell::new(State::new()) }
    }

    /// Does what the app behind this window asks for, and tells it what comes of it. It goes on beside
    /// [`keep`](Self::keep), for as long as the app is open.
    pub async fn serve(&self, window: &Window, room: &mut Room) -> Infallible {
        let mut person = |act| match act {
            Act::Locks(is_locked) => self.lock(is_locked),
            Act::Key(false) => self.key_up(),
            Act::Key(true) | Act::Leaves(_) => {}
        };
        let news = async {
            loop {
                if let Some(news) = window.idle(self.next(room)).await {
                    window.tell(&news, put_pin_news);
                }
            }
        };
        let (mut hand, mut answer) = (self.hand(), [0; REQUEST]);
        match select3(window.watch(&mut person), serve(window, &mut hand, &mut answer), news).await {
            Either3::First(never) | Either3::Second(never) | Either3::Third(never) => never,
        }
    }

    pub const fn hand(&self) -> Hand<'_> {
        Hand { wires: self, words: Words::new() }
    }

    /// Goes on with what works by itself. It is polled for as long as the app is there, also while it is busy or hangs,
    /// and by the same task as all the rest here.
    pub async fn keep(&self) -> Infallible {
        poll_fn(|context| {
            self.with(|state| state.keep(context, &self.name));
            Poll::Pending
        })
        .await
    }

    /// Waits for the next thing to tell the app, which is idle meanwhile. Nothing is lost when this is dropped.
    pub async fn next<'r>(&self, room: &'r mut Room) -> News<'r> {
        let fresh = poll_fn(|context| self.with(|state| state.poll_fresh(context, room))).await;
        match (fresh, room) {
            (Fresh::Small(told), _) => told,
            (Fresh::Bytes(channel, count), Room::Bytes(bytes)) => News::Bytes(Part::Serial, channel, &bytes[..count]),
            (Fresh::Pulses(pin, count), Room::Pulses(pulses)) => News::PinPulses(pin, &pulses[..count]),
            (Fresh::Samples(count), Room::Samples(samples)) => News::Samples(&samples[..count]),
            (Fresh::OnBus(count), Room::OnBus(heard)) => News::OnBus(&heard[..count]),
            _ => BROKEN,
        }
    }

    /// Under the lock what a key began is over, but for the 5 V. What the app listens to is not told, and goes on after it.
    pub fn lock(&self, is_locked: bool) {
        self.with(|state| {
            if is_locked && !state.is_locked {
                state.stop_serving();
                state.tidy();
            }
            state.is_locked = is_locked;
        });
    }

    /// The key came up that the app last heard of. Pulses that are [`WhileHeld`](oxiflipper_kit::Lasts::WhileHeld) end.
    pub fn key_up(&self) {
        self.with(|state| {
            state.key_up();
            state.tidy();
        });
    }

    fn with<R>(&self, act: impl FnOnce(&mut State) -> R) -> R {
        act(&mut self.state.borrow_mut())
    }

    async fn lend(&self, parts: Parts) -> Result<Loan, Refusal> {
        let wish = Ask::new(self.name.as_str(), parts).lend().map_err(|taken| who(&taken))?;
        match with_timeout(PATIENCE, wish).await {
            Ok(Ok(loan)) => Ok(loan),
            _ => Err(OTHER),
        }
    }

    /// Lends what is missing for this. It is the only thing that most of what an app asks for has to wait for.
    async fn get_ready(&self, wired: &Wired<'_>) -> Result<(), Refusal> {
        let mut needs = self.with(|state| state.needs(wired))?;
        while let Some(pin) = first(&mut needs.pins) {
            let loan = self.lend(pins::parts(self::wired(pin))).await?;
            self.with(|state| state.pins[pin as usize] = Some(Own { does: Does::Nothing, loan }));
        }
        if let Some(parts) = needs.more {
            let lent = self.lend(parts).await;
            // A pin is heard without its line too.
            let lent = if parts == LINE_7 { lent.ok() } else { Some(lent?) };
            self.with(|state| state.lent = lent);
        }
        Ok(())
    }

    async fn answer(&self, wired: Wired<'_>, words: &mut Words, to: &mut Writer<'_>) -> Result<(), Refusal> {
        self.get_ready(&wired).await?;
        match wired {
            Wired::Ask { pin, low, .. } => {
                self.with(|state| self.pull_low(state, pin))?;
                pins::rest(low).await;
            }
            Wired::Millivolts(pin) => return self.millivolts(pin).await.map(|millivolts| to.put(millivolts)),
            Wired::Sample { pins, rate } => return self.sample(pins, rate).await,
            Wired::Wave { pin, frequency, duty } => {
                return self.wave(pin, frequency, duty).await.map(|frequency| to.put(frequency));
            }
            Wired::Shift { clock, speed, steps } => return self.shift(clock, speed, steps, to).await,
            Wired::I2c { address, steps } => return self.talk(address, steps.as_slice(), words, to).await,
            Wired::Spi { write, read, goes_on } => return self.exchange(write, Some(read), goes_on, words, to).await,
            Wired::Transfer { bytes, goes_on } => return self.exchange(bytes, None, goes_on, words, to).await,
            Wired::PowerOn => return self.power_on().await,
            _ => {}
        }
        self.with(|state| self.at_once(state, wired, to))
    }

    /// Does what has all that it needs.
    fn at_once(&self, state: &mut State, wired: Wired<'_>, to: &mut Writer<'_>) -> Result<(), Refusal> {
        match wired {
            Wired::Watch { pin, pull } => self.listen(state, pin, pull, None),
            Wired::Listen { pin, pull, silence } => self.listen(state, pin, pull, Some(silence)),
            Wired::Ask { pin, silence, .. } => self.hear_answer(state, pin, silence),
            Wired::Level(pin) => state.level(pin).map(|level| to.put(level)),
            Wired::Drive { pin, how, level } => self.drive(state, pin, how, on_chip(level)),
            Wired::Set(pin, level) => state.set(pin, on_chip(level)),
            Wired::Oppose(pin, other) => state.oppose(pin, other),
            Wired::Pulses { pin, pulses, lasts, goes_on } => self.pulses(state, pin, pulses, lasts, goes_on),
            Wired::Bits { pin, shape, bytes, goes_on } => self.bits(state, pin, shape, bytes, goes_on),
            Wired::Release(pin) => {
                state.release(pin);
                Ok(())
            }
            Wired::OpenI2c { speed } => state.open_i2c(speed),
            Wired::Overhear => state.overhear(),
            Wired::OpenSpi(settings) => self.open_spi(state, settings),
            Wired::OpenSerial(port, ways, settings) => self.open_serial(state, port, ways, settings),
            Wired::Write(port, bytes) => state.write(port, bytes).map(|count| to.put(count)),
            Wired::Close(port) => {
                state.close(port);
                Ok(())
            }
            Wired::RestartPower { off } => self.restart_power(state, off),
            Wired::IsPowerOn => {
                let is_on =
                    power::known().has_cable || matches!(five_volts::supply(), Supply::FromCable | Supply::FromBattery);
                to.put(is_on);
                Ok(())
            }
            // The player of sounds has no way to the pins yet, and there is no driver for a chip that is the device itself.
            // The others had to wait for more, and were answered.
            _ => Err(Refusal::NotPossible),
        }
    }

    /// The bench too, when one of these is only for who has that.
    fn header(&self, state: &mut State, loan: &Loan, parts: Parts) -> Result<Header<'static>, Refusal> {
        if parts.meets(Parts::BROUGHT) {
            state.take_bench(self.shared)?;
        }
        Ok(state.header(loan))
    }
}

/// No more than a row has are ever in a [`Room`].
const BROKEN: News<'static> = News::Broken(Part::Pins, 0);

fn who(taken: &Taken) -> Refusal {
    let is_module = taken.by.as_str().is_empty() && modules::connected().is_some();
    Refusal::InUse(if is_module { By::Module } else { By::Other })
}

/// As the header says it. What another part of the app has is found out before.
const fn refused(why: header::Refusal) -> Refusal {
    match why {
        header::Refusal::InUse => OTHER,
        header::Refusal::Unable => Refusal::NotPossible,
        header::Refusal::Broken => Refusal::Damaged,
        header::Refusal::NoRoom => Refusal::Missing(Missing::Memory),
    }
}

/// Does something with parts that it has in its hand, unless somebody takes them away first.
async fn unless_lost<T>(loan: &Loan, work: Pin<&mut impl Future<Output = T>>) -> Option<T> {
    match select(loan.lost(), work).await {
        Either::First(_) => None,
        Either::Second(done) => Some(done),
    }
}

const fn on_chip(level: signal::Level) -> Level {
    match level {
        signal::Level::Low => Level::Low,
        signal::Level::High => Level::High,
    }
}

const fn of_chip(is_high: bool) -> signal::Level {
    if is_high { signal::Level::High } else { signal::Level::Low }
}

/// Both lists have the pins in the order of the header.
const fn wired(pin: KitPin) -> Wire {
    Wire::ALL[pin as usize]
}

impl Drop for Hand<'_> {
    fn drop(&mut self) {
        self.wires.with(|state| *state = State::new());
    }
}

impl Drivers for Hand<'_> {
    const CAN: Can = Can::WIRED;

    async fn wired(&mut self, wired: Wired<'_>, to: &mut Writer<'_>) -> Result<(), Refusal> {
        let (wires, words) = (self.wires, &mut self.words);
        wires.with(|state| state.end_unfinished(Some(&wired)));
        let done = wires.answer(wired, words, to).await;
        wires.with(|state| {
            state.lent = None;
            for own in &mut state.pins {
                own.take_if(|own| matches!(own.does, Does::Nothing));
            }
            // The lock came while this waited, and what a key began is out of its reach until now.
            if state.is_locked {
                state.stop_serving();
            }
            state.tidy();
        });
        done
    }

    async fn stop(&mut self, part: Part) {
        self.wires.with(|state| {
            state.end_unfinished(None);
            state.stop(part);
            state.tidy();
        });
    }
}

impl State {
    fn new() -> Self {
        Self {
            pins: [const { None }; KitPin::ALL.len()],
            line_7: None,
            row: None,
            gather: None,
            samples: None,
            converter: None,
            looks: None,
            i2c: None,
            spi: None,
            serial: [None, None],
            lent: None,
            volts: Volts::Off,
            bench: None,
            is_locked: false,
            ended: [const { None }; PARTS.len()],
            over: 0,
            broken: 0,
            bus_broken: false,
            sent: [false; 2],
            turn: 0,
            start: edges::now(),
        }
    }

    /// Who of the app has the pin.
    fn user(&self, pin: KitPin) -> Option<Part> {
        let pin = wired(pin);
        let has = |parts: Parts| parts.has(Parts::pin(pin));
        if self.pins[pin as usize].is_some() {
            Some(Part::Pins)
        } else if self.i2c.is_some() && has(OnI2c::PARTS) {
            Some(Part::I2c)
        } else if self.spi.as_ref().is_some_and(|spi| has(spi.parts)) {
            Some(Part::Spi)
        } else if self.serial.iter().flatten().any(|port| has(port.parts)) {
            Some(Part::Serial)
        } else {
            None
        }
    }

    /// Whether this part of the app can have the pins.
    fn check(&self, parts: Parts, by: Part) -> Result<(), Refusal> {
        for pin in KitPin::ALL.into_iter().filter(|pin| parts.has(Parts::pin(wired(*pin)))) {
            if let Some(user) = self.user(pin).filter(|user| *user != by) {
                return Err(Refusal::InUse(By::App(user)));
            }
        }
        Ok(())
    }

    /// What has to be lent first. What the app has of it already stops here.
    fn needs(&mut self, wired: &Wired<'_>) -> Result<Needs, Refusal> {
        let mut needs = Needs::default();
        match *wired {
            Wired::Watch { pin, .. } | Wired::Listen { pin, .. } | Wired::Ask { pin, .. } => {
                self.rest(pin, &mut needs)?;
                if self::wired(pin).line() == Some(7) && self.line_7.is_none() {
                    needs.more = Some(LINE_7);
                }
            }
            Wired::Millivolts(pin) => needs.more = self.needs_to_measure(pin)?,
            Wired::Sample { pins, rate } => self.needs_to_sample(pins, rate, &mut needs)?,
            Wired::Drive { pin, .. } => {
                self.end_row(pin);
                self.part(pin);
                // One that drives already changes without a rest in between.
                if !matches!(&self.pins[pin as usize], Some(Own { does: Does::Drives(_), .. })) {
                    self.rest(pin, &mut needs)?;
                }
            }
            Wired::Shift { clock, speed, steps } => self.needs_to_shift(clock, speed, steps, &mut needs)?,
            Wired::OpenI2c { .. } | Wired::Overhear => {
                self.check(OnI2c::PARTS, Part::I2c)?;
                self.bus_broken = false;
                self.lent = self.i2c.take().map(|i2c| i2c.loan);
                needs.more = self.lent.is_none().then_some(OnI2c::PARTS);
            }
            Wired::OpenSpi(settings) => {
                let parts = OnSpi::parts(&settings)?;
                self.check(parts, Part::Spi)?;
                self.lent = self.spi.take().filter(|spi| spi.parts == parts).map(|spi| spi.loan);
                needs.more = self.lent.is_none().then_some(parts);
            }
            Wired::OpenSerial(port, ways, settings) => {
                let parts = Serial::wiring(port, ways, &settings)?.0;
                self.check(parts, Part::Serial)?;
                let other = self.serial[1 - port as usize].as_ref();
                // Its own part is not among them, so what is left are the pins.
                if other.is_some_and(|other| other.parts.meets(parts)) {
                    return Err(Refusal::InUse(By::App(Part::Serial)));
                }
                self.sent[port as usize] = false;
                let had = self.serial[port as usize].take();
                self.lent = had.filter(|port| port.parts == parts).map(|port| port.loan);
                needs.more = self.lent.is_none().then_some(parts);
            }
            _ => {}
        }
        Ok(needs)
    }

    fn header(&self, loan: &Loan) -> Header<'static> {
        match &self.bench {
            Some(bench) => loan.with(bench.brings()),
            None => **loan,
        }
    }

    fn take_bench(&mut self, shared: &'static Shared) -> Result<(), Refusal> {
        if self.bench.is_none() {
            let turn = shared.bench.try_take().ok_or(OTHER)?;
            // SAFETY: all that is made with it is in this state, which drops the bench last and by itself only when nothing
            // of it is out, or in a transfer of the `Hand`, which has to be dropped before the `Hand` can end all this.
            self.bench = Some(unsafe { HeldBench::new(turn) });
        }
        Ok(())
    }

    /// Lets go of what is only there for something that is over.
    fn tidy(&mut self) {
        let mut looks = self.pins.iter().flatten().filter_map(Own::looks);
        match looks.next() {
            None => self.looks = None,
            Some(first) => {
                let is_fast = first || looks.any(|is_fast| is_fast);
                if let Some(looks) = &mut self.looks {
                    looks.every(if is_fast { Looks::FAST } else { Looks::SLOW });
                }
            }
        }
        self.bench.take_if(|bench| !bench.is_used());
    }

    /// What came in pieces is over when something else is asked for, or nothing any more.
    fn end_unfinished(&mut self, now: Option<&Wired<'_>>) {
        self.gather.take_if(|gather| !now.is_some_and(|now| gather.goes_on_with(now)));
        if !matches!(now, Some(Wired::Spi { .. } | Wired::Transfer { .. }))
            && let Some(spi) = &mut self.spi
            && spi.chip.is_selected()
        {
            spi.chip.let_go();
        }
    }

    fn stop(&mut self, part: Part) {
        match part {
            Part::Pins => self.stop_pins(),
            Part::I2c => (self.i2c, self.bus_broken) = (None, false),
            Part::Spi => self.spi = None,
            Part::Serial => (self.serial, self.sent) = ([None, None], [false; 2]),
            Part::Power => self.volts = Volts::Off,
            _ => {}
        }
        self.tell_end(part, None);
    }

    fn tell_end(&mut self, part: Part, told: Option<News<'static>>) {
        if let Some(at) = PARTS.iter().position(|other| *other == part) {
            self.ended[at] = told;
        }
    }

    /// Somebody else has something of this part now.
    fn lose(&mut self, part: Part) {
        self.stop(part);
        self.tell_end(part, Some(News::Lost(part, OTHER)));
    }

    fn stop_serving(&mut self) {
        self.end_unfinished(None);
        let ended = |part| Some(News::Ended(part, Ending::Stopped));
        if self.stop_driving() {
            self.tell_end(Part::Pins, ended(Part::Pins));
        }
        if self.spi.take().is_some() {
            self.tell_end(Part::Spi, ended(Part::Spi));
        }
        let mut talked = false;
        for (port, sent) in self.serial.iter_mut().zip(&mut self.sent) {
            if port.take_if(|port| port.talks).is_some() {
                (talked, *sent) = (true, false);
            }
        }
        if talked {
            self.tell_end(Part::Serial, ended(Part::Serial));
        }
    }

    fn keep(&mut self, context: &mut Context<'_>, name: &Holder) {
        let waker = Some(context.waker());
        let is_lost = |loan: &Loan| loan.look(waker).is_ready();
        let had_told = self.has_told();
        let mut soon = None;

        let pins = self.pins.iter().flatten().map(|own| &own.loan).chain(&self.line_7);
        if pins.chain(self.samples.as_ref().map(|samples| &samples.loan)).any(is_lost) {
            self.lose(Part::Pins);
        }
        self.converter.take_if(|(_, loan)| is_lost(loan));
        if self.i2c.as_ref().is_some_and(|i2c| is_lost(&i2c.loan)) {
            self.lose(Part::I2c);
        }
        if self.spi.as_ref().is_some_and(|spi| is_lost(&spi.loan)) {
            self.lose(Part::Spi);
        }
        if self.serial.iter().flatten().any(|port| is_lost(&port.loan)) {
            self.lose(Part::Serial);
        }

        match self.row.as_ref().map(|playing| (playing.pin, playing.row.look(context.waker()))) {
            None | Some((_, Now::Plays)) => {}
            Some((_, Now::Ends)) => sooner(&mut soon, Instant::now() + Duration::from_millis(1)),
            Some((pin, how)) => {
                self.row = None;
                self.over |= bit(pin);
                if how == Now::Late {
                    self.broken |= bit(pin);
                }
            }
        }
        if let Some(then) = self.i2c.as_mut().and_then(|i2c| i2c.go_on(&mut self.bus_broken)) {
            sooner(&mut soon, then);
        }
        for (port, sent) in self.serial.iter_mut().zip(&mut self.sent) {
            *sent |= port.as_mut().is_some_and(|port| port.port.poll_out(context).is_ready());
        }
        match self.volts.go_on(context, name) {
            Ok(then) => then.into_iter().for_each(|then| sooner(&mut soon, then)),
            Err(why) => self.tell_end(Part::Power, Some(News::Ended(Part::Power, Ending::Refused(why)))),
        }

        self.tidy();
        if !had_told && self.has_told() {
            // Whoever waits in `next` may have been polled before this.
            context.waker().wake_by_ref();
        }
        wake_at(soon, context);
    }

    /// Whether something waits that is told also under the lock.
    fn has_told(&self) -> bool {
        self.ended.iter().any(Option::is_some)
            || self.over | self.broken != 0
            || self.bus_broken
            || self.sent != [false; 2]
    }

    fn poll_fresh(&mut self, context: &mut Context<'_>, room: &mut Room) -> Poll<Fresh> {
        // It answered, so nothing more of that comes.
        self.end_unfinished(None);
        if let Some(told) = self.ended.iter_mut().find_map(Option::take) {
            return Poll::Ready(Fresh::Small(told));
        }
        if self.is_locked {
            return Poll::Pending;
        }
        if let Some(told) = self.small() {
            return Poll::Ready(Fresh::Small(told));
        }
        let mut soon = None;
        for after in 0..SOURCES {
            let source = (self.turn + after) % SOURCES;
            let fresh = match source {
                0 => self.edges(context, room, &mut soon),
                1 => self.silence(&mut soon),
                2 => self.sampled(room, &mut soon),
                3 => self.i2c.as_mut().and_then(|i2c| i2c.heard(context, room, &mut soon)),
                4 => self.serial[0].as_mut().and_then(|port| port.hear(context, room, 0)),
                _ => self.serial[1].as_mut().and_then(|port| port.hear(context, room, 1)),
            };
            if let Some(fresh) = fresh {
                self.turn = source + 1;
                return Poll::Ready(fresh);
            }
        }
        wake_at(soon, context);
        Poll::Pending
    }

    fn small(&mut self) -> Option<News<'static>> {
        // What was lost comes before the end of it.
        if let Some(pin) = first(&mut self.broken) {
            return Some(News::Broken(Part::Pins, pin.number()));
        }
        if let Some(pin) = first(&mut self.over) {
            return Some(News::PulsesOver(pin));
        }
        if core::mem::take(&mut self.bus_broken) {
            return Some(News::Broken(Part::I2c, 0));
        }
        let port = [SerialPort::Main, SerialPort::Second].into_iter().find(|port| self.sent[*port as usize])?;
        self.sent[port as usize] = false;
        Some(News::Sent(Part::Serial, port.channel()))
    }
}

/// Takes the first one out.
fn first(pins: &mut u16) -> Option<KitPin> {
    let pin = *KitPin::ALL.get(pins.trailing_zeros() as usize)?;
    *pins &= *pins - 1;
    Some(pin)
}

const fn bit(pin: KitPin) -> u16 {
    1 << pin as u8
}

fn sooner(soon: &mut Option<Instant>, then: Instant) {
    *soon = Some(soon.map_or(then, |soon| soon.min(then)));
}

fn wake_at(soon: Option<Instant>, context: &Context<'_>) {
    if let Some(then) = soon {
        embassy_time_driver::schedule_wake(then.as_ticks(), context.waker());
    }
}
