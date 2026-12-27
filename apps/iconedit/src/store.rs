// SPDX-License-Identifier: GPL-3.0-only

//! Which files a picture becomes, on the card and on a computer, and how they get there without a loss.

use core::fmt::{self, Write as _};

use oxiflipper_design::{Line, cut, is_same_name};
use oxiflipper_kit::{Files, Over, Trouble, file_named};

use crate::{
    album::Album,
    write::{Made, digits, made, type_bytes},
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
#[derive(Clone, Copy)]
pub struct Own {
    has_one: [bool; Format::ALL.len()],
    /// How many frames there are.
    all: [Option<u16>; Format::ALL.len()],
}

impl Own {
    pub const NONE: Self = Self { has_one: [false; Format::ALL.len()], all: [None; Format::ALL.len()] };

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
        match self.format {
            Format::Png => whole(format_args!("{place}{name}/A_{name}")),
            _ => whole(format_args!("{place}{name}")),
        }
    }

    fn path(&self, at: u16) -> Result<Line, Trouble> {
        let (Self { place, name, .. }, ending) = (self, self.format.ending());
        let Some(count) = self.own_files() else { return whole(format_args!("{place}{name}{ending}")) };
        if at == count {
            return whole(format_args!("{place}{name}{SPEED}"));
        }
        let digits = digits(count);
        let mut path = self.stem()?;
        write!(path, "_{at:0digits$}{ending}").map_err(|_| Trouble::BadName)?;
        Ok(path)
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
        if self.frames == Frames::All && at == self.album.count() {
            return put(files, path, over, &mut self.speed().as_str().bytes());
        }
        let name;
        let name = match self.own_files() {
            Some(count) => {
                let digits = digits(count);
                name = Line::from_format(format_args!("{}_{at:0digits$}", self.name));
                name.as_str()
            }
            None => self.name,
        };
        put(files, path, over, &mut self.made(at, name))
    }

    /// What the file with this number has in it.
    fn made(&self, at: u16, name: &str) -> Made<'_> {
        let frames = match self.frames {
            Frames::All if self.format == Format::C => 0..self.album.count(),
            Frames::All => at..at + 1,
            Frames::One(at) => at..at + 1,
        };
        made(self.format, self.album, frames, name)
    }

    fn speed(&self) -> Line {
        Line::from_format(format_args!("{}", self.album.rate))
    }

    /// Whether this name, after its [`Target::stem`], is one of `count` files. `None` for the count takes a frame of any
    /// animation.
    fn is_frame(&self, stem: &str, path: &str, count: Option<u16>) -> bool {
        let number = path.split_at_checked(stem.len()).and_then(|(start, end)| {
            let (number, ending) = end.strip_prefix('_')?.rsplit_once('.')?;
            let is_own = start.eq_ignore_ascii_case(stem)
                && ending.eq_ignore_ascii_case(cut(self.format.ending(), 1..))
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
    fn find(&self, files: &mut dyn Files, is_it: &dyn Fn(&str) -> bool) -> Result<Option<Line>, Trouble> {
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
        let (before, stem) = (own.all[at], self.stem()?);
        let is_frame = |path: &str, count| self.is_frame(stem.as_str(), path, count);
        // The folder of an animation is all of it. The other files are among those of other pictures.
        let is_folder = self.format == Format::Png;
        let is_own = |path: &str| before.is_some_and(|before| is_folder || is_frame(path, Some(before)));
        let is_in_the_way = |path: &str| is_frame(path, (!is_folder).then_some(new)) && !is_own(path);
        if !is_sure && self.find(files, &is_in_the_way)?.is_some() {
            return Err(Trouble::Taken);
        }
        self.save_all(files, new + u16::from(is_folder))?;
        let is_old = |path: &str| {
            let is_of_picture = if is_folder { is_frame(path, None) } else { is_own(path) };
            is_of_picture && !is_frame(path, Some(new))
        };
        while let Some(old) = self.find(files, &is_old)? {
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
        let mut path = self.path(at)?;
        write!(path, ".{number}").map_err(|_| Trouble::BadName)?;
        Ok(path)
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
    pub fn type_out(&self, part: Part, each: &mut dyn FnMut(char) -> bool) {
        if part == Part::Name {
            _ = self.title().as_str().chars().chain(['\n', '\n']).all(each);
            return;
        }
        let each = &mut *each;
        _ = match self.format {
            Format::C | Format::Xbm => self.made(0, self.name).map(char::from).all(&mut *each) && each('\n'),
            Format::Bmx => type_bytes(self.made(0, self.name), each),
            Format::Png => {
                // One of them, or all and how fast they go.
                let count = if self.frames == Frames::All { self.album.count() } else { 1 };
                (0..count).all(|at| type_bytes(self.made(at, self.name), &mut *each))
                    && (self.frames != Frames::All
                        || cut(SPEED, 1..).chars().chain(['\n', '\n']).all(&mut *each)
                            && self.speed().as_str().chars().chain(['\n', '\n']).all(each))
            }
        };
    }
}

/// One that is too long is refused, because cut short it would be another file.
fn whole(name: fmt::Arguments<'_>) -> Result<Line, Trouble> {
    let mut line = Line::default();
    line.write_fmt(name).map_err(|_| Trouble::BadName)?;
    Ok(line)
}

fn put(
    files: &mut dyn Files,
    path: &str,
    over: Over,
    bytes: &mut dyn Iterator<Item = u8>,
) -> Result<(), Trouble> {
    files.save(path, over, &mut |piece| piece.iter_mut().zip(&mut *bytes).map(|(place, byte)| *place = byte).count())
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
            let mut picture = made(Format::C, album, 0..album.count(), name).marked(MARK);
            put(files, draft.path().as_str(), over, &mut picture)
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
