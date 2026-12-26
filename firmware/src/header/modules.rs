// SPDX-License-Identifier: GPL-3.0-only

//! Who has the serial ports. While nobody wants one it waits for an expansion module, writes the log, or rests, as the
//! person's settings say, and lets go at once when somebody asks here. Of those who ask, a job comes before a GPS that
//! listens beside another one.
//!
//! Waiting costs nothing. The port is off, and only the falling edge of a module that calls wakes the chip.

use core::{
    cell::Cell,
    future::pending,
    mem,
    ops::{Deref, DerefMut},
    task::Waker,
};

use embassy_futures::select::{Either, Either3, select, select3};
use embassy_stm32::gpio::Pull;
use embassy_sync::{
    blocking_mutex::{CriticalSectionMutex, raw::CriticalSectionRawMutex},
    signal::Signal,
    waitqueue::AtomicWaker,
};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_expansion::{End, Host, Order, Port as ModulePort, PortUse, Power};
use oxiflipper_header::{Line, Unfit};
use oxiflipper_ports::{Connected, Holder, ModuleEnd, Taken};
use oxiflipper_services::{
    Text,
    log::{LONGEST, Read, Reader},
};

use super::{
    Header, Loose,
    edges::{self, Edges},
    five_volts::Feed,
    serial::{Came, Closed, Own, Port, Which},
};
use crate::{
    log,
    shared::{LowPowerSerial, Serial, Shared, Supply},
    turns::{Rest, Turn, Turns},
};

/// What the person chose. Nobody reads the file about modules yet, so they are where a new Flipper has them: on TX and RX.
/// Where the log goes is kept with the date, and `main` says it.
#[derive(Clone, Copy)]
struct Settings {
    modules: Option<Which>,
    log: Option<(Which, Line)>,
}

static SETTINGS: CriticalSectionMutex<Cell<Settings>> =
    CriticalSectionMutex::new(Cell::new(Settings { modules: Some(Which::Usart), log: None }));

/// Those who have a port or wait for it.
#[derive(Clone, Copy)]
struct Wanted {
    jobs: u8,
    /// The job that has it, or that was the first to ask.
    by: &'static str,
    /// They only listen to what is plugged in there, and let go when a job comes.
    beside: u8,
}

const NOBODY: Wanted = Wanted { jobs: 0, by: "", beside: 0 };

static WANTED: [CriticalSectionMutex<Wanted>; 2] = [const { CriticalSectionMutex::new(NOBODY) }; 2];
/// The settings are others, or somebody came or went.
static NEWS: [Signal<CriticalSectionRawMutex, ()>; 2] = [Signal::new(), Signal::new()];
/// For a job that has to ask again once a port is free.
static FREED: [AtomicWaker; 2] = [AtomicWaker::new(), AtomicWaker::new()];

fn wanted(port: Which) -> Wanted {
    WANTED[port as usize].lock(|all| *all)
}

fn tell_all() {
    for news in &NEWS {
        news.signal(());
    }
}

/// Where to look for modules, or nowhere. One that is connected elsewhere is let go.
pub fn listen(port: Option<Which>) {
    SETTINGS.lock(|all| all.set(Settings { modules: port, ..all.get() }));
    tell_all();
}

/// Where the log goes, or nowhere. A line that the port cannot do changes nothing.
pub fn log_to(place: Option<(Which, Line)>) -> Result<(), Unfit> {
    if let Some((port, line)) = place {
        port.fit(line)?;
    }
    SETTINGS.lock(|all| all.set(Settings { log: place, ..all.get() }));
    tell_all();
    Ok(())
}

/// One of the ports with its pins, for a job, until this is dropped.
pub struct Lent<T: Rest + 'static> {
    /// Dropped first, so that what waits in the background finds the port at rest.
    turn: Turn<'static, T>,
    _wish: Wish,
}

impl<T: Rest> Deref for Lent<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.turn
    }
}

impl<T: Rest> DerefMut for Lent<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.turn
    }
}

/// While there is one, nothing in the background takes the port.
struct Wish {
    port: Which,
    /// The name of the job. There is none for who listens beside one.
    by: Option<&'static str>,
}

impl Wish {
    fn new(port: Which, by: Option<&'static str>) -> Self {
        WANTED[port as usize].lock(|all| match by {
            Some(name) => {
                if all.jobs == 0 {
                    all.by = name;
                }
                all.jobs += 1;
            }
            None => all.beside += 1,
        });
        NEWS[port as usize].signal(());
        Self { port, by }
    }

    fn came_true(&self) {
        if let Some(name) = self.by {
            WANTED[self.port as usize].lock(|all| all.by = name);
        }
    }
}

impl Drop for Wish {
    fn drop(&mut self) {
        WANTED[self.port as usize].lock(|all| match self.by {
            Some(_) => all.jobs -= 1,
            None => all.beside -= 1,
        });
        NEWS[self.port as usize].signal(());
        FREED[self.port as usize].wake();
    }
}

/// TX and RX, from whatever has them in the background. It waits for another job that does. `by` is the name that the
/// person knows this one by, for who is told that they are taken.
pub async fn serial(shared: &'static Shared, by: &'static str) -> Lent<Serial> {
    Asking::new(shared, Which::Usart, by).serial().await
}

/// The same for C1 and C0, also when they are for I2C.
pub async fn low_power_serial(shared: &'static Shared, by: &'static str) -> Lent<LowPowerSerial> {
    Asking::new(shared, Which::Lpuart, by).low_power_serial().await
}

/// Somebody who wants a port. What works there in the background stops as soon as there is one of these.
pub struct Asking {
    shared: &'static Shared,
    wish: Wish,
}

impl Asking {
    pub fn new(shared: &'static Shared, port: Which, by: &'static str) -> Self {
        Self { shared, wish: Wish::new(port, Some(by)) }
    }

    async fn serial(self) -> Lent<Serial> {
        let turn = self.shared.serial.take().await;
        self.wish.came_true();
        Lent { turn, _wish: self.wish }
    }

    pub async fn low_power_serial(self) -> Lent<LowPowerSerial> {
        let turn = self.shared.low_power_serial.take().await;
        self.wish.came_true();
        Lent { turn, _wish: self.wish }
    }

    /// The port, unless somebody still has it. Then the waker is told when to ask again.
    fn get(self, waker: Option<&Waker>) -> Result<LentPort, Self> {
        let Self { shared, wish } = self;
        if let Some(waker) = waker {
            FREED[wish.port as usize].register(waker);
        }
        let turn = match wish.port {
            Which::Usart => shared.serial.try_take().map(Kept::Usart),
            Which::Lpuart => shared.low_power_serial.try_take().map(Kept::Lpuart),
        };
        match turn {
            Some(turn) => {
                wish.came_true();
                Ok(LentPort { _turn: turn, wish })
            }
            None => Err(Self { shared, wish }),
        }
    }
}

/// One of the ports, whichever it is, until this is dropped.
pub struct LentPort {
    /// Dropped first, as in [`Lent`].
    _turn: Kept,
    wish: Wish,
}

#[expect(dead_code, reason = "they are only here to be dropped")]
enum Kept {
    Usart(Turn<'static, Serial>),
    Lpuart(Turn<'static, LowPowerSerial>),
}

impl LentPort {
    pub const fn which(&self) -> Which {
        self.wish.port
    }
}

/// A place at a port for who is only asked now and then: first in the line for it, and then with it open.
pub struct Seat {
    line: Line,
    asking: Option<Asking>,
    own: Option<Own>,
}

impl Seat {
    /// For a job, by its name.
    pub fn new(shared: &'static Shared, port: Which, line: Line, by: &'static str) -> Self {
        Self { line, asking: Some(Asking::new(shared, port, by)), own: None }
    }

    /// For who listens beside a job. It lets go with [`Self::make_room`].
    pub fn beside(shared: &'static Shared, port: Which, line: Line) -> Self {
        Self { line, asking: Some(Asking { shared, wish: Wish::new(port, None) }), own: None }
    }

    /// The port, once it is there. Else the waker is told when to look again.
    pub fn own(&mut self, waker: Option<&Waker>) -> Option<&mut Own> {
        if let Some(asking) = self.asking.take() {
            match asking.get(waker) {
                Ok(lent) => match Own::new(lent, self.line) {
                    Ok(own) => self.own = Some(own),
                    Err(why) => defmt::warn!("a serial port does not open: {}", defmt::Debug2Format(&why)),
                },
                Err(asking) => self.asking = Some(asking),
            }
        }
        self.own.as_mut()
    }

    /// Another speed or format. One that the port cannot do changes nothing.
    pub fn change(&mut self, line: Line) {
        self.line = line;
        if let Some(own) = &mut self.own
            && let Err(why) = own.change(line)
        {
            defmt::warn!("a serial port stays as it is: {}", defmt::Debug2Format(&why));
        }
    }

    /// Lets go of the port when a job wants it, and waits for it to come back.
    pub fn make_room(&mut self, shared: &'static Shared) {
        let Some(own) = self.own.take_if(|own| wanted(own.which()).jobs > 0) else { return };
        // This one asks before the other one is gone, so that nothing in the background starts in between.
        self.asking = Some(Asking { shared, wish: Wish::new(own.which(), None) });
        drop(own);
    }
}

/// Whether a job may ask for the port now, or who has it. What works in the background always lets go, but for a module
/// that is connected: it does when the person or whoever asks said so.
pub fn may_ask(port: Which, takes_over: bool) -> Result<(), Taken> {
    let now = wanted(port);
    if now.jobs > 0 {
        return Err(Taken { by: Holder::of(now.by), is_cable: false });
    }
    let is_there = PLUGGED.lock(|now| now.module.is_some_and(|(place, _)| place == port));
    // A module has no name.
    if is_there && !takes_over { Err(Taken::default()) } else { Ok(()) }
}

/// The module that is there.
pub fn connected() -> Option<Connected> {
    PLUGGED.lock(|now| now.module.map(|(_, module)| module))
}

/// Why the last one is not there any more.
pub fn last_end() -> Option<ModuleEnd> {
    PLUGGED.lock(|now| now.last_end)
}

struct Plugged {
    module: Option<(Which, Connected)>,
    last_end: Option<ModuleEnd>,
}

static PLUGGED: CriticalSectionMutex<Plugged> = CriticalSectionMutex::new(Plugged { module: None, last_end: None });

/// The module on this port is gone, if there was one.
fn gone(port: Which, why: ModuleEnd) {
    PLUGGED.lock(|now| {
        if now.module.is_some_and(|(place, _)| place == port) {
            *now = Plugged { module: None, last_end: Some(why) };
        }
    });
}

const fn seen(end: End) -> ModuleEnd {
    match end {
        End::Silent | End::Unconfirmed | End::SessionStuck => ModuleEnd::Quiet,
        End::Line | End::Damaged(_) | End::OutOfTurn | End::Refused => ModuleEnd::Garbled,
        End::SessionOver | End::PortTaken => ModuleEnd::LetGo,
    }
}

#[embassy_executor::task(pool_size = 2)]
pub async fn run(port: Which, shared: &'static Shared) {
    match port {
        Which::Usart => {
            serve(port, shared, &shared.serial, |part| Header::new(None, None, Some(part), None, None)).await
        }
        Which::Lpuart => {
            serve(port, shared, &shared.low_power_serial, |part| Header::new(None, None, None, Some(part), None)).await
        }
    }
}

async fn serve<T: Rest>(
    port: Which,
    shared: &'static Shared,
    turns: &'static Turns<T>,
    header: fn(&mut T) -> Header<'_>,
) {
    let news = &NEWS[port as usize];
    // From the oldest line on, for who chooses a port only now.
    let mut reader = log::reader();
    loop {
        let now = SETTINGS.lock(|cell| cell.get());
        let listens = now.modules == Some(port);
        let log = now.log.filter(|(other, _)| *other == port).map(|(_, line)| line);
        let wanted = wanted(port);
        if wanted.jobs + wanted.beside > 0 || (!listens && log.is_none()) {
            // Nothing of the background has it by now.
            FREED[port as usize].wake();
            news.wait().await;
            continue;
        }
        let mut turn = turns.take_asleep().await;
        let header = header(&mut turn);
        // Dropped halfway, all of it lets go: a module finds out because nobody answers.
        if let Either::Second(Err(why)) =
            select(news.wait(), work(&header, &shared.supply, port, listens, log, &mut reader)).await
        {
            defmt::warn!("a serial port does not open: {}", defmt::Debug2Format(&why));
            news.wait().await;
        }
    }
}

/// What the port is for now.
enum Now<'h> {
    Rests,
    Listens(Listens<'h>),
    Speaks(Port<'h>),
}

/// A module may call. The port is off, and so it is there for the log.
struct Listens<'h> {
    _edge: edges::Line<'h>,
    /// Its pull holds the line up.
    _wire: Loose<'h>,
}

enum Event {
    Called,
    Came(Came),
    Time,
    Log,
}

/// The line fell while the port waited for a module.
static CALLED: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// What a module had is not there any more when nobody talks to it.
struct Served {
    port: Which,
    feed: Option<Feed>,
    /// A card that hangs would turn off the 3.3 V, which the module may live from.
    supply: Option<Turn<'static, Supply>>,
}

impl Drop for Served {
    fn drop(&mut self) {
        gone(self.port, ModuleEnd::LetGo);
    }
}

async fn work(
    header: &Header<'_>,
    supply: &'static Turns<Supply>,
    port: Which,
    listens: bool,
    log: Option<Line>,
    reader: &mut Reader,
) -> Result<(), Closed> {
    if !listens {
        let Some(line) = log else { return Ok(()) };
        loop {
            send_log(header, port, line, reader).await?;
            log::more(reader).await;
        }
    }

    let mut served = Served { port, feed: None, supply: None };
    let mut speed = 0;
    let place = match port {
        Which::Usart => ModulePort::Usart,
        Which::Lpuart => ModulePort::Lpuart,
    };
    let mut host = Host::new(Some(place));
    let mut now = Now::Rests;
    let mut bytes = [0; 64];
    // The ones that came and that the host did not take yet: it says when it has to do something first.
    let mut waiting = 0..0;
    loop {
        while let Some(order) = host.next(millis()) {
            match order {
                Order::Port(PortUse::Free) => now = Now::Rests,
                Order::Port(PortUse::Listen(_)) => {
                    // What had the pins goes before others have them.
                    drop(mem::replace(&mut now, Now::Rests));
                    now = Now::Listens(listen_on(header, port).await?);
                }
                // All that was sent is out, because `say` waits for that.
                Order::Port(PortUse::Speak { speed: wanted, .. }) => {
                    speed = wanted;
                    if let Now::Speaks(open) = &mut now {
                        open.change(Line::at(speed)).map_err(Closed::Unfit)?;
                    } else {
                        drop(mem::replace(&mut now, Now::Rests));
                        now = Now::Speaks(Port::new(header, port, Line::at(speed))?);
                    }
                    PLUGGED.lock(|now| {
                        if let Some((_, module)) = &mut now.module {
                            module.speed = speed;
                        }
                    });
                }
                Order::Send(packet) => {
                    if let Now::Speaks(open) = &mut now {
                        open.speaks.say(&packet).await;
                    }
                }
                Order::Power(power) => served.feed = (power == Power::On).then(Feed::new),
                Order::Connected => {
                    defmt::info!("a module is there");
                    // Another speed comes with the next order.
                    let module = Connected { speed, since: millis() };
                    PLUGGED.lock(|now| now.module = Some((port, module)));
                    // The card may have them off right now, and the module does not wait for it.
                    served.supply = supply.try_take();
                }
                // Nobody answers the messages that go through it yet, and the module hears that.
                Order::OpenSession => host.opened(false, millis()),
                Order::CloseSession => {}
                Order::Gone(why) => {
                    defmt::info!("the module is gone: {}", defmt::Debug2Format(&why));
                    gone(port, seen(why));
                    served.supply = None;
                }
            }
        }
        if !waiting.is_empty() {
            waiting.start += host.feed(&bytes[waiting.clone()], millis());
            continue;
        }

        let time = until(host.wakes_at());
        let event = match &mut now {
            Now::Rests => {
                time.await;
                Event::Time
            }
            Now::Speaks(open) => match select(open.hears.hear(&mut bytes), time).await {
                Either::First(came) => Event::Came(came),
                Either::Second(()) => Event::Time,
            },
            Now::Listens(_) => {
                if let Some(line) = log {
                    send_log(header, port, line, reader).await?;
                }
                let more = async {
                    if log.is_none() {
                        pending::<()>().await;
                    }
                    log::more(reader).await;
                };
                match select3(CALLED.wait(), time, more).await {
                    Either3::First(()) => Event::Called,
                    Either3::Second(()) => Event::Time,
                    Either3::Third(()) => Event::Log,
                }
            }
        };
        match event {
            Event::Called => host.called(millis()),
            Event::Came(Came::Bytes(count)) => waiting = 0..count,
            Event::Came(Came::Quiet) => {}
            Event::Came(Came::Late(_) | Came::Wrong(_)) => host.line_error(millis()),
            Event::Time => host.tick(millis()),
            Event::Log => {}
        }
    }
}

/// Sends the lines that are new. The port is on only meanwhile, so the chip can sleep between them.
async fn send_log(header: &Header<'_>, port: Which, line: Line, reader: &mut Reader) -> Result<(), Closed> {
    let mut room = [0; LONGEST];
    let mut open = None;
    while let Some(read) = log::read(reader, &mut room) {
        // The line, and what upstream puts around it.
        let text = match read {
            Read::Line(line) => Text::<{ LONGEST + 48 }>::from_format(format_args!("{line}")),
            Read::Lost(count) => Text::from_format(format_args!("{count} lines were lost\r\n")),
        };
        let open = match &mut open {
            Some(open) => open,
            None => open.insert(Port::that_speaks(header, port, line)?),
        };
        open.speaks.say(text.as_str().as_bytes()).await;
    }
    Ok(())
}

async fn listen_on<'h>(header: &'h Header<'_>, port: Which) -> Result<Listens<'h>, Closed> {
    let pin = port.hears_on();
    let mut wire = header.pin(pin)?;
    wire.hear(Pull::Up);
    // The pull needs a moment for what is plugged in, and that is no call.
    Timer::after_millis(1).await;
    CALLED.reset();
    let edge = edges::Line::new(header, pin, Edges::Falling, |_, _| CALLED.signal(()))?;
    Ok(Listens { _edge: edge, _wire: wire })
}

/// Since the start, in milliseconds.
fn millis() -> u64 {
    Instant::now().as_millis()
}

async fn until(time: Option<u64>) {
    match time {
        // One tick more, because a millisecond is no whole number of them and this may not be too early.
        Some(time) => Timer::at(Instant::from_millis(time) + Duration::from_ticks(1)).await,
        None => pending().await,
    }
}
