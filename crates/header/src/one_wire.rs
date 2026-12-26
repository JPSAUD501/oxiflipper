// SPDX-License-Identifier: GPL-3.0-only

/// One way through the numbers of the chips on 1-Wire, bit by bit, as all of them say together what bits there are. The
/// order is always the same, so whoever knows one number finds the next one without anything else.
///
/// It takes two ways for that. The first goes along the number that is known, and sees where the last place was at which
/// it could have turned. The second turns there.
#[derive(Clone, Copy, Debug)]
pub struct Walk {
    /// The lowest bit first, as on the wire.
    along: u64,
    /// For how many bits it goes along. After that it takes the zeros.
    until: u8,
    at: u8,
    found: u64,
    /// Where it took a zero last, and there was a one too.
    turn: Option<u8>,
}

impl Walk {
    /// So many steps there are.
    pub const BITS: u8 = 64;

    pub const fn to_the_first() -> Self {
        Self { along: 0, until: 0, at: 0, found: 0, turn: None }
    }

    pub const fn along(number: [u8; 8]) -> Self {
        Self { along: u64::from_le_bytes(number), until: Self::BITS, ..Self::to_the_first() }
    }

    /// Which bit to go on with, when some chip has a zero here, or a one. None is that no chip is on this way any more.
    pub const fn step(&mut self, has_zero: bool, has_one: bool) -> Option<bool> {
        let is_one = match (has_zero, has_one) {
            (false, false) => return None,
            (true, false) => false,
            (false, true) => true,
            (true, true) => self.at < self.until && self.along >> self.at & 1 == 1,
        };
        if has_zero && has_one && !is_one {
            self.turn = Some(self.at);
        }
        self.found |= (is_one as u64) << self.at;
        self.at += 1;
        Some(is_one)
    }

    /// The way to the number after the one that this went along. None is that there is no other.
    pub const fn to_the_next(&self) -> Option<Self> {
        let Some(turn) = self.turn else { return None };
        Some(Self { along: self.along | 1 << turn, until: turn + 1, ..Self::to_the_first() })
    }

    pub const fn found(&self) -> [u8; 8] {
        self.found.to_le_bytes()
    }

    /// Whether what it found is a number, by the check at its end.
    pub fn is_whole(&self) -> bool {
        // All zeros check out as well, and are what a wire that is held low says.
        let check = self.found().into_iter().fold(0, |check: u8, byte| {
            (0..8).fold(check ^ byte, |check, _| check >> 1 ^ if check & 1 == 1 { 0x8C } else { 0 })
        });
        self.at == Self::BITS && check == 0 && self.found != 0
    }
}
