// SPDX-License-Identifier: GPL-3.0-only

//! Which files a picture becomes, on the card and on a computer, and how they get there without a loss.

use oxiflipper_design::{Line, is_same_name};
use oxiflipper_kit::{Files, Over, Trouble, file_named};

use crate::{
    album::Album,
    write::{bmx, code, digits, number, png, typed, typed_name, xbm},
};

/// The file with the speed, beside the frames of an animation.
pub const SPEED: &str = "/frame_rate";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Png,
    C,
    Xbm,
    Bmx,
}

impl Format {
    pub const ALL: [Self; 4] = [Self::Png, Self::C, Self::Xbm, Self::Bmx];

    pub const fn ending(self) -> &'static str {
        match self {
            Self::Png => ".png",
            Self::C => ".c",
            Self::Xbm => ".xbm",
            Self::Bmx => ".bmx",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Frames {
    /// The only one is [`Frames::One`].
    All,
    /// By its place, from 0.
    One(u16),
}

/// The files on the card that are this picture, from before. They are written again without a question.
#[derive(Clone, Copy, Default)]
pub struct Own {
    has_one: [bool; Format::ALL.len()],
    /// How many frames there are.
    all: [Option<u16>; Format::ALL.len()],
}

impl Own {
    pub fn add(&mut self, format: Format, frames: Frames, count: u16) {
        let at = format as usize;
        let is_one = matches!(frames, Frames::One(_));
        // Both are in the same file.
        if format == Format::C {
            (self.has_one[at], self.all[at]) = (false, None);
        }
        if is_one {
            self.has_one[at] = true;
        } else {
            self.all[at] = Some(count);
        }
    }
}

/// A picture on its way out.
#[derive(Clone, Copy)]
pub struct Target<'a> {
    pub album: &'a Album,
    /// The folder of its files, with a `/` at the end, or nothing for that of the app.
    pub place: &'a str,
    pub name: &'a str,
    pub format: Format,
    pub frames: Frames,
}

/// What is typed at once.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Name,
    Picture,
}

impl Target<'_> {
    /// How many frames have a file of their own. None is that all there is goes in one.
    fn own_files(&self) -> Option<u16> {
        (self.frames == Frames::All && self.format != Format::C).then(|| self.album.count())
    }

    /// What is before the number of a frame, from the folder of the app.
    fn stem(&self) -> Result<Line, Trouble> {
        let Self { place, name, .. } = self;
        let folder = file_named(place, name, None)?;
        match self.format {
            Format::Png => file_named(file_named(folder.as_str(), "/A_", None)?.as_str(), name, None),
            _ => Ok(folder),
        }
    }

    fn path(&self, at: u16) -> Result<Line, Trouble> {
        let Some(count) = self.own_files() else {
            return file_named(file_named(self.place, self.name, None)?.as_str(), self.format.ending(), None);
        };
        if at == count {
            return file_named(file_named(self.place, self.name, None)?.as_str(), SPEED, None);
        }
        let digits = digits(count);
        let end = Line::from_format(format_args!("_{at:0digits$}{}", self.format.ending()));
        file_named(self.stem()?.as_str(), end.as_str(), None)
    }

    /// The name of the first file, or of the folder that they are all in.
    pub fn title(&self) -> Line {
        let Self { name, .. } = self;
        match self.own_files() {
            Some(_) if self.format == Format::Png => Line::from_format(format_args!("{name}")),
            Some(count) => {
                let digits = digits(count);
                Line::from_format(format_args!("{name}_{:0digits$}{}", 0, self.format.ending()))
            }
            None => Line::from_format(format_args!("{name}{}", self.format.ending())),
        }
    }

    fn write(&self, files: &mut dyn Files, at: u16, path: &str, over: Over) -> Result<(), Trouble> {
        let frame = if let Frames::One(frame) = self.frames { frame } else { at };
        if frame == self.album.count() {
            return put(files, path, over, number(self.album.rate));
        }
        let bitmap = self.album.frame(frame);
        match (self.format, self.own_files()) {
            (Format::Png, _) => put(files, path, over, png(bitmap)),
            (Format::Bmx, _) => put(files, path, over, bmx(bitmap)),
            (Format::Xbm, None) => put(files, path, over, xbm(bitmap, self.name)),
            (Format::Xbm, Some(count)) => {
                let digits = digits(count);
                let name = Line::from_format(format_args!("{}_{at:0digits$}", self.name));
                put(files, path, over, xbm(bitmap, name.as_str()))
            }
            (Format::C, _) => put(files, path, over, self.code()),
        }
    }

    fn code(&self) -> impl Iterator<Item = u8> {
        let frames = match self.frames {
            Frames::All => 0..self.album.count(),
            Frames::One(at) => at..at + 1,
        };
        code(self.album, frames, self.name)
    }

    /// Whether this name is one of `count` files. `None` for the count takes a frame of any animation.
    fn is_frame(&self, path: &str, count: Option<u16>) -> bool {
        let number = self.stem().ok().and_then(|stem| {
            let (start, end) = path.split_at_checked(stem.as_str().len())?;
            let (number, ending) = end.strip_prefix('_')?.rsplit_once('.')?;
            let is_own = start.eq_ignore_ascii_case(stem.as_str())
                && ending.eq_ignore_ascii_case(&self.format.ending()[1..])
                && number.bytes().all(|byte| byte.is_ascii_digit());
            is_own.then_some(number).filter(|number| !number.is_empty())
        });
        match (number, count) {
            (Some(number), Some(count)) => {
                number.len() == digits(count) && number.parse::<u16>().is_ok_and(|number| number < count)
            }
            (number, None) => number.is_some(),
            (None, _) => false,
        }
    }

    /// A file beside those of this animation, for which this is true.
    fn find(&self, files: &mut dyn Files, is_it: impl Fn(&str) -> bool) -> Result<Option<Line>, Trouble> {
        let first = self.path(0)?;
        let folder = first.as_str().trim_end_matches(|letter| letter != '/');
        let mut found = None;
        let listed = files.list(folder.trim_end_matches('/'), &mut |entry| {
            found = file_named(folder, entry.name, None).ok().filter(|path| !entry.is_folder && is_it(path.as_str()));
            found.is_none()
        });
        match listed {
            Err(Trouble::Gone) => Ok(None),
            listed => listed.map(|()| found),
        }
    }

    /// Without a yes, it stops at a file that is not of this picture, with [`Trouble::Taken`]. While not all of it is
    /// written, what was there before still is. A card that goes away as the files of an animation take their places
    /// leaves some of them under the names that they had until then.
    pub fn save(&self, files: &mut dyn Files, own: &mut Own, is_sure: bool) -> Result<(), Trouble> {
        let at = self.format as usize;
        let count = self.album.count();
        let Some(new) = self.own_files() else {
            let is_own = if self.frames == Frames::All { own.all[at].is_some() } else { own.has_one[at] };
            let over = if is_own || is_sure { Over::Itself } else { Over::Nothing };
            self.write(files, 0, self.path(0)?.as_str(), over)?;
            own.add(self.format, self.frames, count);
            return Ok(());
        };
        let before = own.all[at];
        // The folder of an animation is all of it. The other files are among those of other pictures.
        let is_folder = self.format == Format::Png;
        let is_own = |path: &str| before.is_some_and(|before| is_folder || self.is_frame(path, Some(before)));
        let is_in_the_way = |path: &str| self.is_frame(path, (!is_folder).then_some(new)) && !is_own(path);
        if !is_sure && self.find(files, is_in_the_way)?.is_some() {
            return Err(Trouble::Taken);
        }
        self.save_all(files, new + u16::from(is_folder))?;
        let is_old = |path: &str| {
            let is_of_picture = if is_folder { self.is_frame(path, None) } else { is_own(path) };
            is_of_picture && !self.is_frame(path, Some(new))
        };
        while let Some(old) = self.find(files, is_old)? {
            files.delete(old.as_str())?;
        }
        own.add(self.format, self.frames, count);
        Ok(())
    }

    /// They only take their places when all of them are written. Until then each has a name that no other file has.
    fn save_all(&self, files: &mut dyn Files, count: u16) -> Result<(), Trouble> {
        let number = (1..=99).find_map(|number| match self.write_new(files, count, number) {
            Err(Trouble::Taken) => None,
            written => Some(written.map(|()| number)),
        });
        let number = number.unwrap_or(Err(Trouble::Taken))?;
        for at in 0..count {
            let path = self.path(at)?;
            match files.delete(path.as_str()) {
                Ok(()) | Err(Trouble::Gone) => files.rename(self.new_path(at, number)?.as_str(), path.as_str())?,
                deleted => return deleted,
            }
        }
        Ok(())
    }

    /// What a file is called until all of them are written.
    fn new_path(&self, at: u16, number: u8) -> Result<Line, Trouble> {
        file_named(self.path(at)?.as_str(), Line::from_format(format_args!(".{number}")).as_str(), None)
    }

    /// All of them, or none.
    fn write_new(&self, files: &mut dyn Files, count: u16, number: u8) -> Result<(), Trouble> {
        for at in 0..count {
            let path = self.new_path(at, number)?;
            if let Err(trouble) = self.write(files, at, path.as_str(), Over::Nothing) {
                for at in 0..at {
                    // Why it could not be saved matters more than what stays there.
                    _ = files.delete(self.new_path(at, number)?.as_str());
                }
                return Err(trouble);
            }
        }
        Ok(())
    }

    /// Gives all that is typed for it, letter by letter, until `each` says that it is enough. XBM and BMX have no
    /// animations.
    pub fn type_out(&self, part: Part, each: &mut dyn FnMut(u8) -> bool) {
        let mut give = |mut letters: &mut dyn Iterator<Item = u8>| Iterator::all(&mut letters, &mut *each);
        let frame = if let Frames::One(at) = self.frames { at } else { 0 };
        let frame = self.album.frame(frame);
        match (part, self.format) {
            (Part::Name, _) => _ = give(&mut typed_name(self.title().as_str())),
            (Part::Picture, Format::C) => _ = give(&mut self.code().chain(*b"\n")),
            (Part::Picture, Format::Xbm) => _ = give(&mut xbm(frame, self.name).chain(*b"\n")),
            (Part::Picture, Format::Bmx) => _ = give(&mut typed(bmx(frame))),
            (Part::Picture, Format::Png) if self.frames == Frames::All => {
                let is_going = (0..self.album.count()).all(|at| give(&mut typed(png(self.album.frame(at)))));
                _ = is_going
                    && give(&mut typed_name(&SPEED[1..]))
                    && give(&mut number(self.album.rate).chain(*b"\n\n"));
            }
            (Part::Picture, Format::Png) => _ = give(&mut typed(png(frame))),
        }
    }
}

fn put(files: &mut dyn Files, path: &str, over: Over, mut bytes: impl Iterator<Item = u8>) -> Result<(), Trouble> {
    files.save(path, over, &mut |piece| piece.iter_mut().zip(&mut bytes).map(|(place, byte)| *place = byte).count())
}

/// Where the picture waits that was not saved as the app closed. There is more than one only when the app was opened
/// with another file in the meantime.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Draft(u8);

impl Draft {
    fn all() -> impl Iterator<Item = Self> {
        (1..=9).map(Self)
    }

    pub fn path(self) -> Line {
        match self.0 {
            1 => Line::from_format(format_args!("Unsaved.c")),
            number => Line::from_format(format_args!("Unsaved {number}.c")),
        }
    }

    /// Whether this is what a save of it writes.
    pub fn is_at(self, target: &Target<'_>) -> bool {
        target.path(0).is_ok_and(|path| is_same_name(path.as_str(), self.path().as_str()))
    }

    /// The first one that is there, and the name of its picture.
    pub fn find(files: &mut dyn Files) -> Option<(Self, Line)> {
        Self::all().find_map(|draft| Some((draft, draft.name(files)?)))
    }

    /// The one that is this file, with the name of its picture.
    pub fn at(file: &str, files: &mut dyn Files) -> Option<(Self, Line)> {
        let draft = Self::all().find(|draft| is_same_name(draft.path().as_str(), file))?;
        Some((draft, draft.name(files)?))
    }

    /// None is also that a person made this file.
    fn name(self, files: &mut dyn Files) -> Option<Line> {
        let mut bytes = [0; MARK.len() + 256];
        let count = files.read(self.path().as_str(), 0, &mut bytes).ok()?;
        let line = bytes[..count].split(|byte| *byte == b'\n').next()?;
        let name = str::from_utf8(line.strip_prefix(MARK.as_bytes())?).ok()?;
        (!name.is_empty()).then(|| Line::from_format(format_args!("{name}")))
    }

    /// All of the picture goes to where it was, or to a new place when it has none.
    pub fn keep(before: Option<Self>, files: &mut dyn Files, album: &Album, name: &str) -> Result<Self, Trouble> {
        let mut write = |draft: Self, over| {
            let head = MARK.bytes().chain(name.bytes()).chain(*b"\n");
            put(files, draft.path().as_str(), over, head.chain(code(album, 0..album.count(), "Unsaved")))
        };
        if let Some(draft) = before {
            return write(draft, Over::Itself).map(|()| draft);
        }
        for draft in Self::all() {
            match write(draft, Over::Nothing) {
                Err(Trouble::Taken) => {}
                written => return written.map(|()| draft),
            }
        }
        Err(Trouble::Full)
    }
}

/// How a draft says the name of its picture, which C code does not mind.
const MARK: &str = "// Not saved yet: ";
