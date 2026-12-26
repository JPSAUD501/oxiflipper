// SPDX-License-Identifier: GPL-3.0-only

/// The parts of the device that something uses, as the table in docs/architecture/hardware.md has them.
///
/// In the firmware a driver borrows each part by its field, so two that want the same one do not compile together. This
/// is for what is only known while it runs: whether a job may start beside what a service holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Needs(u64);

#[derive(Clone, Copy)]
enum Part {
    /// One radio works at a time, also two that share no timer.
    Radio,
    Tim1,
    Tim2,
    Tim16,
    Tim17,
    LpTim2,
    Dma1Channel1,
    Dma1Channel5,
    Dma1Channel6,
    Dma1Channel7,
    Dma2Channel1,
    Dma2Channel2,
    Dma2Channel3,
    Dma2Channel4,
    Dma2Channel5,
    Dma2Channel6,
    Dma2Channel7,
    Spi1,
    Usart1,
    LpUart1,
    I2c3,
    NfcPin,
    IbuttonPin,
    A7,
    A6,
    A4,
    B3,
    B2,
    C3,
    C1,
    C0,
    Tx,
    Rx,
}

use Part::*;

impl Needs {
    pub const NOTHING: Self = Self(0);

    pub const INFRARED: Self = Self::of(&[Radio, Tim1, Tim2, Dma2Channel1, Dma2Channel2]);
    pub const RFID: Self = Self::of(&[Radio, Tim1, Tim2, Dma2Channel1, Dma2Channel2, IbuttonPin, NfcPin]);
    pub const IBUTTON: Self = Self::of(&[Radio, Tim1, IbuttonPin]);
    pub const NFC: Self = Self::of(&[Radio, Tim1, Tim17, Spi1, Dma2Channel6, Dma2Channel7, NfcPin]);
    /// To be a card of ISO 14443-3 A.
    pub const NFC_CARD_A: Self = Self(Self::NFC.0 | Self::of(&[Tim2, Dma2Channel1, Dma2Channel4]).0);
    /// To be a card of ISO 15693. It takes the timer of the speaker.
    pub const NFC_CARD_V: Self =
        Self(Self::NFC_CARD_A.0 | Self::of(&[Tim16, Dma2Channel2, Dma2Channel3, Dma2Channel5]).0);
    pub const SUBGHZ: Self = Self::of(&[Radio, Tim2, Spi1, Dma2Channel1, Dma2Channel2, Dma2Channel6, Dma2Channel7]);
    /// With a CC1101 on the header. Its select is A4 or C3, and the other one can turn on an amplifier.
    pub const SUBGHZ_OUTSIDE: Self = Self::of(&[
        Radio,
        Tim17,
        Spi1,
        Dma2Channel3,
        Dma2Channel4,
        Dma2Channel5,
        Dma2Channel6,
        Dma2Channel7,
        A7,
        A6,
        A4,
        B3,
        B2,
        C3,
    ]);

    /// The serial port on TX and RX, where a GPS and the expansion modules are.
    pub const SERIAL: Self = Self::of(&[Usart1, Dma1Channel5, Dma1Channel6, Tx, Rx]);
    /// The other serial port, on C1 and C0.
    pub const SERIAL_C: Self = Self::of(&[LpUart1, Dma1Channel1, Dma1Channel7, C1, C0]);
    pub const I2C: Self = Self::of(&[I2c3, C1, C0]);
    pub const SPI: Self = Self::of(&[Spi1, Dma2Channel6, Dma2Channel7, A7, A6, A4, B3]);
    pub const PULSES_A7: Self = Self::of(&[Tim1, A7]);
    pub const PULSES_A4: Self = Self::of(&[LpTim2, A4]);

    pub const SPEAKER: Self = Self::of(&[Tim16]);

    pub const PIN_A7: Self = Self::of(&[A7]);
    pub const PIN_A6: Self = Self::of(&[A6]);
    pub const PIN_A4: Self = Self::of(&[A4]);
    pub const PIN_B3: Self = Self::of(&[B3]);
    pub const PIN_B2: Self = Self::of(&[B2]);
    pub const PIN_C3: Self = Self::of(&[C3]);
    pub const PIN_C1: Self = Self::of(&[C1]);
    pub const PIN_C0: Self = Self::of(&[C0]);
    pub const PIN_TX: Self = Self::of(&[Tx]);
    pub const PIN_RX: Self = Self::of(&[Rx]);

    const fn of(parts: &[Part]) -> Self {
        let mut all = 0;
        let mut at = 0;
        while at < parts.len() {
            all |= 1 << parts[at] as u8;
            at += 1;
        }
        Self(all)
    }

    /// Both at once, when they share nothing. In a `const`, two that cannot work together do not compile:
    ///
    /// ```
    /// # use oxiflipper_app::Needs;
    /// const WITH_GPS: Needs = Needs::SUBGHZ.and(Needs::SERIAL).expect("they share nothing");
    /// ```
    ///
    /// ```compile_fail
    /// # use oxiflipper_app::Needs;
    /// const BOTH: Needs = Needs::SUBGHZ.and(Needs::NFC).expect("they share nothing");
    /// ```
    #[must_use]
    pub const fn and(self, other: Self) -> Option<Self> {
        if self.0 & other.0 == 0 { Some(Self(self.0 | other.0)) } else { None }
    }

    /// All that either of them has.
    #[must_use]
    pub const fn or(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// What is left without the others.
    pub(crate) const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }
}
