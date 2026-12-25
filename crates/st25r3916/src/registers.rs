// SPDX-License-Identifier: GPL-3.0-only

//! What the chip is told and what it tells, by the names and numbers of its data sheet, DS12484 revision 8. Only what
//! the driver uses is here.

/// The addresses of the second space have this bit.
pub(crate) const SECOND_SPACE: u8 = 0x40;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(crate) enum Register {
    /// Two of them.
    Pins = 0x00,
    /// The only one that keeps its value through [`Command::SetDefault`].
    Operation = 0x02,
    /// It takes a value only while the oscillator runs. After it come the bit rate, and one for type A and two for B.
    Mode = 0x03,
    TypeA = 0x05,
    PassiveTarget = 0x08,
    /// After it come the auxiliary settings and the four of the receiver.
    StreamMode = 0x09,
    /// After it come the two of the no-response timer, and the one that says how long their steps are.
    MaskReceiveTimer = 0x0F,
    InterruptMasks = 0x16,
    Interrupts = 0x1A,
    FifoStatus = 0x1E,
    Collision = 0x20,
    TransmittedBits = 0x22,
    Converter = 0x25,
    /// Two of them.
    AntennaTuning = 0x26,
    /// After it come what the chip does to the field as a card, and the two levels at which a field is there and is gone.
    Driver = 0x28,
    Regulators = 0x2C,
    Display = 0x31,
    Identity = 0x3F,

    NoiseSuppression = SECOND_SPACE | 0x05,
    /// Two of them.
    Correlator = SECOND_SPACE | 0x0C,
    FieldOnGuard = SECOND_SPACE | 0x15,
    Modulation = SECOND_SPACE | 0x28,
    DriverTiming = SECOND_SPACE | 0x2A,
    /// Four that keep the field from swinging too far when it goes off and on.
    Overshoot = SECOND_SPACE | 0x30,
}

/// The bits of [`Register::Operation`]. With none of them, the chip rests.
pub(crate) mod operation {
    /// The oscillator and the regulators.
    pub const ON: u8 = 0x80;
    pub const RECEIVER: u8 = 0x40;
    pub const FIELD: u8 = 0x08;
    /// Looks for the field of somebody else, with the level that fits what goes on. It works alone too.
    pub const DETECTOR: u8 = 0x03;
}

/// The bits of [`Register::TypeA`].
pub(crate) mod type_a {
    /// The parity to send is in the FIFO.
    pub const SENDS_PARITY: u8 = 0x80;
    /// The parity that was heard goes to the FIFO, and nobody checks it.
    pub const KEEPS_PARITY: u8 = 0x40;
    /// The answer goes on from the question, which can be in the middle of a byte. It is for the questions that ask for a
    /// number, and has to be off for all others.
    pub const COLLISIONS: u8 = 0x01;
}

/// The bits of [`Register::PassiveTarget`].
pub(crate) mod passive_target {
    /// How many cycles sooner than the chip thinks an answer of type A goes out, to make up for the way through it. The
    /// data sheet expects 2 to do. Momentum has 5.
    pub const SOONER: u8 = 5 << 4;
    /// The chip leaves these to the driver.
    pub const NOT_ACTIVE: u8 = 0x08;
    pub const NOT_F: u8 = 0x04;
    pub const NOT_A: u8 = 0x01;
}

/// The bits of the last register of [`Register::MaskReceiveTimer`].
pub(crate) mod timers {
    /// The one that masks the receiver counts 512 cycles a step instead of 64.
    pub const LONG_MASK: u8 = 0x08;
    /// The no-response timer counts 4096 cycles a step instead of 64.
    pub const LONG_WAIT: u8 = 0x01;
}

/// The bits of [`Register::Display`].
pub(crate) mod display {
    pub const OTHER_FIELD: u8 = 0x40;
    pub const OSCILLATOR: u8 = 0x10;
}

/// The 512 bytes between the chip and whoever drives it, and the bits of the second register of
/// [`Register::FifoStatus`].
pub(crate) mod fifo {
    pub const LENGTH: usize = 512;
    /// The chip asks for more to send when fewer than these are left.
    pub const LOW: usize = 200;

    pub const UNDERFLOW: u8 = 0x20;
    pub const OVERFLOW: u8 = 0x10;
}

/// What the chip does at once when it is told to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(crate) enum Command {
    SetDefault = 0xC1,
    /// Whatever goes on, with the FIFO, the interrupts and every timer. The field stays as it is.
    ///
    /// Not between a question and the answer of a card: it also stops the timer that puts the answer at its moment.
    Stop = 0xC2,
    /// What is in the FIFO, with no checksum.
    Transmit = 0xC5,
    TransmitReqa = 0xC6,
    TransmitWupa = 0xC7,
    /// The card of type A that the chip plays is awake, and waits for any reader.
    GoToSense = 0xCD,
    /// It is asleep, and waits for one that asks for all.
    GoToSleep = 0xCE,
    /// Hears again, from the start.
    Unmask = 0xD1,
    ResetGain = 0xD5,
    AdjustRegulators = 0xD6,
    ClearFifo = 0xDB,
    /// Until the next transfer, the interrupt line is what the antenna hears and the data line is what it does.
    Transparent = 0xDC,
    MeasureSupply = 0xDF,
}

/// Things that happened, one bit for each. The first register is the lowest byte.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) struct Interrupts(pub u32);

impl Interrupts {
    pub const NONE: Self = Self(0);
    pub const OSCILLATOR: Self = Self(1 << 7);
    /// The FIFO needs more to send, or has much to read.
    pub const WATER_LEVEL: Self = Self(1 << 6);
    pub const RECEIVING: Self = Self(1 << 5);
    pub const RECEIVED: Self = Self(1 << 4);
    pub const SENT: Self = Self(1 << 3);
    pub const COLLISION: Self = Self(1 << 2);
    /// A command that takes time is done.
    pub const DONE: Self = Self(1 << 15);
    pub const NO_RESPONSE: Self = Self(1 << 14);
    pub const FIELD_ON: Self = Self(1 << 12);
    pub const FIELD_OFF: Self = Self(1 << 11);
    pub const PARITY: Self = Self(1 << 22);
    /// What was heard is no frame, and its bits are wrong. The chip knows a softer one, which leaves them right.
    pub const FRAMING: Self = Self(1 << 20);
    /// The chip answered the questions that choose a card by itself: of FeliCa, of type A when the card was asleep, and
    /// of type A when it was not.
    pub const CHOSEN_F: Self = Self(1 << 27);
    pub const CHOSEN_ASLEEP: Self = Self(1 << 25);
    pub const CHOSEN: Self = Self(1 << 24);

    pub const fn or(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Whether one of these is there.
    pub const fn has(self, any: Self) -> bool {
        self.0 & any.0 != 0
    }
}
