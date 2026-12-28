// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::fmt;
use std::rc::Rc;
use std::task::{Context, Poll};

use oxiflipper_design::Text;
use oxiflipper_ports::{
    self as ports,
    bench::{
        self, Charging, Field, Holder, Level, LogLine, Look, Memory, Panel, Piece, Plug, Refused, Register, Rgb, Role,
        Sample, Stack, Task, Wave,
    },
};

use crate::Clock;

/// How many lines the log keeps.
const KEPT: usize = 60;
/// For how long the log takes finer lines after somebody followed it, in milliseconds.
const FOLLOWED_FOR: u64 = 5000;

const PIECES: [Piece; 2] = [Piece { address: 0x2000_8000, size: 60_000 }, Piece { address: 0x2002_1000, size: 20_000 }];
const REGISTERS: [Register; 2] = [
    Register { chip: "BQ25896", name: "REG00", address: 0x00, value: 0x3f },
    Register { chip: "BQ27220", name: "Voltage", address: 0x08, value: 4020 },
];
const TASKS: [Task; 2] = [
    Task {
        name: "screen",
        waits_for: "a key",
        priority: 16,
        stack_used: 1500,
        stack: 4096,
        memory: None,
        processor: 21,
    },
    Task { name: "card", waits_for: "a file", priority: 8, stack_used: 900, stack: 4096, memory: None, processor: 4 },
];

/// What was done with a part of the bench.
#[derive(Clone, PartialEq, Debug)]
pub enum Did {
    Light(Rgb),
    Motor(bool),
    Tone(Option<(u16, u8)>),
    Panel(Panel),
    Listen(Wave),
    Send(Wave),
    Field(Field),
    Plug(Plug),
    Insert,
    Answer(Vec<u8>),
    /// It is as it was before.
    Rest,
}

/// The parts as whoever tests the device uses them, and the log. What is done with them is only written down.
#[derive(Clone)]
pub struct Bench(Rc<Inside>);

struct Inside {
    clock: Clock,
    did: RefCell<Vec<Did>>,
    refuses: RefCell<Option<Refused>>,
    /// What goes wrong while something goes on.
    breaks: RefCell<Option<Refused>>,
    /// What the computer is about to ask of the smart card.
    commands: RefCell<VecDeque<Vec<u8>>>,
    asked: ports::WakerSlot,
    plug: Cell<Option<Plug>>,
    /// The program that is on the cable.
    user: RefCell<Option<Holder>>,
    log: RefCell<VecDeque<LogLine>>,
    /// The number of the last line, and of the last one that [`Bench::said`] gave.
    last: Cell<u32>,
    read: Cell<u32>,
    /// As the person set it, and down to where and until when somebody follows it.
    level: Cell<Level>,
    followed: Cell<Option<(Level, u64)>>,
}

impl Bench {
    pub(crate) fn new(clock: Clock) -> Self {
        Self(Rc::new(Inside {
            clock,
            did: RefCell::default(),
            refuses: RefCell::default(),
            breaks: RefCell::default(),
            commands: RefCell::default(),
            asked: ports::WakerSlot::new(),
            plug: Cell::new(None),
            user: RefCell::default(),
            log: RefCell::default(),
            last: Cell::new(0),
            read: Cell::new(0),
            level: Cell::new(Level::Info),
            followed: Cell::new(None),
        }))
    }

    /// What was done since the last time that somebody asked.
    pub fn did(&self) -> Vec<Did> {
        self.0.did.take()
    }

    /// From now on nothing may be sent or heard, for this reason, or all of it may again.
    pub fn refuse(&self, why: Option<Refused>) {
        self.0.refuses.replace(why);
    }

    /// From now on this goes wrong in all that goes on.
    pub fn breaks(&self, why: Refused) {
        self.0.breaks.replace(Some(why));
    }

    /// The computer asks this of the smart card.
    pub fn command(&self, command: &[u8]) {
        self.0.commands.borrow_mut().push_back(command.to_vec());
        self.0.asked.wake();
    }

    /// This program is on the cable, or none is.
    pub fn has_user(&self, name: Option<&str>) {
        self.0.user.replace(name.map(Holder::of));
    }

    /// The person sets what gets into the log.
    pub fn set_level(&self, level: Level) {
        self.0.level.set(level);
    }

    /// The device writes this to its log, if that takes lines that matter so little.
    pub fn log(&self, level: Level, tag: &'static str, text: fmt::Arguments<'_>) {
        let now = self.0.clock.time();
        let followed = self.0.followed.get().filter(|(_, until)| now < *until).map(|(level, _)| level);
        if level > followed.map_or(self.0.level.get(), |followed| followed.max(self.0.level.get())) {
            return;
        }
        let number = self.0.last.get() + 1;
        self.0.last.set(number);
        let mut log = self.0.log.borrow_mut();
        if log.len() == KEPT {
            log.pop_front();
        }
        log.push_back(LogLine { number, at: now as u32, level, tag: Text::of(tag), text: Text::from_format(text) });
    }

    /// The text of each line since the last time that somebody asked.
    pub fn said(&self) -> Vec<String> {
        let read = self.0.read.replace(self.0.last.get());
        let log = self.0.log.borrow();
        log.iter().filter(|line| line.number > read).map(|line| line.text.as_str().to_owned()).collect()
    }

    fn whole(&self) -> Result<(), Refused> {
        self.0.breaks.borrow().clone().map_or(Ok(()), Err)
    }

    fn note(&self, did: Did) {
        self.0.did.borrow_mut().push(did);
    }

    fn may(&self, did: Did) -> Result<(), Refused> {
        self.0.refuses.borrow().clone().map_or(Ok(()), Err)?;
        self.note(did);
        Ok(())
    }

    fn tuned(&self, wave: &Wave, did: Did) -> Result<u32, Refused> {
        self.may(did)?;
        // The radio has steps, and none of them is just there.
        Ok(match wave {
            Wave::Subghz { kilohertz, .. } => kilohertz - 1,
            Wave::Bluetooth { channel, .. } => 2_402_000 + 2000 * u32::from(*channel),
        })
    }
}

impl bench::Inside for Bench {
    fn memory(&self) -> Memory {
        Memory { free: 80_000, total: 190_000, least: 71_000, largest: 60_000, apps: 60_000 }
    }

    fn piece(&self, at: usize) -> Option<Piece> {
        PIECES.get(at).copied()
    }

    fn task(&self, at: usize) -> Option<Task> {
        TASKS.get(at).copied()
    }

    fn idle(&self) -> u16 {
        975
    }

    fn log(&self, after: u32) -> Option<LogLine> {
        self.0.log.borrow().iter().find(|line| line.number > after).cloned()
    }

    fn follow_log(&self, level: Level) {
        self.0.followed.set(Some((level, self.0.clock.time() + FOLLOWED_FOR)));
    }

    fn note(&self, line: fmt::Arguments<'_>) {
        Self::log(self, Level::Info, "test", line);
    }

    fn microseconds(&self) -> u32 {
        self.0.clock.time() as u32 * 1000
    }

    fn crystal_runs(&self) -> bool {
        true
    }

    fn log_pins_user(&self) -> Option<Holder> {
        None
    }

    fn power(&self) -> Result<bench::Power, Refused> {
        Ok(bench::Power {
            percent: 80,
            state: Charging::Drains,
            milliamps: 60,
            battery_millivolts: 3900,
            input_millivolts: 0,
            limit_millivolts: 4208,
            is_limited: false,
        })
    }

    fn register(&self, at: usize) -> Option<Register> {
        REGISTERS.get(at).copied()
    }

    fn pictures(&self) -> u32 {
        32
    }

    fn stack(&self) -> Stack {
        Stack { is_full: true, version: [1, 20, 0] }
    }

    fn connected(&self) -> Option<Holder> {
        None
    }
}

impl bench::Body for Bench {
    fn light(&mut self, light: Rgb) {
        self.note(Did::Light(light));
    }

    fn blink(&mut self, light: Rgb) {
        self.note(Did::Light(light));
    }

    fn display(&mut self, _: u8) {}

    fn motor(&mut self, is_on: bool) {
        self.note(Did::Motor(is_on));
    }

    fn tone(&mut self, tone: Option<(u16, u8)>) {
        self.note(Did::Tone(tone));
    }

    fn panel(&mut self, panel: Panel) {
        self.note(Did::Panel(panel));
    }

    fn check(&mut self) -> Result<(), Refused> {
        self.whole()
    }

    fn rest(&mut self) {
        self.note(Did::Rest);
    }
}

impl bench::Air for Bench {
    fn listen(&mut self, wave: &Wave) -> Result<u32, Refused> {
        self.tuned(wave, Did::Listen(*wave))
    }

    fn send(&mut self, wave: &Wave, _: &dyn ports::Permit) -> Result<u32, Refused> {
        self.tuned(wave, Did::Send(*wave))
    }

    fn poll_end(&mut self, _: &mut Context<'_>) -> Poll<Result<(), Refused>> {
        self.whole().map_or_else(|why| Poll::Ready(Err(why)), |()| Poll::Pending)
    }

    fn sample(&mut self) -> Sample {
        Sample { dbm: -70, packets: None }
    }

    fn poll_count(&mut self, _: &mut Context<'_>) -> Poll<u32> {
        Poll::Ready(12)
    }

    fn rest(&mut self) {
        self.note(Did::Rest);
    }
}

impl bench::Coil for Bench {
    fn field(&mut self, field: Field, _: &dyn ports::Permit) -> Result<(), Refused> {
        self.may(Did::Field(field))
    }

    fn poll_lost(&mut self, _: &mut Context<'_>) -> Poll<Refused> {
        self.whole().map_or_else(Poll::Ready, |()| Poll::Pending)
    }

    fn rest(&mut self) {
        self.note(Did::Rest);
    }
}

impl bench::Cable for Bench {
    fn look(&self) -> Look {
        let plug = self.0.plug.get();
        let (role, is_connected) = plug.map_or((Role::OnePort, true), |plug| (plug.role, plug.is_connected));
        Look {
            role: Some(role),
            has_cable: true,
            is_connected,
            is_seen: is_connected,
            user: self.0.user.borrow().clone(),
        }
    }

    fn set(&mut self, plug: Plug) -> Result<(), Refused> {
        self.0.plug.set(Some(plug));
        self.may(Did::Plug(plug))
    }

    fn check(&self) -> Result<(), Refused> {
        self.whole()
    }

    fn rest(&mut self) {
        self.0.plug.set(None);
        self.note(Did::Rest);
    }
}

impl bench::Reader for Bench {
    fn insert(&mut self, _: &'static [u8], _: &dyn ports::Permit) -> Result<(), Refused> {
        self.may(Did::Insert)
    }

    fn poll_command(&mut self, cx: &mut Context<'_>, into: &mut [u8]) -> Poll<usize> {
        let Some(command) = self.0.commands.borrow_mut().pop_front() else {
            self.0.asked.register(cx.waker());
            return Poll::Pending;
        };
        into.iter_mut().zip(&command).for_each(|(byte, asked)| *byte = *asked);
        Poll::Ready(command.len())
    }

    fn answer(&mut self, answer: &[u8]) {
        self.note(Did::Answer(answer.to_vec()));
    }

    fn rest(&mut self) {
        self.note(Did::Rest);
    }
}
