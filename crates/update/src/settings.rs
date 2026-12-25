// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use oxiflipper_rescue::Path;
use oxiflipper_storage::{Blocks, Error, File, Place, Storage};

use crate::{Event, Reason, Sink, Workspace, header, read_archive, tar::BLOCK};

/// The folder that Momentum shows as `/int`. Every setting is in it, and nobody else's files are.
pub const SETTINGS: &str = ".int";
/// The name of a copy of the settings, in the folder of a package. Momentum looks for it there after an update.
pub const BACKUP: &str = "backup.tar";

/// Before they were hidden files, these had their names without the dot. A copy from that time is still good (**Read**
/// in `lib/update_util/int_backup.c`).
const ONCE_WITHOUT_A_DOT: [&str; 6] =
    [".bt.settings", ".bt.keys", ".desktop.settings", ".notification.settings", ".slideshow", ".dolphin.state"];

/// Writes the settings to an archive that Momentum takes back, and gives its size. What `leave_out` says yes to is not
/// in it. The file is there whole or not at all.
pub async fn save_settings<B: Blocks>(
    files: &mut Storage<B>,
    to: &str,
    leave_out: impl Fn(&str) -> bool,
    work: &mut Workspace,
) -> Result<u64, Reason> {
    const NEW: &str = ".new";
    let new = Path::of(&[to, NEW]).ok_or(Reason::CardWrite)?;
    remove(files, &new).await?;
    let mut copy = files.create(&new).await.map_err(Reason::writing)?;
    let mut at = 0;
    let mut next = Some(Place::START);
    while let Some(place) = next {
        // A list and an open file take turns with the card, so it goes one name at a time.
        let mut entry = None;
        let found = files
            .list(SETTINGS, place, &mut |found| {
                if entry.is_some() {
                    return ControlFlow::Break(());
                }
                let mut text = [0; 255];
                entry =
                    Some(found.name.text(&mut text).and_then(|name| Path::of(&[name])).map(|name| (name, found.info)));
                ControlFlow::Continue(())
            })
            .await;
        next = match found {
            Err(Error::NotFound) => None,
            found => found.map_err(Reason::reading)?,
        };
        let Some(entry) = entry else { break };
        // Momentum has no folders in there, and an archive of this kind has short names only.
        let Some((name, info)) = entry.filter(|(name, info)| !info.is_folder && !leave_out(name)) else { continue };
        let head = header(&name, Some(info.size)).ok_or(Reason::CardWrite)?;
        append(files, &mut copy, &mut at, &head).await?;
        let path = Path::of(&[SETTINGS, "/", &name]).ok_or(Reason::CardWrite)?;
        let mut file = files.open(&path).await.map_err(Reason::reading)?;
        let mut from = 0;
        while from < info.size {
            let count = files.read(&mut file, from, &mut work.input).await.map_err(Reason::reading)?;
            if count == 0 {
                return Err(Reason::CardRead);
            }
            append(files, &mut copy, &mut at, &work.input[..count]).await?;
            from += count as u64;
        }
        let filling = (info.size.next_multiple_of(BLOCK as u64) - info.size) as usize;
        append(files, &mut copy, &mut at, &[0; BLOCK][..filling]).await?;
    }
    append(files, &mut copy, &mut at, &[0; 2 * BLOCK]).await?;
    files.replace(&new, to).await.map_err(Reason::writing)?;
    Ok(at)
}

pub(crate) async fn append<B: Blocks>(
    files: &mut Storage<B>,
    file: &mut File,
    at: &mut u64,
    mut bytes: &[u8],
) -> Result<(), Reason> {
    while !bytes.is_empty() {
        let count = files.write(file, *at, bytes).await.map_err(Reason::writing)?;
        if count == 0 {
            return Err(Reason::NoRoom(0));
        }
        *at += count as u64;
        bytes = &bytes[count..];
    }
    Ok(())
}

/// Deletes a file, if there is one.
pub(crate) async fn remove<B: Blocks>(files: &mut Storage<B>, path: &str) -> Result<(), Reason> {
    match files.delete(path).await {
        Ok(()) | Err(Error::NotFound) => Ok(()),
        Err(error) => Err(Reason::writing(error)),
    }
}

/// Puts the settings of a copy in the place of the ones that are there, and gives how many files that were. The copy is
/// read to its end first, so one that is damaged changes nothing. Settings that it does not have stay.
pub async fn restore_settings<B: Blocks>(
    files: &mut Storage<B>,
    from: &str,
    work: &mut Workspace,
) -> Result<u32, Reason> {
    let mut look = Restore { writes: false, file: None, count: 0 };
    read_archive(files, from, work, &mut look).await?;
    match files.make_folder(SETTINGS).await {
        Ok(()) | Err(Error::Exists) => {}
        Err(error) => return Err(Reason::writing(error)),
    }
    let mut restore = Restore { writes: true, file: None, count: 0 };
    read_archive(files, from, work, &mut restore).await?;
    Ok(restore.count)
}

struct Restore {
    writes: bool,
    /// The one that is being written, where it goes, and how much of it is there.
    file: Option<(File, Path, u64)>,
    count: u32,
}

/// A file is written under this name, and then takes the place of the one that is there.
const HALF: &str = ".int/.half";

impl<B: Blocks> Sink<B> for Restore {
    async fn take(&mut self, files: &mut Storage<B>, event: Event<'_>) -> Result<(), Reason> {
        match event {
            Event::Folder(_) => {}
            Event::File(name, _) => {
                let once = ONCE_WITHOUT_A_DOT.iter().any(|now| now.strip_prefix('.') == Some(name));
                let path = Path::of(&[SETTINGS, "/", if once { "." } else { "" }, name]).ok_or(Reason::Damaged)?;
                // Momentum keeps no folder in there, so this is no copy of settings.
                if name.contains('/') {
                    return Err(Reason::Damaged);
                }
                if self.writes {
                    remove(files, HALF).await?;
                    self.file = Some((files.create(HALF).await.map_err(Reason::writing)?, path, 0));
                }
                self.count += 1;
            }
            Event::Bytes(bytes) => {
                if let Some((file, _, at)) = &mut self.file {
                    append(files, file, at, bytes).await?;
                }
            }
            Event::End => {
                if let Some((_, path, _)) = self.file.take() {
                    files.replace(HALF, &path).await.map_err(Reason::writing)?;
                }
            }
        }
        Ok(())
    }
}
