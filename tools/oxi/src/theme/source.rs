// SPDX-License-Identifier: GPL-3.0-only

//! Turns the pictures and the letters of a person into the files of a theme. It takes what upstream's `asset_packer.py`
//! takes, and a theme that is one already comes out as it was.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::Path,
};

use oxiflipper_area_look::Why;
use oxiflipper_client::Error;
use oxiflipper_files::{Part, parts};
use oxiflipper_packs::{AnimationReader, Frame, ManifestReader, Moving, Size, Spelling};

use super::{Content, LeftOut, Reason, letters, picture::Picture};

/// The three folders of a theme.
pub const PARTS: [&str; 3] = ["Anims", "Icons", "Fonts"];

/// Files by their names. What starts with a dot is of the computer, and nobody asked for it.
type Files = BTreeMap<String, Vec<u8>>;

#[derive(Default)]
pub struct Packed {
    pub content: Content,
    pub left_out: Vec<LeftOut>,
}

pub fn pack(theme: &Path) -> Result<Packed, Error> {
    let mut packed = Packed::default();
    packed.animations(&theme.join("Anims"))?;
    for group in folders(&theme.join("Icons"))? {
        let folder = theme.join("Icons").join(&group);
        packed.icons(&format!("Icons/{group}"), files(&folder)?);
        for icon in folders(&folder)? {
            packed.moving(&format!("Icons/{group}/{icon}"), &files(&folder.join(&icon))?);
        }
    }
    packed.letters(files(&theme.join("Fonts"))?);
    Ok(packed)
}

/// The files of a theme as they are, or none when something in it is still to be packed.
pub fn as_it_is(theme: &Path) -> Result<Option<Content>, Error> {
    let mut content = Content::new();
    for part in PARTS {
        let mut left = vec![part.to_owned()];
        while let Some(folder) = left.pop() {
            let here = theme.join(&folder);
            left.extend(folders(&here)?.iter().map(|name| format!("{folder}/{name}")));
            for (name, bytes) in files(&here)? {
                let is_source = matches!(split(&name), (_, "png" | "c")) || name == "frame_rate";
                if is_source {
                    return Ok(None);
                }
                content.insert(format!("{folder}/{name}"), bytes);
            }
        }
    }
    Ok(Some(content))
}

impl Packed {
    fn leave_out(&mut self, file: &str, why: impl Into<Reason>) {
        self.left_out.push(LeftOut { file: file.to_owned(), why: why.into() });
    }

    /// Only those of the list, because no other one can play. Without a list all of them, and the device says that it is
    /// missing.
    fn animations(&mut self, folder: &Path) -> Result<(), Error> {
        let list = files(folder)?.remove("manifest.txt");
        let listed = list.as_deref().map(names);
        for name in folders(folder)? {
            let path = format!("Anims/{name}");
            if listed.as_ref().is_some_and(|listed| !listed.contains(&name)) {
                self.leave_out(&path, Reason::NotListed);
                continue;
            }
            self.animation(&path, files(&folder.join(&name))?);
        }
        if let Some(list) = list {
            self.content.insert("Anims/manifest.txt".into(), with_plain_lines(&list));
        }
        Ok(())
    }

    fn animation(&mut self, folder: &str, mut files: Files) {
        let Some(meta) = files.remove("meta.txt") else {
            return self.leave_out(&format!("{folder}/meta.txt"), Why::Missing);
        };
        let size = size(&meta);
        for (name, bytes) in &files {
            let (stem, kind) = split(name);
            let Some(number) = stem.strip_prefix("frame_").and_then(|number| number.parse().ok()) else { continue };
            let path = format!("{folder}/{name}");
            let file = match kind {
                "png" => match Picture::of_png(bytes) {
                    Ok(picture) if size.is_some_and(|size| size != picture.size) => Err(Why::WrongSize),
                    picture => picture.map(|picture| picture.file),
                },
                "bm" if !has_png(&files, stem) => Ok(bytes.clone()),
                _ => continue,
            };
            self.add(format!("{folder}/{}", Frame { number, spelling: Spelling::Short }), &path, file);
        }
        self.content.insert(format!("{folder}/meta.txt"), with_plain_lines(&meta));
    }

    fn icons(&mut self, folder: &str, files: Files) {
        for (name, bytes) in &files {
            let (stem, kind) = split(name);
            let file = match kind {
                "png" => Picture::of_png(bytes).map(|Picture { size, file }| {
                    let size = [size.width(), size.height()].map(|side| u32::from(side).to_le_bytes());
                    [size.as_flattened(), &file].concat()
                }),
                "bmx" if !has_png(&files, stem) => Ok(bytes.clone()),
                _ => continue,
            };
            self.add(format!("{folder}/{stem}.bmx"), &format!("{folder}/{name}"), file);
        }
    }

    /// The pictures are in the order of their numbers, and get new ones.
    fn moving(&mut self, folder: &str, files: &Files) {
        let rate = files.get("frame_rate");
        if rate.is_none() && !files.contains_key("meta") {
            return self.leave_out(&format!("{folder}/frame_rate"), Why::Missing);
        }
        let mut pictures: Vec<_> = files
            .iter()
            .map(|(name, bytes)| (name, split(name), bytes))
            .filter(|(_, (stem, kind), _)| *kind == "png" || *kind == "bm" && !has_png(files, stem))
            .collect();
        pictures.sort_by_key(|(name, (stem, _), _)| (number_of(stem), *name));
        let mut size = None;
        for (number, (name, (_, kind), bytes)) in pictures.iter().enumerate() {
            let path = format!("{folder}/{name}");
            let Ok(number) = u8::try_from(number) else { return self.leave_out(&path, Why::TooBig) };
            let file = match *kind {
                "png" => Picture::of_png(bytes).and_then(|picture| {
                    let is_same = *size.get_or_insert(picture.size) == picture.size;
                    if is_same { Ok(picture.file) } else { Err(Why::WrongSize) }
                }),
                _ => Ok(bytes.to_vec()),
            };
            self.add(format!("{folder}/{}", Frame { number, spelling: Spelling::TwoDigits }), &path, file);
        }
        let meta = match (rate, size) {
            (Some(rate), Some(size)) => {
                let Some(per_second) = str::from_utf8(rate).ok().and_then(|rate| rate.trim().parse::<u8>().ok()) else {
                    return self.leave_out(&format!("{folder}/frame_rate"), Why::Damaged);
                };
                let count = pictures.len() as u32;
                let numbers = [size.width().into(), size.height().into(), per_second.into(), count];
                let meta: [u8; Moving::BYTES] =
                    numbers.map(u32::to_le_bytes).as_flattened().try_into().unwrap_or_default();
                Some(meta.to_vec())
            }
            _ => files.get("meta").cloned(),
        };
        if let Some(meta) = meta {
            self.content.insert(format!("{folder}/meta"), meta);
        }
    }

    fn letters(&mut self, files: Files) {
        for (name, bytes) in &files {
            let (stem, kind) = split(name);
            let file = match kind {
                "c" => letters::of_c(bytes).ok_or(Why::NotAFont),
                "u8f" if !files.contains_key(&format!("{stem}.c")) => Ok(bytes.clone()),
                _ => continue,
            };
            self.add(format!("Fonts/{stem}.u8f"), &format!("Fonts/{name}"), file);
        }
    }

    fn add(&mut self, to: String, from: &str, file: Result<Vec<u8>, Why>) {
        match file {
            Ok(bytes) => {
                self.content.insert(to, bytes);
            }
            Err(why) => self.leave_out(from, why),
        }
    }
}

fn split(name: &str) -> (&str, &str) {
    name.rsplit_once('.').unwrap_or((name, ""))
}

/// The picture of the person comes before what was made of it once.
fn has_png(files: &Files, stem: &str) -> bool {
    files.contains_key(&format!("{stem}.png"))
}

/// The number at the end: 10 for "frame_10".
fn number_of(stem: &str) -> Option<u32> {
    let start = stem.trim_end_matches(|letter: char| letter.is_ascii_digit()).len();
    stem[start..].parse().ok()
}

/// As upstream has them.
fn with_plain_lines(text: &[u8]) -> Vec<u8> {
    let mut plain = Vec::with_capacity(text.len());
    for (at, byte) in text.iter().enumerate() {
        if *byte != b'\r' || text.get(at + 1) != Some(&b'\n') {
            plain.push(*byte);
        }
    }
    plain
}

/// The animations of a list. An entry that is wrong is for the device to say.
fn names(list: &[u8]) -> BTreeSet<String> {
    let (mut names, mut reader) = (BTreeSet::new(), ManifestReader::new());
    each(list, |part| {
        if let Ok(Some(entry)) = reader.read(part) {
            names.insert(entry.name.to_owned());
        }
    });
    names
}

fn size(meta: &[u8]) -> Option<Size> {
    let mut reader = AnimationReader::new();
    // Nothing is lost: the device reads it again, and says what is wrong.
    each(meta, |part| {
        let _ = reader.read(part);
    });
    reader.finish().ok().map(|animation| animation.size)
}

fn each(text: &[u8], mut each: impl FnMut(&Part<'_>)) {
    let Ok(()) = parts(text, |part| {
        each(&part);
        Ok::<_, std::convert::Infallible>(())
    });
}

/// The names of the files or of the folders in a folder, and none when it is not there.
fn listed(folder: &Path, are_folders: bool) -> Result<Vec<String>, Error> {
    let here = |why| Error::Here { path: folder.to_owned(), why };
    let entries = match fs::read_dir(folder) {
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries.map_err(here)?,
    };
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.map_err(here)?;
        // A link counts as what it leads to.
        let is_folder = fs::metadata(entry.path()).map_err(here)?.is_dir();
        if let Ok(name) = entry.file_name().into_string()
            && !name.starts_with('.')
            && is_folder == are_folders
        {
            names.push(name);
        }
    }
    names.sort_unstable();
    Ok(names)
}

pub fn folders(folder: &Path) -> Result<Vec<String>, Error> {
    listed(folder, true)
}

fn files(folder: &Path) -> Result<Files, Error> {
    let read = |name: String| {
        let path = folder.join(&name);
        // An ending in capital letters is the same one.
        let name = match name.rsplit_once('.') {
            Some((stem, kind)) => format!("{stem}.{}", kind.to_ascii_lowercase()),
            None => name,
        };
        fs::read(&path).map(|bytes| (name, bytes)).map_err(|why| Error::Here { path, why })
    };
    listed(folder, false)?.into_iter().map(read).collect()
}
