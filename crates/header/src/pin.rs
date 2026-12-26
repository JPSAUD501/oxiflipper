// SPDX-License-Identifier: GPL-3.0-only

/// A pin of the header that is wired to the chip. The others are 5 V (1), 3.3 V (9) and ground (8, 11 and 18).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pin {
    A7,
    A6,
    A4,
    B3,
    B2,
    C3,
    /// The clock of a debug probe.
    Swc,
    /// The data of a debug probe.
    Sio,
    Tx,
    Rx,
    C1,
    C0,
    /// The contact of the iButton.
    OneWire,
    /// It has no place on the header. Those who drive any pin can drive the speaker too, as in upstream.
    Speaker,
    /// The same with the light of the infrared.
    Light,
}

impl Pin {
    /// The ones on the header, from one end to the other.
    pub const ALL: [Self; 13] = [
        Self::A7,
        Self::A6,
        Self::A4,
        Self::B3,
        Self::B2,
        Self::C3,
        Self::Swc,
        Self::Sio,
        Self::Tx,
        Self::Rx,
        Self::C1,
        Self::C0,
        Self::OneWire,
    ];

    /// The one on the header, or 19 and 20 for what has no place there.
    pub const fn number(self) -> u8 {
        self.names().0
    }

    /// What is printed next to it on the case.
    pub const fn name(self) -> &'static str {
        self.names().1
    }

    /// What the chip calls it, which is what the scripts and the commands of upstream say.
    pub const fn chip_name(self) -> &'static str {
        self.names().2
    }

    const fn names(self) -> (u8, &'static str, &'static str) {
        match self {
            Self::A7 => (2, "A7", "PA7"),
            Self::A6 => (3, "A6", "PA6"),
            Self::A4 => (4, "A4", "PA4"),
            Self::B3 => (5, "B3", "PB3"),
            Self::B2 => (6, "B2", "PB2"),
            Self::C3 => (7, "C3", "PC3"),
            Self::Swc => (10, "SWC", "PA14"),
            Self::Sio => (12, "SIO", "PA13"),
            Self::Tx => (13, "TX", "PB6"),
            Self::Rx => (14, "RX", "PB7"),
            Self::C1 => (15, "C1", "PC1"),
            Self::C0 => (16, "C0", "PC0"),
            Self::OneWire => (17, "1W", "PB14"),
            Self::Speaker => (19, "speaker", "PB8"),
            Self::Light => (20, "infrared", "PB9"),
        }
    }

    /// By its number or by either name, in any case.
    pub fn find(text: &str) -> Option<Self> {
        let number = text.parse().ok();
        Self::ALL.into_iter().find(|pin| {
            number == Some(pin.number())
                || text.eq_ignore_ascii_case(pin.name())
                || text.eq_ignore_ascii_case(pin.chip_name())
        })
    }

    /// Whether the device has a use of its own for it, so that a list for everybody leaves it out, as upstream does.
    pub const fn is_of_the_device(self) -> bool {
        matches!(self, Self::Swc | Self::Sio | Self::Tx | Self::Rx | Self::OneWire)
    }

    /// The input of the converter that is wired to it.
    pub const fn channel(self) -> Option<u8> {
        match self {
            Self::C0 => Some(1),
            Self::C1 => Some(2),
            Self::C3 => Some(4),
            Self::A4 => Some(9),
            Self::A6 => Some(11),
            Self::A7 => Some(12),
            _ => None,
        }
    }

    /// The line that tells of its edges. A6, B3, C3, SIO and TX have none, because theirs are the keys'. A7 and RX share
    /// one, and so do SWC and the iButton.
    pub const fn line(self) -> Option<u8> {
        match self {
            Self::A7 | Self::Rx => Some(7),
            Self::A4 => Some(4),
            Self::B2 => Some(2),
            Self::C1 => Some(1),
            Self::C0 => Some(0),
            Self::Swc | Self::OneWire => Some(14),
            _ => None,
        }
    }
}
