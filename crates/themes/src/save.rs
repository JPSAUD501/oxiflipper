// SPDX-License-Identifier: GPL-3.0-only

//! Where themes go. A folder that this did not make, or that somebody changed after it did, is not touched unless the person
//! says so, and the files that a theme is made from never are.

use std::{
    collections::BTreeMap,
    env,
    ffi::OsStr,
    fmt::Write as _,
    fs, io,
    path::{Component, Path, PathBuf},
};

use oxiflipper_hash::Sha256;

use crate::{Error, Packed, Theme, source};

/// The name of the folder of themes on the card, and so of the one that they are made in.
const FOLDER: &str = "asset_packs";
/// In that folder: a line for each theme that this made, with a digest of its files.
const RECORD: &str = ".oxi-packed";
/// What the systems of computers and the device put in a folder that is not theirs.
const NOT_THEIRS: [&str; 4] = [oxiflipper_area_look::PREPARED, ".DS_Store", "Thumbs.db", "desktop.ini"];

/// What is about to be written.
#[derive(Debug)]
pub struct Plan {
    /// The folder that all of them go to.
    pub folder: PathBuf,
    pub themes: Vec<Planned>,
}

#[derive(Debug)]
pub struct Planned {
    pub theme: Theme,
    pub to: PathBuf,
    pub state: State,
}

/// What is there now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Nothing,
    /// The theme as this made it before.
    Ours,
    /// Anything else, and the person said that it may go.
    Theirs,
}

impl Plan {
    /// For all themes in `from`. Without `to` they go where Momentum's packer puts them: a folder `asset_packs` beside the
    /// theme, or in the folder with all of them. `is_over` lets them take the place of what is not ours.
    pub fn new(from: &Path, to: Option<&Path>, is_over: bool) -> Result<Self, Error> {
        let themes = source::find(from)?;
        let from = from.canonicalize().map_err(Error::at(from))?;
        let is_one = themes.iter().any(|theme| theme.folder == from);
        let beside = from.parent().filter(|_| is_one).unwrap_or(&from);
        let folder = whole(&to.map_or_else(|| beside.join(FOLDER), Path::to_owned))?;
        let record = Record::read(&folder)?;
        let mut planned = Vec::new();
        for theme in themes {
            let to = folder.join(&theme.name);
            if to.starts_with(&theme.folder) || theme.folder.starts_with(&to) {
                return Err(Error::new(
                    &to,
                    "this is the folder of your own files. Say another one for what is made of them",
                ));
            }
            let state = match digest(&to)? {
                None => State::Nothing,
                Some(digest) if record.0.get(&theme.name) == Some(&digest) => State::Ours,
                Some(_) if is_over => State::Theirs,
                Some(_) => {
                    const WHY: &str = "it is there already, and oxi did not make it or it changed since. Say another folder, \
                                       or that this one may go";
                    return Err(Error::new(&to, WHY));
                }
            };
            planned.push(Planned { theme, to, state });
        }
        Ok(Self { folder, themes: planned })
    }

    /// Writes a theme. What was there only goes when the new one is whole.
    pub fn save(&self, planned: &Planned, packed: &Packed) -> Result<(), Error> {
        let name = &planned.theme.name;
        // Only this makes such names, so what an end halfway left behind can go.
        let (new, old) = (self.folder.join(format!(".{name}.oxi-new")), self.folder.join(format!(".{name}.oxi-old")));
        remove(&new).map_err(Error::at(&new))?;
        remove(&old).map_err(Error::at(&old))?;
        for (path, file) in &packed.files {
            let path = new.join(path);
            let folder = path.parent().unwrap_or(&new);
            fs::create_dir_all(folder).map_err(Error::at(folder))?;
            fs::write(&path, &file.bytes).map_err(Error::at(&path))?;
        }
        fs::create_dir_all(&new).map_err(Error::at(&new))?;
        let digest = digest(&new)?.unwrap_or_default();

        let to = &planned.to;
        let has_old = fs::symlink_metadata(to).is_ok();
        if has_old {
            fs::rename(to, &old).map_err(Error::at(to))?;
        }
        if let Err(why) = fs::rename(&new, to) {
            if has_old {
                fs::rename(&old, to).map_err(Error::at(&old))?;
            }
            return Err(Error { path: to.clone(), why });
        }
        let mut record = Record::read(&self.folder)?;
        record.0.insert(name.clone(), digest);
        record.write(&self.folder)?;
        remove(&old).map_err(Error::at(&old))
    }
}

/// Removes a folder, or a link to one. It may not be there.
fn remove(folder: &Path) -> io::Result<()> {
    match fs::symlink_metadata(folder) {
        Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(why) => Err(why),
        Ok(about) if about.is_dir() => fs::remove_dir_all(folder),
        Ok(_) => fs::remove_file(folder),
    }
}

/// The path without links and without "..", of a folder that may not be there yet.
fn whole(folder: &Path) -> Result<PathBuf, Error> {
    let from = env::current_dir().map_err(Error::at(folder))?.join(folder);
    let mut whole = PathBuf::new();
    for part in from.components() {
        match part {
            Component::ParentDir => {
                whole.pop();
            }
            // Alone it is another folder.
            Component::Prefix(_) => {
                whole.push(part);
                continue;
            }
            part => whole.push(part),
        }
        match whole.canonicalize() {
            Ok(there) => whole = there,
            Err(why) if why.kind() == io::ErrorKind::NotFound => {}
            Err(why) => return Err(Error { path: whole, why }),
        }
    }
    Ok(whole)
}

/// Of the names and the bytes of all files of a folder. None when nothing is there.
fn digest(folder: &Path) -> Result<Option<String>, Error> {
    let about = match fs::symlink_metadata(folder) {
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(None),
        about => about.map_err(Error::at(folder))?,
    };
    let mut hash = Sha256::new();
    let mut left = vec![(String::new(), folder.to_owned(), about.is_dir())];
    while let Some((name, path, is_folder)) = left.pop() {
        hash.update(name.as_bytes());
        hash.update(&[0, u8::from(is_folder)]);
        if !is_folder {
            // A link is where it leads to, which may be a folder.
            let bytes = match fs::read_link(&path) {
                Ok(link) => link.to_string_lossy().into_owned().into_bytes(),
                Err(_) => fs::read(&path).map_err(Error::at(&path))?,
            };
            hash.update(&(bytes.len() as u64).to_le_bytes());
            hash.update(&bytes);
            continue;
        }
        let mut inside = Vec::new();
        for entry in fs::read_dir(&path).map_err(Error::at(&path))? {
            let entry = entry.map_err(Error::at(&path))?;
            if !NOT_THEIRS.iter().any(|known| entry.file_name() == OsStr::new(known)) {
                let own = format!("{name}/{}", entry.file_name().to_string_lossy());
                let is_folder = entry.file_type().map_err(Error::at(&entry.path()))?.is_dir();
                inside.push((own, entry.path(), is_folder));
            }
        }
        inside.sort_unstable();
        left.append(&mut inside);
    }
    let mut text = String::new();
    for byte in hash.finish() {
        let _ = write!(text, "{byte:02x}");
    }
    Ok(Some(text))
}

/// The digests of the themes that this made, by their names.
struct Record(BTreeMap<String, String>);

impl Record {
    fn read(folder: &Path) -> Result<Self, Error> {
        let file = folder.join(RECORD);
        let text = match fs::read_to_string(&file) {
            Err(why) if why.kind() == io::ErrorKind::NotFound => String::new(),
            text => text.map_err(Error::at(&file))?,
        };
        let line = |line: &str| line.split_once(' ').map(|(digest, name)| (name.to_owned(), digest.to_owned()));
        Ok(Self(text.lines().filter_map(line).collect()))
    }

    fn write(&self, folder: &Path) -> Result<(), Error> {
        let file = folder.join(RECORD);
        let text: String = self.0.iter().map(|(name, digest)| format!("{digest} {name}\n")).collect();
        fs::write(&file, text).map_err(Error::at(&file))
    }
}
