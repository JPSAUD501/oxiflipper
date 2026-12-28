// SPDX-License-Identifier: GPL-3.0-only

//! The folder of whoever draws a theme, and what becomes of it. It takes what Momentum's packer takes, and a theme that is
//! packed already comes out as it was. Nothing here writes.

use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

use oxiflipper_files::parts;
use oxiflipper_packs::{AnimationReader, Entry, Form, Letters, Size, TOGETHER, Together, UPRIGHT, is_name};

use crate::{
    Error, Kind, letters,
    picture::{Picture, Unreadable},
    problem::Problems,
};

/// The three folders of a theme.
const PARTS: [&str; 3] = ["Anims", "Icons", "Fonts"];
/// Momentum lists a theme with a longer name, and does not find it when it is chosen.
const LONGEST_THERE: usize = 31;
/// The name of a picture of an animation, before its number.
const FRAME: &str = "frame_";

/// A folder with a theme in it, packed or still to be.
#[derive(Clone, Debug)]
pub struct Theme {
    pub name: String,
    /// The whole path, without links.
    pub folder: PathBuf,
}

/// A theme in memory, ready to be written.
#[derive(Default, Debug)]
pub struct Packed {
    pub(crate) name: String,
    /// By their paths, from the folder of the theme on.
    pub files: BTreeMap<String, File>,
    /// The pictures that are together in one of these files, by the paths that they would have alone.
    pub(crate) inside: BTreeMap<String, File>,
    pub(crate) problems: Problems,
}

#[derive(Clone, Debug)]
pub struct File {
    pub bytes: Vec<u8>,
    /// The file of the person that it was made from, by its path in their theme.
    pub from: String,
}

/// The theme in a folder, or all themes in it when it has several.
pub fn find(folder: &Path) -> Result<Vec<Theme>, Error> {
    // "." has no name, and the theme has that of its folder.
    let folder = &folder.canonicalize().map_err(Error::at(folder))?;
    let found = if is_theme(folder)? {
        vec![folder.clone()]
    } else {
        let mut found = Vec::new();
        for name in Listed::of(folder)?.folders {
            let inside = folder.join(name);
            if is_theme(&inside)? {
                found.push(inside);
            }
        }
        found
    };
    if found.is_empty() {
        return Err(Error::new(
            folder,
            "there is no theme in it. A theme is a folder with Anims, Icons or Fonts in it",
        ));
    }
    let theme = |folder: PathBuf| {
        let name = folder.file_name().and_then(|name| name.to_str()).unwrap_or_default().to_owned();
        if !is_name(&name) || !is_on_card(&name) {
            const WHY: &str = "a Flipper cannot have a theme with this name. Give the folder one with at most 64 plain \
                               letters, and without a dot at the start";
            return Err(Error::new(&folder, WHY));
        }
        Ok(Theme { name, folder })
    };
    found.into_iter().map(theme).collect()
}

fn is_theme(folder: &Path) -> Result<bool, Error> {
    let folders = Listed::of(folder)?.folders;
    Ok(folders.iter().any(|name| PARTS.iter().any(|part| part.eq_ignore_ascii_case(name))))
}

/// Whether a card can have a file or a folder with this name.
fn is_on_card(name: &str) -> bool {
    let is_plain = |letter: char| !letter.is_control() && !"\\/:*?\"<>|".contains(letter);
    name.chars().all(is_plain) && !name.ends_with(['.', ' ']) && name.len() <= 255
}

impl Theme {
    /// Turns all of it into the files of a theme, as Momentum's packer does, so that it works in both firmwares. What is
    /// wrong with one file hides nothing of the others, and only a folder that cannot be read is an error.
    pub fn pack(&self) -> Result<Packed, Error> {
        self.pack_as(Across::Each)
    }

    /// The same for our firmware alone: the pictures of an animation are all in one file, so a card does not get thousands.
    pub fn pack_together(&self) -> Result<Packed, Error> {
        self.pack_as(Across::Together)
    }

    fn pack_as(&self, across: Across) -> Result<Packed, Error> {
        let packed = Packed { name: self.name.clone(), ..Packed::default() };
        let mut packing = Packing { folder: &self.folder, across, packed };
        for name in Listed::of(&self.folder)?.folders {
            if let Some(part) = PARTS.iter().find(|part| part.eq_ignore_ascii_case(&name) && **part != name) {
                packing.says(Kind::Wrong, &name, format!("it is not looked at. Call the folder {part}"));
            }
        }
        packing.animations()?;
        packing.icons()?;
        packing.letters()?;
        let mut packed = packing.packed;
        if packed.files.is_empty() {
            packed.problems.add(Kind::Stops, "", "there is nothing in it to pack");
        }
        packed.check_names();
        Ok(packed)
    }
}

impl Packed {
    /// What the names of the files are on a card, where capital letters are no different.
    fn check_names(&mut self) {
        if self.name.len() > LONGEST_THERE {
            let says =
                format!("its name has more than {LONGEST_THERE} letters, and Momentum does not open such a theme");
            self.problems.add(Kind::Note, "", says);
        }
        let mut seen: BTreeMap<String, &str> = BTreeMap::new();
        for (path, File { from, .. }) in &self.files {
            if !path.split('/').all(is_on_card) {
                const WHY: &str = "a card cannot have a file with this name. Leave out \\ : * ? \" < > | and a dot or a \
                                   space at the end";
                self.problems.add(Kind::Wrong, from, WHY);
            }
            if let Some(other) = seen.insert(path.to_lowercase(), from) {
                self.problems.add(
                    Kind::Wrong,
                    from,
                    format!("on a card it has the same name as {other}. Change one of them"),
                );
            }
        }
    }

    pub(crate) fn bytes(&self) -> usize {
        self.files.values().map(|file| file.bytes.len()).sum()
    }
}

/// Where the pictures for the display held across go.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Across {
    /// To a file for each, because Momentum opens nothing else.
    Each,
    Together,
}

struct Packing<'a> {
    folder: &'a Path,
    across: Across,
    packed: Packed,
}

impl Packing<'_> {
    fn says(&mut self, kind: Kind, file: &str, says: impl Into<String>) {
        self.packed.problems.add(kind, file, says);
    }

    fn add(&mut self, path: String, from: &str, bytes: Vec<u8>) {
        self.packed.files.insert(path, File { bytes, from: from.to_owned() });
    }

    /// There is nothing in a folder that is not there.
    fn list(&self, path: &str) -> Result<Listed, Error> {
        Listed::of(&self.folder.join(path))
    }

    fn read(&self, path: &str) -> Result<Vec<u8>, Error> {
        let file = self.folder.join(path);
        fs::read(&file).map_err(Error::at(&file))
    }

    /// Says what is wrong with a picture, and gives none that cannot be read.
    fn picture(&mut self, from: &str) -> Result<Option<Picture>, Error> {
        let picture = match Picture::read(&self.read(from)?) {
            Ok(picture) => picture,
            Err(why) => {
                self.says(
                    Kind::Stops,
                    from,
                    match why {
                        Unreadable::Damaged => "it is no PNG that can be read. Save it again as a PNG",
                        Unreadable::TooLarge => "it is far too large. The display has 128 by 64 dots",
                    },
                );
                return Ok(None);
            }
        };
        if picture.has_dark_glass {
            const WHY: &str = "what is transparent in it comes out dark, by the color that is under it. If it should be \
                               light, put white behind the picture";
            self.says(Kind::Note, from, WHY);
        }
        if picture.has_grays {
            const WHY: &str = "it has other colors than black and white. They become a pattern of dots";
            self.says(Kind::Note, from, WHY);
        }
        Ok(Some(picture))
    }

    /// Only those of the list, because no other one can play.
    fn animations(&mut self) -> Result<(), Error> {
        const LIST: &str = "Anims/manifest.txt";
        let Listed { files, folders } = self.list("Anims")?;
        if !files.iter().any(|name| name == "manifest.txt") {
            if !folders.is_empty() {
                self.says(Kind::Wrong, LIST, "it is missing, so no animation is packed. It says which ones there are");
            }
            return Ok(());
        }
        let list = with_plain_lines(&self.read(LIST)?);
        let names = names(&list);
        self.add(LIST.into(), LIST, list);
        for name in &names {
            if name.split('/').any(|part| part == ".." || part == "." || part.is_empty()) {
                self.says(Kind::Wrong, LIST, format!("\"{name}\" cannot be the name of an animation"));
                continue;
            }
            let folder = format!("Anims/{name}");
            self.animation(&folder, Form::Wide)?;
            self.animation(&format!("{folder}/{UPRIGHT}"), Form::Upright)?;
        }
        for folder in folders {
            if !names.iter().any(|name| name.split('/').next() == Some(&folder)) {
                const WHY: &str = "manifest.txt does not name it, so it would never play, and it is not packed";
                self.says(Kind::Note, &format!("Anims/{folder}"), WHY);
            }
        }
        Ok(())
    }

    /// The list can name one that is not there. That is for the device to say.
    fn animation(&mut self, folder: &str, form: Form) -> Result<(), Error> {
        let files = self.list(folder)?.files;
        if !files.iter().any(|name| name == "meta.txt") {
            return Ok(());
        }
        let from = format!("{folder}/meta.txt");
        let meta = with_plain_lines(&self.read(&from)?);
        let size = size(&meta, form);
        self.add(from.clone(), &from, meta);
        for Source { name, stem, is_png } in sources(&files, "bm") {
            let Some(number) = stem.strip_prefix(FRAME) else { continue };
            // The device asks for "frame_1.bm", and a person who draws also writes "frame_01.png".
            let stem = match number.parse::<u8>() {
                Ok(number) => format!("{FRAME}{number}"),
                Err(_) => stem.to_owned(),
            };
            let (from, to) = (format!("{folder}/{name}"), format!("{folder}/{stem}.bm"));
            if self.packed.files.contains_key(&to) || self.packed.inside.contains_key(&to) {
                self.says(Kind::Wrong, &from, format!("there is another picture for {stem}. Take one of them out"));
                continue;
            }
            let bytes = if is_png {
                let Some(picture) = self.picture(&from)? else { continue };
                if let Some(size) = size
                    && (u32::from(size.width()), u32::from(size.height())) != (picture.width, picture.height)
                {
                    let (width, height) = (size.width(), size.height());
                    let Picture { width: own_width, height: own_height, .. } = picture;
                    let says = format!(
                        "it has {own_width} by {own_height} dots, and meta.txt says {width} by {height}. Both have to be \
                         the same"
                    );
                    self.says(Kind::Wrong, &from, says);
                }
                picture.as_bm()
            } else {
                self.read(&from)?
            };
            match (form, self.across) {
                (Form::Wide, Across::Each) => self.add(to, &from, bytes),
                _ => _ = self.packed.inside.insert(to, File { bytes, from }),
            }
        }
        self.together(folder, &files)
    }

    /// Puts the pictures of an animation that go together into one file. A theme that is packed already can have it.
    fn together(&mut self, folder: &str, files: &[String]) -> Result<(), Error> {
        let path = format!("{folder}/{TOGETHER}");
        let (mut places, mut pictures) = (Vec::with_capacity(Together::PLACES), Vec::new());
        for number in 0..=u8::MAX {
            let picture = self.packed.inside.get(&format!("{folder}/{FRAME}{number}.bm"));
            let place = picture.map_or(0, |_| Together::PLACES + pictures.len());
            places.extend((place as u32).to_le_bytes());
            pictures.extend(picture.iter().flat_map(|picture| &picture.bytes));
        }
        if !pictures.is_empty() {
            self.add(path, folder, [places, pictures].concat());
        } else if files.iter().any(|name| name == TOGETHER) {
            let bytes = self.read(&path)?;
            self.add(path.clone(), &path, bytes);
        }
        Ok(())
    }

    fn icons(&mut self) -> Result<(), Error> {
        let Listed { files, folders } = self.list("Icons")?;
        for Source { name, .. } in sources(&files, "bmx") {
            const WHY: &str =
                "it is in no folder of Icons, so it is not packed. An icon is in one, as Icons/Archive/dir_10px.png";
            self.says(Kind::Wrong, &format!("Icons/{name}"), WHY);
        }
        for group in folders {
            let group = format!("Icons/{group}");
            let Listed { files, folders } = self.list(&group)?;
            for Source { name, stem, is_png } in sources(&files, "bmx") {
                let from = format!("{group}/{name}");
                let bytes = if is_png {
                    let Some(picture) = self.picture(&from)? else { continue };
                    picture.as_bmx()
                } else {
                    self.read(&from)?
                };
                self.add(format!("{group}/{stem}.bmx"), &from, bytes);
            }
            for icon in folders {
                self.moving(&format!("{group}/{icon}"))?;
            }
        }
        Ok(())
    }

    /// An icon that moves. Its pictures get new numbers.
    fn moving(&mut self, folder: &str) -> Result<(), Error> {
        let files = self.list(folder)?.files;
        let has = |wanted: &str| files.iter().any(|name| name == wanted);
        let mut pictures = sources(&files, "bm");
        if !has("frame_rate") && !has("meta") {
            if !pictures.is_empty() {
                const WHY: &str = "it has no file frame_rate, so it is not packed. Put one there with a number in it: how \
                                   many pictures show in a second";
                self.says(Kind::Wrong, folder, WHY);
            }
            return Ok(());
        }
        let by_name: Vec<_> = pictures.iter().map(|source| source.name).collect();
        pictures.sort_by(|one, other| by_number(one.stem, other.stem));
        if pictures.iter().map(|source| source.name).ne(by_name) {
            const WHY: &str = "its pictures go by their numbers, 2 before 10. Momentum's packer has 10 before 2, unless they \
                               are written 02 and 10";
            self.says(Kind::Note, folder, WHY);
        }

        let mut size = None;
        for (at, Source { name, is_png, .. }) in pictures.iter().enumerate() {
            let from = format!("{folder}/{name}");
            let bytes = if *is_png {
                let Some(picture) = self.picture(&from)? else { continue };
                let own = (picture.width, picture.height);
                let (width, height) = *size.get_or_insert(own);
                if own != (width, height) {
                    let says = format!(
                        "it has {} by {} dots, and the first picture of the icon {width} by {height}. All need the same size",
                        own.0, own.1
                    );
                    self.says(Kind::Wrong, &from, says);
                }
                picture.as_bm()
            } else {
                self.read(&from)?
            };
            self.add(format!("{folder}/{FRAME}{at:02}.bm"), &from, bytes);
        }

        if has("meta") {
            let from = format!("{folder}/meta");
            let meta = self.read(&from)?;
            self.add(from.clone(), &from, meta);
        }
        if has("frame_rate") {
            let from = format!("{folder}/frame_rate");
            let rate = self.read(&from)?;
            let rate = str::from_utf8(&rate).ok().and_then(|rate| rate.trim().parse::<u32>().ok());
            match (rate, size) {
                (None, _) => {
                    self.says(
                        Kind::Stops,
                        &from,
                        "it has to have one whole number: how many pictures show in a second",
                    );
                }
                (Some(rate), Some((width, height))) => {
                    let numbers = [width, height, rate, pictures.len() as u32];
                    self.add(format!("{folder}/meta"), &from, numbers.map(u32::to_le_bytes).concat());
                }
                // A .bm does not say its size, so nobody can write the file that says all of it.
                (Some(_), None) => {}
            }
        }
        Ok(())
    }

    fn letters(&mut self) -> Result<(), Error> {
        let files = self.list("Fonts")?.files;
        let has_code = |stem: &str| files.iter().any(|name| ending(name, "c") == Some(stem));
        for name in &files {
            let from = format!("Fonts/{name}");
            let (stem, bytes) = if let Some(stem) = ending(name, "c") {
                match letters::of_c(&self.read(&from)?) {
                    Ok(font) => (stem, font),
                    Err(why) => {
                        self.says(
                            Kind::Stops,
                            &from,
                            format!("{why}. Make it again with bdfconv, the program of u8g2"),
                        );
                        continue;
                    }
                }
            } else if let Some(stem) = ending(name, "u8f").filter(|stem| !has_code(stem)) {
                (stem, self.read(&from)?)
            } else {
                continue;
            };
            if !Letters::ALL.iter().any(|letters| letters.file() == stem) {
                let names = Letters::ALL.map(Letters::file).join(", ");
                self.says(
                    Kind::Note,
                    &from,
                    format!("no screen asks for letters with this name. The names are {names}"),
                );
            }
            self.add(format!("Fonts/{stem}.u8f"), &from, bytes);
        }
        Ok(())
    }
}

/// A picture of the person: a PNG, or one that is packed already.
struct Source<'a> {
    name: &'a str,
    stem: &'a str,
    is_png: bool,
}

/// The pictures among some files. A PNG comes before what was made of it once.
fn sources<'a>(files: &'a [String], packed: &str) -> Vec<Source<'a>> {
    let has_png = |stem: &str| files.iter().any(|name| ending(name, "png") == Some(stem));
    let source = |name: &'a String| match (ending(name, "png"), ending(name, packed)) {
        (Some(stem), _) => Some(Source { name, stem, is_png: true }),
        (None, Some(stem)) if !has_png(stem) => Some(Source { name, stem, is_png: false }),
        _ => None,
    };
    files.iter().filter_map(source).collect()
}

/// What comes before this ending, in capital letters or not.
fn ending<'a>(name: &'a str, kind: &str) -> Option<&'a str> {
    name.rsplit_once('.').filter(|(stem, own)| !stem.is_empty() && own.eq_ignore_ascii_case(kind)).map(|(stem, _)| stem)
}

/// "frame_2" comes before "frame_10".
fn by_number(one: &str, other: &str) -> Ordering {
    let split = |stem: &str| {
        let start = stem.trim_end_matches(|letter: char| letter.is_ascii_digit()).len();
        (stem[..start].to_owned(), stem[start..].parse::<u64>().ok(), stem.to_owned())
    };
    split(one).cmp(&split(other))
}

/// As Momentum has the lines of a text file.
fn with_plain_lines(text: &[u8]) -> Vec<u8> {
    let mut plain = Vec::with_capacity(text.len());
    for (at, byte) in text.iter().enumerate() {
        if *byte != b'\r' || text.get(at + 1) != Some(&b'\n') {
            plain.push(*byte);
        }
    }
    plain
}

/// The animations of a list, as Momentum's packer reads them. What is wrong with an entry is for the device to say.
fn names(list: &[u8]) -> BTreeSet<String> {
    let list = String::from_utf8_lossy(list);
    let names = list.lines().filter_map(|line| line.split_once("Name: "));
    names.map(|(_, name)| name.trim().replace('\\', "/")).filter(|name| name.len() <= Entry::LONGEST_NAME).collect()
}

fn size(meta: &[u8], form: Form) -> Option<Size> {
    let mut reader = AnimationReader::of(form);
    let Ok(()) = parts(meta, |part| {
        // The device reads it again, and says what is wrong.
        let _ = reader.read(&part);
        Ok::<_, std::convert::Infallible>(())
    });
    reader.finish().ok().map(|animation| animation.size)
}

/// The names in a folder, in order. What starts with a dot is of the computer, and nobody asked for it.
#[derive(Default)]
struct Listed {
    files: Vec<String>,
    folders: Vec<String>,
}

impl Listed {
    /// Nothing when it is not there.
    fn of(folder: &Path) -> Result<Self, Error> {
        let here = |why| Error { path: folder.to_owned(), why };
        let entries = match fs::read_dir(folder) {
            Err(why) if matches!(why.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => {
                return Ok(Self::default());
            }
            entries => entries.map_err(here)?,
        };
        let mut listed = Self::default();
        for entry in entries {
            let entry = entry.map_err(here)?;
            let name = entry.file_name().into_string();
            let name = name.map_err(|_| Error::new(&entry.path(), "its name is no text. Give it another one"))?;
            if name.starts_with('.') {
                continue;
            }
            // A link counts as what it leads to.
            let is_folder = fs::metadata(entry.path()).map_err(Error::at(&entry.path()))?.is_dir();
            if is_folder { &mut listed.folders } else { &mut listed.files }.push(name);
        }
        listed.files.sort_unstable();
        listed.folders.sort_unstable();
        Ok(listed)
    }
}
