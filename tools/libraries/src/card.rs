// SPDX-License-Identifier: GPL-3.0-only

use std::{collections::BTreeMap, error::Error, fs, path::Path};

use oxiflipper_infrared::Index;
use oxiflipper_known_cards::lists::List;

/// By their paths from the root of the card.
pub type Files = BTreeMap<String, Vec<u8>>;

/// The universal remotes, from the root of this repository.
pub const LIBRARIES: &str = "protocols/infrared/libraries";
/// Where Momentum has them too.
const REMOTES: &str = "infrared/assets";
/// What goes as it is, with the folders in it, and where to.
const FOLDERS: [(&str, &str); 6] = [
    ("protocols/infrared/libraries/remotes", "infrared"),
    ("protocols/rfid/lists", "lfrfid/assets"),
    ("protocols/subghz/makers", "subghz/assets"),
    ("protocols/subghz/recordings", "subghz"),
    ("protocols/subghz/samples", "subghz/assets"),
    ("protocols/ultralight/samples", "nfc"),
];
/// The crate with the lists for NFC. Each of them says where it goes, under the name that its file has here.
const CARDS: &str = "protocols/cards";
const LISTS: [List; 6] =
    [List::Applications, List::Countries, List::Currencies, List::Makers, List::Paris, List::Japan];
/// Says whose work the files beside it are.
const NOTICE: &str = "NOTICE";
/// All that the notices say, which goes to the card with the files.
const ORIGINS: &str = "oxiflipper/origins.txt";

/// Everything that the firmware brings for the card out of the folders of this repository, but for `assets/card`.
pub fn card(root: &Path) -> Result<Files, Box<dyn Error>> {
    let mut files = Files::new();

    for (name, library) in read(&root.join(LIBRARIES))? {
        let index = crate::index(&library).map_err(|flaw| format!("{name}, {flaw}"))?;
        // The index is never older than its library. If it is, somebody changed that.
        files.insert(format!("{REMOTES}/{name}{}", Index::TYPE), index);
        files.insert(format!("{REMOTES}/{name}"), library);
    }

    for (from, to) in FOLDERS {
        let mut folders = vec![(root.join(from), to.to_owned())];
        while let Some((folder, to)) = folders.pop() {
            files.extend(read(&folder)?.into_iter().map(|(name, bytes)| (format!("{to}/{name}"), bytes)));
            for entry in fs::read_dir(folder)? {
                let entry = entry?;
                if entry.file_type()?.is_dir() {
                    folders.push((entry.path(), format!("{to}/{}", name_of(&entry)?)));
                }
            }
        }
    }

    let mut lists = read(&root.join(CARDS).join("lists"))?;
    for list in LISTS {
        let path = list.path().strip_prefix("/ext/").ok_or("a list is not for the card")?;
        let name = path.rsplit('/').next().unwrap_or(path);
        files.insert(path.to_owned(), lists.remove(name).ok_or_else(|| format!("there is no {name}"))?);
    }
    if let Some(name) = lists.keys().next() {
        return Err(format!("no list says where {name} goes").into());
    }

    files.insert(ORIGINS.to_owned(), origins(root)?.into_bytes());
    Ok(files)
}

fn origins(root: &Path) -> Result<String, Box<dyn Error>> {
    let mut text = "Some of the files that Oxiflipper brings for this card are the work of others.\n".to_owned();
    for folder in [LIBRARIES, CARDS].into_iter().chain(FOLDERS.map(|(from, _)| from)) {
        let notice = root.join(folder).join(NOTICE);
        if notice.exists() {
            text += &format!("\n{folder}\n\n{}\n", fs::read_to_string(notice)?.trim_end());
        }
    }
    Ok(text)
}

/// The files in this folder itself, by their names.
fn read(folder: &Path) -> Result<Files, Box<dyn Error>> {
    let mut files = Files::new();
    for entry in fs::read_dir(folder).map_err(|why| format!("{}: {why}", folder.display()))? {
        let entry = entry?;
        let name = name_of(&entry)?;
        if entry.file_type()?.is_file() && name != NOTICE {
            files.insert(name, fs::read(entry.path())?);
        }
    }
    Ok(files)
}

fn name_of(entry: &fs::DirEntry) -> Result<String, &'static str> {
    entry.file_name().into_string().map_err(|_| "a name is not a text")
}
