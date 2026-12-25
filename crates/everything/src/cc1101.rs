// SPDX-License-Identifier: GPL-3.0-only

use core::convert::Infallible;
use core::hint::black_box;

use embedded_hal::digital::{ErrorType as PinType, InputPin, OutputPin};
use embedded_hal::spi::{ErrorType as BusType, SpiBus};
use oxiflipper_cc1101::{
    Band, Board, DataPin, Direct, Frequency, LONGEST_PACKET, Packets, Payload, Place, Preset, Pull, Receiving, Register,
    Registers, Rules, Sending, Strength, Tuned,
};

use crate::{future, wait};

type Radio = oxiflipper_cc1101::Radio<Made>;

pub fn call() {
    resident![Radio];
    keep![Radio::new, Radio::rest, check, tune::<Direct>, tune::<Packets>, drop::<Tuned<'_, Made, Direct>>];
    keep![Tuned::<Made, Direct>::frequency, Tuned::<Made, Direct>::isolate, retune, receive::<Direct>];
    keep![receive::<Packets>, send, send_packet, next, Sending::<Made>::confirm, drop::<Sending<'_, '_, Made>>];
    keep![Receiving::<Made, Direct>::strength, Receiving::<Made, Direct>::quality, Receiving::<Made, Direct>::confirm];
    keep![Frequency::new, Frequency::hertz, Frequency::real, Frequency::path, Strength::half_dbm, Strength::dbm];
    keep![Preset::read, Register::at, Registers::get, Registers::with, Payload::new];
    keep![Rules::check, Place::sold, Band::holds];
    black_box([&Preset::AM270, &Preset::AM650, &Preset::FM238, &Preset::FM476]);
    black_box([&Preset::SCAN_WIDE, &Preset::SCAN_NARROW]);
    black_box([&Preset::GFSK, &Preset::MSK]);
}

fn check(radio: &mut Radio, data: &mut Part) {
    future(radio.check(data));
}

fn tune<M>(radio: &mut Radio, preset: &Preset<M>, frequency: Frequency) {
    future(radio.tune(preset, frequency));
}

fn retune(tuned: Tuned<'_, Made, Direct>, frequency: Frequency) {
    future(tuned.retune(frequency));
}

fn receive<M>(tuned: &mut Tuned<'_, Made, M>) {
    future(tuned.receive());
}

fn send(tuned: &mut Tuned<'_, Made, Direct>, rules: &Rules<'_>) {
    future(tuned.send(rules));
}

fn send_packet(tuned: &mut Tuned<'_, Made, Packets>, rules: &Rules<'_>, payload: Payload<'_>) {
    future(tuned.send(rules, payload));
}

fn next(receiving: &mut Receiving<'_, '_, Made, Packets>, buffer: &mut [u8; LONGEST_PACKET]) {
    future(receiving.next(buffer));
}

/// The bus and the pins, which do as little as the compiler lets them.
struct Made;

struct Part;

impl Board for Made {
    type Bus = Part;
    type Output = Part;
    type Input = Part;
    type Delay = Part;
}

impl PinType for Part {
    type Error = Infallible;
}

impl OutputPin for Part {
    fn set_low(&mut self) -> Result<(), Infallible> {
        black_box(Ok(()))
    }

    fn set_high(&mut self) -> Result<(), Infallible> {
        black_box(Ok(()))
    }
}

impl InputPin for Part {
    fn is_high(&mut self) -> Result<bool, Infallible> {
        black_box(Ok(true))
    }

    fn is_low(&mut self) -> Result<bool, Infallible> {
        black_box(Ok(true))
    }
}

impl DataPin for Part {
    fn is_high(&mut self, pull: Pull) -> bool {
        black_box(pull) == Pull::Up
    }
}

impl BusType for Part {
    type Error = Infallible;
}

impl SpiBus for Part {
    fn read(&mut self, words: &mut [u8]) -> Result<(), Infallible> {
        black_box(words);
        Ok(())
    }

    fn write(&mut self, words: &[u8]) -> Result<(), Infallible> {
        black_box(words);
        Ok(())
    }

    fn transfer(&mut self, read: &mut [u8], write: &[u8]) -> Result<(), Infallible> {
        black_box((read, write));
        Ok(())
    }

    fn transfer_in_place(&mut self, words: &mut [u8]) -> Result<(), Infallible> {
        black_box(words);
        Ok(())
    }

    fn flush(&mut self) -> Result<(), Infallible> {
        Ok(())
    }
}

impl embedded_hal::delay::DelayNs for Part {
    fn delay_ns(&mut self, ns: u32) {
        black_box(ns);
    }
}

impl embedded_hal_async::delay::DelayNs for Part {
    async fn delay_ns(&mut self, ns: u32) {
        wait(ns).await;
    }
}
