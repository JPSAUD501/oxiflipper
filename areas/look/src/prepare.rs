// SPDX-License-Identifier: GPL-3.0-only

//! What is done with the themes on the card: to list them, to look at all the files of one, and to write the
//! [prepared file](crate::Header) beside it. Each of these can be dropped at any time, and then nothing has changed.

use core::{array, ops::ControlFlow};

use oxiflipper_animations::Reel;
use oxiflipper_app::Tell;
use oxiflipper_design::{Icon, Line, Text};
use oxiflipper_files::Place as TextPlace;
use oxiflipper_packs::{
    Animation, AnimationReader, BUILT_IN, Entry, FILM, Font, Frame, Held, Letters, ManifestReader, Moving, Picture,
    PictureReader, Size, Spelling, icon_names, is_name,
};
use oxiflipper_ports::{Files, Folder, Path};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::{Error, File, Info, Place, Stamp};
use oxiflipper_trash::{Seen, Walk, join};
use oxiflipper_ui::{Permit, card_code};

use crate::{
    Found, ThemeName,
    theme::{Block, Header, Kind, PREPARED, Summary, Why},
};

pub(crate) const THEMES: Folder = Folder::new("asset_packs");
const OLD_THEMES: Folder = Folder::new("dolphin_custom");

/// How tall letters may be, in dots: a line of a screen has 10, and the large digits stand alone (Assumed, until a screen
/// draws with them).
const TALLEST: u8 = 10;
const TALLEST_DIGITS: u8 = 24;

/// The memory that a theme is looked at with. It is for one work, and there is nothing in it for the next one.
pub struct Bench {
    /// A whole file of letters, or a picture and a piece of its file.
    bytes: [u8; Self::BYTES],
    icons: Icons,
}

impl Bench {
    /// The longest file of letters.
    const BYTES: usize = 3584;
    const PIECE: usize = 512;

    pub const fn new() -> Self {
        Self { bytes: [0; Self::BYTES], icons: Icons::NONE }
    }
}

impl Default for Bench {
    fn default() -> Self {
        Self::new()
    }
}

/// The icons of the theme that take the place of one of ours, in the order of [`Icon::ALL`].
struct Icons([Option<Kept>; Icon::ALL.len()]);

#[derive(Clone, Copy)]
pub(crate) struct Kept {
    /// One of [`icon_names`].
    name: &'static str,
    width: u8,
    height: u8,
    rows: [u8; Kept::BYTES],
}

impl Kept {
    /// How much of a picture is kept, in dots each way. What is around that is cut, since our icons have 9.
    pub(crate) const SIDE: u8 = 16;
    const BYTES: usize = Self::SIDE as usize * Self::SIDE as usize / 8;

    /// The middle of the picture.
    fn new(name: &'static str, picture: &Picture<'_>) -> Self {
        let (width, height) = (picture.size.width().min(Self::SIDE), picture.size.height().min(Self::SIDE));
        let left = i32::from((picture.size.width() - width) / 2);
        let top = i32::from((picture.size.height() - height) / 2);
        let stride = usize::from(width.div_ceil(8));
        let mut rows = [0; Self::BYTES];
        for y in 0..height {
            for x in 0..width {
                if picture.is_dark(left + i32::from(x), top + i32::from(y)) {
                    rows[usize::from(y) * stride + usize::from(x / 8)] |= 0x80 >> (x % 8);
                }
            }
        }
        Self { name, width, height, rows }
    }

    fn rows(&self) -> &[u8] {
        &self.rows[..usize::from(self.width.div_ceil(8)) * usize::from(self.height)]
    }
}

impl Icons {
    const NONE: Self = Self([None; Icon::ALL.len()]);

    /// Says whether one more of ours has an icon of the theme. Of two for the same one the better name stays.
    fn keep(&mut self, kept: Kept) -> bool {
        for (place, icon) in self.0.iter_mut().zip(Icon::ALL) {
            let rank = |name| icon_names(*icon).iter().position(|known| *known == name);
            let Some(new) = rank(kept.name) else { continue };
            let old = place.as_ref().map(|other| rank(other.name));
            if old.flatten().is_none_or(|old| new < old) {
                *place = Some(kept);
            }
            return old.is_none();
        }
        false
    }

    fn all(&self) -> impl Iterator<Item = &Kept> {
        self.0.iter().flatten()
    }
}

/// The name of an icon that one of ours has a place for.
fn known(name: &str) -> Option<&'static str> {
    let names = Icon::ALL.iter().flat_map(|icon| icon_names(*icon));
    names.copied().find(|known| known.eq_ignore_ascii_case(name))
}

/// What something in the folder of a theme is, by where it is.
#[derive(Clone, Copy)]
enum Thing<'a> {
    /// A folder with things in it.
    Way,
    Letters(Letters),
    /// By its folder and name, "NFC/card".
    Icon(&'a str),
    /// The same, and it is a folder with pictures.
    Moving(&'a str),
    /// The list of the animations.
    Manifest,
    Animation,
    /// An animation that is one file.
    Film,
    /// A file of one of the two before.
    Part,
    /// It is not of a theme, so nobody looks at it.
    Else,
}

impl<'a> Thing<'a> {
    /// `path` is from the folder of the theme on.
    fn of(path: &'a str, is_folder: bool) -> Self {
        if path.split('/').any(|name| name.starts_with('.')) {
            return Self::Else;
        }
        let mut names = path.split('/');
        let names: [Option<&str>; 5] = array::from_fn(|_| names.next());
        match (names, is_folder) {
            ([Some("Fonts" | "Icons" | "Anims"), None, ..], true) | ([Some("Icons"), Some(_), None, ..], true) => {
                Self::Way
            }
            ([Some("Fonts"), Some(file), None, ..], false) => {
                let name = file.strip_suffix(".u8f");
                let letters = Letters::ALL.into_iter().find(|letters| Some(letters.file()) == name);
                letters.map_or(Self::Else, Self::Letters)
            }
            ([Some(top), Some(_), Some(file), None, _], false) if top == "Icons" && file.ends_with(".bmx") => {
                Self::Icon(&path[top.len() + 1..path.len() - ".bmx".len()])
            }
            ([Some(top @ "Icons"), Some(_), Some(_), None, _], true) => Self::Moving(&path[top.len() + 1..]),
            ([Some("Anims"), Some("manifest.txt"), None, ..], false) => Self::Manifest,
            ([Some("Anims"), Some(file), None, ..], false) if file.ends_with(FILM) => Self::Film,
            ([Some("Anims"), Some(_), None, ..], true) => Self::Animation,
            ([Some("Anims"), Some(_), Some(_), None, _], false)
            | ([Some("Icons"), Some(_), Some(_), Some(_), None], false) => Self::Part,
            _ => Self::Else,
        }
    }
}

/// Goes through the files and folders of a theme that count.
struct Tour {
    walk: Walk,
    /// How much of a path is the folder of the theme.
    root: usize,
}

impl Tour {
    fn new(theme: &ThemeName) -> Self {
        let folder = Line::from_format(format_args!("{}/{}", oxiflipper_packs::PACKS, theme.as_str()));
        Self { root: folder.as_str().len() + 1, walk: Walk::new(folder) }
    }

    /// From the folder of the theme on.
    fn path(&self) -> &str {
        self.walk.path().get(self.root..).unwrap_or_default()
    }

    async fn next(&mut self, files: &mut Files<'_>) -> Result<Option<Info>, Error> {
        while let Some(seen) = self.walk.next(files).await? {
            let (Seen::File(info) | Seen::Folder(info)) = seen else { continue };
            if !matches!(Thing::of(self.path(), info.is_folder), Thing::Else) {
                return Ok(Some(info));
            }
            self.walk.skip();
        }
        Ok(None)
    }

    /// How many files there are, and their digest. The order on the card does not matter, so a theme that was copied with
    /// its dates is the same.
    async fn survey(mut self, files: &mut Files<'_>) -> Result<(u32, u32), Error> {
        let (mut count, mut digest) = (0, 0_u32);
        while let Some(info) = self.next(files).await? {
            if !info.is_folder {
                count += 1;
                digest = digest.wrapping_add(digest_of(self.path(), &info));
            }
        }
        Ok((count, digest))
    }
}

/// FNV-1a, by Fowler, Noll and Vo.
fn digest_of(path: &str, info: &Info) -> u32 {
    let Stamp { year, month, day, hour, minute, second } = info.modified;
    let [low, high] = year.to_le_bytes();
    let numbers = info.size.to_le_bytes().into_iter().chain([low, high, month, day, hour, minute, second]);
    let start = 0x811c_9dc5_u32;
    path.bytes().chain(numbers).fold(start, |digest, byte| (digest ^ u32::from(byte)).wrapping_mul(0x0100_0193))
}

/// Gives each theme on the card as [`Found::Theme`], in any order.
pub async fn list(files: &mut Files<'_>, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    let mut from = Some(Place::START);
    while let Some(place) = from {
        let mut name: Option<ThemeName> = None;
        let listing = files.list(THEMES.itself(), place, |listed| {
            if name.is_some() {
                return ControlFlow::Break(());
            }
            if listed.info.is_folder && !listed.is_cut && is_name(listed.name) {
                name = Text::whole(listed.name);
            }
            ControlFlow::Continue(())
        });
        from = match listing.await {
            Ok(next) => next,
            // Nobody put one there yet.
            Err(Error::NotFound) => return Ok(()),
            Err(error) => return Err(card_code(error)),
        };
        if let Some(name) = name {
            let prepared = prepared(files, &name).await.map_err(card_code)?.map(|header| header.summary);
            tell.fact(Found::Theme { name, prepared }).await;
        }
    }
    Ok(())
}

/// How the prepared file of a theme starts, when it has one that can be read.
async fn prepared(files: &mut Files<'_>, theme: &ThemeName) -> Result<Option<Header>, Error> {
    let path = Text::<{ Path::LONGEST }>::from_format(format_args!("{}/{PREPARED}", theme.as_str()));
    let mut start = [0; Header::BYTES];
    let reading = async {
        let mut file = files.open(THEMES.path(path.as_str())?).await?;
        files.read(&mut file, 0, &mut start).await
    };
    match reading.await {
        Ok(count) => Ok(Header::read(&start[..count])),
        Err(Error::Gone) => Err(Error::Gone),
        // It is made again.
        Err(_) => Ok(None),
    }
}

/// Whether the blocks of a prepared file end where the file does. It is written whole or not at all, so only somebody else
/// can have left it otherwise.
async fn is_whole(files: &mut Files<'_>, theme: &ThemeName) -> Result<bool, Error> {
    let path = Text::<{ Path::LONGEST }>::from_format(format_args!("{}/{PREPARED}", theme.as_str()));
    let path = THEMES.path(path.as_str())?;
    let size = files.stat(path).await?.size;
    let mut file = files.open(path).await?;
    let mut at = Header::BYTES as u64;
    while at < size {
        let mut start = [0; Block::BYTES];
        let count = files.read(&mut file, at, &mut start).await?;
        let Some(block) = Block::read(&start[..count]) else { return Ok(false) };
        at += Block::BYTES as u64 + u64::from(block.name) + u64::from(block.bytes);
    }
    Ok(at == size)
}

/// Looks at every file of a theme. It gives what is wrong as [`Found::LeftOut`], and at its end [`Found::Ready`].
pub async fn check(
    files: &mut Files<'_>,
    bench: &mut Bench,
    theme: &ThemeName,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let (total, _) = Tour::new(theme).survey(files).await.map_err(card_code)?;
    let mut looking = Looking::new(files, bench, tell);
    looking.look(theme, total).await.map_err(card_code)?;
    tell.fact(Found::Ready(looking.summary)).await;
    Ok(())
}

/// The same, and then writes the prepared file, unless the one that is there is of these same files. A theme with nothing
/// for us is [`ProblemCode::Failed`], and nothing else is.
pub async fn prepare(
    files: &mut Files<'_>,
    bench: &mut Bench,
    theme: &ThemeName,
    _: &Permit,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    if theme.as_str().is_empty() {
        tell.fact(Found::Ready(Summary::default())).await;
        return Ok(());
    }
    let (total, digest) = Tour::new(theme).survey(files).await.map_err(card_code)?;
    if let Some(header) = prepared(files, theme).await.map_err(card_code)?
        && header.digest == digest
        && is_whole(files, theme).await.map_err(card_code)?
    {
        tell.fact(Found::Ready(header.summary)).await;
        return Ok(());
    }
    let mut looking = Looking::new(files, bench, tell);
    looking.look(theme, total).await.map_err(card_code)?;
    let (summary, letters) = (looking.summary, looking.letters);
    if summary.is_empty() {
        return Err(ProblemCode::Failed);
    }
    save(files, theme, Header { summary, digest }, letters, &bench.icons).await.map_err(card_code)?;
    tell.fact(Found::Ready(summary)).await;
    Ok(())
}

/// The letters of a theme that can be used, each with the length of its file.
type Fonts = [Option<(File, u16)>; Letters::ALL.len()];

async fn save(
    files: &mut Files<'_>,
    theme: &ThemeName,
    header: Header,
    letters: Fonts,
    icons: &Icons,
) -> Result<(), Error> {
    let path = Text::<{ Path::LONGEST }>::from_format(format_args!("{}/{PREPARED}", theme.as_str()));
    // Until it is finished no other file opens, so those of the letters are open already.
    let mut saving = files.save(THEMES.path(path.as_str())?).await?;
    saving.write(&header.write()).await?;
    for (letters, file) in Letters::ALL.into_iter().zip(letters) {
        let Some((mut file, bytes)) = file else { continue };
        let name = letters.file();
        saving.write(&Block { kind: Kind::Letters, name: name.len() as u8, bytes }.write()).await?;
        saving.write(name.as_bytes()).await?;
        saving.copy(&mut file, 0..bytes.into()).await?;
    }
    for icon in icons.all() {
        let (name, rows) = (icon.name, icon.rows());
        let bytes = 2 + rows.len() as u16;
        saving.write(&Block { kind: Kind::Icon, name: name.len() as u8, bytes }.write()).await?;
        saving.write(name.as_bytes()).await?;
        saving.write(&[icon.width, icon.height]).await?;
        saving.write(rows).await?;
    }
    saving.finish().await
}

/// One look at all of a theme.
struct Looking<'a, 'p, 't> {
    files: &'a mut Files<'p>,
    bench: &'a mut Bench,
    tell: &'a Tell<'t, Found>,
    /// How much of a path is the folder of the theme.
    root: usize,
    summary: Summary,
    letters: Fonts,
}

impl<'a, 'p, 't> Looking<'a, 'p, 't> {
    fn new(files: &'a mut Files<'p>, bench: &'a mut Bench, tell: &'a Tell<'t, Found>) -> Self {
        bench.icons = Icons::NONE;
        Self { files, bench, tell, root: 0, summary: Summary::default(), letters: [const { None }; Letters::ALL.len()] }
    }

    async fn look(&mut self, theme: &ThemeName, total: u32) -> Result<(), Error> {
        let mut tour = Tour::new(theme);
        self.root = tour.root;
        let (mut done, mut has_manifest) = (0, false);
        self.tell.progress(done, total);
        while let Some(info) = tour.next(self.files).await? {
            let path = tour.walk.path();
            match Thing::of(tour.path(), info.is_folder) {
                Thing::Letters(letters) => self.letters(letters, path, info.size).await?,
                Thing::Icon(name) => self.icon(name, path).await?,
                Thing::Moving(name) => self.moving(name, path).await?,
                Thing::Animation => {
                    if self.animation(path).await? {
                        self.summary.animations = self.summary.animations.saturating_add(1);
                    }
                }
                Thing::Film => {
                    if self.film(path).await? {
                        self.summary.animations = self.summary.animations.saturating_add(1);
                    }
                }
                Thing::Manifest => {
                    has_manifest = true;
                    self.manifest(path).await?;
                }
                Thing::Way | Thing::Part | Thing::Else => {}
            }
            if !info.is_folder {
                done += 1;
                self.tell.progress(done, total);
            }
        }
        if self.summary.animations > 0 && !has_manifest {
            // Without the list nobody knows when they play, so the original ones do.
            self.summary.animations = 0;
            self.leave_out("Anims/manifest.txt", Why::Missing).await;
        }
        Ok(())
    }

    /// `path` is from the folder of the theme on.
    async fn leave_out(&mut self, path: &str, why: Why) {
        self.summary.left_out = self.summary.left_out.saturating_add(1);
        // The end says more than the start.
        let start = (0..path.len()).find(|at| path.is_char_boundary(*at) && path.len() - at <= Found::PATH);
        let file = Text::of(&path[start.unwrap_or(0)..]);
        self.tell.fact(Found::LeftOut { file, why }).await;
    }

    async fn is_wrong(&mut self, path: &str, why: Why) {
        self.leave_out(path.get(self.root..).unwrap_or_default(), why).await;
    }

    /// There is none when it is not there.
    async fn open(&mut self, path: &str) -> Result<Option<File>, Error> {
        match self.files.open(Path::named(path)?).await {
            Ok(file) => Ok(Some(file)),
            Err(Error::NotFound) => Ok(None),
            Err(error) => Err(error),
        }
    }

    async fn is_there(&mut self, path: &str) -> Result<bool, Error> {
        match self.files.stat(Path::named(path)?).await {
            Ok(_) => Ok(true),
            Err(Error::NotFound | Error::BadName) => Ok(false),
            Err(error) => Err(error),
        }
    }

    async fn letters(&mut self, letters: Letters, path: &str, size: u64) -> Result<(), Error> {
        let Some(mut file) = self.open(path).await? else { return Ok(()) };
        let room = usize::try_from(size).ok().and_then(|size| self.bench.bytes.get_mut(..size));
        let Some(room) = room else {
            self.is_wrong(path, Why::TooBig).await;
            return Ok(());
        };
        let count = self.files.read(&mut file, 0, room).await?;
        let tallest = if letters == Letters::Numerals { TALLEST_DIGITS } else { TALLEST };
        let wrong = match Font::new(&room[..count]) {
            Ok(font) if font.above() + font.below() > tallest => Some(Why::TooBig),
            Ok(_) => None,
            Err(oxiflipper_packs::Flaw::OtherKind) => Some(Why::NotAFont),
            Err(flaw) => Some(flaw.into()),
        };
        match (wrong, Letters::ALL.into_iter().position(|other| other == letters)) {
            (Some(why), _) => self.is_wrong(path, why).await,
            (None, Some(at)) => {
                self.letters[at] = Some((file, count as u16));
                self.summary.letters += 1;
            }
            (None, None) => {}
        }
        Ok(())
    }

    async fn icon(&mut self, name: &str, path: &str) -> Result<(), Error> {
        let Some(mut file) = self.open(path).await? else { return Ok(()) };
        let mut start = [0; Size::OF_ICON];
        let count = self.files.read(&mut file, 0, &mut start).await?;
        let size = Size::of_icon(&start[..count]).map_err(Why::from);
        let icon = match size {
            Ok(size) => self.picture(&mut file, start.len() as u64, size, known(name)).await?,
            Err(why) => Err(why),
        };
        match icon {
            Ok(icon) => self.count(icon),
            Err(why) => self.is_wrong(path, why).await,
        }
        Ok(())
    }

    /// Reads all of a picture, from this place of its file on, and gives it when `keep` says what it is.
    async fn picture(
        &mut self,
        file: &mut File,
        from: u64,
        size: Size,
        keep: Option<&'static str>,
    ) -> Result<Result<Option<Kept>, Why>, Error> {
        let (rows, piece) = self.bench.bytes.split_at_mut(Size::MOST_BYTES);
        let piece = &mut piece[..Bench::PIECE];
        let mut reader = match PictureReader::new(size, rows) {
            Ok(reader) => reader,
            Err(flaw) => return Ok(Err(flaw.into())),
        };
        let mut at = from;
        loop {
            let count = self.files.read(file, at, piece).await?;
            if count == 0 || !reader.read(&piece[..count]) {
                break;
            }
            at += count as u64;
        }
        Ok(reader.finish().map(|picture| keep.map(|name| Kept::new(name, &picture))).map_err(Why::from))
    }

    /// An icon with nothing wrong. One that has no place here is of no use, and neither is a second one for a place.
    fn count(&mut self, icon: Option<Kept>) {
        if icon.is_some_and(|icon| self.bench.icons.keep(icon)) {
            self.summary.icons += 1;
        } else {
            self.summary.unused = self.summary.unused.saturating_add(1);
        }
    }

    /// The first picture is the one that is kept, because our icons stand still.
    async fn moving(&mut self, name: &str, folder: &str) -> Result<(), Error> {
        let Some(path) = join(folder, "meta") else { return Ok(()) };
        let path = path.as_str();
        let Some(mut file) = self.open(path).await? else {
            self.is_wrong(path, Why::Missing).await;
            return Ok(());
        };
        let mut meta = [0; Moving::BYTES];
        let count = self.files.read(&mut file, 0, &mut meta).await?;
        let moving = match Moving::read(&meta[..count]) {
            Ok(moving) => moving,
            Err(flaw) => {
                self.is_wrong(path, flaw.into()).await;
                return Ok(());
            }
        };
        let (mut first, mut is_whole) = (None, true);
        for number in 0..moving.pictures {
            let keep = known(name).filter(|_| number == 0);
            match self.frame(folder, number, Spelling::TwoDigits, moving.size, keep).await? {
                Some(kept) => first = first.or(kept),
                None => is_whole = false,
            }
        }
        if is_whole {
            self.count(first);
        }
        Ok(())
    }

    /// One picture of several. There is none when it is wrong, and the person hears of it.
    async fn frame(
        &mut self,
        folder: &str,
        number: u8,
        spelling: Spelling,
        size: Size,
        keep: Option<&'static str>,
    ) -> Result<Option<Option<Kept>>, Error> {
        let other = if spelling == Spelling::Short { Spelling::TwoDigits } else { Spelling::Short };
        let path = |spelling| Line::from_format(format_args!("{folder}/{}", Frame { number, spelling }));
        let mut name = path(spelling);
        let mut file = self.open(name.as_str()).await?;
        if file.is_none() {
            file = self.open(path(other).as_str()).await?;
            if file.is_some() {
                name = path(other);
            }
        }
        let read = match &mut file {
            Some(file) => self.picture(file, 0, size, keep).await?,
            None => Err(Why::Missing),
        };
        match read {
            Ok(kept) => Ok(Some(kept)),
            Err(why) => {
                self.is_wrong(name.as_str(), why).await;
                Ok(None)
            }
        }
    }

    /// Says whether it can play. Without some of its bubbles it still can.
    async fn animation(&mut self, folder: &str) -> Result<bool, Error> {
        let Some(path) = join(folder, "meta.txt") else { return Ok(false) };
        let path = path.as_str();
        let Some(mut file) = self.open(path).await? else {
            self.is_wrong(path, Why::Missing).await;
            return Ok(false);
        };
        let mut reader = AnimationReader::new();
        let mut is_damaged = false;
        let reading = self.files.read_text(&mut file, TextPlace::START, |part| {
            is_damaged |= reader.read(&part).is_err();
            ControlFlow::<()>::Continue(())
        });
        let _ = reading.await?;
        is_damaged |= reader.unfinished().is_some();
        let animation = reader.finish().ok();
        if is_damaged || animation.is_none() {
            self.is_wrong(path, Why::Damaged).await;
        }
        let Some(animation) = animation else { return Ok(false) };
        let mut is_whole = true;
        for number in pictures(&animation) {
            is_whole &= self.frame(folder, number, Spelling::Short, animation.size, None).await?.is_some();
        }
        Ok(is_whole)
    }

    /// The same for one that is one file. Every picture that it plays is read, both ways that the display is held.
    async fn film(&mut self, path: &str) -> Result<bool, Error> {
        let why = match Reel::open(self.files, Path::named(path)?).await? {
            Ok(mut reel) => self.reel(&mut reel).await?,
            Err(flaw) => Some(flaw.into()),
        };
        if let Some(why) = why {
            self.is_wrong(path, why).await;
        }
        Ok(why.is_none())
    }

    async fn reel(&mut self, reel: &mut Reel) -> Result<Option<Why>, Error> {
        let mut reader = AnimationReader::new();
        let mut is_damaged = false;
        let is_whole = reel.text(self.files, |part| is_damaged |= reader.read(part).is_err()).await?;
        is_damaged |= !is_whole || reader.unfinished().is_some();
        let Some(animation) = reader.finish().ok().filter(|_| !is_damaged) else { return Ok(Some(Why::Damaged)) };
        let (rows, piece) = self.bench.bytes.split_at_mut(Size::MOST_BYTES);
        let ways = [Some((Held::Landscape, animation.size)), reel.film.upright().map(|size| (Held::Portrait, size))];
        for (held, size) in ways.into_iter().flatten() {
            for number in pictures(&animation) {
                let picture = (held, number, size);
                if let Err(flaw) = reel.picture(self.files, picture, rows, &mut piece[..Bench::PIECE]).await? {
                    return Ok(Some(flaw.into()));
                }
            }
        }
        Ok(None)
    }

    /// The list of the animations: whether each entry can be read, and whether what it names is there.
    async fn manifest(&mut self, path: &str) -> Result<(), Error> {
        let Some(mut file) = self.open(path).await? else { return Ok(()) };
        let mut reader = ManifestReader::new();
        let (mut from, mut is_damaged) = (TextPlace::START, false);
        loop {
            // No other file is read while it goes through this one, so it stops at each entry.
            let reading = self.files.read_text(&mut file, from, |part| {
                match reader.read(&part) {
                    Ok(Some(Entry { name, .. })) if !BUILT_IN.iter().any(|entry| entry.name == name) => {
                        let next = TextPlace { offset: part.end(), line: part.place.line + 1 };
                        return ControlFlow::Break((Text::<{ Entry::LONGEST_NAME }>::of(name), next));
                    }
                    Ok(_) => {}
                    Err(_) => is_damaged = true,
                }
                ControlFlow::Continue(())
            });
            let ControlFlow::Break((name, next)) = reading.await? else { break };
            from = next;
            let folder = path.strip_suffix("/manifest.txt").unwrap_or_default();
            let animation = Line::from_format(format_args!("{folder}/{}", name.as_str()));
            let film = Line::from_format(format_args!("{folder}/{}{FILM}", name.as_str()));
            if !self.is_there(film.as_str()).await? && !self.is_there(animation.as_str()).await? {
                self.is_wrong(animation.as_str(), Why::Missing).await;
            }
        }
        if is_damaged || reader.finish().is_some() {
            self.is_wrong(path, Why::Damaged).await;
        }
        Ok(())
    }
}

/// The numbers of the pictures that its steps show, each once.
fn pictures(animation: &Animation) -> impl Iterator<Item = u8> {
    let steps = usize::from(animation.passive()) + usize::from(animation.active());
    (0..=u8::MAX).filter(move |number| (0..steps).any(|step| animation.picture(step) == *number))
}

/// Themes were in another folder in the first versions of Momentum. Each comes to where they are now, unless there is one
/// with that name. Whoever starts the card calls this, and the card has nothing half done if it is dropped.
pub async fn move_old(files: &mut Files<'_>) -> Result<(), ProblemCode> {
    let mut from = Some(Place::START);
    while let Some(place) = from {
        let mut name: Option<ThemeName> = None;
        let listing = files.list(OLD_THEMES.itself(), place, |listed| {
            if name.is_some() {
                return ControlFlow::Break(());
            }
            if listed.info.is_folder && !listed.is_cut && is_name(listed.name) {
                name = Text::whole(listed.name);
            }
            ControlFlow::Continue(())
        });
        from = match listing.await {
            Ok(next) => next,
            Err(Error::NotFound) => return Ok(()),
            Err(error) => return Err(card_code(error)),
        };
        let Some(name) = name else { continue };
        match files.make_folder(THEMES.itself()).await {
            Ok(()) | Err(Error::Exists) => {}
            Err(error) => return Err(card_code(error)),
        }
        let moving = async { files.rename(OLD_THEMES.path(name.as_str())?, THEMES.path(name.as_str())?).await };
        match moving.await {
            Ok(()) | Err(Error::Exists) => {}
            Err(error) => return Err(card_code(error)),
        }
    }
    Ok(())
}
