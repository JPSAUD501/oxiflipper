// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use oxiflipper_rescue::Path;
use oxiflipper_stays::Stays;
use oxiflipper_storage::{BLOCK, Error, File, Place};

use crate::{Event, Files, OWN, OwnCheck, Reason, Sink, Workspace, header, read_archive};

/// The folder that Momentum shows as `/int`. Every setting is in it, and nobody else's files are.
pub const SETTINGS: &str = ".int";
/// The name of a copy of the settings, in the folder of a package. Momentum looks for it there after an update.
pub const BACKUP: &str = "backup.tar";

/// Before they were hidden files, these had their names without the dot. A copy from that time is still good (**Read**
/// in `lib/update_util/int_backup.c`).
const ONCE_WITHOUT_A_DOT: [&str; 6] =
    [".bt.settings", ".bt.keys", ".desktop.settings", ".notification.settings", ".slideshow", ".dolphin.state"];

/// Writes the settings to an archive that Momentum takes back, and gives its size. What `leave_out` says yes to is not
/// in it. The file is there whole or not at all. Each file goes through `room`, which has a block at least.
pub fn save_settings(
    files: &mut dyn Files,
    to: &str,
    leave_out: &dyn Fn(&str) -> bool,
    room: &mut [u8],
) -> Result<u64, Reason> {
    let new = Path::of(&[to, ".new"]).ok_or(Reason::CardWrite)?;
    remove(files, &new)?;
    let mut copy = files.create(&new).map_err(Reason::writing)?;
    let mut at = 0;
    let mut next = Some(Place::START);
    while let Some(place) = next {
        let found;
        (found, next) = setting_at(files, place, leave_out)?;
        if let Some((name, size)) = found {
            put_in(files, &mut copy, &mut at, &name, size, room)?;
        }
    }
    for _ in 0..2 {
        append_zeros(files, &mut copy, &mut at, BLOCK, room)?;
    }
    files.replace(&new, to).map_err(Reason::writing)?;
    Ok(at)
}

/// The name and the size of a file of settings.
type Setting = (Path, u64);

/// The file of settings at this place, if that is what is there, and where the next one is.
#[inline(never)]
fn setting_at(
    files: &mut dyn Files,
    place: Place,
    leave_out: &dyn Fn(&str) -> bool,
) -> Result<(Option<Setting>, Option<Place>), Reason> {
    // A list and an open file take turns with the card, so it goes one name at a time.
    let (mut found, mut is_seen) = (None, false);
    let next = files.list(SETTINGS, place, &mut |name, info| {
        if is_seen {
            return ControlFlow::Break(());
        }
        is_seen = true;
        // Momentum has no folders in there, and an archive of this kind has short names only.
        if !info.is_folder && !name.is_empty() && !leave_out(name) {
            found = Path::of(&[name]).map(|name| (name, info.size));
        }
        ControlFlow::Continue(())
    });
    match next {
        Err(Error::NotFound) => Ok((None, None)),
        next => Ok((found, next.map_err(Reason::reading)?)),
    }
}

/// Puts a file of settings in the copy.
#[inline(never)]
fn put_in(
    files: &mut dyn Files,
    copy: &mut File,
    at: &mut u64,
    name: &str,
    size: u64,
    room: &mut [u8],
) -> Result<(), Reason> {
    append(files, copy, at, head_of(name, size, room)?)?;
    let path = Path::of(&[SETTINGS, "/", name]).ok_or(Reason::CardWrite)?;
    let mut file = files.open(&path).map_err(Reason::reading)?;
    let mut from = 0;
    while from < size {
        let count = files.read(&mut file, from, room).map_err(Reason::reading)?;
        if count == 0 {
            return Err(Reason::CardRead);
        }
        append(files, copy, at, &room[..count])?;
        from += count as u64;
    }
    append_zeros(files, copy, at, (size.next_multiple_of(BLOCK as u64) - size) as usize, room)
}

/// Makes in `room` what comes before a file.
#[inline(never)]
fn head_of<'r>(name: &str, size: u64, room: &'r mut [u8]) -> Result<&'r [u8], Reason> {
    let (head, _) = room.split_first_chunk_mut::<BLOCK>().ok_or(Reason::CardWrite)?;
    let made = header(name, Some(size));
    head.copy_from_slice(made.as_ref().ok_or(Reason::CardWrite)?);
    Ok(head)
}

pub(crate) fn append(files: &mut dyn Files, file: &mut File, at: &mut u64, mut bytes: &[u8]) -> Result<(), Reason> {
    while !bytes.is_empty() {
        let count = files.write(file, *at, bytes).map_err(Reason::writing)?;
        if count == 0 {
            return Err(Reason::NoRoom(0));
        }
        *at += count as u64;
        bytes = &bytes[count..];
    }
    Ok(())
}

/// At most a block of zeros. They are made in `room`, because the updater has no space for some that lie in it.
fn append_zeros(
    files: &mut dyn Files,
    file: &mut File,
    at: &mut u64,
    count: usize,
    room: &mut [u8],
) -> Result<(), Reason> {
    let zeros = room.get_mut(..count).ok_or(Reason::CardWrite)?;
    zeros.fill(0);
    append(files, file, at, zeros)
}

/// Deletes a file, if there is one.
pub(crate) fn remove(files: &mut dyn Files, path: &str) -> Result<(), Reason> {
    match files.delete(path) {
        Ok(()) | Err(Error::NotFound) => Ok(()),
        Err(error) => Err(Reason::writing(error)),
    }
}

/// What came back from a copy.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Restored {
    pub files: u32,
    /// What was set in Oxiflipper is among them, in [`OWN`]. A copy that another firmware made has none of it.
    pub has_own: bool,
}

/// Puts the settings of a copy in the place of the ones that are there. The copy is read to its end first, so one that is
/// damaged changes nothing. Settings that it does not have stay.
pub fn restore_settings(files: &mut dyn Files, from: &str, work: &mut Workspace) -> Result<Restored, Reason> {
    let copy = check_settings(files, from, work)?;
    // One of another time must not pass for that of this copy, also when this is cut.
    remove(files, OWN)?;
    match files.make_folder(SETTINGS) {
        Ok(()) | Err(Error::Exists) => {}
        Err(error) => return Err(Reason::writing(error)),
    }
    let mut restore = Restore::new(true);
    read_archive(files, from, work, &mut restore)?;
    Ok(copy)
}

/// Reads a copy to its end, writes nothing, and gives what would come back from it.
pub fn check_settings(files: &mut dyn Files, from: &str, work: &mut Workspace) -> Result<Restored, Reason> {
    let mut look = Restore::new(false);
    read_archive(files, from, work, &mut look)?;
    Ok(Restored { files: look.count, has_own: look.has_own })
}

struct Restore {
    writes: bool,
    /// The one that is being written, where it goes, and how much of it is there.
    file: Option<(File, Path, u64)>,
    count: u32,
    /// What came so far of our own file, while that is the one that comes.
    own: Option<OwnCheck>,
    /// It came, and is whole.
    has_own: bool,
}

impl Restore {
    const fn new(writes: bool) -> Self {
        Self { writes, file: None, count: 0, own: None, has_own: false }
    }
}

/// A file is written under this name, and then takes the place of the one that is there.
const HALF: &str = ".int/.half";

impl Sink for Restore {
    fn take(&mut self, files: &mut dyn Files, event: Event<'_>) -> Result<(), Reason> {
        match event {
            Event::Folder(_) => {}
            Event::File(name, _) => {
                let once = ONCE_WITHOUT_A_DOT.iter().any(|now| now.strip_prefix('.') == Some(name));
                let path = Path::of(&[SETTINGS, "/", if once { "." } else { "" }, name]).ok_or(Reason::Damaged)?;
                // Momentum keeps no folder in there, so this is no copy of settings.
                if name.bytes().any(|letter| letter == b'/') {
                    return Err(Reason::Damaged);
                }
                self.own = (*path == *OWN).then(OwnCheck::new);
                if self.writes {
                    remove(files, HALF)?;
                    self.file = Some((files.create(HALF).map_err(Reason::writing)?, path, 0));
                }
                self.count += 1;
            }
            Event::Bytes(bytes) => {
                if let Some(own) = &mut self.own {
                    own.add(bytes);
                }
                if let Some((file, _, at)) = &mut self.file {
                    append(files, file, at, bytes)?;
                }
            }
            Event::End => {
                if let Some(own) = self.own.take() {
                    own.finish()?;
                    self.has_own = true;
                }
                if let Some((_, path, _)) = self.file.take() {
                    files.replace(HALF, &path).map_err(Reason::writing)?;
                }
            }
        }
        Ok(())
    }
}
