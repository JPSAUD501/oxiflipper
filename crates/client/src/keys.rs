// SPDX-License-Identifier: GPL-3.0-only

//! The secret of each pairing, in a file that only the person can read.

use std::{
    env,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

use crate::Error;

/// What a device gave when the person accepted a program. Whoever has it can do all that the person can.
#[derive(Clone, PartialEq, Eq)]
pub struct Key {
    /// The name that the person accepted.
    pub program: String,
    pub token: Vec<u8>,
}

/// Where they are kept, one file for each device.
#[derive(Clone, Debug)]
pub struct Keys {
    folder: PathBuf,
}

impl Keys {
    /// With the settings of who runs the program. `OXI_HOME` is another place.
    pub fn of_this_person() -> Result<Self, Error> {
        let named = |name: &str| env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
        let settings = || match cfg!(windows) {
            true => named("APPDATA"),
            false => named("XDG_CONFIG_HOME").or_else(|| Some(env::home_dir()?.join(".config"))),
        };
        let home = named("OXI_HOME").or_else(|| Some(settings()?.join("oxi")));
        let no_home = || Error::Here {
            path: "OXI_HOME".into(),
            why: io::Error::new(io::ErrorKind::NotFound, "there is no home folder to keep the secret of a pairing in"),
        };
        Ok(Self::at(home.ok_or_else(no_home)?.join("keys")))
    }

    pub const fn at(folder: PathBuf) -> Self {
        Self { folder }
    }

    /// The one of a device, by the number of its chip.
    pub fn get(&self, device: &str) -> Result<Option<Key>, Error> {
        let path = self.path(device);
        let text = match fs::read_to_string(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(why) => return Err(Error::Here { path, why }),
            Ok(text) => text,
        };
        if is_exposed(&path) {
            return Err(Error::Exposed(path));
        }
        // One that cannot be read is as good as none, and the next pairing writes it again.
        Ok(serde_json::from_str(&text).ok().and_then(|kept: Value| {
            Some(Key { program: kept["program"].as_str()?.into(), token: from_hex(kept["token"].as_str()?)? })
        }))
    }

    pub fn put(&self, device: &str, key: &Key) -> Result<(), Error> {
        let path = self.path(device);
        let kept = json!({ "program": key.program, "token": hex(&key.token) });
        // Another program may read it at the same time, so the old one is there until the new one is whole.
        let new = path.with_extension(format!("{}.new", std::process::id()));
        let write = || {
            create_folder(&self.folder)?;
            let mut file = create_file(&new)?;
            file.write_all(kept.to_string().as_bytes())?;
            file.sync_all()?;
            fs::rename(&new, &path)
        };
        write().map_err(|why| Error::Here { path: path.clone(), why })
    }

    /// Forgets it on this computer. The device keeps the pairing until the person takes it back there.
    pub fn remove(&self, device: &str) -> Result<(), Error> {
        let path = self.path(device);
        match fs::remove_file(&path) {
            Err(why) if why.kind() != io::ErrorKind::NotFound => Err(Error::Here { path, why }),
            _ => Ok(()),
        }
    }

    /// The device says its number, so it can be anything, and must not lead out of the folder.
    fn path(&self, device: &str) -> PathBuf {
        self.folder.join(hex(device.as_bytes())).with_extension("json")
    }
}

#[cfg(unix)]
fn create_folder(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().recursive(true).mode(0o700).create(path)
}

#[cfg(unix)]
fn create_file(path: &Path) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    File::options().write(true).create(true).truncate(true).mode(0o600).open(path)
}

#[cfg(unix)]
fn is_exposed(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).is_ok_and(|file| file.permissions().mode() & 0o077 != 0)
}

// On Windows the settings of a person are only theirs already.
#[cfg(not(unix))]
fn create_folder(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)
}

#[cfg(not(unix))]
fn create_file(path: &Path) -> io::Result<File> {
    File::create(path)
}

#[cfg(not(unix))]
fn is_exposed(_: &Path) -> bool {
    false
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    let byte = |pair: &[u8]| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok();
    let digits = text.as_bytes();
    digits.len().is_multiple_of(2).then(|| digits.chunks(2).map(byte).collect())?
}
