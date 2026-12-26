// SPDX-License-Identifier: GPL-3.0-only

//! What the serial ports do while no job has them: each waits for an expansion module, writes the log, or rests. Whoever
//! wants one asks here, and gets it from whatever is there. The person's settings say what a port does.
//!
//! Waiting costs nothing. The port is off, and only the falling edge of a module that calls wakes the chip.

use core::{
    cell::Cell,
    future::pending,
    mem,
    ops::{Deref, DerefMut},
    sync::atomic::{AtomicU8, Ordering::Relaxed},
};

use embassy_futures::select::{Either, Either3, select, select3};
use embassy_stm32::gpio::Pull;
use embassy_sync::{
    blocking_mutex::{CriticalSectionMutex, raw::CriticalSectionRawMutex},
    signal::Signal,
};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_expansion::{Host, Order, Port as ModulePort, PortUse, Power};
use oxiflipper_header::{Line, Unfit};
use oxiflipper_services::{
    Text,
    log::{LONGEST, Level, Read, Reader},
};

use super::{
    Header, Loose,
    edges::{self, Edges},
    five_volts::Feed,
    serial::{Came, Closed, Port, Which},
};
use crate::{
    arena::Arena,
    log,
    placed::Placed,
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

/// How many jobs have each port or wait for it.
static WANTED: [AtomicU8; 2] = [AtomicU8::new(0), AtomicU8::new(0)];
/// The settings are others, or somebody came or went.
static NEWS: [Signal<CriticalSectionRawMutex, ()>; 2] = [Signal::new(), Signal::new()];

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
struct Wish(Which);

impl Wish {
    fn new(port: Which) -> Self {
        WANTED[port as usize].fetch_add(1, Relaxed);
        NEWS[port as usize].signal(());
        Self(port)
    }
}

impl Drop for Wish {
    fn drop(&mut self) {
        WANTED[self.0 as usize].fetch_sub(1, Relaxed);
        NEWS[self.0 as usize].signal(());
    }
}

/// TX and RX, from a module or the log. It waits for another job that has them.
pub async fn serial(shared: &'static Shared) -> Lent<Serial> {
    let wish = Wish::new(Which::Usart);
    Lent { turn: shared.serial.take().await, _wish: wish }
}

/// The same for C1 and C0, also when they are for I2C.
pub async fn low_power_serial(shared: &'static Shared) -> Lent<LowPowerSerial> {
    let wish = Wish::new(Which::Lpuart);
    Lent { turn: shared.low_power_serial.take().await, _wish: wish }
}

/// Whether another job has the port or waits for it, for a screen that has to say so.
pub fn is_lent(port: Which) -> bool {
    WANTED[port as usize].load(Relaxed) > 0
}

/// A module that is there would lose its port, so a screen may ask first.
pub fn has_module() -> bool {
    HAS_MODULE.lock(|cell| cell.get())
}

static HAS_MODULE: CriticalSectionMutex<Cell<bool>> = CriticalSectionMutex::new(Cell::new(false));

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
    let mut reader = log::reader_of_this_run();
    loop {
        let now = SETTINGS.lock(|cell| cell.get());
        let listens = now.modules == Some(port);
        let log = now.log.filter(|(other, _)| *other == port).map(|(_, line)| line);
        if is_lent(port) || (!listens && log.is_none()) {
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
#[derive(Default)]
struct Served {
    feed: Option<Feed>,
    /// A card that hangs would turn off the 3.3 V, which the module may live from.
    supply: Option<Turn<'static, Supply>>,
}

impl Drop for Served {
    fn drop(&mut self) {
        HAS_MODULE.lock(|has| has.set(false));
    }
}

/// What takes more than to wait is in the arena, and only while it goes on.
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

    let mut was_told = false;
    loop {
        let line = listen_on(header, port).await?;
        loop {
            if let Some(line) = log {
                send_log(header, port, line, reader).await?;
            }
            if let Either::First(()) = select(CALLED.wait(), more(log, reader)).await {
                break;
            }
        }
        let session = Arena::shared()
            .and_then(|arena| Placed::new(arena, || serve_module(header, supply, port, line, log, &mut *reader)));
        match session {
            Some(session) => session.await?,
            // It calls again and again, and nobody has to read that each time.
            None if was_told => {}
            None => {
                log::say!(Level::Warning, "modules", "no memory is left for the module that calls");
                was_told = true;
            }
        }
    }
}

/// Waits for a line of the log, if it goes out here.
async fn more(log: Option<Line>, reader: &Reader) {
    if log.is_none() {
        pending::<()>().await;
    }
    log::more(reader).await;
}

/// From the call of a module until it is gone, with all that it had.
async fn serve_module(
    header: &Header<'_>,
    supply: &'static Turns<Supply>,
    port: Which,
    line: Listens<'_>,
    log: Option<Line>,
    reader: &mut Reader,
) -> Result<(), Closed> {
    let mut served = Served::default();
    let place = match port {
        Which::Usart => ModulePort::Usart,
        Which::Lpuart => ModulePort::Lpuart,
    };
    let mut host = Host::new(Some(place));
    // It says to listen, which the port did until now.
    host.next(millis());
    host.called(millis());
    let mut now = Now::Listens(line);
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
                Order::Port(PortUse::Speak { speed, .. }) => {
                    if let Now::Speaks(open) = &mut now {
                        open.change(Line::at(speed)).map_err(Closed::Unfit)?;
                    } else {
                        drop(mem::replace(&mut now, Now::Rests));
                        now = Now::Speaks(Port::new(header, port, Line::at(speed))?);
                    }
                }
                Order::Send(packet) => {
                    if let Now::Speaks(open) = &mut now {
                        open.speaks.say(&packet).await;
                    }
                }
                Order::Power(power) => served.feed = (power == Power::On).then(Feed::new),
                Order::Connected => {
                    defmt::info!("a module is there");
                    HAS_MODULE.lock(|has| has.set(true));
                    // The card may have them off right now, and the module does not wait for it.
                    served.supply = supply.try_take();
                }
                // Nobody answers the messages that go through it yet, and the module hears that.
                Order::OpenSession => host.opened(false, millis()),
                Order::CloseSession => {}
                Order::Gone(why) => {
                    defmt::info!("the module is gone: {}", defmt::Debug2Format(&why));
                    HAS_MODULE.lock(|has| has.set(false));
                    served.supply = None;
                }
            }
        }
        if !waiting.is_empty() {
            waiting.start += host.feed(&bytes[waiting.clone()], millis());
            continue;
        }

        let wakes_at = host.wakes_at();
        if wakes_at.is_none() && matches!(now, Now::Listens(_)) {
            return Ok(());
        }
        let time = until(wakes_at);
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
                match select3(CALLED.wait(), time, more(log, reader)).await {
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
    /// Until there is memory again. The lines wait in the log.
    const LATER: Duration = Duration::from_secs(1);

    if !log::has_more(reader) {
        return Ok(());
    }
    loop {
        let sends =
            Arena::shared().and_then(|arena| Placed::new(arena, || send_lines(header, port, line, &mut *reader)));
        match sends {
            Some(sends) => return sends.await,
            None => Timer::after(LATER).await,
        }
    }
}

async fn send_lines(header: &Header<'_>, port: Which, line: Line, reader: &mut Reader) -> Result<(), Closed> {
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
