// SPDX-License-Identifier: GPL-3.0-only

use core::iter::from_fn;

use oxiflipper_signal::{Level, Pulse};

/// The same wave so many times, as a coil makes it: first on, and then off. A time may be zero, and then the coil goes on
/// with what is before it or after it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Waves {
    /// In microseconds, or in those of a reader's field at 125 kHz.
    pub on: u16,
    pub off: u16,
    pub times: u16,
}

impl Waves {
    /// How many bytes they are.
    pub const SIZE: usize = 6;

    pub const fn once(on: u16, off: u16) -> Self {
        Self { on, off, times: 1 }
    }

    pub const fn to_bytes(self) -> [u8; Self::SIZE] {
        let ([a, b], [c, d], [e, f]) = (self.on.to_le_bytes(), self.off.to_le_bytes(), self.times.to_le_bytes());
        [a, b, c, d, e, f]
    }

    pub const fn from_bytes([a, b, c, d, e, f]: [u8; Self::SIZE]) -> Self {
        Self { on: u16::from_le_bytes([a, b]), off: u16::from_le_bytes([c, d]), times: u16::from_le_bytes([e, f]) }
    }
}

/// Winds pulses up. None of them may be longer than 65 ms.
pub fn waves(pulses: impl IntoIterator<Item = Pulse>) -> impl Iterator<Item = Waves> {
    let mut pulses = pulses.into_iter().peekable();
    let mut wave = move || {
        let mut part = |level| {
            let mut length = 0;
            while let Some(pulse) = pulses.next_if(|pulse| pulse.level() == level || pulse.length() == 0) {
                length += pulse.length();
            }
            u16::try_from(length).unwrap_or(u16::MAX)
        };
        let wave = (part(Level::High), part(Level::Low));
        (wave != (0, 0)).then_some(wave)
    };
    let mut next = wave();
    from_fn(move || {
        let (on, off) = next?;
        let mut times = 1;
        loop {
            next = wave();
            if next != Some((on, off)) || times == u16::MAX {
                return Some(Waves { on, off, times });
            }
            times += 1;
        }
    })
}
