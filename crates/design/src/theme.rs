// SPDX-License-Identifier: GPL-3.0-only

//! The letters and the icons that a person chose, in the place of ours.
//!
//! **A theme changes how a picture looks, and nothing else.** Where a line breaks, what is shortened and what a key does
//! are always measured in our letters. A text is then written in those of the theme when it has all of them and they
//! have room, and all of it is in ours when not. So our words always fit, and Portuguese has its accents with any theme.
//!
//! **It never decides what a person is told.** What sends, saves or deletes, a question, a passcode and a permission are
//! on a [plain](Canvas::plain) canvas. So is what is read letter by letter: a page, a script, the value that is typed.

use core::num::NonZeroU8;

use crate::{
    canvas::{Area, Canvas, Way},
    drawing::Drawing,
    frame::Ink,
    icons::Icon,
    letters::{ABOVE, Align, LINE, Weight, only_letters},
    numerals::{NUMERAL_HEIGHT, numeral},
};

/// What a theme has letters for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Face {
    Regular,
    Bold,
    /// On the keys of the keyboard. [`Self::Regular`] stands in for it.
    Keys,
    /// How full the battery is. [`Self::Regular`] stands in for it.
    Percent,
    /// The large digits.
    Numerals,
}

impl Face {
    pub const ALL: [Self; 5] = [Self::Regular, Self::Bold, Self::Keys, Self::Percent, Self::Numerals];

    /// How many rows a line of them has. What does not fit there is no letter for us.
    pub const fn rows(self) -> u8 {
        (if let Self::Numerals = self { NUMERAL_HEIGHT } else { LINE }) as u8
    }

    /// The row that our capitals and digits stand on, from 0.
    pub const fn foot(self) -> u8 {
        (if let Self::Numerals = self { NUMERAL_HEIGHT - 1 } else { ABOVE + 6 }) as u8
    }

    /// Whether we ever write this with it. A theme keeps no other letters.
    pub const fn writes(self, letter: char) -> bool {
        match self {
            Self::Regular | Self::Bold | Self::Keys => true,
            Self::Percent => matches!(letter, '0'..='9' | '%'),
            Self::Numerals => numeral(letter).is_some(),
        }
    }
}

impl Weight {
    /// None for the one whose letters are all as wide: columns have to stay columns.
    pub(crate) const fn face(self) -> Option<Face> {
        match self {
            Self::Regular => Some(Face::Regular),
            Self::Bold => Some(Face::Bold),
            Self::Even => None,
        }
    }
}

/// The letters of one [`Face`], as bytes that are drawn from where they are. Numbers of two bytes have the lower one first:
///
/// - which rows any of them has dots in, with the top one in the lowest bit, in two bytes
/// - the code of the first letter, and how many codes there are from that to the last one
/// - for each of these, in two bytes, where its columns start, and after the last one where those end. Both are counted
///   from the first byte of all, and the [`Form`] of the letter is in the highest bits. A letter that starts where the next
///   one does is not there.
/// - the columns. The space after a letter is a part of it.
#[derive(Clone, Copy)]
pub struct Alphabet<'a>(&'a [u8]);

/// How the columns of a letter lie in an [`Alphabet`], each with the top dot in the lowest bit. Most letters take no more
/// than eight rows, so a column is a byte, and this is how many rows are above that. Those of a taller one are of two.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Form(u8);

impl Form {
    const BITS: u32 = 3;
    const TALL: Self = Self((1 << Self::BITS) - 1);

    /// Of a letter that has dots in these rows.
    pub const fn of(rows: u16) -> Self {
        let (above, most) = (rows.trailing_zeros() as u8, Self::TALL.0 - 1);
        let above = if above < most { above } else { most };
        if rows >> above <= u8::MAX as u16 { Self(above) } else { Self::TALL }
    }

    /// How many bytes a column has.
    pub const fn bytes(self) -> usize {
        if self.0 == Self::TALL.0 { 2 } else { 1 }
    }

    /// A column with these dots. Only the first [`Self::bytes`] are of it.
    pub const fn column(self, dots: u16) -> [u8; 2] {
        if self.0 == Self::TALL.0 { dots.to_le_bytes() } else { [(dots >> self.0) as u8, 0] }
    }
}

/// Where the columns of a letter are in its [`Alphabet`]. It is a word, because each letter of a text is looked up three
/// times for one picture.
#[derive(Clone, Copy)]
struct Letter {
    from: u16,
    bytes: NonZeroU8,
    form: Form,
}

impl Letter {
    const fn width(self) -> usize {
        self.bytes.get() as usize / self.form.bytes()
    }
}

impl<'a> Alphabet<'a> {
    /// The first code that there can be a letter for. The last one is "ÿ".
    pub const FIRST: u8 = b' ';
    /// How wide a letter can be.
    pub const WIDEST: usize = 16;
    /// The last code that there can be a letter for.
    const LAST: u8 = u8::MAX;
    const START: usize = 4;
    const PLACE: u16 = u16::MAX >> Form::BITS;

    /// What is before all places, for letters with dots in these rows.
    pub const fn start(rows: u16, first: u8, last: u8) -> [u8; 4] {
        let [low, high] = rows.to_le_bytes();
        [low, high, first, last - first + 1]
    }

    /// Where the columns of a letter start, and its form.
    pub const fn place(at: u16, form: Form) -> [u8; 2] {
        const {
            let columns = (Self::LAST - Self::FIRST + 1) as usize * Self::WIDEST;
            assert!(Self::head(Self::FIRST, Self::LAST) + 2 * columns <= Self::PLACE as usize, "each has a place");
        }
        (at | (form.0 as u16) << (u16::BITS - Form::BITS)).to_le_bytes()
    }

    /// Where the first column is.
    pub const fn head(first: u8, last: u8) -> usize {
        Self::START + 2 * (last as usize + 2 - first as usize)
    }

    pub const fn of(bytes: &'a [u8]) -> Option<Self> {
        if let [_, _, _, codes, ..] = *bytes
            && bytes.len() > Self::START + 2 * codes as usize
        {
            Some(Self(bytes))
        } else {
            None
        }
    }

    /// Those that any letter has dots in.
    const fn rows(self) -> u16 {
        if let [low, high, ..] = *self.0 { u16::from_le_bytes([low, high]) } else { 0 }
    }

    /// None when it is not there. Ours for a line that goes on looks like a letter of others, and is no word. A minus is not
    /// among the codes, and a hyphen says the same.
    #[inline]
    fn letter(self, letter: char) -> Option<Letter> {
        let [_, _, first, codes, ref places @ ..] = *self.0 else { return None };
        let code = if letter == '−' { '-' } else { letter };
        let at = (code as u32).wrapping_sub(first.into());
        if at >= codes.into() || letter == '¬' {
            return None;
        }
        let [low, high, low_end, high_end] = *places.get(2 * at as usize..)?.first_chunk()?;
        let (place, end) = (u16::from_le_bytes([low, high]), u16::from_le_bytes([low_end, high_end]));
        let from = place & Self::PLACE;
        let bytes = NonZeroU8::new((end & Self::PLACE).wrapping_sub(from) as u8)?;
        Some(Letter { from, bytes, form: Form((place >> (u16::BITS - Form::BITS)) as u8) })
    }

    fn columns(self, letter: Letter) -> &'a [u8] {
        let from = usize::from(letter.from);
        self.0.get(from..from + usize::from(letter.bytes.get())).unwrap_or_default()
    }

    /// Each column of a letter with the top dot in the lowest bit, for as long as nobody puts the next one there.
    fn dots(self, letter: Letter, place: &mut [u16; Alphabet::WIDEST]) -> &[u16] {
        let columns = self.columns(letter);
        if letter.form == Form::TALL {
            for (dots, column) in place.iter_mut().zip(columns.as_chunks().0) {
                *dots = u16::from_le_bytes(*column);
            }
        } else {
            for (dots, column) in place.iter_mut().zip(columns) {
                *dots = u16::from(*column) << letter.form.0;
            }
        }
        place.get(..letter.width()).unwrap_or(place)
    }

    /// How wide a text is, when all of it is there and it is no wider than this.
    fn width(self, text: impl Iterator<Item = char>, most: i32) -> Option<i32> {
        let (mut width, mut last) = (0, None);
        for letter in text {
            let letter = self.letter(letter)?;
            width += letter.width() as i32;
            if width > most + 1 {
                return None;
            }
            last = Some(letter);
        }
        // After the last one nobody needs the space.
        let has_air =
            last.is_some_and(|last| matches!((self.columns(last), last.form.bytes()), ([.., 0], 1) | ([.., 0, 0], _)));
        let width = width - i32::from(has_air);
        (0..=most).contains(&width).then_some(width)
    }
}

/// Everything that a theme has for us. What it does not have stays as ours is.
#[derive(Clone, Copy, Default)]
pub struct Theme<'a> {
    alphabets: [Option<Alphabet<'a>>; Face::ALL.len()],
    /// A bit for each icon that is there, in the order of [`Icon::ALL`].
    has: u64,
    icons: &'a [u8],
}

impl<'a> Theme<'a> {
    /// What each icon takes: its rows, each with the first dot in the lowest bit.
    pub const ICON: usize = Icon::SIZE as usize * (Icon::SIZE as usize).div_ceil(8);

    /// `has` has a bit for each icon that is there, in the order of [`Icon::ALL`], and `icons` those, one after the other.
    pub const fn new(has: u64, icons: &'a [u8]) -> Self {
        const { assert!(Icon::ALL.len() <= u64::BITS as usize, "each icon has its bit") };
        Self { alphabets: [None; Face::ALL.len()], has, icons }
    }

    pub const fn with(mut self, face: Face, alphabet: Alphabet<'a>) -> Self {
        self.alphabets[face as usize] = Some(alphabet);
        self
    }

    fn alphabet(&self, face: Face) -> Option<Alphabet<'a>> {
        let own = self.alphabets[face as usize];
        if matches!(face, Face::Keys | Face::Percent) { own.or(self.alphabets[Face::Regular as usize]) } else { own }
    }

    /// None when it stays ours.
    pub fn icon(&self, icon: Icon) -> Option<Drawing<'a>> {
        let bit = 1 << Icon::ALL.iter().position(|other| *other == icon)?;
        if self.has & bit == 0 {
            return None;
        }
        let before = (self.has & (bit - 1)).count_ones() as usize;
        Drawing::of(Icon::SIZE as usize, Icon::SIZE as usize, self.icons.get(before * Self::ICON..)?)
    }
}

/// Where a line of text goes, and how much it may take there.
#[derive(Clone, Copy)]
pub(crate) struct Room {
    /// Which side of this the text is on is for `align` to say.
    pub x: i32,
    pub align: Align,
    /// Its first row, over the capitals.
    pub top: i32,
    /// How wide it is in our letters.
    pub own: i32,
    pub most: i32,
}

impl<'f> Canvas<'f> {
    /// From here on, in the letters and with the icons of this theme. `crates/theme` has the feature for it, and a program
    /// without that crate has no theme.
    pub const fn in_theme(mut self, theme: Option<&'f Theme<'f>>) -> Self {
        self.theme = theme;
        self
    }

    /// All of this part, in our letters and with our icons whatever the person chose.
    pub fn plain(&mut self) -> Canvas<'_> {
        self.plain_if(true)
    }

    pub(crate) fn plain_if(&mut self, is_plain: bool) -> Canvas<'_> {
        let theme = if is_plain { None } else { self.theme };
        self.part(self.area()).in_theme(theme)
    }

    /// The one of the theme, or ours. Both are as large.
    pub fn icon(&self, icon: Icon) -> Drawing<'f> {
        self.theme().and_then(|theme| theme.icon(icon)).unwrap_or(*icon.drawing())
    }

    pub(crate) const fn theme(&self) -> Option<&'f Theme<'f>> {
        if cfg!(feature = "themes") { self.theme } else { None }
    }

    /// Another ink is for what is dark already. Where it is not, nobody would see the letters, and only ours say so.
    fn alphabet(&self, face: Face) -> Option<Alphabet<'f>> {
        self.theme().filter(|_| self.ink() == Ink::Dark)?.alphabet(face)
    }

    /// Whether the theme has all letters of a line, and they have room. What cannot be in sight has none, however large its
    /// place is, so a text that goes far beyond the display is not measured to its end.
    pub(crate) fn fits_in_theme(&self, text: impl Iterator<Item = char>, face: Face, most: i32) -> bool {
        // What moves is only partly in sight, and keeps the letters that it has at rest.
        let sight = if self.is_again() { self.width() } else { self.columns_in_sight().len() as i32 };
        let most = most.min(sight);
        self.alphabet(face).is_some_and(|letters| letters.width(text, most).is_some())
    }

    /// Writes a line in the letters of the theme, and says whether it did. It does not when any of it, or of what we would
    /// write there, is out of sight: then ours says what is wrong with the picture.
    pub(crate) fn write_in_theme(
        &mut self,
        text: impl Iterator<Item = char> + Clone,
        face: Face,
        Room { x, align, top, own, most }: Room,
    ) -> bool {
        let Some(letters) = self.alphabet(face) else { return false };
        let Some(width) = letters.width(text.clone(), most) else { return false };
        let mut left = align.left(x, width);
        let rows = letters.rows();
        let first = top + rows.trailing_zeros() as i32;
        let end = top + (u16::BITS - rows.leading_zeros()) as i32;
        let (columns, seen) = (self.columns_in_sight(), self.rows_in_sight());
        let is_in = |left: i32, width| left >= columns.start && left + width <= columns.end;
        let is_whole = is_in(left, width) && is_in(align.left(x, own), own) && first >= seen.start && end <= seen.end;
        if !is_whole && !self.is_again() {
            return false;
        }
        let mut place = [0; Alphabet::WIDEST];
        for letter in text.filter_map(|letter| letters.letter(letter)) {
            let dots = letters.dots(letter, &mut place);
            // Where they fall on something dark the picture is not broken: whether that can be is decided with ours.
            self.strokes(left, top, dots, Way::Down);
            left += dots.len() as i32;
        }
        true
    }

    /// The same for large digits around a middle, at twice their size.
    pub(crate) fn write_double_in_theme(&mut self, text: &str, width: i32, y: i32) -> bool {
        const TALL: usize = NUMERAL_HEIGHT as usize;
        let Some(letters) = self.alphabet(Face::Numerals) else { return false };
        let Some(wide) = letters.width(only_letters(text), width / 2) else { return false };
        let mut left = width / 2 - wide;
        for letter in only_letters(text).filter_map(|letter| letters.letter(letter)) {
            let mut rows = [0; 2 * TALL];
            for (dots, x) in letters.dots(letter, &mut [0; _]).iter().zip(0..) {
                for y in (0..TALL).filter(|y| dots >> y & 1 != 0) {
                    rows[2 * y + x / 8] |= 1 << (x % 8);
                }
            }
            if let Some(drawing) = Drawing::of(Alphabet::WIDEST, TALL, &rows) {
                let place = Area::new(left, y, 2 * letter.width() as i32, 2 * NUMERAL_HEIGHT);
                self.part(place).draw_large(&drawing, 0, 0);
            }
            left += 2 * letter.width() as i32;
        }
        true
    }

    /// Writes a text of ours as [`Canvas::write`] does, in the letters that a theme has for this.
    pub(crate) fn write_as(&mut self, text: &str, x: i32, y: i32, align: Align, weight: Weight, face: Face) {
        /// What is beside a text leaves it more air than this.
        const SPARE: i32 = 1;
        if self.fits_in_theme(only_letters(text), face, i32::MAX) {
            let own = weight.width(text);
            let room = Room { x, align, top: y - ABOVE, own, most: own + SPARE };
            if self.write_in_theme(only_letters(text), face, room) {
                return;
            }
        }
        self.write_ours(text, x, y, align, weight);
    }

    pub(crate) fn write_here(&mut self, text: &str, x: i32, y: i32, align: Align, weight: Weight) {
        match weight.face() {
            Some(face) => self.write_as(text, x, y, align, weight, face),
            None => self.write_ours(text, x, y, align, weight),
        }
    }
}
