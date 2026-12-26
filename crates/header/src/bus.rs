// SPDX-License-Identifier: GPL-3.0-only

/// What is said on I2C, as somebody hears it who only listens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said {
    Start,
    Byte { byte: u8, is_taken: bool },
    Stop,
}

/// Makes bytes of the edges of the two wires.
#[derive(Clone, Copy, Debug, Default)]
pub struct Spy {
    /// The bits of the byte that is on its way, behind a one. None is that nobody has begun.
    bits: Option<u16>,
}

impl Spy {
    pub const fn new() -> Self {
        Self { bits: None }
    }

    /// The clock went high, and the data was like this.
    pub const fn clock(&mut self, is_high: bool) -> Option<Said> {
        let Some(bits) = self.bits else { return None };
        let bits = bits << 1 | is_high as u16;
        if bits >> 9 == 0 {
            self.bits = Some(bits);
            return None;
        }
        self.bits = Some(1);
        Some(Said::Byte { byte: (bits >> 1) as u8, is_taken: !is_high })
    }

    /// The data changed to this while the clock was high.
    pub const fn data(&mut self, is_high: bool) -> Option<Said> {
        if !is_high {
            self.bits = Some(1);
            return Some(Said::Start);
        }
        match self.bits.take() {
            Some(_) => Some(Said::Stop),
            None => None,
        }
    }

    /// Something was missed, so nothing counts before the next start.
    pub const fn begin_anew(&mut self) {
        self.bits = None;
    }
}
