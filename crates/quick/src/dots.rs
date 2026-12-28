// SPDX-License-Identifier: GPL-3.0-only

//! The bytes of the display hold eight dots of a column each, and four columns go together in one word here. So the dots of a
//! row, which are in as many bytes, take no more time than those of a column.

use core::ops::Range;

const WIDTH: usize = 128;
/// In a strip, and so in a byte.
const ROWS: usize = 8;
const WORD: usize = size_of::<u32>();

/// The display, in strips of eight rows with one byte for each column. Its top row is in the lowest bit.
pub type Strips = [u8; WIDTH * 64 / ROWS];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    Dark,
    Clear,
    /// Dark becomes clear and clear becomes dark.
    Flip,
}

/// What an ink turns over, without a question for each dot: those that are dark, those that are not, or all.
#[derive(Clone, Copy)]
struct Turns {
    /// All or none, as the next one.
    clear: u32,
    both: u32,
}

impl Turns {
    #[inline(always)]
    const fn of(ink: Ink) -> Self {
        match ink {
            Ink::Dark => Self { clear: u32::MAX, both: 0 },
            Ink::Clear => Self { clear: 0, both: 0 },
            Ink::Flip => Self { clear: 0, both: u32::MAX },
        }
    }

    /// Which of these it turns over, where this is what is there.
    #[inline(always)]
    const fn among(self, bits: u32, before: u32) -> u32 {
        bits & ((before ^ self.clear) | self.both)
    }
}

/// Which way the dots of a line go on the display as it is built, from the first one on.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Along {
    Down,
    Up,
    Right,
    Left,
}

/// Up to sixteen dots in each of some lines side by side: the columns of a letter, or the rows of a picture.
pub struct Strokes<'a> {
    /// With the first dot in the lowest bit. All of them are in sight.
    pub lines: &'a [u16],
    /// The dots of them that are in sight.
    pub seen: u16,
    /// Where the first dot of the first line is. That may be past the edge its line goes over.
    pub at: (i32, i32),
    pub along: Along,
    /// Whether each line is before the one before it, and not after it.
    pub is_back: bool,
    pub ink: Ink,
}

/// Puts what is in sight of these, and says whether that is all of them and each dot changed something.
#[inline(never)]
pub fn stroke(strips: &mut Strips, strokes: &Strokes<'_>) -> bool {
    let Strokes { lines, seen, at: (x, y), along, is_back, ink } = *strokes;
    let far = u16::BITS as i32 - 1;
    // Where the dots go to a lower place the last one comes first. Then they are what is over the lower half of a word.
    let (start, mut across, half) = match along {
        Along::Down => (y, x, 0),
        Along::Up => (y - far, x, u16::BITS),
        Along::Right => (x, y, 0),
        Along::Left => (x - far, y, u16::BITS),
    };
    let is_down = matches!(along, Along::Down | Along::Up);
    let (step, before_edge) = (if is_back { -1 } else { 1 }, (-start).clamp(0, 31));
    let start = start.max(0) as usize;
    // Beside the edge the words of a row start where all of them have room, and their first bits are none.
    let first = if is_down { start } else { start.min(WIDTH - u16::BITS as usize) };
    let past_first = (start - first) as u32 % u32::BITS;
    let (ink, mut is_whole) = (Turns::of(ink), true);
    for line in lines {
        let line = u32::from(*line);
        let dots = line & u32::from(seen);
        is_whole &= dots == line;
        let mut dots = ((dots | dots.reverse_bits()) >> half & 0xffff) >> before_edge;
        let side = across as usize;
        across += step;
        if is_down {
            dots <<= start % ROWS;
            let mut place = start / ROWS * WIDTH + side;
            while dots != 0 {
                if let Some(byte) = strips.get_mut(place) {
                    let (before, bits) = (u32::from(*byte), dots & 0xff);
                    let turned = ink.among(bits, before);
                    *byte = (before ^ turned) as u8;
                    is_whole &= turned == bits;
                }
                (dots, place) = (dots >> ROWS, place + WIDTH);
            }
        } else {
            dots <<= past_first;
            let mut place = side / ROWS * WIDTH + first;
            while dots != 0 {
                // Each of four bits becomes the lowest one of a byte.
                let bits = (((dots & 0xf) * 0x0020_4081) & 0x0101_0101) << (side % ROWS);
                if let Some(word) = strips.get_mut(place..place + WORD).and_then(|word| word.as_mut_array()) {
                    let before = u32::from_le_bytes(*word);
                    let turned = ink.among(bits, before);
                    *word = (before ^ turned).to_le_bytes();
                    is_whole &= turned == bits;
                }
                (dots, place) = (dots >> WORD, place + WORD);
            }
        }
    }
    is_whole
}

/// What goes over a letter, or under it.
#[derive(Clone, Copy)]
pub struct Accent {
    /// Its two rows, with the last column in the lowest bit, and how many columns it has.
    pub rows: [u8; 2],
    pub wide: u32,
    /// Which row of the letter its upper one is.
    pub top: u32,
    /// The rows that the letter keeps, and those that go one down.
    pub kept: u16,
    pub raised: u16,
    /// The column of all that the letter starts at, and that of the accent.
    pub places: [usize; 2],
}

/// The columns of a letter with its accent, and whether each has its own dots.
#[inline(never)]
pub fn put_on(accent: &Accent, letter: &[u16], columns: &mut [u16]) -> bool {
    let Accent { rows, wide, top, kept, raised, places: [own, left] } = *accent;
    for (column, dots) in columns.iter_mut().skip(own).zip(letter) {
        *column = dots & kept | (dots & raised) << 1;
    }
    let mut is_clear = true;
    for (column, at) in columns.iter_mut().skip(left).zip((0..wide).rev()) {
        let [upper, lower] = rows.map(|row| u16::from(row) >> at & 1);
        let dots = (upper | lower << 1) << top;
        is_clear &= *column & dots == 0;
        *column |= dots;
    }
    is_clear
}

/// Fills a rectangle.
#[inline(never)]
pub fn fill(strips: &mut Strips, columns: Range<usize>, rows: Range<usize>, ink: Ink) {
    let (ink, mut from) = (Turns::of(ink), rows.start);
    while from < rows.end {
        let end = rows.end.min((from / ROWS + 1) * ROWS);
        let bits = (((1 << (end - from)) - 1) << (from % ROWS)) * 0x0101_0101;
        let strip = from / ROWS * WIDTH;
        let Some(bytes) = strips.get_mut(strip + columns.start..strip + columns.end.min(WIDTH)) else { return };
        let (words, rest) = bytes.as_chunks_mut();
        for word in words {
            let before = u32::from_le_bytes(*word);
            *word = (before ^ ink.among(bits, before)).to_le_bytes();
        }
        rest.iter_mut().for_each(|byte| *byte ^= ink.among(bits, (*byte).into()) as u8);
        from = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where a dot is for whoever draws them one by one.
    fn dot_of(strokes: &Strokes<'_>, line: i32, dot: i32) -> (i32, i32) {
        let (x, y) = strokes.at;
        let line = if strokes.is_back { -line } else { line };
        match strokes.along {
            Along::Down => (x + line, y + dot),
            Along::Up => (x + line, y - dot),
            Along::Right => (x + dot, y + line),
            Along::Left => (x - dot, y + line),
        }
    }

    #[test]
    fn lines_have_the_dots_that_they_have_one_by_one_at_every_edge() {
        const LINES: [u16; 9] = [0x8001, 0xffff, 0x0f30, 0, 0x5555, 0x0180, 0xc00f, 0x7ffe, 0x1248];
        let ways = [Along::Down, Along::Up, Along::Right, Along::Left];
        let places = [-17, -9, -1, 0, 3, 50, 63, 64, 111, 113, 126, 127, 140];
        for (along, x, y) in ways
            .into_iter()
            .flat_map(|along| places.map(|x| (along, x)))
            .flat_map(|(along, x)| places.map(|y| (along, x, y)))
        {
            for (is_back, ink) in
                [Ink::Dark, Ink::Clear, Ink::Flip].into_iter().flat_map(|ink| [(false, ink), (true, ink)])
            {
                let all = Strokes { lines: &LINES, seen: u16::MAX, at: (x, y), along, is_back, ink };
                let is_in = |line: usize, dot: i32| {
                    let (x, y) = dot_of(&all, line as i32, dot);
                    (0..128).contains(&x) && (0..64).contains(&y)
                };
                // What is in sight is a rectangle, so one of its lines says it for all of them.
                let is_shown = |line: usize| (0..16).any(|dot| is_in(line, dot));
                let Some(first) = (0..LINES.len()).find(|line| is_shown(*line)) else { continue };
                let shown = first..(first..LINES.len()).take_while(|line| is_shown(*line)).count() + first;
                let seen = (0..16).filter(|dot| is_in(first, *dot)).fold(0, |seen, dot| seen | 1 << dot);
                let mut strips: Strips = core::array::from_fn(|at| ((at * 37) >> 2) as u8);
                let (mut expected, mut is_whole) = (strips, true);
                for (line, dot) in shown.clone().flat_map(|line| (0..16).map(move |dot| (line, dot))) {
                    if LINES[line] >> dot & 1 == 0 {
                        continue;
                    }
                    let (x, y) = dot_of(&all, line as i32, dot);
                    if !is_in(line, dot) {
                        is_whole = false;
                        continue;
                    }
                    let byte = &mut expected[y as usize / ROWS * WIDTH + x as usize];
                    let (before, bit) = (*byte, 1 << (y % 8));
                    *byte = match ink {
                        Ink::Dark => before | bit,
                        Ink::Clear => before & !bit,
                        Ink::Flip => before ^ bit,
                    };
                    is_whole &= *byte != before;
                }
                let in_sight = Strokes { lines: &LINES[shown], seen, at: dot_of(&all, first as i32, 0), ..all };
                assert_eq!(stroke(&mut strips, &in_sight), is_whole, "{x} {y}");
                assert!(strips == expected, "{x} {y}");
            }
        }
    }
}
