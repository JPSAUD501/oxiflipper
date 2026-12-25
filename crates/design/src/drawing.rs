// SPDX-License-Identifier: GPL-3.0-only

/// A picture, one bit per dot. [`drawing!`](crate::drawing!) makes one in the code itself, with one character per dot: `#`
/// is dark and anything else is clear.
#[derive(Clone, Copy)]
pub struct Drawing<'a> {
    width: usize,
    height: usize,
    bits: &'a [u8],
}

impl<'a> Drawing<'a> {
    /// Each row starts on a byte, with its first dot in the highest bit. None when these are not the bits of a picture of
    /// this size.
    pub const fn packed(width: usize, height: usize, bits: &'a [u8]) -> Option<Self> {
        if width.div_ceil(8) * height == bits.len() { Some(Self { width, height, bits }) } else { None }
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
        x < self.width && y < self.height && self.bits[y * self.width.div_ceil(8) + x / 8] & (0x80 >> (x % 8)) != 0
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
                bits[y * stride + x / 8] |= 0x80 >> (x % 8);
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
        const PICTURE: $crate::Drawing<'static> = $crate::Drawing::packed(WIDTH, ROWS.len(), &$crate::pack::<BYTES>(ROWS))
            .expect("as many bits as dots");
        PICTURE
    }};
}
