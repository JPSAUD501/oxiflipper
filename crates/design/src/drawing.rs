// SPDX-License-Identifier: GPL-3.0-only

/// A picture of dots. Ours are in the code itself: [`drawing!`](crate::drawing!) has one character per dot, `#` is dark and
/// anything else is clear. One that a file or a mod brings is there for as long as its bytes are.
#[derive(Clone, Copy)]
pub struct Drawing<'a> {
    width: usize,
    height: usize,
    bits: &'a [u8],
}

impl<'a> Drawing<'a> {
    /// One bit per dot and each row starting on a byte, with the first dot in the lowest bit, as every icon that is made
    /// for a Flipper has it. There is none when it has no dots, or when the bytes are too few for it.
    pub const fn of(width: usize, height: usize, bits: &'a [u8]) -> Option<Self> {
        if width == 0 || height == 0 || width > 1024 || height > 1024 {
            return None;
        }
        match bits.split_at_checked(width.div_ceil(8) * height) {
            Some((bits, _)) => Some(Self { width, height, bits }),
            None => None,
        }
    }

    pub const fn bits(&self) -> &'a [u8] {
        self.bits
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

    /// The dots of this row from here on, with the first one in the lowest bit: 25 of them at least. The one before the
    /// first is a place too, and it is clear like all that is outside.
    pub(crate) fn part(&self, x: i32, y: i32) -> u32 {
        let (stride, from) = (self.width.div_ceil(8), (x + 8) as usize);
        let Some(row) = usize::try_from(y).ok().and_then(|y| self.bits.chunks_exact(stride).nth(y)) else { return 0 };
        let byte = |at: usize| (from / 8 + at).checked_sub(1).and_then(|at| row.get(at)).copied().unwrap_or(0);
        let dots = u32::from_le_bytes([0, 1, 2, 3].map(byte)) >> (from % 8);
        // What a file has after the end of a row is no part of it.
        dots & (1_u32.checked_shl((self.width() - x) as u32).unwrap_or(0).wrapping_sub(1))
    }

    /// The dots of each row, eight by eight: where they start, and the first one in the lowest bit.
    pub(crate) fn rows(&self) -> impl Iterator<Item = impl Iterator<Item = (i32, u32)>> {
        let width = self.width;
        self.bits.chunks_exact(width.div_ceil(8)).map(move |row| {
            row.iter().zip((0..width).step_by(8)).map(move |(byte, from)| {
                // What a file has after the end of a row is no part of it.
                let rest = (width - from).min(8);
                (from as i32, u32::from(*byte) & ((1 << rest) - 1))
            })
        })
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
        const PICTURE: $crate::Drawing<'static> = $crate::Drawing::of(WIDTH, ROWS.len(), &$crate::pack::<BYTES>(ROWS))
            .expect("as many bits as dots");
        PICTURE
    }};
}
