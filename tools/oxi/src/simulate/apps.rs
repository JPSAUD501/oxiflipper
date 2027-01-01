// SPDX-License-Identifier: GPL-3.0-only

//! The apps on the card of the simulated device. Nothing of them runs here: their files are checked with the code of the
//! firmware, and an app that is open is only a name.

use std::ops::ControlFlow;

use oxiflipper_ports::{Files, Path};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_sandbox::Refusal;
use oxiflipper_storage::{Error, Place, Stamp};
use oxiflipper_trash::{Put, Who, clear, make_way, measure, put};
use oxiflipper_ui::card_code;

use crate::app::Package;

const APPS: &str = "/ext/apps";
const DATA: &str = "/ext/apps_data";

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

/// Where the old ones go.
pub struct Trash {
    pub who: Who,
    pub when: Stamp,
    /// How many bytes it may hold.
    pub room: u64,
}

/// Those with this in their name, as the person reads it.
pub async fn list(files: &mut Files<'_>, query: &str) -> Result<Vec<Listed>, ProblemCode> {
    let mut apps = Vec::new();
    let folders = match names(files, APPS).await {
        Err(Error::NotFound) => return Ok(apps),
        folders => folders.map_err(card_code)?,
    };
    for (folder, _) in folders.into_iter().filter(|(_, is_folder)| *is_folder) {
        let folder = format!("{APPS}/{folder}");
        for (file, _) in names(files, &folder).await.map_err(card_code)? {
            let Some(stem) = file.strip_suffix(".oxi") else { continue };
            let path = format!("{folder}/{file}");
            let listed = match Package::read(read(files, &path).await.map_err(card_code)?) {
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
    Ok(apps)
}

/// The file is moved to its place, and the one that is there goes to the trash.
pub async fn install(
    files: &mut Files<'_>,
    path: &str,
    group: &str,
    may_be_unsigned: bool,
    trash: &Trash,
) -> Result<Installed, ProblemCode> {
    let content = read(files, path).await.map_err(card_code)?;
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
    let old = list(files, "").await?.into_iter().find(|app| app.id == id);
    if let Some(old) = &old {
        throw_away(files, &old.path, trash).await.map_err(card_code)?;
    }
    let put = async {
        let folder = format!("{APPS}/{group}");
        make_way(files, &folder).await?;
        files.replace(Path::named(path)?, Path::named(&format!("{folder}/{id}.oxi"))?).await
    };
    put.await.map_err(card_code)?;
    Ok(Installed { id, version, replaced: old.map(|old| old.version).unwrap_or_default() })
}

/// Gives its number in the trash, or 0.
pub async fn delete(
    files: &mut Files<'_>,
    id: &str,
    for_good: bool,
    keep_files: bool,
    trash: &Trash,
) -> Result<u32, ProblemCode> {
    let app = list(files, "").await?.into_iter().find(|app| app.id == id).ok_or(ProblemCode::NotFound)?;
    let own = format!("{DATA}/{id}");
    let goes = async {
        let has_own = !keep_files && files.stat(Path::named(&own)?).await.is_ok();
        if has_own {
            if for_good { clear(files, &own, &mut |_| {}).await? } else { _ = throw_away(files, &own, trash).await? }
        }
        if !for_good {
            return throw_away(files, &app.path, trash).await;
        }
        clear(files, &app.path, &mut |_| {}).await?;
        Ok(0)
    };
    goes.await.map_err(card_code)
}

async fn throw_away(files: &mut Files<'_>, path: &str, trash: &Trash) -> Result<u32, Error> {
    let bytes = measure(files, path, &mut |_| {}).await?.bytes;
    let Trash { who, when, room } = trash;
    put(files, Put { path, parts: &[], who, when: *when, bytes, favorite: None, with: None }, *room).await
}

/// What is right in this folder, and whether that is a folder.
pub async fn names(files: &mut Files<'_>, folder: &str) -> Result<Vec<(String, bool)>, Error> {
    let mut names = Vec::new();
    let each = |listed: oxiflipper_ports::Listed<'_>| {
        names.push((listed.name.into(), listed.info.is_folder));
        ControlFlow::Continue(())
    };
    files.list(Path::named(folder)?, Place::START, each).await?;
    Ok(names)
}

pub async fn read(files: &mut Files<'_>, path: &str) -> Result<Vec<u8>, Error> {
    let mut file = files.open(Path::named(path)?).await?;
    let mut content = vec![0; file.size() as usize];
    let length = files.read(&mut file, 0, &mut content).await?;
    content.truncate(length);
    Ok(content)
}
