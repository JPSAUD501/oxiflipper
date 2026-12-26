// SPDX-License-Identifier: GPL-3.0-only

//! What the card has of Bluetooth: whether it is on, and who was let in, as Momentum keeps both. The device has its own
//! copy in the internal memory, so it is as the person left it without a card too. Whoever has the radio calls these.
//!
//! The secrets of programs are not here: they never go on the card.

use core::ops::ControlFlow;

use oxiflipper_bluetooth::{Pairings, SWITCH_LENGTH, read_switch, switch};
use oxiflipper_design::Text;
use oxiflipper_ports::{Files, Folder, Path};
use oxiflipper_storage::{Error, Place};

/// What Momentum calls the internal memory.
const INT: Folder = Folder::new(".int");
/// Where it was in older versions.
const OLD: Folder = Folder::new(".config");
const APPS: Folder = Folder::new("apps_data");
const KEYS: &str = ".bt.keys";
const LOST: &str = ".bt.keys.bad";
const SWITCH: &str = ".bt.settings";
/// Each file with the name that it had.
const MOVED: [(&str, &str); 2] = [("bt.keys", KEYS), ("bt.settings", SWITCH)];

/// The room to read the pairings in. The last byte shows a file that is too long.
pub const PAIRINGS_ROOM: usize = Pairings::LONGEST + 1;

/// Tells the pairings that were written last from any others. It goes in the internal memory, beside them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Mark(pub u32);

/// What the pairings on a card are to this device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OnCard<'r> {
    Nothing,
    /// Those that this device wrote last, so its own copy is as new or newer.
    Ours,
    /// Of another device, or of the other firmware on this one. They take the place of its own.
    Others(Pairings<'r>),
    /// They cannot be read. The file is beside its place now, for whoever wants to mend it, and nothing writes over it. The
    /// person hears it once, with [`Coming::PairingsLost`](crate::Coming::PairingsLost).
    Lost,
}

/// Puts the files of older versions in their place, as Momentum does when it starts. One that is there already stays.
pub async fn move_old(files: &mut Files<'_>) -> Result<(), Error> {
    for (old, new) in MOVED {
        let (old, new) = (OLD.path(old)?, INT.path(new)?);
        if !is_there(files, old).await? {
            continue;
        }
        if is_there(files, new).await? {
            files.delete(old).await?;
            continue;
        }
        match files.make_folder(INT.itself()).await {
            Ok(()) | Err(Error::Exists) => files.rename(old, new).await?,
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

/// Whether Bluetooth is on, as the card has it. None when it does not say, and then the device goes by its own.
pub async fn load_switch(files: &mut Files<'_>) -> Result<Option<bool>, Error> {
    let mut bytes = [0; SWITCH_LENGTH + 1];
    let read = load(files, INT.path(SWITCH)?, &mut bytes).await?;
    Ok(read_switch(read))
}

pub async fn save_switch(files: &mut Files<'_>, is_on: bool) -> Result<(), Error> {
    let mut saving = files.save(INT.path(SWITCH)?).await?;
    saving.write(&switch(is_on)).await?;
    saving.finish().await
}

/// Reads who was let in from a card that came in, unless the device is locked: whoever holds a locked device may not let
/// their own phone in with a card. `last` is of what this device wrote last, on any card.
pub async fn load_pairings<'r>(
    files: &mut Files<'_>,
    last: Option<Mark>,
    room: &'r mut [u8; PAIRINGS_ROOM],
) -> Result<OnCard<'r>, Error> {
    let path = INT.path(KEYS)?;
    let read = load(files, path, room).await?;
    // Momentum leaves an empty one behind, and nothing was lost with it.
    if read.is_empty() {
        return Ok(OnCard::Nothing);
    }
    match Pairings::read(read) {
        Ok(pairings) if last == Some(mark(&pairings)) => Ok(OnCard::Ours),
        Ok(pairings) => Ok(OnCard::Others(pairings)),
        Err(_) => {
            files.replace(path, INT.path(LOST)?).await?;
            Ok(OnCard::Lost)
        }
    }
}

/// Writes them after the radio said that they changed. The mark is for the next [`load_pairings`].
pub async fn save_pairings(files: &mut Files<'_>, pairings: &Pairings<'_>) -> Result<Mark, Error> {
    let mut saving = files.save(INT.path(KEYS)?).await?;
    saving.write(&pairings.start()).await?;
    saving.write(pairings.devices).await?;
    saving.finish().await?;
    Ok(mark(pairings))
}

/// Takes away what the apps of Momentum keep of who was let in, for "Forget all". Each one has it in its own folder, as
/// ".bt_hid.keys" or another name of that kind, so no list of apps has to be right.
pub async fn forget_in_apps(files: &mut Files<'_>) -> Result<(), Error> {
    let mut from = Some(Place::START);
    while let Some(place) = from {
        let mut app = None;
        let listed = files.list(APPS.itself(), place, |listed| match app {
            None => {
                app = Some((listed.info.is_folder && !listed.is_cut).then(|| Text::<64>::whole(listed.name)).flatten());
                ControlFlow::Continue(())
            }
            Some(_) => ControlFlow::Break(()),
        });
        from = match listed.await {
            Err(Error::NotFound) => return Ok(()),
            listed => listed?,
        };
        if let Some(app) = app.flatten() {
            while forget_one(files, app.as_str()).await? {}
        }
    }
    Ok(())
}

/// Whether there was one. A list does not go on after something in it was deleted, so it begins again.
async fn forget_one(files: &mut Files<'_>, app: &str) -> Result<bool, Error> {
    let mut found = None;
    let folder = APPS.path(app)?;
    let is_it = |name: &str| name.starts_with(".bt_") && name.ends_with(".keys");
    let each = files.list(folder, Place::START, |listed| {
        if listed.info.is_folder || listed.is_cut || !is_it(listed.name) {
            return ControlFlow::Continue(());
        }
        found = Some(Text::<128>::from_format(format_args!("{app}/{}", listed.name)));
        ControlFlow::Break(())
    });
    each.await?;
    let Some(found) = found else { return Ok(false) };
    files.delete(APPS.path(found.as_str())?).await?;
    Ok(true)
}

fn mark(pairings: &Pairings<'_>) -> Mark {
    let start = pairings.start();
    let all = start.iter().chain(pairings.devices);
    Mark(all.fold(0x811C_9DC5, |sum: u32, byte| (sum ^ u32::from(*byte)).wrapping_mul(0x0100_0193)))
}

/// As much as there is room for, and nothing when there is no such file.
async fn load<'r>(files: &mut Files<'_>, path: Path<'_>, room: &'r mut [u8]) -> Result<&'r [u8], Error> {
    let mut file = match files.open(path).await {
        Err(Error::NotFound) => return Ok(&[]),
        file => file?,
    };
    let count = files.read(&mut file, 0, room).await?;
    Ok(room.get(..count).unwrap_or_default())
}

async fn is_there(files: &mut Files<'_>, path: Path<'_>) -> Result<bool, Error> {
    match files.stat(path).await {
        Err(Error::NotFound) => Ok(false),
        found => found.map(|_| true),
    }
}
