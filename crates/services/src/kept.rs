// SPDX-License-Identifier: GPL-3.0-only

//! The registers that keep their values while the device is off, laid out as upstream does in `furi_hal_rtc.c`. So a person
//! who goes from one firmware to the other, in either direction, keeps the date and these settings.

/// How many registers there are. The first eight are upstream's, and the others are free.
pub const COUNT: usize = 20;

/// Which register is which.
pub mod register {
    /// [`MARK`](super::MARK), when the others mean something.
    pub const HEADER: usize = 0;
    /// A [`System`](super::System).
    pub const SYSTEM: usize = 1;
    /// Upstream keeps the address of the message of a crash here and shows what is there after the start. In another
    /// firmware that is any memory, so we never leave one.
    pub const FAULT: usize = 4;
}

pub const MARK: u32 = 0x10f1;

/// What to write so that every setting is as on a new device. None when the registers already mean something.
pub const fn repair(header: u32) -> Option<[u32; COUNT]> {
    /// A byte that nobody uses comes after the mark and the version.
    const USED: u32 = 0x00ff_ffff;
    if header & USED == MARK {
        return None;
    }
    let mut registers = [0; COUNT];
    registers[register::HEADER] = MARK;
    Some(registers)
}

/// What the device does when it starts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Boot {
    /// Also when upstream had an update half done, which only it can go on with.
    Firmware,
    /// ST's, over USB.
    Bootloader,
}

/// The settings that both firmwares keep in one register.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct System(pub u32);

impl System {
    const HAND: u32 = 1 << 12;
    const LIGHT_SLEEP: u32 = 1 << 13;
    const SILENT: u32 = 1 << 14;
    const BOOT: u32 = 0b1111 << 16;
    const BOOTLOADER: u32 = 1 << 16;
    const TWELVE_HOURS: u32 = 1 << 23;

    pub const fn boot(self) -> Boot {
        if self.0 & Self::BOOT == Self::BOOTLOADER { Boot::Bootloader } else { Boot::Firmware }
    }

    pub const fn with_boot(self, boot: Boot) -> Self {
        let mode = match boot {
            Boot::Firmware => 0,
            Boot::Bootloader => Self::BOOTLOADER,
        };
        Self(self.0 & !Self::BOOT | mode)
    }

    /// The person holds it with the left hand.
    pub const fn is_left_handed(self) -> bool {
        self.0 & Self::HAND != 0
    }

    /// The person chose not to sleep deeply.
    pub const fn sleeps_lightly(self) -> bool {
        self.0 & Self::LIGHT_SLEEP != 0
    }

    pub const fn is_silent(self) -> bool {
        self.0 & Self::SILENT != 0
    }

    /// The time of day has AM and PM.
    pub const fn has_twelve_hours(self) -> bool {
        self.0 & Self::TWELVE_HOURS != 0
    }

    /// The most that the log takes, as [`Level`](crate::log::Level) counts. 0 leaves it to the firmware.
    pub const fn log_level(self) -> u8 {
        self.0 as u8 & 0b1111
    }

    pub const fn log_port(self) -> LogPort {
        let speed = SPEEDS[(self.0 >> 28 & 0b111) as usize];
        match self.0 >> 26 & 0b11 {
            0 => LogPort::Serial(speed),
            1 => LogPort::LowPowerSerial(speed),
            _ => LogPort::None,
        }
    }
}

/// Bits per second, in upstream's order.
const SPEEDS: [u32; 8] = [230_400, 9_600, 38_400, 57_600, 115_200, 460_800, 921_600, 1_843_200];

/// Where the log goes, and how fast.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LogPort {
    /// TX of the header.
    Serial(u32),
    /// C1 of the header.
    LowPowerSerial(u32),
    None,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Put together by hand from the bit fields of upstream's `SystemReg`, which start at the lowest bit: the log (4 bits),
    /// 4 unused, the flags (8), the boot (4), the heap (2), units, time, date (2), port (2), speed (3), and one unused.
    #[test]
    fn reads_what_upstream_keeps() {
        // Debug log, left hand and stealth, an update half done, 12 hours, LPUART at 115,200.
        let system = System(5 | 0b0101_0000 << 8 | 3 << 16 | 1 << 23 | 1 << 26 | 4 << 28);
        assert_eq!((system.log_level(), system.log_port()), (5, LogPort::LowPowerSerial(115_200)));
        assert!(system.is_left_handed() && system.is_silent() && system.has_twelve_hours());
        assert!(!system.sleeps_lightly());
        assert_eq!(system.boot(), Boot::Firmware);

        // Only the way to start changes, also of what nobody uses.
        let next = System(u32::MAX).with_boot(Boot::Bootloader);
        assert_eq!((next.0, next.boot()), (0xfff1_ffff, Boot::Bootloader));
    }

    #[test]
    fn registers_that_mean_something_stay() {
        assert_eq!(repair(0x0000_10f1), None);
        assert_eq!(repair(0xab00_10f1), None);
        // Another version, which upstream erases too.
        assert_eq!(repair(0x0001_10f1).map(|registers| registers[0]), Some(MARK));
        assert_eq!(repair(0).map(|registers| registers[1]), Some(0));
    }
}
