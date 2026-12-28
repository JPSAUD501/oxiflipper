// SPDX-License-Identifier: GPL-3.0-only

use stm32_metapac::{
    GPIOA, GPIOB, GPIOC, GPIOD, GPIOE, GPIOH, PWR, RCC,
    gpio::{
        Gpio,
        regs::Bsrr,
        vals::{Idr, Moder, Ospeedr, Ot, Pupdr},
    },
};

/// One of the pins below, which are all that is used here.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Pin(Gpio, usize);

pub const LEFT: Pin = Pin(GPIOB, 11);
pub const OK: Pin = Pin(GPIOH, 3);
pub const BACK: Pin = Pin(GPIOC, 13);

pub const CARD_POWER: Pin = Pin(GPIOA, 3);
/// Low while there is a card.
pub const CARD_CONTACT: Pin = Pin(GPIOC, 10);
pub const CARD_SELECT: Pin = Pin(GPIOC, 12);
pub const DISPLAY_SELECT: Pin = Pin(GPIOC, 11);
pub const DISPLAY_RESET: Pin = Pin(GPIOB, 0);
/// High for pixels, low for commands.
pub const DISPLAY_DATA: Pin = Pin(GPIOB, 1);
pub const SPI_CLOCK: Pin = Pin(GPIOD, 1);
pub const SPI_IN: Pin = Pin(GPIOC, 2);
pub const SPI_OUT: Pin = Pin(GPIOB, 15);

pub const I2C_CLOCK: Pin = Pin(GPIOA, 9);
pub const I2C_DATA: Pin = Pin(GPIOA, 10);

/// The CC1101 and the ST25R3916 share three wires.
pub const SUBGHZ_SELECT: Pin = Pin(GPIOD, 0);
pub const NFC_SELECT: Pin = Pin(GPIOE, 4);
pub const RADIO_CLOCK: Pin = Pin(GPIOA, 5);
pub const RADIO_IN: Pin = Pin(GPIOB, 4);
pub const RADIO_OUT: Pin = Pin(GPIOB, 5);

/// Holds the wires that do something by themselves while no program has them, with weak pulls that are not those of the
/// pins. They stay on through a restart, under the firmware and in ST's bootloader (**Read** in upstream's
/// `furi_hal_resources.c`, which has them for all but the RFID coil). Whoever drives such a pin is stronger.
pub fn hold() {
    const MOTOR_ON_A: usize = 8;
    const SPEAKER_ON_B: usize = 8;
    const INFRARED_ON_B: usize = 9;
    const RFID_ON_B: usize = 13;
    /// It tells data from orders. With this one low and the reset high the display keeps its picture.
    const DISPLAY_IS_DATA_ON_B: usize = 1;
    PWR.pdcr(0).modify(|w| w.set_p(MOTOR_ON_A, true));
    PWR.pdcr(1).modify(|w| {
        [SPEAKER_ON_B, INFRARED_ON_B, RFID_ON_B, DISPLAY_IS_DATA_ON_B].into_iter().for_each(|pin| w.set_p(pin, true));
    });
    PWR.pucr(1).modify(|w| w.set_p(DISPLAY_RESET.1, true));
    PWR.cr3().modify(|w| w.set_apc(true));
}

/// No pin works before this.
pub fn wake() {
    RCC.ahb2enr().modify(|w| {
        w.set_gpioaen(true);
        w.set_gpioben(true);
        w.set_gpiocen(true);
        w.set_gpioden(true);
        w.set_gpioeen(true);
        w.set_gpiohen(true);
    });
    // The clock comes two beats after it was asked for, and this takes as long.
    _ = RCC.ahb2enr().read();
}

/// Every pin as after a reset.
pub fn forget() {
    for is_reset in [true, false] {
        RCC.ahb2rstr().modify(|w| {
            w.set_gpioarst(is_reset);
            w.set_gpiobrst(is_reset);
            w.set_gpiocrst(is_reset);
            w.set_gpiodrst(is_reset);
            w.set_gpioerst(is_reset);
            w.set_gpiohrst(is_reset);
        });
    }
    RCC.ahb2enr().modify(|w| {
        w.set_gpioaen(false);
        w.set_gpioben(false);
        w.set_gpiocen(false);
        w.set_gpioden(false);
        w.set_gpioeen(false);
        w.set_gpiohen(false);
    });
}

impl Pin {
    pub fn listen(self, pull: Pupdr) {
        let Self(port, n) = self;
        port.pupdr().modify(|w| w.set_pupdr(n, pull));
        port.moder().modify(|w| w.set_moder(n, Moder::Input));
    }

    pub fn drive(self, is_high: bool) {
        self.put(is_high, Ot::PushPull);
    }

    /// Low is driven, and high is left to what pulls the wire up.
    pub fn drive_low_only(self, is_high: bool) {
        self.put(is_high, Ot::OpenDrain);
    }

    fn put(self, is_high: bool, kind: Ot) {
        let Self(port, n) = self;
        self.set(is_high);
        port.otyper().modify(|w| w.set_ot(n, kind));
        port.pupdr().modify(|w| w.set_pupdr(n, Pupdr::Floating));
        port.moder().modify(|w| w.set_moder(n, Moder::Output));
    }

    /// Gives it to a peripheral, by the number that the chip has for that.
    pub fn lend(self, function: u8) {
        let Self(port, n) = self;
        port.ospeedr().modify(|w| w.set_ospeedr(n, Ospeedr::VeryHighSpeed));
        port.otyper().modify(|w| w.set_ot(n, Ot::PushPull));
        self.give(function);
    }

    /// The same for a wire that others pull low too.
    pub fn share(self, function: u8) {
        let Self(port, n) = self;
        port.otyper().modify(|w| w.set_ot(n, Ot::OpenDrain));
        self.give(function);
    }

    fn give(self, function: u8) {
        let Self(port, n) = self;
        port.pupdr().modify(|w| w.set_pupdr(n, Pupdr::Floating));
        port.afr(n / 8).modify(|w| w.set_afr(n % 8, function));
        port.moder().modify(|w| w.set_moder(n, Moder::Alternate));
    }

    pub fn set(self, is_high: bool) {
        let Self(port, n) = self;
        port.bsrr().write_value(Bsrr(if is_high { 1 << n } else { 1 << (n + 16) }));
    }

    pub fn is_high(self) -> bool {
        self.0.idr().read().idr(self.1) == Idr::High
    }
}
