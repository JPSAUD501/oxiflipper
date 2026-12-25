// SPDX-License-Identifier: GPL-3.0-only

/// Digits of memory.
pub const MEMORY: usize = 0x280;
/// Registers of what is around the processor, from F00 on.
pub const REGISTERS: usize = 0x80;
/// Digits of what the display shows: E00 to E4F, and then E80 to ECF.
pub const DISPLAY: usize = 0xA0;

pub(crate) const CARRY: u8 = 1;
pub(crate) const ZERO: u8 = 2;
pub(crate) const DECIMAL: u8 = 4;
/// Interrupts are let in.
pub(crate) const OPEN: u8 = 8;

/// All that the chip has to remember to go on later, but for the picture, which is on its own in
/// [`Chip::display`](crate::Chip::display). The fields have the width that the chip gives them, and what is over it
/// is dropped by [`Chip::resume`](crate::Chip::resume). Each digit of `memory` and of `registers` is one byte.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct State {
    /// PC, with the bank in bit 12 and the page over the step.
    pub counter: u16,
    /// NP: the bank and the page of the next jump.
    pub next_page: u8,
    pub x: u16,
    pub y: u16,
    pub a: u8,
    pub b: u8,
    pub stack: u8,
    /// From the lowest bit on: carry, zero, decimal, and whether interrupts are let in.
    pub flags: u8,
    /// How many have gone by. It goes round, and the next two are by the same count.
    pub cycles: u32,
    /// When the clock timer was last at zero, which is once in a second.
    pub second: u32,
    /// When the programmable timer last counted.
    pub counted: u32,
    pub is_counting: bool,
    /// What the programmable timer is at, and where it begins again.
    pub timer: u8,
    pub reload: u8,
    /// In the order of [`Source::ALL`].
    pub interrupts: [Interrupt; Source::ALL.len()],
    pub memory: [u8; MEMORY],
    pub registers: [u8; REGISTERS],
}

/// Where an interrupt comes from. The first one is let in first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Timer,
    Serial,
    /// K10 to K13
    SecondKeys,
    /// K00 to K03
    Keys,
    Stopwatch,
    Clock,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Interrupt {
    /// What happened. The program reads it, and that clears it.
    pub factor: u8,
    /// What the program wants to be called for.
    pub mask: u8,
}

impl Source {
    pub const ALL: [Self; 6] = [Self::Timer, Self::Serial, Self::SecondKeys, Self::Keys, Self::Stopwatch, Self::Clock];

    /// By the last digit of its two registers, F00 to F05 and F10 to F15.
    pub(crate) fn of_register(digit: u8) -> Option<Self> {
        Some(match digit {
            0 => Self::Clock,
            1 => Self::Stopwatch,
            2 => Self::Timer,
            3 => Self::Serial,
            4 => Self::Keys,
            5 => Self::SecondKeys,
            _ => return None,
        })
    }

    /// The step in page 1 where the program goes on.
    pub(crate) const fn vector(self) -> u16 {
        match self {
            Self::Timer => 0xC,
            Self::Serial => 0xA,
            Self::SecondKeys => 0x8,
            Self::Keys => 0x6,
            Self::Stopwatch => 0x4,
            Self::Clock => 0x2,
        }
    }

    /// The bits that its factor and its mask have.
    const fn widths(self) -> (u8, u8) {
        match self {
            Self::Timer | Self::Serial => (1, 1),
            Self::SecondKeys | Self::Keys => (1, 0xF),
            Self::Stopwatch => (3, 3),
            Self::Clock => (0xF, 0xF),
        }
    }

    pub(crate) const fn fit(self, interrupt: Interrupt) -> Interrupt {
        let (factor, mask) = self.widths();
        Interrupt { factor: interrupt.factor & factor, mask: interrupt.mask & mask }
    }

    /// Whether the program has to be called. The factor of the keys is one bit for all four of them, and only comes
    /// from those in the mask.
    pub(crate) const fn calls(self, interrupt: Interrupt) -> bool {
        match self {
            Self::SecondKeys | Self::Keys => interrupt.factor != 0 && interrupt.mask != 0,
            _ => interrupt.factor & interrupt.mask != 0,
        }
    }
}

impl State {
    /// As the power comes on. The manual leaves the memory open, and here it is empty.
    pub const START: Self = {
        let mut registers = [0; REGISTERS];
        // K00 to K03 are compared with this.
        registers[0x41] = 0xF;
        // The buzzer is off.
        registers[0x54] = 0xF;
        // The display is off.
        registers[0x71] = 0x8;
        Self {
            counter: 0x100,
            next_page: 1,
            x: 0,
            y: 0,
            a: 0,
            b: 0,
            stack: 0,
            flags: 0,
            cycles: 0,
            second: 0,
            counted: 0,
            is_counting: false,
            timer: 0,
            reload: 0,
            interrupts: [Interrupt { factor: 0, mask: 0 }; _],
            memory: [0; MEMORY],
            registers,
        }
    };

    pub fn interrupt(&mut self, source: Source) -> &mut Interrupt {
        &mut self.interrupts[source as usize]
    }

    /// Whether the program has to be called for this one.
    pub fn is_pending(&self, source: Source) -> bool {
        source.calls(self.interrupts[source as usize])
    }

    /// Drops what the chip has no bits for.
    pub(crate) fn fit(&mut self) {
        self.counter &= 0x1FFF;
        self.next_page &= 0x1F;
        (self.x, self.y) = (self.x & 0xFFF, self.y & 0xFFF);
        (self.a, self.b, self.flags) = (self.a & 0xF, self.b & 0xF, self.flags & 0xF);
        for source in Source::ALL {
            let interrupt = self.interrupt(source);
            *interrupt = source.fit(*interrupt);
        }
        self.memory.iter_mut().chain(&mut self.registers).for_each(|digit| *digit &= 0xF);
    }
}
