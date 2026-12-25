// SPDX-License-Identifier: GPL-3.0-only

/// A picture of dots. Ours are in the code itself, one character per dot: `#` is dark and anything else is clear. One
/// that a file or a mod brings is there for as long as its bytes are.
#[derive(Clone, Copy)]
pub struct Drawing<'a> {
    width: usize,
    height: usize,
    bits: &'a [u8],
}

impl<'a> Drawing<'a> {
    /// One bit per dot and each row starting on a byte, with the first dot in the lowest bit, as every icon that is made
    /// for a Flipper has it. There is none when it has no dots, or when the bytes are too few for it.
    pub fn of(width: usize, height: usize, bits: &'a [u8]) -> Option<Self> {
        let needed = width.div_ceil(8).checked_mul(height)?;
        (needed > 0 && needed <= bits.len() && width.max(height) <= 1024).then_some(Self { width, height, bits })
    }

    /// Use [`drawing!`](crate::drawing!), which also packs the rows.
    #[doc(hidden)]
    pub const fn packed(width: usize, height: usize, bits: &'a [u8]) -> Self {
        Self { width, height, bits }
    }

    pub const fn width(&self) -> i32 {
        self.width as i32
    }

    pub const fn height(&self) -> i32 {
        self.height as i32
    }

    /// Outside the picture is clear.
    pub fn is_dark(&self, x: i32, y: i32) -> bool {
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else { return false };
        x < self.width && y < self.height && self.bits[y * self.width.div_ceil(8) + x / 8] & (1 << (x % 8)) != 0
    }

    pub fn dots(&self) -> impl Iterator<Item = (i32, i32)> {
        (0..self.height()).flat_map(|y| (0..self.width()).map(move |x| (x, y))).filter(|(x, y)| self.is_dark(*x, *y))
    }
}

/// One bit per dot, each row starting on a byte.
#[doc(hidden)]
pub const fn pack<const BYTES: usize>(rows: &[&str]) -> [u8; BYTES] {
    let mut bits = [0; BYTES];
    let stride = rows[0].len().div_ceil(8);
    let mut y = 0;
    while y < rows.len() {
        let row = rows[y].as_bytes();
        assert!(row.len() == rows[0].len(), "every row has the same width");
        let mut x = 0;
        while x < row.len() {
            if row[x] == b'#' {
                bits[y * stride + x / 8] |= 1 << (x % 8);
            }
            x += 1;
        }
        y += 1;
    }
    bits
}

/// Makes a [`Drawing`] from its rows, when the code is compiled.
#[macro_export]
macro_rules! drawing {
    ($($row:literal)+) => {{
        const ROWS: &[&str] = &[$($row),+];
        const WIDTH: usize = ROWS[0].len();
        const BYTES: usize = ROWS.len() * WIDTH.div_ceil(8);
        $crate::Drawing::packed(WIDTH, ROWS.len(), const { &$crate::pack::<BYTES>(ROWS) })
    }};
}
