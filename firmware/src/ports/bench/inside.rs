// SPDX-License-Identifier: GPL-3.0-only

//! What the device knows of itself.

use core::{
    cell::{Cell, RefCell},
    convert::Infallible,
    fmt,
    ops::Range,
};

use cortex_m::peripheral::DWT;
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_design::Text;
use oxiflipper_parts::{charger, gauge};
use oxiflipper_ports::bench::{
    Charging, Holder, Inside, Level, LogLine, Memory, Piece, Power, Refused, Register, Stack, Task, Wrong,
};
use oxiflipper_second_core::Kind;
use oxiflipper_services::{
    battery::Use,
    log::{LONGEST, Level as Matters, Line, Read},
};

use crate::{
    arena::Arena,
    bus::Bus,
    clock, crash, display,
    header::modules,
    interrupts, log,
    platform::roles::Roles,
    ports::links,
    power::{self, Trouble},
    tasks,
};

/// How often the charger and the gauge are asked while somebody looks.
const LOOK: Duration = Duration::from_millis(500);

/// All of it is asked when somebody wants it, but for what is on a bus: [`look_at_power`](Self::look_at_power) and
/// [`read_registers`](Self::read_registers) go on beside the job for that.
pub struct Within {
    arena: &'static Arena,
    roles: &'static Roles,
    registers: RefCell<[Option<u16>; REGISTERS.len()]>,
    /// How many pictures there were when somebody last asked, and when that was.
    pictures: Cell<(u32, Instant)>,
}

impl Within {
    pub fn new(arena: &'static Arena, roles: &'static Roles) -> Self {
        Self {
            arena,
            roles,
            registers: RefCell::new([None; REGISTERS.len()]),
            pictures: Cell::new((display::pictures(), Instant::now())),
        }
    }

    pub async fn look_at_power(&self) -> Infallible {
        loop {
            power::look_now();
            Timer::after(LOOK).await;
        }
    }

    pub async fn keep_reading(&self, bus: &Bus) -> Infallible {
        loop {
            Timer::after(LOOK).await;
            self.read_registers(bus).await;
        }
    }

    /// The first time has to be over before the job begins, which takes a chip that does not answer for a broken one.
    pub async fn read_registers(&self, bus: &Bus) {
        for (at, Place { chip, address, .. }) in REGISTERS.iter().enumerate() {
            let read = match (chip, address) {
                (Chip::Charger, &FAULTS) => power::known().faults.map(|faults| faults.bits().into()),
                (Chip::Charger, address) => bus.read(charger::ADDRESS, *address).await.ok().map(|[byte]| byte.into()),
                (Chip::Gauge, address) => bus.read(gauge::ADDRESS, *address).await.ok().map(u16::from_le_bytes),
            };
            self.registers.borrow_mut()[at] = read;
        }
    }
}

impl Inside for Within {
    fn memory(&self) -> Memory {
        self.arena.look(|shelf| {
            let total = shelf.whole().len() as u32;
            Memory {
                free: shelf.free() as u32,
                total,
                least: shelf.least() as u32,
                largest: shelf.gaps().map(|gap| gap.len()).max().unwrap_or(0) as u32,
                // There is no other memory for them, so an app may have all of it.
                apps: total,
            }
        })
    }

    fn piece(&self, at: usize) -> Option<Piece> {
        let piece = |gap: Range<usize>| Piece { address: gap.start as u32, size: gap.len() as u32 };
        self.arena.look(|shelf| shelf.gaps().nth(at).map(piece))
    }

    fn task(&self, at: usize) -> Option<Task> {
        let tasks::Task { name, is_running, processor } = tasks::task(at)?;
        // All of them are on the same one, which `main` has too.
        let (stack_used, stack) = crash::stack();
        Some(Task {
            name,
            waits_for: if is_running { "" } else { "event" },
            priority: u8::from(interrupts::TASKS).into(),
            stack_used,
            stack,
            memory: None,
            processor,
        })
    }

    fn crystal_runs(&self) -> bool {
        clock::is_exact()
    }

    fn idle(&self) -> u16 {
        tasks::idle()
    }

    fn follow_log(&self, level: Level) {
        log::follow(match level {
            Level::Error => Matters::Error,
            Level::Warning => Matters::Warning,
            Level::Info => Matters::Info,
            Level::Debug => Matters::Debug,
            Level::Trace => Matters::Trace,
        });
    }

    fn log(&self, after: u32) -> Option<LogLine> {
        let (mut reader, mut room) = (log::reader_after(after), [0; LONGEST]);
        loop {
            // What is not kept any more is missing in the numbers.
            let Read::Line(Line { level, time, tag, text }) = log::read(&mut reader, &mut room)? else { continue };
            let level = match level {
                Matters::Error => Level::Error,
                Matters::Warning => Level::Warning,
                Matters::Info => Level::Info,
                Matters::Debug => Level::Debug,
                Matters::Trace => Level::Trace,
            };
            let (tag, text) = (Text::of(tag), Text::of(text));
            return Some(LogLine { number: reader.number(), at: time, level, tag, text });
        }
    }

    fn note(&self, text: fmt::Arguments<'_>) {
        log::push(Matters::Info, "diagnostics", text);
    }

    fn microseconds(&self) -> u32 {
        /// Of the core in a microsecond.
        const BEATS: u32 = 64;
        DWT::cycle_count() / BEATS
    }

    fn log_pins_user(&self) -> Option<Holder> {
        modules::log_user()
    }

    fn power(&self) -> Result<Power, Refused> {
        let known = power::known();
        let (reading, does) = known.battery.ok_or(match known.trouble {
            Some(Trouble::NoAnswer) | None => Refused::Failed,
            Some(Trouble::IsNotTheGauge(number)) => Refused::Wrong(Wrong {
                what: Text::of("BQ27220 number"),
                measured: number.into(),
                expected: gauge::NUMBER.into(),
            }),
            Some(Trouble::DoesNotLearn) => Refused::Stuck,
        })?;
        Ok(Power {
            percent: reading.level,
            state: match does {
                Use::Charging => Charging::Charges,
                Use::Full | Use::Held => Charging::Full,
                Use::Rests if reading.milliamperes >= 0 => Charging::Full,
                Use::Feeds | Use::Rests => Charging::Drains,
            },
            milliamps: reading.milliamperes.unsigned_abs().into(),
            battery_millivolts: reading.millivolts.into(),
            input_millivolts: reading.charger.cable.unwrap_or(0).into(),
            limit_millivolts: power::charges_up_to().into(),
            is_limited: known.is_limited || power::charges_up_to() < charger::MOST_CHARGE,
        })
    }

    fn register(&self, at: usize) -> Option<Register> {
        let registers = self.registers.borrow();
        let known = REGISTERS.iter().zip(registers.iter());
        let (Place { chip, name, address }, value) =
            known.filter_map(|(place, value)| Some((place, (*value)?))).nth(at)?;
        let chip = match chip {
            Chip::Charger => "charger",
            Chip::Gauge => "gauge",
        };
        Some(Register { chip, name, address: (*address).into(), value: value.into() })
    }

    fn pictures(&self) -> u32 {
        let (count, now) = (display::pictures(), Instant::now());
        let (before, since) = self.pictures.replace((count, now));
        let passed = now.duration_since(since).as_millis().max(1);
        let in_a_second = u64::from(count.wrapping_sub(before)) * 1000 / passed;
        in_a_second as u32
    }

    fn stack(&self) -> Stack {
        let found = self.roles.bluetooth().found().and_then(|found| found.stack);
        found.map_or(Stack { is_full: false, version: [0; 3] }, |stack| Stack {
            is_full: stack.kind == Kind::Full,
            version: [stack.version.major, stack.version.minor, stack.version.patch],
        })
    }

    fn connected(&self) -> Option<Holder> {
        let mut paired = (0..).map_while(|at| self.roles.paired(at));
        paired.find_map(|(known, is_here)| is_here.then(|| links::name(&known).1))
    }
}

struct Place {
    chip: Chip,
    /// As its data sheet has it.
    name: &'static str,
    address: u8,
}

#[derive(Clone, Copy)]
enum Chip {
    /// BQ25896. Each register has a byte.
    Charger,
    /// BQ27220. Each has a word.
    Gauge,
}

/// To read it clears it, and [`power`] has to see what is there.
const FAULTS: u8 = 0x0C;

const fn byte(address: u8, name: &'static str) -> Place {
    Place { chip: Chip::Charger, name, address }
}

const fn word(address: u8, name: &'static str) -> Place {
    Place { chip: Chip::Gauge, name, address }
}

/// None of the others of the gauge says anything about the battery as it is now.
const REGISTERS: [Place; 40] = [
    byte(0x00, "REG00"),
    byte(0x01, "REG01"),
    byte(0x02, "REG02"),
    byte(0x03, "REG03"),
    byte(0x04, "REG04"),
    byte(0x05, "REG05"),
    byte(0x06, "REG06"),
    byte(0x07, "REG07"),
    byte(0x08, "REG08"),
    byte(0x09, "REG09"),
    byte(0x0A, "REG0A"),
    byte(0x0B, "REG0B"),
    byte(FAULTS, "REG0C"),
    byte(0x0D, "REG0D"),
    byte(0x0E, "REG0E"),
    byte(0x0F, "REG0F"),
    byte(0x10, "REG10"),
    byte(0x11, "REG11"),
    byte(0x12, "REG12"),
    byte(0x13, "REG13"),
    byte(0x14, "REG14"),
    word(gauge::CONTROL, "Control"),
    word(gauge::TEMPERATURE, "Temperature"),
    word(gauge::VOLTAGE, "Voltage"),
    word(gauge::FLAGS, "BatteryStatus"),
    word(gauge::CURRENT, "Current"),
    word(gauge::LEFT, "RemainingCapacity"),
    word(gauge::FITS, "FullChargeCapacity"),
    word(0x14, "AverageCurrent"),
    word(gauge::UNTIL_EMPTY, "TimeToEmpty"),
    word(gauge::UNTIL_FULL, "TimeToFull"),
    word(0x24, "AveragePower"),
    word(0x28, "InternalTemperature"),
    word(0x2A, "CycleCount"),
    word(gauge::CHARGE, "StateOfCharge"),
    word(gauge::HEALTH, "StateOfHealth"),
    word(0x30, "ChargeVoltage"),
    word(0x32, "ChargeCurrent"),
    word(gauge::OPERATION, "OperationStatus"),
    word(0x3C, "DesignCapacity"),
];
