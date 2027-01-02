// SPDX-License-Identifier: GPL-3.0-only

use core::str;

use oxiflipper_storage::Blocks;

use crate::{Crc, DESCRIPTION, Disk, Folder, PACKAGES, POINTER, Path, Program, SPARE, State, Trouble};

/// The path on the card, of one as the storage of a Flipper names it.
pub fn on_card(path: &str) -> Option<&str> {
    path.strip_prefix("/ext/").or_else(|| path.strip_prefix("/any/"))
}

/// Finds an updater of ours on the card and reads it to the start of `into`. Gives how long it is.
///
/// First comes that of the package that was being installed, then that of the package that waits, then the one that the
/// last updater left, and then that of any package. Each of them can install any package, and finds out by itself which.
pub fn find_updater<B: Blocks>(disk: &mut Disk<B>, state: &State, into: &mut [u8]) -> Result<usize, Trouble> {
    if let Some(path) = state.package()
        && let Some(length) = of_package(disk, path, into)?
    {
        return Ok(length);
    }
    let pointer = some(read(disk, disk.root(), POINTER, into))?;
    // The buffer is about to be used for what it points to.
    let path = Path::of(&[pointer
        .and_then(|length| str::from_utf8(&into[..length]).ok())
        .and_then(on_card)
        .unwrap_or_default()]);
    if let Some(path) = path
        && let Some(length) = of_package(disk, &path, into)?
    {
        return Ok(length);
    }
    if let Some(length) = some(read(disk, disk.root(), SPARE, into))?
        && Program::Updater.is(&into[..length])
    {
        return Ok(length);
    }
    let mut packages = some(disk.find(PACKAGES))?.and_then(|node| node.open()).ok_or(Trouble::NotFound)?;
    while let Some(node) = disk.next(&mut packages)? {
        if let Some(folder) = node.open()
            && let Some(length) = in_folder(disk, folder, DESCRIPTION, into)?
        {
            return Ok(length);
        }
    }
    Err(Trouble::NotFound)
}

fn of_package<B: Blocks>(disk: &mut Disk<B>, path: &str, into: &mut [u8]) -> Result<Option<usize>, Trouble> {
    let name = path.bytes().rposition(|byte| byte == b'/').map_or(0, |slash| slash + 1);
    let Some((folder, name)) = path.split_at_checked(name) else { return Ok(None) };
    let folder = if matches!(folder, "" | "/") {
        disk.root()
    } else {
        match some(disk.find(folder))?.and_then(|node| node.open()) {
            Some(folder) => folder,
            None => return Ok(None),
        }
    };
    in_folder(disk, folder, name, into)
}

/// The updater of the package in this folder, when it is whole and ours.
fn in_folder<B: Blocks>(
    disk: &mut Disk<B>,
    folder: Folder,
    description: &str,
    into: &mut [u8],
) -> Result<Option<usize>, Trouble> {
    let Some(length) = some(read(disk, folder, description, into))? else { return Ok(None) };
    let Some((name, sum)) = loader(&into[..length]) else { return Ok(None) };
    let Some(length) = some(read(disk, folder, &name, into))? else { return Ok(None) };
    let updater = &into[..length];
    Ok((Crc::of(updater) == sum && Program::Updater.is(updater)).then_some(length))
}

/// The name and the sum of the updater of a package. That is all that is needed here, and [`crate::Package`] for the rest
/// takes 10 KB of the flash.
fn loader(description: &[u8]) -> Option<(Path, u32)> {
    let value = |key: &[u8]| {
        let mut lines = description.split(|byte| *byte == b'\n');
        lines.find_map(|line| line.strip_prefix(key)?.strip_prefix(b":")).map(<[u8]>::trim_ascii)
    };
    let (mut sum, mut digits) = (0, 0);
    for letter in value(b"Loader CRC")?.iter().filter(|letter| **letter != b' ').take(8) {
        sum = sum << 4 | char::from(*letter).to_digit(16)?;
        digits += 1;
    }
    let name = Path::of(&[str::from_utf8(value(b"Loader")?).ok()?])?;
    // Its first byte is the lowest one.
    (digits == 8).then_some((name, sum.swap_bytes()))
}

/// A file that is larger than the room for it is none of those that are looked for.
fn read<B: Blocks>(disk: &mut Disk<B>, folder: Folder, path: &str, into: &mut [u8]) -> Result<usize, Trouble> {
    let node = disk.find_in(folder, path)?;
    if node.is_folder || node.size > into.len() as u64 {
        return Err(Trouble::NotFound);
    }
    disk.read(&node, into)
}

/// One file that cannot be read is no reason to give up the others. A card that is gone is.
fn some<T>(result: Result<T, Trouble>) -> Result<Option<T>, Trouble> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(Trouble::Gone) => Err(Trouble::Gone),
        Err(_) => Ok(None),
    }
}
