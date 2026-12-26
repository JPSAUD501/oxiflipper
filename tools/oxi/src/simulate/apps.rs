// SPDX-License-Identifier: GPL-3.0-only

//! The apps on the card of the simulated device. Nothing of them runs here: their files are checked with the code of the
//! firmware, and an app that is open is only a name.

use oxiflipper_protocol::{oxi::ProblemCode, pb::CommandStatus as Status};
use oxiflipper_sandbox::Refusal;

use super::card::Card;
use crate::app::Package;

const APPS: &str = "/ext/apps";
const DATA: &str = "/ext/apps_data";
const TRASH: &str = "/ext/.trash";

pub struct Listed {
    pub id: String,
    pub name: String,
    pub version: String,
    pub path: String,
    pub is_game: bool,
    /// Why it does not open, as the messages have it.
    pub refusal: &'static str,
}

pub struct Installed {
    pub id: String,
    pub version: String,
    /// Empty when there was none.
    pub replaced: String,
}

/// Those with this in their name, as the person reads it.
pub fn list(card: &Card, query: &str) -> Vec<Listed> {
    let mut apps = Vec::new();
    for folder in card.list(APPS).unwrap_or_default().into_iter().filter(|entry| entry.size.is_none()) {
        let folder = format!("{APPS}/{}", folder.name);
        for (file, content) in card.files_in(&folder) {
            let Some(stem) = file.strip_suffix(".oxi") else { continue };
            let path = format!("{folder}/{file}");
            let listed = match Package::read(content.to_vec()) {
                Ok(Package { id, name, version, group, .. }) => {
                    Listed { id, name, version, path, is_game: group == "Games", refusal: "" }
                }
                Err(refusal) => {
                    let refusal = match refusal {
                        Refusal::TooNew => "too_new",
                        Refusal::TooOld => "too_old",
                        Refusal::OtherFirmware => "other_firmware",
                        Refusal::NoRoom => "too_big",
                        _ => "broken",
                    };
                    let (id, version) = (String::new(), String::new());
                    Listed { id, name: stem.into(), version, path, is_game: false, refusal }
                }
            };
            apps.push(listed);
        }
    }
    let query = query.to_lowercase();
    apps.retain(|app| app.name.to_lowercase().contains(&query));
    apps
}

/// The file is moved to its place, and the one that is there goes to the trash.
pub fn install(card: &mut Card, path: &str, group: &str, may_be_unsigned: bool) -> Result<Installed, ProblemCode> {
    let content = card.read(path).map_err(code)?.to_vec();
    let Package { id, version, .. } = Package::read(content).map_err(|refusal| match refusal {
        Refusal::NotAnApp | Refusal::Cut | Refusal::Changed => ProblemCode::Invalid,
        _ => ProblemCode::Unsupported,
    })?;
    if !may_be_unsigned {
        return Err(ProblemCode::Unsupported);
    }
    if group.is_empty() || group.contains('/') {
        return Err(ProblemCode::Invalid);
    }
    let old = list(card, "").into_iter().find(|app| app.id == id);
    if let Some(old) = &old {
        throw_away(card, &[&old.path])?;
    }
    for folder in [APPS, &format!("{APPS}/{group}")] {
        make_folder(card, folder)?;
    }
    card.rename(path, &format!("{APPS}/{group}/{id}.oxi")).map_err(code)?;
    Ok(Installed { id, version, replaced: old.map(|old| old.version).unwrap_or_default() })
}

/// Gives its number in the trash, or 0.
pub fn delete(card: &mut Card, id: &str, for_good: bool, keep_files: bool) -> Result<u32, ProblemCode> {
    let app = list(card, "").into_iter().find(|app| app.id == id).ok_or(ProblemCode::NotFound)?;
    let files = format!("{DATA}/{id}");
    let has_files = !keep_files && card.stat(&files).is_ok();
    let paths = [&*app.path].into_iter().chain(has_files.then_some(&*files)).collect::<Vec<_>>();
    if for_good {
        paths.iter().try_for_each(|path| card.delete(path, true)).map_err(code)?;
        return Ok(0);
    }
    throw_away(card, &paths)
}

fn throw_away(card: &mut Card, paths: &[&str]) -> Result<u32, ProblemCode> {
    make_folder(card, TRASH)?;
    let number = card.list(TRASH).map_err(code)?.len() + 1;
    let place = format!("{TRASH}/{number}");
    make_folder(card, &place)?;
    for path in paths {
        let name = path.rsplit('/').next().unwrap_or(path);
        card.rename(path, &format!("{place}/{name}")).map_err(code)?;
    }
    Ok(number as u32)
}

fn make_folder(card: &mut Card, path: &str) -> Result<(), ProblemCode> {
    match card.create_folder(path) {
        Ok(()) | Err(Status::ErrorStorageExist) => Ok(()),
        Err(status) => Err(code(status)),
    }
}

fn code(status: Status) -> ProblemCode {
    match status {
        Status::ErrorStorageNotReady => ProblemCode::NoCard,
        Status::ErrorStorageNotExist => ProblemCode::NotFound,
        Status::ErrorStorageInvalidName | Status::ErrorStorageInvalidParameter => ProblemCode::Invalid,
        _ => ProblemCode::Failed,
    }
}
