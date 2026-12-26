// SPDX-License-Identifier: GPL-3.0-only

//! The pairings of apps, which have no book of their own: all of them are in one value on the device, the one that
//! changed last first. Each is what comes before it, the keys, and the memory of the second core up to its last byte that
//! is not 0. They are never written to the card, where the app could read them.

use oxiflipper_bluetooth::{Name, Pairings, RootKeys};
use oxiflipper_ports::{Folder, Store, Unkept};
use oxiflipper_storage::Error;

use super::{START, Sheet, Shelf, head, keys_of, read, settle};
use crate::roles::AppFolder;

const NAME: &str = "bluetooth.apps";
/// How many bytes the apps besides the one that is kept can have. When there are more, the one that changed longest ago
/// pairs again.
const OTHERS: usize = 1024;

/// What an app of Momentum's calls its file, when it has the name of that app's folder.
const OF_MOMENTUM: [&str; 3] = [".bt_hid.keys", ".bt_serial.keys", ".bt_hid_00.keys"];

/// How long the folder is, the folder, the keys, and how many bytes follow. The bytes of one that was forgotten are none.
const HEAD: usize = 1 + AppFolder::LONGEST + 32 + 2;

struct Record {
    at: usize,
    folder: AppFolder,
    keys: RootKeys,
    count: usize,
}

impl Record {
    /// Where its devices begin.
    fn devices(&self) -> usize {
        self.at + 1 + self.folder.as_str().len() + 32 + 2
    }

    fn end(&self) -> usize {
        self.devices() + self.count
    }

    fn read(store: &dyn Store, at: usize) -> Option<Self> {
        let mut bytes = [0; HEAD];
        let length = read(store, NAME, at, &mut bytes);
        let (folder_length, rest) = bytes.get(..length)?.split_first()?;
        let (folder, rest) = rest.split_at_checked(usize::from(*folder_length))?;
        let (encryption, rest) = rest.split_first_chunk()?;
        let (identity, rest) = rest.split_first_chunk()?;
        let count = u16::from_le_bytes(*rest.first_chunk()?);
        Some(Self {
            at,
            folder: Name::new(str::from_utf8(folder).ok()?),
            keys: RootKeys { encryption: *encryption, identity: *identity },
            count: count.into(),
        })
    }
}

fn records(store: &dyn Store) -> impl Iterator<Item = Record> {
    core::iter::successors(Record::read(store, 0), move |record| Record::read(store, record.end()))
}

impl Shelf<'_> {
    pub const APPS: &'static str = NAME;
    /// The most bytes of [`Shelf::APPS`]. An app whose own do not fit in it keeps those from before.
    pub const LONGEST_APPS: usize = Pairings::LONGEST;

    /// Opens the pairings of the app with this folder, and gives the keys that they come from. None when there are none
    /// yet, and then the sheet is one for [`Shelf::begin_app`]. As [`Shelf::open`], only while no role is on.
    ///
    /// An app that never paired here takes the file of Momentum's app from the card, once.
    pub async fn open_app(&mut self, folder: &AppFolder, has_card: bool, sheet: &mut Sheet) -> Option<RootKeys> {
        sheet.fill(0);
        let kept = records(self.store).find(|record| record.folder == *folder);
        let Some(record) = kept else {
            // A card that does not answer is like none.
            let keys = if has_card { self.open_of_momentum(folder, sheet).await.ok()? } else { None };
            if keys.is_none() {
                sheet.fill(0);
            }
            return keys;
        };
        let room = sheet.get_mut(START..START + record.count).filter(|room| !room.is_empty())?;
        read(self.store, NAME, record.devices(), room);
        head(sheet, record.keys);
        Some(record.keys)
    }

    async fn open_of_momentum(&mut self, folder: &AppFolder, sheet: &mut Sheet) -> Result<Option<RootKeys>, Error> {
        for name in OF_MOMENTUM {
            let path = path_of(folder, name);
            let mut file = match self.files.open(Folder::CARD.path(path.as_str())?).await {
                Err(Error::NotFound) => continue,
                file => file?,
            };
            if file.size() > Pairings::LONGEST as u64 {
                continue;
            }
            let length = self.files.read(&mut file, 0, sheet).await?;
            if let Ok(keys) = settle(sheet, length) {
                // When there is no room for it, the file is still there the next time.
                _ = self.keep_app(folder, sheet);
                return Ok(Some(keys));
            }
        }
        Ok(None)
    }

    /// Nobody is known yet. It is kept once somebody pairs, so an app that never does takes no room.
    pub fn begin_app(&mut self, keys: RootKeys, sheet: &mut Sheet) {
        sheet.fill(0);
        head(sheet, keys);
    }

    /// Keeps what is on the sheet for this app, and says whether something was new. The second core may not write to it
    /// meanwhile.
    #[inline(never)]
    pub fn keep_app(&mut self, folder: &AppFolder, sheet: &Sheet) -> Result<bool, Unkept> {
        let keys = keys_of(sheet);
        let devices = &sheet[START..];
        let count = devices.iter().rposition(|byte| *byte != 0).map_or(0, |last| last + 1);
        let devices = devices.get(..count).unwrap_or_default();
        if self.has_app(folder, keys, devices) {
            return Ok(false);
        }
        self.put_app_first(folder, keys, devices, &mut [0; OTHERS])?;
        Ok(true)
    }

    /// Forgets who paired with this app. The files of Momentum's app do not come back later, also when the card is away
    /// now. While the app is something, the second core still has them.
    pub async fn forget_app(&mut self, folder: &AppFolder, has_card: bool) -> Result<(), Unkept> {
        self.empty_app(folder)?;
        if has_card {
            for name in OF_MOMENTUM {
                if let Ok(path) = Folder::CARD.path(path_of(folder, name).as_str()) {
                    // Without it there is nothing to do.
                    _ = self.files.delete(path).await;
                }
            }
        }
        Ok(())
    }

    /// Apart from the rest, so that the room for all of the others is on the stack only for a moment.
    #[inline(never)]
    fn empty_app(&self, folder: &AppFolder) -> Result<(), Unkept> {
        let nothing = RootKeys { encryption: [0; 16], identity: [0; 16] };
        // An app may ask for this again and again, and each time would wear the flash.
        if records(self.store).any(|record| record.folder == *folder && record.count == 0) {
            return Ok(());
        }
        self.put_app_first(folder, nothing, &[], &mut [0; Self::LONGEST_APPS])
    }

    fn has_app(&self, folder: &AppFolder, keys: RootKeys, devices: &[u8]) -> bool {
        let Some(record) = records(self.store).find(|record| record.folder == *folder) else {
            return devices.is_empty();
        };
        let mut piece = [0; super::PIECE];
        record.count == devices.len()
            && record.keys == keys
            && devices.chunks(piece.len()).enumerate().all(|(number, devices)| {
                let Some(piece) = piece.get_mut(..devices.len()) else { return false };
                read(self.store, NAME, record.devices() + number * super::PIECE, piece);
                piece == devices
            })
    }

    /// The others go in `room` for a moment, as many of them as fit.
    fn put_app_first(
        &self,
        folder: &AppFolder,
        keys: RootKeys,
        devices: &[u8],
        room: &mut [u8],
    ) -> Result<(), Unkept> {
        let name = folder.as_str().as_bytes();
        let own = 1 + name.len() + 32 + 2 + devices.len();
        let left = Self::LONGEST_APPS.checked_sub(own).ok_or(Unkept)?.min(room.len());
        let mut length = 0;
        for record in records(self.store).filter(|record| record.folder != *folder) {
            let end = length + record.end() - record.at;
            let Some(room) = room.get_mut(..left).and_then(|room| room.get_mut(length..end)) else { break };
            read(self.store, NAME, record.at, room);
            length = end;
        }
        let count = (devices.len() as u16).to_le_bytes();
        let parts =
            [&[name.len() as u8][..], name, &keys.encryption, &keys.identity, &count, devices, &room[..length]];
        let mut bytes = parts.into_iter().flatten();
        self.store.keep(NAME, &mut |room| room.iter_mut().zip(&mut bytes).map(|(to, from)| *to = *from).count())
    }
}

fn path_of(folder: &AppFolder, name: &str) -> Name<{ "apps_data/".len() + AppFolder::LONGEST + 1 + 15 }> {
    let mut path = Name::new("apps_data/");
    [folder.as_str(), "/", name].into_iter().for_each(|part| path.push(part));
    path
}
