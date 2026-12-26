// SPDX-License-Identifier: GPL-3.0-only

/// How loud, in the 25 steps of Momentum's player: 0.4 more for each, up to ten times what the file has. What gets too
/// large for the speaker is bent by a tangent and not cut, so the small speaker is loud and still clear.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Volume(u8);

/// Entries for each whole number, and where the tangent is as good as flat.
const FINE: usize = 16;
const FLAT: usize = 8;
static BENT: [i32; FINE * FLAT + 2] = tangent();

impl Volume {
    pub const MOST: u8 = 25;

    pub fn new(steps: u8) -> Self {
        Self(steps.min(Self::MOST))
    }

    pub const fn steps(self) -> u8 {
        self.0
    }

    pub fn changed(self, by: i8) -> Self {
        Self(self.0.saturating_add_signed(by).min(Self::MOST))
    }

    pub fn of(self, sample: i16) -> i16 {
        // One step is 0.4, which is 32 / 5 entries for a whole sample.
        let place = i32::from(sample).abs() * i32::from(self.0) * 32 / 5;
        let (entry, rest) = ((place >> 15) as usize, place & 0x7FFF);
        let bent = match BENT.get(entry..entry + 2) {
            Some(&[from, to]) => from + (((to - from) * rest) >> 15),
            _ => 32_767,
        };
        i16::try_from(if sample < 0 { -bent } else { bent }).unwrap_or(i16::MAX)
    }
}

const fn tangent() -> [i32; FINE * FLAT + 2] {
    /// e, raised to two of an entry.
    const STEP: f64 = 1.133_148_453_066_826_3;
    let mut table = [0; FINE * FLAT + 2];
    let mut power = 1.0;
    let mut at = 0;
    while at < table.len() {
        table[at] = (32_767.0 * (power - 1.0) / (power + 1.0) + 0.5) as i32;
        power *= STEP;
        at += 1;
    }
    table
}
