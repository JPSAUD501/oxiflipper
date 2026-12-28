// SPDX-License-Identifier: GPL-3.0-only

//! What a program on the cable or on a phone gets for its questions about the device and its files.

use core::cell::{Cell, RefCell};

use embassy_futures::select::select;
use embassy_sync::{
    blocking_mutex::{CriticalSectionMutex, raw::CriticalSectionRawMutex},
    signal::Signal,
};
use embassy_time::{Instant, Timer};
use oxiflipper_card::State as CardState;
use oxiflipper_design::{Signal as Sign, Text as Name};
use oxiflipper_device::{
    Boot, Card, DateOrder, Device, End, Facts, Firmware, Gauge, HeapTrack, Hours, Keys as FactoryKeys, Light, LogLevel,
    Memory, Moment, Move, Power, PowerDebug, Pressing, Radio, Rail, Setting, Settings, State, Still, Task, Units,
    Unpacked, Watching, key_for,
};
use oxiflipper_parts::{
    gauge::{CHARGE, CURRENT, DESIGN, FITS, FLAGS, HEALTH, LEFT, OPERATION, TEMPERATURE, VOLTAGE, celsius},
    identity::{Case, Identity, Panel, Region},
};
use oxiflipper_protocol::gui::{InputKey, InputType};
use oxiflipper_second_core::{Found, Version};
use oxiflipper_services::{
    Text,
    battery::Use,
    calendar::{at, seconds, weekday},
    glow::Guest,
    kept,
    log::{LONGEST, Read, Reader},
};
use oxiflipper_storage::{Error, Stamp, sd};

use super::{built, files, unpacking::Unpacking};
use crate::{
    arena::Arena,
    calendar,
    card::{self, Keeper, Socket},
    feedback, gauge,
    header::five_volts,
    light, log,
    platform::{factory_keys, guise},
    power,
    shared::{Motor, Shared, Supply},
    sleep,
    turns::Turn,
};

/// From 1970, where programs start to count, to 2000, where the clock does.
const UNTIL_2000: u32 = 946_684_800;
/// A line of the log with its time, its colors and its end.
const LINE: usize = LONGEST + 48;

pub const NAME: &str = "Oxiflipper";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// As programs know it from upstream, where nobody knows it.
const fn known(text: &'static str) -> &'static str {
    if text.is_empty() { "unknown" } else { text }
}

/// Between the programs, who press keys and are told of them, and the interface, which has them.
struct Keys {
    pressing: Pressing,
    watching: Option<Watching>,
    /// A program called the person, who did not come yet.
    is_calling: bool,
}

static KEYS: CriticalSectionMutex<RefCell<Keys>> =
    CriticalSectionMutex::new(RefCell::new(Keys { pressing: Pressing::new(), watching: None, is_calling: false }));
static PRESSED: Signal<CriticalSectionRawMutex, ()> = Signal::new();

fn keys<R>(act: impl FnOnce(&mut Keys) -> R) -> R {
    KEYS.lock(|keys| act(&mut keys.borrow_mut()))
}

/// What a program does with a key now. The interface takes one after the other, as if a finger did it, but not as a sign
/// that the person is there.
pub fn next_move() -> Option<Move> {
    keys(|keys| keys.pressing.next(millis()))
}

/// Waits until [`next_move`] has something.
pub async fn moves() {
    loop {
        match keys(|keys| keys.pressing.wakes_at()) {
            Some(at) if at <= millis() => return,
            Some(at) => _ = select(PRESSED.wait(), Timer::at(Instant::from_millis(at))).await,
            None => PRESSED.wait().await,
        }
    }
}

/// The interface says each move of a key here, of a finger and of a program.
pub fn moved(r#move: Move) {
    let was_calling = keys(|keys| {
        if let Some(watching) = &mut keys.watching {
            watching.moved(r#move, millis());
        }
        core::mem::take(&mut keys.is_calling)
    });
    if was_calling {
        light::say(None);
        feedback::hush();
    }
}

fn press(key: InputKey, r#type: InputType) {
    keys(|keys| keys.pressing.press(key, r#type));
    PRESSED.signal(());
}

fn millis() -> u64 {
    Instant::now().as_millis()
}

/// The device itself. What a program turned on and did not turn off goes with [`Own::let_go`].
pub struct Own {
    shared: &'static Shared,
    identity: &'static Identity,
    arena: &'static Arena,
    /// The day of the commit.
    made: Text<10>,
    lent: RefCell<Lent>,
    end: Cell<Option<End>>,
}

/// What a program has.
struct Lent {
    /// It vibrates.
    motor: Option<Turn<'static, Motor>>,
    /// The 3.3 V are off.
    supply: Option<Turn<'static, Supply>>,
    lights: Guest,
    log: Option<Follower>,
}

struct Follower {
    reader: Reader,
    line: Text<LINE>,
    /// How much of the line it has.
    said: usize,
}

impl Own {
    pub fn new(shared: &'static Shared, identity: &'static Identity, arena: &'static Arena) -> Self {
        let Stamp { year, month, day, .. } = at(built::SECONDS);
        let made = Text::from_format(format_args!("{day:02}-{month:02}-{year}"));
        let lent = Lent { motor: None, supply: None, lights: light::NO_GUEST, log: None };
        Self { shared, identity, arena, made, lent: RefCell::new(lent), end: Cell::new(None) }
    }

    /// Nobody is there any more. The 5 V stay as they were set, because that is the switch that the person has too.
    pub fn let_go(&self) {
        {
            let mut lent = self.lent.borrow_mut();
            (lent.motor, lent.supply) = (None, None);
            if lent.lights != light::NO_GUEST {
                lent.lights = light::NO_GUEST;
                light::lend(light::NO_GUEST);
            }
        }
        self.follow(None);
        keys(|keys| {
            keys.watching = None;
            keys.pressing.let_go();
        });
        PRESSED.signal(());
    }

    /// Lets go of one key, which its program has not any more.
    pub fn release(&self, key: InputKey) {
        press(key, InputType::Release);
    }

    /// As a computer lists it.
    pub fn on_the_cable(&self) -> Identity {
        guise::on_the_cable(self.identity)
    }

    /// What a program asked for, once everything was said that it waits for.
    pub fn take_end(&self) -> Option<End> {
        self.end.take()
    }

    pub fn is_ending(&self) -> bool {
        self.end.get().is_some()
    }

    fn follow(&self, level: Option<LogLevel>) {
        let mut lent = self.lent.borrow_mut();
        if level.is_none() && lent.log.is_none() {
            return;
        }
        log::take_up_to(level.map_or_else(|| calendar::system().log_level(), |level| level as u8));
        lent.log = level.map(|_| Follower { reader: log::reader(), line: Text::EMPTY, said: 0 });
    }

    fn radio(&self) -> Option<Radio> {
        let Found { stack, installer, installer_memory } = self.shared.bluetooth.found()?;
        let number = |version: Version| [version.major, version.minor, version.patch];
        let [major, minor, patch] = stack.map_or([0; 3], |stack| number(stack.version));
        let memory = stack.map(|stack| stack.memory);
        Some(Radio {
            // Without a Bluetooth, ST's own program is what runs there.
            is_updating: stack.is_none(),
            updater: number(installer),
            updater_ram_2b: installer_memory.sram2b,
            updater_ram_2a: installer_memory.sram2a,
            updater_flash: installer_memory.flash_pages,
            kind: stack.map_or(0, |stack| stack.kind.number()),
            stack: [major, minor, patch, stack.map_or(0, |stack| stack.branch), stack.map_or(0, |stack| stack.release)],
            ram_2b: memory.map_or(0, |memory| memory.sram2b),
            ram_2a: memory.map_or(0, |memory| memory.sram2a),
            ram_1: memory.map_or(0, |memory| memory.sram1),
            flash: memory.map_or(0, |memory| memory.flash_pages),
            // Upstream writes it from its last byte on.
            address: guise::address().reversed(),
            keys: factory_keys::good().map(|(good, is_all)| FactoryKeys { good, is_all }),
        })
    }

    fn settings() -> Settings {
        let system = calendar::system();
        Settings {
            is_debug: system.is_debug(),
            is_locked: system.is_locked(),
            is_left_handed: system.is_left_handed(),
            sleeps_lightly: system.sleeps_lightly(),
            is_silent: system.is_silent(),
            heap_track: match system.heap_track() {
                0 => HeapTrack::None,
                1 => HeapTrack::Main,
                2 => HeapTrack::Tree,
                _ => HeapTrack::All,
            },
            boot: match system.boot_number() {
                1 => Boot::Dfu,
                2 => Boot::BeforeUpdate,
                3 => Boot::Update,
                4 => Boot::AfterUpdate,
                _ => Boot::Normal,
            },
            hours: if system.has_twelve_hours() { Hours::Twelve } else { Hours::TwentyFour },
            dates: match system.date_order() {
                1 => DateOrder::MonthFirst,
                2 => DateOrder::YearFirst,
                _ => DateOrder::DayFirst,
            },
            units: if system.is_imperial() { Units::Imperial } else { Units::Metric },
            log: match system.log_level() {
                1 => LogLevel::None,
                2 => LogLevel::Error,
                3 => LogLevel::Warn,
                4 => LogLevel::Info,
                5 => LogLevel::Debug,
                6 => LogLevel::Trace,
                _ => LogLevel::Default,
            },
        }
    }
}

/// [`Own`], as a program asks it.
#[derive(Clone, Copy)]
pub struct Asked(pub &'static Own);

impl Device for Asked {
    fn facts(&self) -> Facts<'_> {
        let identity = guise::seen(self.0.identity);
        let (target, body, connect) = identity.make.map_or((0, 0, 0), |make| (make.target, make.body, make.connect));
        Facts {
            chip: identity.serial.0,
            record: identity.layout.unwrap_or_default(),
            made_at: identity.made.unwrap_or_default(),
            board: identity.board.unwrap_or_default(),
            target,
            body,
            connect,
            display: match identity.panel {
                Panel::Erc => 1,
                Panel::Mgg => 2,
            },
            color: match identity.case {
                None => 0,
                Some(Case::Black) => 1,
                Some(Case::White) => 2,
                Some(Case::Transparent) => 3,
            },
            region: match identity.region {
                None => 0,
                Some(Region::Europe) => 1,
                Some(Region::America) => 2,
                Some(Region::Japan) => 3,
                Some(Region::World) => 4,
            },
            // As upstream says it before a country was set.
            country: "--",
            name: identity.name().map(Name::of),
            firmware: Firmware {
                commit: known(built::COMMIT),
                is_dirty: built::IS_DIRTY,
                branch: known(built::BRANCH),
                branch_number: known(built::COUNT),
                version: VERSION,
                built: self.0.made.as_str(),
                // Of the functions for `.fap` apps, and there are none. A program finds no app that fits.
                api: (0, 0),
                origin: NAME,
                source: env!("CARGO_PKG_REPOSITORY"),
            },
            radio: self.0.radio(),
            settings: Own::settings(),
        }
    }

    async fn power(&mut self) -> Power {
        let charge_limit = power::charges_up_to();
        let Some((now, does)) = power::known().battery else {
            // The gauge does not answer, and upstream says the same then.
            return Power {
                percent: 0,
                state: State::Discharging,
                charge_limit,
                voltage: 0,
                current: 0,
                celsius: 0,
                health: 0,
                remaining: 0,
                full: 0,
                design: 0,
            };
        };
        let [design] = gauge::words(&self.0.shared.bus, [DESIGN]).await.unwrap_or_default();
        Power {
            percent: now.level,
            state: match does {
                Use::Charging => State::Charging,
                Use::Full => State::Charged,
                Use::Feeds | Use::Held | Use::Rests => State::Discharging,
            },
            charge_limit,
            voltage: now.millivolts,
            current: now.milliamperes,
            celsius: now.temperature / 10,
            health: now.health,
            remaining: now.left.into(),
            full: now.fits.into(),
            design: design.into(),
        }
    }

    async fn power_debug(&mut self) -> PowerDebug {
        const WHAT: [u8; 10] = [OPERATION, FLAGS, FITS, DESIGN, LEFT, CHARGE, HEALTH, VOLTAGE, CURRENT, TEMPERATURE];
        let bus = &self.0.shared.bus;
        let charger = power::charger(bus).await.ok();
        let gauge = gauge::words(bus, WHAT).await.ok();
        PowerDebug {
            charger: charger
                .map_or([0; 4], |now| [now.cable.unwrap_or_default(), now.system, now.battery, power::charges_up_to()]),
            charge_current: charger.map_or(0, |now| now.current),
            charger_heat: charger.map_or(0, |now| now.sensor),
            gauge: gauge.map(
                |[operation, battery, full, design, remaining, percent, health, voltage, current, temperature]| Gauge {
                    operation,
                    battery,
                    full,
                    design,
                    remaining,
                    percent,
                    health,
                    voltage,
                    current: current.cast_signed(),
                    celsius: celsius(temperature) / 10,
                },
            ),
        }
    }

    async fn set_rail(&mut self, rail: Rail, is_on: bool) {
        match (rail, is_on) {
            (Rail::FiveVolts, _) => five_volts::switch(is_on),
            (Rail::ThreeVolts, true) => self.0.lent.borrow_mut().supply = None,
            (Rail::ThreeVolts, false) => {
                if self.0.lent.borrow().supply.is_none() {
                    let mut turn = self.0.shared.supply.take().await;
                    turn.0.set_low();
                    self.0.lent.borrow_mut().supply = Some(turn);
                }
            }
        }
    }

    fn uptime(&self) -> u64 {
        millis()
    }

    fn clock(&self) -> Moment {
        let Stamp { year, month, day, hour, minute, second } = calendar::now();
        let weekday = weekday(seconds(calendar::now()).unwrap_or_default()) + 1;
        Moment { year, month, day, weekday, hour, minute, second }
    }

    fn set_clock(&mut self, now: Moment) {
        let Moment { year, month, day, hour, minute, second, .. } = now;
        // The chip gets the day of the week of the date, whatever the program thinks it is.
        if !calendar::set(Stamp { year, month, day, hour, minute, second }) {
            defmt::warn!("a program set a date that there is not");
        }
    }

    fn set(&mut self, setting: Setting) {
        let system = calendar::system();
        calendar::keep_system(match setting {
            Setting::Debug(is_debug) => system.with_debug(is_debug),
            Setting::HeapTrack(track) => system.with_heap_track(track as u8),
            Setting::LightSleep(is_light) => {
                sleep::only_lightly(is_light);
                system.with_light_sleep(is_light)
            }
            Setting::Log(level) => {
                log::take_up_to(level as u8);
                system.with_log_level(level as u8)
            }
        });
    }

    fn end(&mut self, end: End) -> bool {
        // No message looks yet at what an update left on the card. And all that the person set only goes when they say so
        // themselves, on a screen that says what is lost.
        let can = !matches!(end, End::Update | End::FactoryReset);
        if can {
            self.0.end.set(Some(end));
        }
        can
    }

    fn light(&mut self, light: Light, level: u8) {
        let mut lent = self.0.lent.borrow_mut();
        if light == Light::Display {
            lent.lights.display = Some(level);
        } else {
            let mut color = lent.lights.color.unwrap_or_default();
            match light {
                Light::Red => color.red = level,
                Light::Green => color.green = level,
                Light::Blue | Light::Display => color.blue = level,
            }
            lent.lights.color = Some(color);
        }
        light::lend(lent.lights);
    }

    async fn vibrate(&mut self, is_on: bool) -> Result<(), Still> {
        if !is_on {
            self.0.lent.borrow_mut().motor = None;
            return Ok(());
        }
        if calendar::system().is_silent() {
            return Err(Still::Silent);
        }
        if !light::comfort().vibrates || light::has_colors() {
            return Err(Still::TurnedOff);
        }
        if self.0.lent.borrow().motor.is_none() {
            let mut turn = self.0.shared.motor.take().await;
            turn.0.set_high();
            self.0.lent.borrow_mut().motor = Some(turn);
        }
        Ok(())
    }

    fn alert(&mut self) {
        let pattern = Sign::Attention.pattern();
        keys(|keys| keys.is_calling = true);
        light::say(Some(pattern));
        feedback::play(pattern);
    }

    fn press(&mut self, key: InputKey, r#type: InputType) {
        press(key, r#type);
    }

    fn letter(&mut self, letter: u8) {
        // No screen takes text from outside yet, so the others go nowhere.
        if let Some(key) = key_for(letter) {
            press(key, InputType::Short);
        }
    }

    /// The link does not offer it: only the person opens the lock.
    fn unlock(&mut self) {}

    fn follow_keys(&mut self, follows: bool) {
        keys(|keys| keys.watching = follows.then(Watching::new));
    }

    fn next_key(&mut self) -> Option<(InputKey, InputType)> {
        keys(|keys| keys.watching.as_mut()?.next(millis()))
    }

    fn follow_log(&mut self, level: Option<LogLevel>) {
        self.0.follow(level);
    }

    fn read_log(&mut self, into: &mut [u8]) -> usize {
        let mut lent = self.0.lent.borrow_mut();
        let Some(Follower { reader, line, said }) = &mut lent.log else { return 0 };
        if *said == line.as_str().len() {
            let mut room = [0; LONGEST];
            *line = match log::read(reader, &mut room) {
                Some(Read::Line(new)) => Text::from_format(format_args!("{new}")),
                Some(Read::Lost(count)) => Text::from_format(format_args!("[{count} lines are lost]\r\n")),
                None => return 0,
            };
            *said = 0;
        }
        let left = &line.as_str().as_bytes()[*said..];
        let count = left.len().min(into.len());
        into[..count].copy_from_slice(&left[..count]);
        *said += count;
        count
    }

    fn memory(&self) -> Memory {
        let gaps = (0..).map_while(|number| self.0.arena.gap(number));
        Memory {
            total: self.0.arena.size() as u32,
            free: self.0.arena.free() as u32,
            least: self.0.arena.least_free() as u32,
            largest: gaps.map(|gap| gap.len()).max().unwrap_or_default() as u32,
            // Nobody asks for a piece of what the two cores share.
            pool_free: 0,
            pool_largest: 0,
        }
    }

    fn free_block(&self, number: usize) -> Option<(u32, u32)> {
        self.0.arena.gap(number).map(|gap| (gap.start as u32, gap.len() as u32))
    }

    /// Embassy keeps no list of its tasks, and does not know who used the time.
    fn look_at_tasks(&mut self) -> (usize, u16) {
        (0, 0)
    }

    fn task(&self, _: usize) -> Option<Task<'_>> {
        None
    }
}

/// The files of the card.
pub struct Files {
    keeper: &'static Keeper,
    identity: &'static Identity,
    changed_at: Cell<u32>,
    unpacking: Unpacking,
}

impl Files {
    pub const fn new(keeper: &'static Keeper, identity: &'static Identity, arena: &'static Arena) -> Self {
        Self { keeper, identity, changed_at: Cell::new(0), unpacking: Unpacking::new(keeper, arena) }
    }

    pub fn keeper(&self) -> &'static Keeper {
        self.keeper
    }

    /// Something else on the device changed files, or there is another card.
    pub fn touch(&self) {
        self.changed_at.set(UNTIL_2000 + seconds(calendar::now()).unwrap_or_default());
    }
}

impl Card for &'static Files {
    type Blocks = oxiflipper_ports::Disk<'static, sd::Card<Socket>>;
    type Guard<'a> = oxiflipper_card::Files<'static, CriticalSectionRawMutex, Socket>;
    type Format = oxiflipper_card::Formatting<'static, CriticalSectionRawMutex, Socket, card::Device>;

    async fn storage(&mut self) -> Result<Self::Guard<'_>, Error> {
        files::turn(self.keeper).await
    }

    fn changed(&mut self) {
        self.touch();
    }

    fn changed_at(&self) -> u32 {
        self.changed_at.get()
    }

    async fn identity(&mut self) -> Option<sd::Identity> {
        match self.keeper.state() {
            CardState::Ready { identity, .. } => Some(identity),
            _ => None,
        }
    }

    fn device_name(&self) -> Option<Name<8>> {
        guise::seen(self.identity).name().map(Name::of)
    }

    async fn start_format(&mut self) -> Result<Self::Format, Error> {
        // Whoever has the card for long is told now, and not after a silence.
        drop(files::turn(self.keeper).await?);
        self.keeper.start_format().await
    }

    async fn go_on_formatting(&mut self, format: &mut Self::Format) -> Result<bool, Error> {
        Ok(format.go_on().await?.1.is_some())
    }

    async fn unpack(&mut self, archive: &str, folder: &str) -> bool {
        self.unpacking.open(archive, folder).await
    }

    async fn go_on_unpacking(&mut self, name: &mut [u8]) -> Unpacked {
        self.unpacking.go_on(name).await
    }

    async fn stop_unpacking(&mut self) {
        self.unpacking.stop().await;
    }
}

/// Whether the settings mean the same to both.
const _: () = {
    assert!(LogLevel::Trace as u8 == 6 && HeapTrack::All as u8 == 3);
    assert!(kept::System(0).with_log_level(LogLevel::Trace as u8).log_level() == 6);
};
