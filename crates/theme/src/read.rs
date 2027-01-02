// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{
    Icon, Text,
    theme::{Alphabet, Face, Form, Theme},
};
use oxiflipper_kept::{PAGE, Pages};
use oxiflipper_packs::{FontStart, Glyph, Letters, icon_names};
use oxiflipper_ports::{Files, Path};
use oxiflipper_storage::File;

use crate::{
    Block, Header, Kind, PREPARED, THEMES, ThemeName, Unused, Worn, Writer,
    letters::{self, Fit, LONGEST, Search},
    worn::{self, HEAD, Part, Pour},
};

/// How many dots an icon in the prepared file has at most, each way. What a theme has around that is cut.
pub const SIDE: u8 = 16;

/// The prepared file of a theme, with nothing wrong in any part of it that is of use here. Reading it again gives the same,
/// because a file that changed is an error.
pub struct Prepared {
    name: ThemeName,
    digest: u32,
    file: File,
    window: Window,
    fonts: [Option<Font>; Face::ALL.len()],
    icons: [Option<Shape>; Icon::ALL.len()],
}

/// The letters of one [`Face`].
#[derive(Clone, Copy)]
struct Font {
    start: FontStart,
    /// The letters in the file.
    letters: Place,
    fit: Fit,
    /// The first code of a letter that has room, and the last one.
    first: u8,
    last: u8,
    /// Those that any of them has dots in.
    rows: u16,
    /// What the columns of all of them take in an [`Alphabet`].
    columns: u16,
}

#[derive(Clone, Copy)]
struct Shape {
    /// The rows in the file, each with the first dot in the highest bit.
    rows: Place,
    width: u8,
    height: u8,
    /// Its place in [`icon_names`]: the first that a theme has is the one.
    rank: u8,
}

/// So many bytes of the file from here on.
#[derive(Clone, Copy)]
struct Place {
    from: u32,
    bytes: u16,
}

impl Place {
    const fn end(self) -> u32 {
        self.from + self.bytes as u32
    }

    /// Without its first bytes.
    fn after(self, bytes: usize) -> Result<Self, Unused> {
        let left = usize::from(self.bytes).checked_sub(bytes).ok_or(Unused::Damaged)?;
        Ok(Self { from: self.from + bytes as u32, bytes: left as u16 })
    }
}

/// A piece of the file, because all of it does not fit in memory.
struct Window {
    bytes: [u8; Self::BYTES],
    from: u32,
    count: usize,
}

impl Window {
    const BYTES: usize = 512;

    /// What the file has from this place on: this much at least, unless it ends before.
    async fn look(&mut self, files: &mut Files<'_>, file: &mut File, at: u32, most: usize) -> Result<&[u8], Unused> {
        let has = |window: &Self| at.checked_sub(window.from).map(|start| start as usize..window.count);
        let is_here = has(self).is_some_and(|here| here.len() >= most);
        if !is_here {
            self.count = 0;
            self.count = files.read(file, at.into(), &mut self.bytes).await?;
            self.from = at;
        }
        Ok(has(self).and_then(|here| self.bytes.get(here)).unwrap_or_default())
    }
}

impl Prepared {
    /// Reads all of it once. It stays in this place, because one that is handed over takes its 2 KB twice.
    pub async fn open<'p>(
        files: &mut Files<'_>,
        theme: &ThemeName,
        place: &'p mut Option<Self>,
    ) -> Result<&'p mut Self, Unused> {
        if theme.as_str().is_empty() {
            return Err(Unused::NotPrepared);
        }
        let path = Text::<{ Path::LONGEST }>::from_format(format_args!("{}/{PREPARED}", theme.as_str()));
        let file = files.open(THEMES.path(path.as_str())?).await?;
        let prepared = place.insert(Self {
            name: theme.clone(),
            digest: 0,
            file,
            window: Window { bytes: [0; _], from: 0, count: 0 },
            fonts: [None; _],
            icons: [None; _],
        });
        prepared.read(files).await?;
        Ok(prepared)
    }

    /// Of the files that it was made from.
    pub const fn digest(&self) -> u32 {
        self.digest
    }

    async fn read(&mut self, files: &mut Files<'_>) -> Result<(), Unused> {
        let size = u32::try_from(self.file.size()).map_err(|_| Unused::Damaged)?;
        let start = self.window.look(files, &mut self.file, 0, Header::BYTES).await?;
        self.digest = Header::read(start).ok_or(Unused::NotPrepared)?.digest;
        let mut at = Header::BYTES as u32;
        while at < size {
            /// The name, and the size of an icon.
            const MOST: usize = Block::BYTES + u8::MAX as usize + 2;
            let start = self.window.look(files, &mut self.file, at, MOST).await?;
            let block = Block::read(start).ok_or(Unused::Damaged)?;
            let named = Block::BYTES + usize::from(block.name);
            let (name, inside) = start.split_at_checked(named).ok_or(Unused::Damaged)?;
            let name = &name[Block::BYTES..];
            let place = Place { from: at + named as u32, bytes: block.bytes };
            at = place.end();
            if at > size {
                return Err(Unused::Damaged);
            }
            match block.kind {
                Kind::Letters => {
                    let letters = Letters::ALL.into_iter().find(|letters| letters.file().as_bytes() == name);
                    if let Some(face) = letters.map(letters::face) {
                        self.fonts[face as usize] = self.font(files, place, face).await?;
                    }
                }
                Kind::Icon => {
                    let [width, height, ..] = *inside else { return Err(Unused::Damaged) };
                    let rows = place.after(2)?;
                    let is_right = (1..=SIDE).contains(&width)
                        && (1..=SIDE).contains(&height)
                        && rows.bytes == u16::from(width.div_ceil(8)) * u16::from(height);
                    if !is_right {
                        return Err(Unused::Damaged);
                    }
                    for (best, icon) in self.icons.iter_mut().zip(Icon::ALL) {
                        let Some(rank) = icon_names(*icon).iter().position(|known| known.as_bytes() == name) else {
                            continue;
                        };
                        if best.is_none_or(|best| rank < best.rank.into()) {
                            *best = Some(Shape { rows, width, height, rank: rank as u8 });
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Checks all of a font. There is none when none of its letters has room in a line of ours.
    async fn font(&mut self, files: &mut Files<'_>, place: Place, face: Face) -> Result<Option<Font>, Unused> {
        let start = self.window.look(files, &mut self.file, place.from, FontStart::BYTES).await?;
        let start = FontStart::new(start)?;
        let letters = place.after(FontStart::BYTES)?;
        let mut search = Search::new(face);
        self.each_letter(files, &start, letters, async |code, glyph| {
            search.see(code, glyph);
            Ok(())
        })
        .await?;
        let Some(fit) = search.best() else { return Ok(None) };
        let mut font: Option<Font> = None;
        self.each_letter(files, &start, letters, async |code, glyph| {
            let Some(columns) = fit.columns(code, glyph) else { return Ok(()) };
            let new = Font { start, letters, fit, first: code, last: code, rows: 0, columns: 0 };
            let font = font.get_or_insert(new);
            font.last = code;
            font.rows |= columns.rows();
            font.columns += columns.bytes();
            Ok(())
        })
        .await?;
        Ok(font)
    }

    /// Goes through the letters up to U+00FF, each code once, in their order.
    async fn each_letter(
        &mut self,
        files: &mut Files<'_>,
        start: &FontStart,
        letters: Place,
        mut each: impl AsyncFnMut(u8, &Glyph<'_>) -> Result<(), Unused>,
    ) -> Result<(), Unused> {
        let (mut at, mut last) = (letters.from, None);
        loop {
            let left = (letters.end() - at) as usize;
            let bytes = self.window.look(files, &mut self.file, at, left.min(LONGEST)).await?;
            let bytes = &bytes[..bytes.len().min(left)];
            let Some((code, glyph, length)) = start.letter(bytes)? else { return Ok(()) };
            at += length as u32;
            // A font is in order. One of two that are not is as good as the other.
            if last.is_none_or(|last| code > last) {
                last = Some(code);
                each(code, &glyph).await?;
            }
        }
    }

    /// Writes it to these pages, over what they had. The first piece comes last, so it counts only when all of it is there.
    /// This can be dropped at any moment, and then there is no theme.
    ///
    /// A theme with so many letters that they have no room goes without some of them.
    pub async fn write<W: Writer>(&mut self, files: &mut Files<'_>, pages: &mut W) -> Result<(), Unused> {
        let has = self.icons.iter().enumerate().fold(0, |has, (at, icon)| has | u64::from(icon.is_some()) << at);
        let icons = has.count_ones() as usize * Theme::ICON;
        let (alphabets, end) = self.places(HEAD + icons, W::Pages::COUNT * PAGE);
        for page in 0..end.div_ceil(PAGE) {
            pages.erase(page).await?;
        }

        let mut pour = Pour::at(HEAD);
        for shape in self.icons.iter().flatten() {
            let rows = self.window.look(files, &mut self.file, shape.rows.from, shape.rows.bytes.into()).await?;
            let rows = rows.get(..shape.rows.bytes.into()).ok_or(Unused::Damaged)?;
            pour.add(pages, &shape.cut(rows)).await?;
        }
        pour.end(pages).await?;
        for (font, part) in self.fonts.into_iter().zip(&alphabets) {
            if let (Some(font), Some(part)) = (font, part) {
                self.alphabet(files, font, part.start, pages).await?;
            }
        }
        Ok(Worn::seal(pages, &self.name, self.digest, has, alphabets, end).await?)
    }

    /// Where each alphabet goes, from here on, and where the last one ends. What people see most comes first.
    fn places(&self, from: usize, room: usize) -> ([Option<Part>; Face::ALL.len()], usize) {
        let (mut parts, mut end) = ([const { None }; _], from);
        for face in [Face::Regular, Face::Bold, Face::Numerals, Face::Percent, Face::Keys] {
            let Some(font) = &self.fonts[face as usize] else { continue };
            let start = worn::start_of_alphabet(end);
            let part = start..start + Alphabet::head(font.first, font.last) + usize::from(font.columns);
            if part.end <= room {
                end = part.end;
                parts[face as usize] = Some(part);
            }
        }
        (parts, end)
    }

    async fn alphabet(
        &mut self,
        files: &mut Files<'_>,
        font: Font,
        start: usize,
        pages: &mut impl Writer,
    ) -> Result<(), Unused> {
        let Font { fit, first, last, rows, .. } = font;
        let mut pour = Pour::at(start);
        pour.add(pages, &Alphabet::start(rows, first, last)).await?;
        let (mut next, mut at) = (first, Alphabet::head(first, last) as u16);
        self.each_letter(files, &font.start, font.letters, async |code, glyph| {
            let Some(columns) = fit.columns(code, glyph) else { return Ok(()) };
            // The codes before it that have no letter start where it does.
            for _ in next..=code {
                pour.add(pages, &Alphabet::place(at, columns.form())).await?;
            }
            (next, at) = (code.saturating_add(1), at + columns.bytes());
            Ok(())
        })
        .await?;
        pour.add(pages, &Alphabet::place(at, Form::of(0))).await?;
        self.each_letter(files, &font.start, font.letters, async |code, glyph| {
            let Some(columns) = fit.columns(code, glyph) else { return Ok(()) };
            let form = columns.form();
            for dots in columns.dots() {
                pour.add(pages, &form.column(*dots)[..form.bytes()]).await?;
            }
            Ok(())
        })
        .await?;
        Ok(pour.end(pages).await?)
    }
}

/// Whether at least one letter of this file stands in a line of ours, so that a theme can use it for this.
pub fn has_room(letters: Letters, font: &[u8]) -> bool {
    let Ok(start) = FontStart::new(font) else { return false };
    let each = |see: &mut dyn FnMut(u8, &Glyph<'_>)| {
        let mut rest = font.get(FontStart::BYTES..).unwrap_or_default();
        while let Ok(Some((code, glyph, length))) = start.letter(rest) {
            see(code, &glyph);
            rest = rest.get(length..).unwrap_or_default();
        }
    };
    let mut search = Search::new(letters::face(letters));
    each(&mut |code, glyph| search.see(code, glyph));
    let Some(fit) = search.best() else { return false };
    let mut has_room = false;
    each(&mut |code, glyph| has_room |= fit.columns(code, glyph).is_some());
    has_room
}

impl Shape {
    /// As our icons are: with so many dots each way, and the first one in the lowest bit. A smaller one is in the middle, and
    /// of a larger one stays the part with the most dark dots.
    fn cut(&self, rows: &[u8]) -> [u8; Theme::ICON] {
        const OURS: i32 = Icon::SIZE;
        const STRIDE: usize = Theme::ICON / Icon::SIZE as usize;
        let (width, height) = (i32::from(self.width), i32::from(self.height));
        let stride = usize::from(self.width.div_ceil(8));
        let is_dark = |x: i32, y: i32| {
            (0..width).contains(&x)
                && (0..height).contains(&y)
                && rows[y as usize * stride + x as usize / 8] & (0x80 >> (x % 8)) != 0
        };
        let place = move |left: i32, top: i32| (0..OURS).flat_map(move |y| (0..OURS).map(move |x| (left + x, top + y)));
        let starts =
            |size: i32| if size > OURS { 0..size - OURS + 1 } else { (size - OURS) / 2..(size - OURS) / 2 + 1 };
        let all = starts(height).flat_map(|top| starts(width).map(move |left| (left, top)));
        // Of several that are as good the one in the middle, where the picture is.
        let score = |(left, top): &(i32, i32)| {
            let aside = (2 * left + OURS - width).abs() + (2 * top + OURS - height).abs();
            (place(*left, *top).filter(|(x, y)| is_dark(*x, *y)).count(), -aside)
        };
        let (left, top) = all.max_by_key(score).unwrap_or_default();
        let mut cut = [0; Theme::ICON];
        for (at, _) in place(left, top).enumerate().filter(|(_, (x, y))| is_dark(*x, *y)) {
            let (x, y) = (at % OURS as usize, at / OURS as usize);
            cut[y * STRIDE + x / 8] |= 1 << (x % 8);
        }
        cut
    }
}
