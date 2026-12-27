// SPDX-License-Identifier: GPL-3.0-only

//! A pretend chip, from the data sheet and its errata and not from our driver: both ours and Momentum's talk to it. It
//! has a clock of its own, that moves when somebody waits, and it panics when it is used in a way that the data sheet
//! forbids.

use std::cell::{RefCell, RefMut};
use std::collections::VecDeque;
use std::convert::Infallible;
use std::pin::{Pin, pin};
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use embedded_hal::digital::{ErrorType as PinType, InputPin, OutputPin};
use embedded_hal::spi::{ErrorType as BusType, SpiBus};
use oxiflipper_cc1101::{Board, DataPin, Front, Pull, Radio, Wiring};

const IDLE: u8 = 1;
const MANUAL_CALIBRATION: u8 = 5;
const CALIBRATING: u8 = 8;
const RECEIVING: u8 = 13;
const OVERFLOW: u8 = 17;
const SENDING: u8 = 19;
const UNDERFLOW: u8 = 22;

const IOCFG2: usize = 0x00;
const IOCFG1: usize = 0x01;
const IOCFG0: usize = 0x02;
const PKTLEN: usize = 0x06;
const PKTCTRL1: usize = 0x07;
const PKTCTRL0: usize = 0x08;
const FREQ2: usize = 0x0D;
const FREQ0: usize = 0x0F;
const MDMCFG4: usize = 0x10;
const MDMCFG3: usize = 0x11;
const MCSM1: usize = 0x17;
const MCSM0: usize = 0x18;
const FSCAL1: usize = 0x25;
/// The registers from here on forget in sleep.
const FSTEST: usize = 0x29;

/// Field by field, from the pages of section 29.
#[expect(clippy::unusual_byte_groupings, reason = "the groups are the fields")]
#[rustfmt::skip]
pub const RESET: [u8; 0x2F] = [
    // The pins: CHIP_RDYn, open, and the crystal divided by 192.
    0x29, 0x2E, 0x3F,
    // FIFOTHR, and the sync word.
    0b0_0_00_0111, 211, 145,
    // The packets: 255 bytes, status after them, whitening, checksum, and a length of their own.
    255, 0b000_0_0_1_00, 0b0_1_00_0_1_01, 0, 0,
    // FSCTRL1 and 0, and 800 MHz.
    0b000_01111, 0, 0b00_011110, 0b11000100, 0b11101100,
    // MDMCFG4 to 0, and DEVIATN.
    0b10_00_1100, 0b00100010, 0b0_000_0_010, 0b0_010_00_10, 0b11111000, 0b0_100_0_111,
    // MCSM2 to 0, FOCCFG and BSCFG.
    0b000_0_0_111, 0b00_11_00_00, 0b00_00_01_0_0, 0b00_1_10_1_10, 0b01_10_1_1_00,
    // AGCCTRL2 to 0, WOREVT1 and 0, and WORCTRL.
    0b00_000_011, 0b0_1_00_0000, 0b10_01_00_01, 135, 107, 0b1_111_1_0_00,
    // FREND1 and 0, and FSCAL3 to 0.
    0b01_01_01_10, 0b00_01_0_000, 0b10_10_1001, 0b00_0_01010, 0b00_100000, 0b0_0001101,
    // RCCTRL1 and 0, and the ones that are only for tests.
    65, 0, 0x59, 0x7F, 0x3F, 0x88, 0x31, 0b000010_1_1,
];

/// What can be wrong with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    /// Nobody is there, and the line has a pull-up.
    Absent,
    /// Nobody is there, and the line is low.
    Shorted,
    NoLock,
    /// It does not stop when it is told to, only with a reset.
    Stubborn,
    /// The wire of the data pin is broken.
    DataWire,
    /// It never starts a signal.
    Mute,
}

/// What the next byte of a transfer is.
#[derive(Clone, Copy)]
enum Next {
    Header,
    Value { address: usize, read: bool, burst: bool },
}

pub struct Chip {
    pub registers: [u8; 0x2F],
    pub power: [u8; 8],
    pub asleep: bool,
    pub switch: bool,
    pub amplifier: bool,
    pub fault: Option<Fault>,
    /// The byte that the chip has for how strong the signal is.
    pub strength: u8,
    /// The frequency words that something was sent on.
    pub air: Vec<u32>,
    /// The packets that went out, with their length.
    pub sent: Vec<Vec<u8>>,
    /// In microseconds: how much later than it asked for a job goes on, because another one had the processor.
    pub late: u64,
    /// The same before each transfer, because an interrupt came.
    pub interrupted: u64,
    /// A packet that is on its way, and comes in as soon as the chip listens.
    pub coming: Option<&'static [u8]>,
    /// After how many transfers it is pulled out, right when it has said that it is ready for the next one.
    pub leaves_after: Option<usize>,
    /// How strong the signal is at each frequency word, where it is not `strength`.
    pub around: fn(u32) -> Option<u8>,
    pub now: u64,
    ready_at: u64,
    /// MARCSTATE, and what it will be when.
    state: u8,
    plan: VecDeque<(u64, u8)>,
    to_send: VecDeque<u8>,
    /// Until when some of the packet that is on the air is still in the memory.
    empty_at: u64,
    received: VecDeque<u8>,
    selected: bool,
    next: Next,
    power_index: usize,
    sleep_when_released: bool,
}

/// What a person with a probe would see, and all that the two drivers have to agree on.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Seen {
    pub registers: [u8; 0x2F],
    pub power: [u8; 8],
    pub state: u8,
    pub asleep: bool,
    pub switch: bool,
    pub amplifier: bool,
}

impl Chip {
    fn new(fault: Option<Fault>) -> Self {
        Self {
            registers: RESET,
            power: [0xC6, 0, 0, 0, 0, 0, 0, 0],
            asleep: false,
            switch: false,
            amplifier: false,
            fault,
            strength: 0,
            air: Vec::new(),
            sent: Vec::new(),
            late: 0,
            interrupted: 0,
            coming: None,
            leaves_after: None,
            around: |_| None,
            now: 0,
            ready_at: 0,
            state: IDLE,
            plan: VecDeque::new(),
            to_send: VecDeque::new(),
            empty_at: 0,
            received: VecDeque::new(),
            selected: false,
            next: Next::Header,
            power_index: 0,
            sleep_when_released: false,
        }
    }

    pub fn seen(&self) -> Seen {
        Seen {
            registers: self.registers,
            power: self.power,
            state: self.state,
            asleep: self.asleep,
            switch: self.switch,
            amplifier: self.amplifier,
        }
    }

    /// Asleep, silent, and with no pin of its own on the lines.
    pub fn assert_rest(&self) {
        assert!(self.asleep, "it is awake, in state {}", self.state);
        assert!(!self.selected, "it is still selected");
        assert_eq!(self.registers[IOCFG0], 0x2E, "it holds the data pin");
        assert!(!self.switch && !self.amplifier, "the way to the antenna is open");
        assert!([0x2F, 0x2E].contains(&self.registers[IOCFG2]), "the way to the antenna is open");
    }

    /// Someone pulls the module out and puts it back.
    pub fn lose_power(&mut self) {
        self.registers = RESET;
        self.power = [0xC6, 0, 0, 0, 0, 0, 0, 0];
        self.state = IDLE;
        self.plan.clear();
        self.to_send.clear();
        self.empty_at = 0;
        self.received.clear();
    }

    /// A packet comes, and is taken if the chip listens for packets.
    pub fn hear(&mut self, payload: &[u8], strength: u8, quality: u8) {
        self.wait(5_000);
        assert_eq!(self.state, RECEIVING, "nobody listens");
        assert_eq!(self.registers[PKTCTRL0] & 0b0011_0011, 0b0000_0001, "it wants packets with a length");
        assert_ne!(self.registers[PKTCTRL1] & 0b100, 0, "it says how strong they were");
        // The data sheet forbids 0. Upstream writes it all the same, so here it means that there is no limit (assumed).
        let limit = self.registers[PKTLEN];
        if limit != 0 && payload.len() > usize::from(limit) {
            return;
        }
        self.received.push_back(payload.len() as u8);
        self.received.extend(payload);
        self.received.extend([strength, quality]);
        self.state = if self.received.len() > 64 { OVERFLOW } else { IDLE };
    }

    /// The memory has something in it that is no packet, and the chip may have run out of room.
    pub fn garble(&mut self, bytes: &[u8]) {
        self.received.extend(bytes);
        self.state = if self.received.len() == 64 { OVERFLOW } else { IDLE };
    }

    pub fn wait(&mut self, microseconds: u64) {
        let end = self.now + microseconds;
        while let Some((at, state)) = self.plan.pop_front_if(|(at, _)| *at <= end) {
            self.now = at;
            self.state = state;
            if state == SENDING {
                self.begin_to_send();
            }
            if state == RECEIVING
                && let Some(payload) = self.coming.take()
            {
                self.hear(payload, 0, 0x80);
            }
        }
        self.now = self.now.max(end);
    }

    /// What it is tuned to, in its own steps.
    fn word(&self) -> u32 {
        let [high, middle, low] = [FREQ2, FREQ2 + 1, FREQ0].map(|address| self.registers[address]);
        u32::from_be_bytes([0, high, middle, low])
    }

    fn begin_to_send(&mut self) {
        let is_serial = self.registers[PKTCTRL0] & 0b0001_0000 != 0;
        if is_serial {
            return;
        }
        if self.to_send.is_empty() {
            self.state = UNDERFLOW;
            return;
        }
        // Ten more bytes: the preamble, the sync word and the checksum.
        let bits = 8 * (self.to_send.len() as u64 + 10);
        let rate = (256 + u64::from(self.registers[MDMCFG3])) << (self.registers[MDMCFG4] & 0xF);
        let baud = (rate * 26_000_000) >> 28;
        self.plan.push_back((self.now + bits * 1_000_000 / baud, IDLE));
        // The last byte and the checksum are on their way after the memory is empty.
        self.empty_at = self.now + (bits - 24) * 1_000_000 / baud;
        self.sent.push(self.to_send.drain(..).collect());
    }

    /// Until nothing changes by itself any more.
    pub fn settle(&mut self) {
        self.wait(self.ready_at.saturating_sub(self.now));
        while let Some((at, _)) = self.plan.back() {
            self.wait(at.saturating_sub(self.now));
        }
    }

    fn is_ready(&self) -> bool {
        match self.fault {
            Some(Fault::Absent) => false,
            Some(Fault::Shorted) => true,
            _ => self.now >= self.ready_at,
        }
    }

    /// The crystal, and then as many turns of the counter as PO_TIMEOUT asks for.
    fn wake_time(&self) -> u64 {
        150 + [2, 39, 155, 620][usize::from(self.registers[MCSM0] >> 2 & 0b11)]
    }

    pub fn select(&mut self) {
        if self.selected {
            return;
        }
        self.wait(self.interrupted);
        self.selected = true;
        self.next = Next::Header;
        self.power_index = 0;
        if self.asleep {
            self.asleep = false;
            self.ready_at = self.now + self.wake_time();
        }
    }

    pub fn release(&mut self) {
        self.selected = false;
        if std::mem::take(&mut self.sleep_when_released) {
            self.asleep = true;
            self.registers[FSTEST..].copy_from_slice(&RESET[FSTEST..]);
            self.power[1..].fill(0);
            self.to_send.clear();
            self.received.clear();
        }
    }

    /// One byte each way.
    pub fn exchange(&mut self, byte: u8) -> u8 {
        assert!(self.selected, "nobody was selected");
        match self.fault {
            Some(Fault::Absent) => return 0xFF,
            Some(Fault::Shorted) => return 0,
            _ => {}
        }
        assert!(self.is_ready(), "it was spoken to before it was ready");
        self.wait(1);
        match self.next {
            Next::Header => {
                let address = usize::from(byte & 0x3F);
                let (read, burst) = (byte & 0x80 != 0, byte & 0x40 != 0);
                assert_ne!(address, 0x2F, "there is nothing at 0x2F");
                if (0x30..=0x3D).contains(&address) && !burst {
                    self.obey(address);
                } else {
                    self.next = Next::Value { address, read, burst };
                }
                self.status_byte()
            }
            Next::Value { address, read, burst } => {
                let answer = if read { self.read(address) } else { self.write(address, byte) };
                self.next = match address {
                    0x3E | 0x3F if burst => self.next,
                    0..=0x2E if burst => Next::Value { address: address + 1, read, burst },
                    _ => Next::Header,
                };
                answer
            }
        }
    }

    fn status_byte(&self) -> u8 {
        let state = match self.state {
            IDLE => 0,
            RECEIVING => 1,
            SENDING => 2,
            OVERFLOW => 6,
            UNDERFLOW => 7,
            _ => 4,
        };
        state << 4 | 15
    }

    fn obey(&mut self, order: usize) {
        let calibrates = self.registers[MCSM0] >> 4 & 0b11 == 1;
        match order {
            0x30 => {
                let (fault, now, ready_at) = (self.fault, self.now, self.now + 200);
                let outside = (self.switch, self.amplifier, self.strength, self.late, self.interrupted);
                let (air, sent) = (std::mem::take(&mut self.air), std::mem::take(&mut self.sent));
                let (coming, around) = (self.coming, self.around);
                *self = Self { now, ready_at, selected: true, air, sent, coming, around, ..Self::new(fault) };
                (self.switch, self.amplifier, self.strength, self.late, self.interrupted) = outside;
            }
            0x33 => {
                assert_eq!(self.state, IDLE, "it calibrates from idle");
                self.calibrate();
                self.state = MANUAL_CALIBRATION;
                self.plan.push_back((self.now + 735, IDLE));
            }
            0x34 | 0x35 if self.fault == Some(Fault::Mute) => {}
            0x34 | 0x35 => {
                let end = if order == 0x34 { RECEIVING } else { SENDING };
                if self.state == end {
                    return;
                }
                assert_eq!(self.state, IDLE, "a signal starts from idle");
                if end == SENDING {
                    self.air.push(self.word());
                }
                if calibrates {
                    self.calibrate();
                }
                self.state = CALIBRATING;
                self.plan.push_back((self.now + if calibrates { 799 } else { 75 }, end));
            }
            0x36 if self.fault == Some(Fault::Stubborn) && self.state != IDLE => {}
            0x36 => {
                self.plan.clear();
                self.state = IDLE;
            }
            0x39 => {
                assert_eq!(self.state, IDLE, "it falls asleep from idle");
                self.sleep_when_released = true;
            }
            0x3A => {
                assert!([IDLE, OVERFLOW].contains(&self.state), "flushed while it listens");
                self.received.clear();
                self.state = IDLE;
            }
            0x3B => {
                assert!([IDLE, UNDERFLOW].contains(&self.state), "flushed while it sends");
                self.to_send.clear();
                self.empty_at = 0;
                self.state = IDLE;
            }
            0x3D => {}
            other => panic!("nobody needs the order {other:#x}"),
        }
    }

    fn calibrate(&mut self) {
        self.registers[FSCAL1] = if self.fault == Some(Fault::NoLock) { 0x3F } else { 0x12 };
    }

    fn read(&mut self, address: usize) -> u8 {
        match address {
            0..=0x2E => self.registers[address],
            0x30 => 0,
            0x31 => 0x14,
            0x33 => 0x80 | 0x2A,
            0x34 => (self.around)(self.word()).unwrap_or(self.strength),
            0x35 => self.state,
            0x3A if self.now < self.empty_at => 1,
            0x3A => self.to_send.len() as u8 | u8::from(self.state == UNDERFLOW) << 7,
            0x3B => self.received.len() as u8 | u8::from(self.state == OVERFLOW) << 7,
            0x3F => {
                assert_ne!(self.state, RECEIVING, "the last byte could come twice (errata)");
                self.received.pop_front().expect("nothing is read past the end")
            }
            other => panic!("nobody needs to read {other:#x}"),
        }
    }

    fn write(&mut self, address: usize, value: u8) -> u8 {
        match address {
            0..=0x2E => {
                match address {
                    IOCFG1 => assert_eq!(value & 0x7F, 0x2E, "it drives the line of the bus while others use it"),
                    MCSM0 => assert_eq!(value & 0b10, 0, "the lines of the bus start the radio"),
                    MCSM1 => assert_ne!(value >> 2 & 0b11, 2, "it sends because it received"),
                    FREQ2..=FREQ0 => assert_eq!(self.state, IDLE, "the frequency only changes in idle"),
                    _ => {}
                }
                self.registers[address] = value;
            }
            0x3E => {
                self.power[self.power_index] = value;
                self.power_index = (self.power_index + 1) % 8;
            }
            0x3F => {
                assert!(self.to_send.len() < 64, "more bytes than fit");
                self.to_send.push_back(value);
            }
            other => panic!("nothing is written to {other:#x}"),
        }
        self.status_byte()
    }
}

/// The chip and the wires to it, for whoever holds an end.
#[derive(Clone)]
pub struct Bench(Rc<RefCell<Chip>>);

#[derive(Clone, Copy)]
pub enum Wire {
    Select,
    Switch,
    Amplifier,
}

pub struct Output(Bench, Wire);
pub struct Ready(Bench);
pub struct Bus(Bench);
pub struct Clock(Bench);

impl Bench {
    pub fn new(fault: Option<Fault>) -> Self {
        Self(Rc::new(RefCell::new(Chip::new(fault))))
    }

    pub fn chip(&self) -> RefMut<'_, Chip> {
        self.0.borrow_mut()
    }

    fn wiring(&self) -> Wiring<Self> {
        Wiring {
            bus: Bus(self.clone()),
            select: Output(self.clone(), Wire::Select),
            ready: Ready(self.clone()),
            delay: Clock(self.clone()),
        }
    }

    /// By the names of the recorded cases. Which pin selects a module is not something that the driver knows.
    pub fn radio(&self, place: &str) -> Radio<Self> {
        let front = match place {
            "inside" => Front::Inside { switch: Output(self.clone(), Wire::Switch) },
            "module" | "other-select" => Front::Header { amplifier: None },
            "amplifier" => Front::Header { amplifier: Some(Output(self.clone(), Wire::Amplifier)) },
            _ => panic!("nobody has a chip at {place}"),
        };
        Radio::new(self.wiring(), front)
    }
}

impl Board for Bench {
    type Bus = Bus;
    type Output = Output;
    type Input = Ready;
    type Delay = Clock;
}

impl PinType for Output {
    type Error = Infallible;
}

impl OutputPin for Output {
    fn set_low(&mut self) -> Result<(), Infallible> {
        let mut chip = self.0.chip();
        match self.1 {
            Wire::Select => chip.select(),
            Wire::Switch => chip.switch = false,
            Wire::Amplifier => chip.amplifier = false,
        }
        Ok(())
    }

    fn set_high(&mut self) -> Result<(), Infallible> {
        let mut chip = self.0.chip();
        match self.1 {
            Wire::Select => chip.release(),
            Wire::Switch => chip.switch = true,
            Wire::Amplifier => chip.amplifier = true,
        }
        Ok(())
    }
}

impl PinType for Ready {
    type Error = Infallible;
}

impl InputPin for Ready {
    fn is_high(&mut self) -> Result<bool, Infallible> {
        Ok(!self.0.chip().is_ready())
    }

    fn is_low(&mut self) -> Result<bool, Infallible> {
        self.is_high().map(|high| !high)
    }
}

impl BusType for Bus {
    type Error = Infallible;
}

impl SpiBus for Bus {
    fn read(&mut self, words: &mut [u8]) -> Result<(), Infallible> {
        words.fill(0);
        self.transfer_in_place(words)
    }

    fn write(&mut self, words: &[u8]) -> Result<(), Infallible> {
        self.transfer_in_place(&mut words.to_vec())
    }

    fn transfer(&mut self, read: &mut [u8], write: &[u8]) -> Result<(), Infallible> {
        read.copy_from_slice(write);
        self.transfer_in_place(read)
    }

    fn transfer_in_place(&mut self, words: &mut [u8]) -> Result<(), Infallible> {
        let mut chip = self.0.chip();
        match chip.leaves_after {
            Some(0) => chip.fault = Some(Fault::Absent),
            Some(more) => chip.leaves_after = Some(more - 1),
            None => {}
        }
        for word in words {
            *word = chip.exchange(*word);
        }
        Ok(())
    }

    fn flush(&mut self) -> Result<(), Infallible> {
        Ok(())
    }
}

impl embedded_hal::delay::DelayNs for Clock {
    fn delay_ns(&mut self, ns: u32) {
        self.0.chip().wait(u64::from(ns.div_ceil(1_000)));
    }
}

impl embedded_hal_async::delay::DelayNs for Clock {
    /// Gives way once, so that the job can be dropped here.
    async fn delay_ns(&mut self, ns: u32) {
        give_way().await;
        let mut chip = self.0.chip();
        let late = chip.late;
        chip.wait(u64::from(ns.div_ceil(1_000)) + late);
    }
}

impl DataPin for Bench {
    fn is_high(&mut self, pull: Pull) -> bool {
        let chip = self.chip();
        match chip.registers[IOCFG0] {
            _ if chip.fault == Some(Fault::DataWire) => pull == Pull::Up,
            0x2F => false,
            0x6F => true,
            0x2E => pull == Pull::Up,
            other => panic!("the data pin has {other:#x} on it"),
        }
    }
}

pub async fn give_way() {
    let mut gave_way = false;
    std::future::poll_fn(|_| if std::mem::replace(&mut gave_way, true) { Poll::Ready(()) } else { Poll::Pending })
        .await;
}

/// Polls a job so many times. `None` means that it is not done, and it was dropped.
pub fn poll<T>(job: impl Future<Output = T>, times: usize) -> Option<T> {
    let mut job = pin!(job);
    let mut context = Context::from_waker(Waker::noop());
    for _ in 0..times {
        if let Poll::Ready(value) = Pin::as_mut(&mut job).poll(&mut context) {
            return Some(value);
        }
    }
    None
}

/// Runs a job to its end. None takes longer than the two seconds of a packet that never leaves.
pub fn run<T>(job: impl Future<Output = T>) -> T {
    poll(job, 100_000).expect("the job ends")
}
