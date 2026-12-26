// SPDX-License-Identifier: GPL-3.0-only

/// How many rows below its own a dot can reach.
const BELOW: usize = 2;
/// The grey is kept in parts of this, so that a share of an error is hardly rounded.
const ONE: i32 = 1 << 16;
const WHITE: i32 = 255 * ONE;

/// How the error of each dot is given to those around it. The values are what Camera Suite calls them, on the line and in
/// its file.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Way {
    #[default]
    FloydSteinberg = 0,
    Stucki = 1,
    JarvisJudiceNinke = 2,
}

/// Where a part of the error goes: so many dots to the right, so many rows down, so many shares.
type Share = (isize, usize, i32);

// These are the tables of the papers: R. W. Floyd and L. Steinberg, 1976; P. Stucki, 1981; J. F. Jarvis, C. N. Judice and
// W. H. Ninke, 1976.
const FLOYD_STEINBERG: &[Share] = &[(1, 0, 7), (-1, 1, 3), (0, 1, 5), (1, 1, 1)];
const STUCKI: &[Share] = &[
    (1, 0, 8),
    (2, 0, 4),
    (-2, 1, 2),
    (-1, 1, 4),
    (0, 1, 8),
    (1, 1, 4),
    (2, 1, 2),
    (-2, 2, 1),
    (-1, 2, 2),
    (0, 2, 4),
    (1, 2, 2),
    (2, 2, 1),
];
const JARVIS_JUDICE_NINKE: &[Share] = &[
    (1, 0, 7),
    (2, 0, 5),
    (-2, 1, 3),
    (-1, 1, 5),
    (0, 1, 7),
    (1, 1, 5),
    (2, 1, 3),
    (-2, 2, 1),
    (-1, 2, 3),
    (0, 2, 5),
    (1, 2, 3),
    (2, 2, 1),
];

impl Way {
    pub const ALL: [Self; 3] = [Self::FloydSteinberg, Self::Stucki, Self::JarvisJudiceNinke];

    /// The shares, and how many there are in all.
    const fn shares(self) -> (&'static [Share], i32) {
        match self {
            Self::FloydSteinberg => (FLOYD_STEINBERG, 16),
            Self::Stucki => (STUCKI, 42),
            Self::JarvisJudiceNinke => (JARVIS_JUDICE_NINKE, 48),
        }
    }
}

/// Takes the rows of a picture from the top, and keeps what the dots of one row owe to the next two.
#[derive(Clone, Debug)]
pub struct Dither<const WIDTH: usize> {
    way: Option<Way>,
    /// What is owed to this row and to those below it.
    owed: [[i32; WIDTH]; BELOW + 1],
}

impl<const WIDTH: usize> Dither<WIDTH> {
    /// With no way, whatever is darker than the middle is a dot.
    pub const fn new(way: Option<Way>) -> Self {
        Self { way, owed: [[0; WIDTH]; BELOW + 1] }
    }

    /// The next row. 0 is black and 255 is white, and a dark dot is true.
    pub fn row(&mut self, grey: &[u8; WIDTH]) -> [bool; WIDTH] {
        let (shares, all) = self.way.map_or((&[][..], 1), Way::shares);
        let dots = core::array::from_fn(|x| {
            let wanted = (i32::from(grey[x]) * ONE + self.owed[0][x]).clamp(0, WHITE);
            let is_dark = wanted <= WHITE / 2;
            let error = if is_dark { wanted } else { wanted - WHITE };
            for (right, down, share) in shares {
                if let Some(owed) = x.checked_add_signed(*right).and_then(|x| self.owed[*down].get_mut(x)) {
                    *owed += error * share / all;
                }
            }
            is_dark
        });
        self.owed.rotate_left(1);
        self.owed[BELOW] = [0; WIDTH];
        dots
    }
}
