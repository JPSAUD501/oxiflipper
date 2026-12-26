// SPDX-License-Identifier: GPL-3.0-only

/// The parts of the device that something uses, as the table in docs/architecture/hardware.md has them.
///
/// In the firmware a driver borrows each part by its field, so two that want the same one do not compile together. This
/// is for what is only known while it runs: whether a job may start beside what a service holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Needs(u64);

#[derive(Clone, Copy)]
enum Part {
    /// The bench. One radio works at a time, also two that share no timer, and what the header borrows from the bench waits
    /// for them too.
    Radio,
    /// The turn with each serial port, whichever part of it somebody wants.
    Serial,
    LowPowerSerial,
    /// The turn with SWC and SIO.
    Probe,
    /// The turn with the speaker: its pin, its timer and its DMA.
    Speaker,
    Tim1,
    Tim2,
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
    Swc,
    Sio,
    /// Of B2 and of the NFC chip.
    Line2,
    /// Of A7 and of RX.
    Line7,
    /// Of pin 17 and of SWC.
    Line14,
    Converter,
    /// What tells one job about every pin of the header that changes.
    Changes,
}

use Part::*;

impl Needs {
    pub const NOTHING: Self = Self(0);

    pub const INFRARED: Self = Self::of(&[Radio, Tim1, Tim2, Dma2Channel1, Dma2Channel2]);
    /// With the LEDs of a module on the header.
    pub const INFRARED_MODULE: Self = Self(Self::INFRARED.0 | Self::PIN_A7.0);
    /// The iButton pin is on its antenna, and so is the one of the NFC interrupt.
    pub const RFID: Self = Self::of(&[Radio, Tim1, Tim2, Dma2Channel1, Dma2Channel2, IbuttonPin, NfcPin]);
    pub const IBUTTON: Self = Self(Self::RFID.0 | Self::of(&[Line14]).0);
    pub const NFC: Self = Self::of(&[Radio, Tim1, Tim17, Spi1, Dma2Channel6, Dma2Channel7, NfcPin, Line2]);
    /// To be a card of ISO 14443-3 A.
    pub const NFC_CARD_A: Self = Self(Self::NFC.0 | Self::of(&[Tim2, Dma2Channel1, Dma2Channel4]).0);
    /// To be a card of ISO 15693. It takes the timer of the speaker.
    pub const NFC_CARD_V: Self =
        Self(Self::NFC_CARD_A.0 | Self::of(&[Speaker, Dma2Channel2, Dma2Channel3, Dma2Channel5]).0);
    pub const SUBGHZ: Self = Self::of(&[Radio, Tim2, Spi1, Dma2Channel1, Dma2Channel2, Dma2Channel6, Dma2Channel7]);
    /// While the person hears what the chip does.
    pub const SUBGHZ_ON_SPEAKER: Self = Self(Self::SUBGHZ.0 | Self::SPEAKER.0);
    /// What it takes beside that while pin 17 does what the data pin of the chip does.
    pub const SUBGHZ_COPY_ON_17: Self = Self::of(&[Dma2Channel3, Dma2Channel4, IbuttonPin]);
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
        Line2,
    ]);

    /// The serial port on TX and RX, where a GPS and the expansion modules are.
    pub const SERIAL: Self = Self::of(&[Serial, Usart1, Dma1Channel5, Dma1Channel6, Tx, Rx]);
    /// The other serial port, on C1 and C0.
    pub const SERIAL_C: Self = Self::of(&[LowPowerSerial, LpUart1, Dma1Channel1, Dma1Channel7, C1, C0]);
    pub const I2C: Self = Self::of(&[LowPowerSerial, I2c3, C1, C0]);
    /// SPI on the header, which no radio inside can use meanwhile.
    pub const SPI: Self = Self::of(&[Radio, Spi1, Dma2Channel6, Dma2Channel7, A7, A6, A4, B3]);
    pub const PULSES_A7: Self = Self::of(&[Radio, Tim1, A7]);
    pub const PULSES_A4: Self = Self::of(&[LpTim2, A4]);
    pub const CONVERTER: Self = Self::of(&[Converter]);

    pub const SPEAKER: Self = Self::of(&[Speaker]);

    pub const PIN_A7: Self = Self::of(&[A7]);
    pub const PIN_A6: Self = Self::of(&[A6]);
    pub const PIN_A4: Self = Self::of(&[A4]);
    pub const PIN_B3: Self = Self::of(&[B3]);
    pub const PIN_B2: Self = Self::of(&[B2]);
    pub const PIN_C3: Self = Self::of(&[C3]);
    pub const PIN_C1: Self = Self::of(&[LowPowerSerial, C1]);
    pub const PIN_C0: Self = Self::of(&[LowPowerSerial, C0]);
    pub const PIN_TX: Self = Self::of(&[Serial, Tx]);
    pub const PIN_RX: Self = Self::of(&[Serial, Rx]);
    pub const PIN_SWC: Self = Self::of(&[Probe, Swc]);
    pub const PIN_SIO: Self = Self::of(&[Probe, Sio]);
    /// Pin 17, which is the one of the iButton.
    pub const PIN_17: Self = Self::of(&[Radio, IbuttonPin]);

    /// To hear when a pin changes. The others share their line with a key.
    pub const EDGES_A7: Self = Self(Self::PIN_A7.0 | Self::of(&[Changes, Serial, Line7]).0);
    pub const EDGES_A4: Self = Self(Self::PIN_A4.0 | Self::of(&[Changes]).0);
    pub const EDGES_B2: Self = Self(Self::PIN_B2.0 | Self::of(&[Changes, Radio, Line2]).0);
    pub const EDGES_C1: Self = Self(Self::PIN_C1.0 | Self::of(&[Changes]).0);
    pub const EDGES_C0: Self = Self(Self::PIN_C0.0 | Self::of(&[Changes]).0);
    pub const EDGES_RX: Self = Self(Self::PIN_RX.0 | Self::of(&[Changes, Line7]).0);
    pub const EDGES_SWC: Self = Self(Self::PIN_SWC.0 | Self::of(&[Changes, Radio, Line14]).0);
    pub const EDGES_17: Self = Self(Self::PIN_17.0 | Self::of(&[Changes, Line14]).0);

    /// What one job takes once and then uses for several things.
    const SHARED_IN_A_JOB: Self = Self::of(&[Radio, Serial, LowPowerSerial, Probe, Converter, Changes]);

    const fn of(parts: &[Part]) -> Self {
        let mut all = 0;
        let mut at = 0;
        while at < parts.len() {
            all |= 1 << parts[at] as u8;
            at += 1;
        }
        Self(all)
    }

    /// Two jobs at once, when they share nothing. In a `const`, two that cannot work together do not compile:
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

    /// Two things that one job does. It has a turn once for both of them, so only what a turn has once must not be the same:
    ///
    /// ```
    /// # use oxiflipper_app::Needs;
    /// const MODULE: Needs = Needs::SPI.with(Needs::EDGES_B2).expect("they fit in one job");
    /// ```
    #[must_use]
    pub const fn with(self, other: Self) -> Option<Self> {
        if self.0 & other.0 & !Self::SHARED_IN_A_JOB.0 == 0 { Some(Self(self.0 | other.0)) } else { None }
    }

    /// What is left without the others.
    pub(crate) const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }
}
