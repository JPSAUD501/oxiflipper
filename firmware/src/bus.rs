// SPDX-License-Identifier: GPL-3.0-only

//! The I2C bus inside the device, with the light, the charger and the gauge on it. They take turns, so that none waits
//! while another thinks.
//!
//! The driver is our own, because all that they need is to write a few bytes and to read a few back. Its interrupt does a
//! whole transfer, byte by byte, and whoever asked for it only hears how it ended.

use core::{future::poll_fn, slice, task::Poll};

use cortex_m::asm;
use embassy_stm32::{
    Peri, bind_interrupts,
    gpio::{AfType, Flex, OutputType, Speed as Edge},
    interrupt::typelevel::{Handler, I2C1_ER, I2C1_EV, Interrupt},
    pac::{
        I2C1 as LINES,
        i2c::{
            regs::Cr1,
            vals::{Autoend, Dir},
        },
    },
    peripherals::{I2C1, PA9, PA10},
    rcc,
};
use embassy_sync::{blocking_mutex::CriticalSectionMutex, waitqueue::WakerRegistration};
use embassy_time::{Duration, Timer, with_timeout};
use oxiflipper_parts::charger::Change;

use crate::turns::{Rest, Turns};

bind_interrupts!(struct Interrupts {
    I2C1_EV => Goes;
    I2C1_ER => Goes;
});

/// The most bytes of a write, with its register, and of an answer. That is one of the programs that the light has.
const MOST: usize = 33;
/// How long one transfer may take. The longest takes less than 4 ms, and the gauge can hold the clock while it thinks.
const LONGEST: Duration = Duration::from_millis(50);

pub struct Wires {
    pub i2c: Peri<'static, I2C1>,
    pub clock: Peri<'static, PA9>,
    pub data: Peri<'static, PA10>,
}

/// The two that the devices have, in thousands of bits a second.
#[derive(Clone, Copy)]
#[allow(dead_code, reason = "most trials only have one")]
pub enum Speed {
    K100,
    K400,
}

impl Speed {
    /// How the part counts them from its clock of 64 MHz (Read in upstream, `furi_hal_i2c_config.c`).
    const fn timing(self) -> u32 {
        match self {
            Self::K100 => 0x1070_7dbc,
            Self::K400 => 0x0060_2173,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, defmt::Format)]
pub enum Error {
    /// Nobody has this address, or whoever has it does not take what it was sent.
    ///
    /// From 1 on, so that a transfer that went well is all zeros, which takes no flash.
    NoAnswer = 1,
    /// Somebody else moved the wires.
    Disturbed,
    /// It did not end in time: a wire is held low.
    Stuck,
    /// It is more than one transfer can have.
    TooLong,
}

pub struct Bus(Turns<Lines>);

struct Lines {
    /// Its registers are nobody else's.
    _i2c: Peri<'static, I2C1>,
    clock: Flex<'static>,
    data: Flex<'static>,
}

impl Bus {
    pub fn new(wires: Wires, speed: Speed) -> Self {
        let Wires { i2c, clock, data } = wires;
        rcc::enable_and_reset::<I2C1>();
        LINES.timingr().write(|w| w.0 = speed.timing());
        let mut lines = Lines { _i2c: i2c, clock: Flex::new(clock), data: Flex::new(data) };
        lines.connect();
        // A restart can have cut off a chip.
        lines.rest();
        // SAFETY: the handler shares nothing outside of a critical section.
        unsafe {
            I2C1_EV::enable();
            I2C1_ER::enable();
        }
        Self(Turns::new(lines))
    }

    /// Does one after another with the part at this address. What it reads goes into `answer`, in that order.
    ///
    /// All that a part needs in one go belongs in one list, because each place that waits has its own way in and out.
    pub async fn run(&self, address: u8, steps: &[Step<'_>], answer: &mut [u8]) -> Result<(), Error> {
        let mut ended = Ok(());
        let mut room = answer.iter_mut();
        for step in steps {
            if ended.is_err() && !matches!(step, Step::Undo(..)) {
                continue;
            }
            if let Step::Wait(time) | Step::Undo(time, _) = *step {
                Timer::after_millis(time.into()).await;
            }
            let _turn = self.0.take().await;
            let mut round = 0;
            let done = loop {
                match TRANSFER.lock(|transfer| transfer.begin(address, step, round)) {
                    Ok(true) => round += 1,
                    Ok(false) => break Ok(()),
                    Err(error) => break Err(error),
                }
                let over = poll_fn(|context| {
                    TRANSFER.lock(|transfer| match transfer.ended {
                        Some(ended) => Poll::Ready(ended),
                        None => {
                            transfer.waiting.register(context.waker());
                            Poll::Pending
                        }
                    })
                });
                if let Err(error) = with_timeout(LONGEST, over).await.unwrap_or(Err(Error::Stuck)) {
                    break Err(error);
                }
                if matches!(step, Step::Read(..) | Step::Words(_)) {
                    TRANSFER.lock(|transfer| {
                        let came = transfer.bytes.iter().take(transfer.back.into());
                        came.zip(&mut room).for_each(|(byte, to)| *to = *byte);
                    });
                }
            };
            ended = ended.and(done);
        }
        ended
    }

    #[allow(dead_code, reason = "most give it a list")]
    pub async fn write(&self, address: u8, bytes: &[u8]) -> Result<(), Error> {
        self.run(address, &[Step::Write(bytes)], &mut []).await
    }

    #[allow(dead_code, reason = "most give it a list")]
    pub async fn read<const LENGTH: usize>(&self, address: u8, register: u8) -> Result<[u8; LENGTH], Error> {
        const { assert!(LENGTH <= MOST) };
        let mut bytes = [0; LENGTH];
        self.run(address, &[Step::Read(register, LENGTH as u8)], &mut bytes).await?;
        Ok(bytes)
    }
}

/// What to do with a part. Each has the wires for itself, and the other parts have their turns in between. What comes after
/// one that failed is left out.
#[derive(Clone, Copy)]
#[allow(dead_code, reason = "a trial may have only one of the parts")]
pub enum Step<'s> {
    /// A register, and what goes there and into the ones after it.
    Write(&'s [u8]),
    /// Several registers, each with its value.
    Set(&'s [[u8; 2]]),
    /// So many bytes, from this register and the ones after it.
    Read(u8, u8),
    /// Two bytes from each of these.
    Words(&'s [u8]),
    /// Some bits of a register. It is only written when they are others.
    Change(Change),
    /// The same after so many milliseconds, for what may not stay. So it is done whatever failed before.
    Undo(u16, Change),
    /// So many milliseconds.
    Wait(u16),
}

/// What goes over the wires now. The bytes are in here and not lent, so whoever asked can go away at any moment.
struct Transfer {
    address: u8,
    /// First what goes out, and then what comes back.
    bytes: [u8; MOST],
    out: u8,
    back: u8,
    /// Which one is next.
    at: u8,
    is_refused: bool,
    /// None while it goes on.
    ended: Option<Result<(), Error>>,
    waiting: WakerRegistration,
}

static TRANSFER: CriticalSectionMutex<Transfer> = CriticalSectionMutex::new(Transfer {
    address: 0,
    bytes: [0; MOST],
    out: 0,
    back: 0,
    at: 0,
    is_refused: false,
    ended: Some(Ok(())),
    waiting: WakerRegistration::new(),
});

impl Transfer {
    /// Goes on with a step, and says whether there was more to do for it. The bytes of the round before are still here.
    fn begin(&mut self, address: u8, step: &Step<'_>, round: usize) -> Result<bool, Error> {
        let is_first = round == 0;
        let own;
        let (bytes, back): (&[u8], u8) = match step {
            Step::Write(bytes) if is_first => (bytes, 0),
            Step::Set(table) if round < table.len() => (&table[round], 0),
            Step::Words(registers) if round < registers.len() => (&registers[round..][..1], 2),
            Step::Read(register, count) if is_first => (slice::from_ref(register), *count),
            Step::Change(change) | Step::Undo(_, change) if is_first => (slice::from_ref(&change.register), 1),
            Step::Change(change) | Step::Undo(_, change)
                if round == 1 && change.over(self.bytes[0]) != self.bytes[0] =>
            {
                own = [change.register, change.over(self.bytes[0])];
                (&own, 0)
            }
            _ => return Ok(false),
        };
        if bytes.len().max(back.into()) > MOST {
            return Err(Error::TooLong);
        }
        self.bytes.iter_mut().zip(bytes).for_each(|(to, byte)| *to = *byte);
        (self.address, self.out, self.back) = (address, bytes.len() as u8, back);
        (self.is_refused, self.ended) = (false, None);
        LINES.cr1().write(|w| {
            w.set_pe(true);
            w.set_txie(true);
            w.set_rxie(true);
            w.set_tcie(true);
            w.set_nackie(true);
            w.set_stopie(true);
            w.set_errie(true);
        });
        self.start(Dir::Write);
        Ok(true)
    }

    /// The start and the address. The part sends the stop by itself, unless the bus stays ours for the answer.
    fn start(&mut self, way: Dir) {
        self.at = 0;
        let is_last = way == Dir::Read || self.back == 0;
        LINES.cr2().write(|w| {
            w.set_sadd(u16::from(self.address) << 1);
            w.set_dir(way);
            w.set_nbytes(if way == Dir::Read { self.back } else { self.out });
            w.set_autoend(if is_last { Autoend::Automatic } else { Autoend::Software });
            w.set_start(true);
        });
    }

    /// The part stands still until it is told more, so nothing is lost when this comes late.
    fn go_on(&mut self) {
        let now = LINES.isr().read();
        // The chip can say this for nothing, and then the transfer goes on (Read in its errata, ES0394, 2.13.2).
        LINES.icr().write(|w| w.set_berrcf(true));
        if now.arlo() {
            return self.end(Err(Error::Disturbed));
        }
        // The stop comes by itself after this.
        if now.nackf() {
            LINES.icr().write(|w| w.set_nackcf(true));
            self.is_refused = true;
        }
        if now.rxne() || now.txis() {
            let byte = self.bytes.get_mut(usize::from(self.at));
            if now.rxne() {
                let came = LINES.rxdr().read().rxdata();
                byte.into_iter().for_each(|to| *to = came);
            } else {
                LINES.txdr().write(|w| w.set_txdata(byte.map_or(0, |byte| *byte)));
            }
            self.at = self.at.saturating_add(1);
        }
        if now.tc() {
            self.start(Dir::Read);
        }
        if now.stopf() {
            self.end(if self.is_refused { Err(Error::NoAnswer) } else { Ok(()) });
        }
    }

    /// Off, it lets go of both wires, and forgets all that it was about to do.
    fn end(&mut self, how: Result<(), Error>) {
        LINES.cr1().write_value(Cr1(0));
        self.ended = Some(how);
        self.waiting.wake();
    }
}

/// Moves a transfer on, in the interrupts of the part.
struct Goes;

impl<I: Interrupt> Handler<I> for Goes {
    unsafe fn on_interrupt() {
        TRANSFER.lock(|transfer| {
            if transfer.ended.is_none() {
                transfer.go_on();
            }
        });
    }
}

impl Lines {
    fn connect(&mut self) {
        /// Of I2C1, for both pins.
        const FUNCTION: u8 = 4;
        for wire in [&mut self.clock, &mut self.data] {
            wire.set_as_af_unchecked(FUNCTION, AfType::output(OutputType::OpenDrain, Edge::Medium));
        }
    }

    /// A chip that was cut off while it sent a byte holds its bit until it hears more of the clock, and then the start and
    /// the stop tell it that all is over. There is no clock more than that, or a chip that was cut off while it heard a
    /// byte would take the rest for ones.
    fn free(&mut self) {
        /// Half a clock of the slow one, for a core of 64 MHz.
        fn moment() {
            asm::delay(320);
        }
        for wire in [&mut self.clock, &mut self.data] {
            wire.set_high();
            wire.set_as_input_output(Edge::Medium);
        }
        moment();
        for _ in 0..9 {
            if self.data.is_high() {
                break;
            }
            self.clock.set_low();
            moment();
            self.clock.set_high();
            moment();
        }
        self.data.set_low();
        moment();
        self.data.set_high();
        moment();
        self.connect();
    }
}

impl Rest for Lines {
    /// A transfer that nobody waits for any more ends where it is.
    fn rest(&mut self) {
        let is_cut_off = TRANSFER.lock(|transfer| {
            let is_cut_off = transfer.ended.is_none();
            if is_cut_off {
                transfer.end(Err(Error::Stuck));
            }
            is_cut_off
        });
        if is_cut_off || self.data.is_low() {
            self.free();
        }
    }
}
