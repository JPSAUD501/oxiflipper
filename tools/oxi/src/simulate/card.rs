// SPDX-License-Identifier: GPL-3.0-only

//! The files of the simulated device. The card is a pretend one, and what reads and writes it is what runs on a real
//! device, so whatever else uses files finds the same ones. What goes wrong is said to a program as Momentum says it, by its
//! source at `mntm-012`.

use std::cell::RefCell;
use std::{cell::Cell, ops::ControlFlow};

use md5::{Digest as _, Md5};
use oxiflipper_ports::{Desk, Files, Folder, Path, Slot, serve};
use oxiflipper_pretend::{Card as Chip, Clock, Tasks};
use oxiflipper_protocol::pb::CommandStatus as Status;
use oxiflipper_storage::{Error, Info, Place, Storage};
use oxiflipper_trash::clear;

/// What is left of the room when somebody fills the card.
const FULL: &str = "/ext/Holidays.mp4";

pub struct Card {
    chip: Chip,
    clock: Clock,
    is_there: bool,
}

pub struct Entry {
    pub name: String,
    /// None for a folder.
    pub size: Option<u32>,
}

impl Card {
    /// With what a person could have saved. All of it is made up.
    pub fn new() -> Self {
        let device = oxiflipper_pretend::Device::new();
        let mut card = Self { chip: device.card, clock: device.clock, is_there: true };
        let remote = "Filetype: IR signals file\nVersion: 1\n#\nname: Power\ntype: parsed\nprotocol: NEC\n\
                      address: 04 00 00 00\ncommand: 08 00 00 00\n";
        card.chip.put("infrared/Television.ir", remote.as_bytes());
        card.run(async |files| {
            for folder in [".int", "nfc", "subghz"] {
                files.make_folder(Folder::CARD.path(folder)?).await?;
            }
            Ok::<_, Error>(())
        })
        .expect("a new card has room");
        card
    }

    /// Does a job with the files, whole and at once. The time stands still for as long as it takes.
    pub fn run<T>(&mut self, work: impl AsyncFnOnce(&mut Files<'_>) -> T) -> T {
        self.at_desk(async |desk| work(&mut Files::new(desk)).await)
    }

    fn at_desk<T>(&mut self, work: impl AsyncFnOnce(&Desk) -> T) -> T {
        let desk = Desk::new();
        let done = Cell::new(None);
        {
            let mut tasks = Tasks::new();
            tasks.add(async {
                let storage = RefCell::new(Storage::new(self.chip.clone()));
                serve(async || storage.borrow_mut(), &[&desk], &self.clock).await
            });
            tasks.add(async {
                // Without a card every question after this one says that there is none.
                let _ = Slot::new(&desk).mount().await;
                done.set(Some(work(&desk).await));
            });
            tasks.settle();
        }
        done.take().expect("it waits for nothing but the card")
    }

    pub const fn is_there(&self) -> bool {
        self.is_there
    }

    pub fn put_in(&mut self, is_there: bool) {
        self.is_there = is_there;
        if is_there { self.chip.put_in() } else { self.chip.pull_out() }
    }

    pub fn list(&mut self, path: &str) -> Result<Vec<Entry>, Status> {
        if path == "/" {
            return Ok(["ext", "int"].map(|name| Entry { name: name.into(), size: None }).into());
        }
        let path = on_card(path);
        self.ask(async |files| {
            let mut entries = Vec::new();
            let each = |listed: oxiflipper_ports::Listed<'_>| {
                entries.push(entry(listed.name, listed.info));
                ControlFlow::Continue(())
            };
            files.list(Path::named(&path)?, Place::START, each).await?;
            Ok(entries)
        })
    }

    /// What is right in this folder, with the names as they are.
    pub fn files_in(&mut self, folder: &str) -> Vec<(String, Vec<u8>)> {
        let entries = self.list(folder).unwrap_or_default().into_iter().filter(|entry| entry.size.is_some());
        entries
            .filter_map(|Entry { name, .. }| self.read(&format!("{folder}/{name}")).ok().map(|it| (name, it)))
            .collect()
    }

    pub fn stat(&mut self, path: &str) -> Result<Entry, Status> {
        let on_card = on_card(path);
        let info = self.ask(async |files| files.stat(Path::named(&on_card)?).await)?;
        Ok(entry(path.rsplit('/').next().unwrap_or_default(), info))
    }

    pub fn read(&mut self, path: &str) -> Result<Vec<u8>, Status> {
        let path = on_card(path);
        self.ask(async |files| {
            let mut file = files.open(Path::named(&path)?).await?;
            let mut bytes = vec![0; usize::try_from(file.size()).map_err(|_| Error::TooLarge)?];
            let count = files.read(&mut file, 0, &mut bytes).await?;
            bytes.truncate(count);
            Ok(bytes)
        })
    }

    pub fn md5(&mut self, path: &str) -> Result<String, Status> {
        Ok(data_encoding::HEXLOWER.encode(&Md5::digest(self.read(path)?)))
    }

    /// All of it, and what is free.
    pub fn space(&mut self) -> Result<(u64, u64), Status> {
        let space = self.at_desk(async |desk| Slot::new(desk).space().await).map_err(status)?;
        Ok((space.total, space.free))
    }

    /// From now on there is no room for more.
    pub fn fill(&mut self) {
        let Ok((_, free)) = self.space() else { return };
        let _ = self.ask(async |files| {
            let mut file = files.create(Path::named(FULL)?).await?;
            let nothing = [0; 4096];
            let mut at = 0;
            while at < free {
                let length = (free - at).min(nothing.len() as u64);
                files.write(&mut file, at, &nothing[..length as usize]).await?;
                at += length;
            }
            Ok(())
        });
    }

    pub fn has_room_for(&mut self, content: &[u8]) -> bool {
        self.space().is_ok_and(|(_, free)| content.len() as u64 <= free)
    }

    /// Whether a file can be there, before any of it came.
    pub fn check_new(&mut self, path: &str) -> Result<(), Status> {
        let path = on_card(path);
        let (folder, name) = path.rsplit_once('/').ok_or(Status::ErrorStorageInvalidName)?;
        if name.is_empty() {
            return Err(Status::ErrorStorageInvalidName);
        }
        self.ask(async |files| {
            if !files.stat(Path::named(folder)?).await?.is_folder {
                return Err(Error::NotAFolder);
            }
            match files.stat(Path::named(&path)?).await {
                Ok(info) if info.is_folder => Err(Error::Exists),
                Ok(_) | Err(Error::NotFound) => Ok(()),
                Err(error) => Err(error),
            }
        })
    }

    pub fn write(&mut self, path: &str, content: &[u8]) -> Result<(), Status> {
        self.check_new(path)?;
        let path = on_card(path);
        self.ask(async |files| {
            let mut saving = files.save(Path::named(&path)?).await?;
            saving.write(content).await?;
            saving.finish().await
        })
    }

    pub fn create_folder(&mut self, path: &str) -> Result<(), Status> {
        let path = on_card(path);
        self.ask(async |files| files.make_folder(Path::named(&path)?).await)
    }

    /// What is not there counts as deleted.
    pub fn delete(&mut self, path: &str, with_contents: bool) -> Result<(), Status> {
        let path = on_card(path);
        self.ask(async |files| {
            let deleted = match with_contents {
                true => clear(files, &path, &mut |_| {}).await,
                false => files.delete(Path::named(&path)?).await,
            };
            if deleted == Err(Error::NotFound) { Ok(()) } else { deleted }
        })
    }

    /// Over the file that has the new name.
    pub fn rename(&mut self, from: &str, to: &str) -> Result<(), Status> {
        let (from, to) = (on_card(from), on_card(to));
        self.ask(async |files| match files.replace(Path::named(&from)?, Path::named(&to)?).await {
            Err(Error::IsAFolder) => Err(Error::Exists),
            renamed => renamed,
        })
    }

    fn ask<T>(&mut self, work: impl AsyncFnOnce(&mut Files<'_>) -> Result<T, Error>) -> Result<T, Status> {
        self.run(work).map_err(status)
    }
}

/// "/int" is a folder of the card, as in Momentum.
fn on_card(path: &str) -> String {
    match path.strip_prefix("/int") {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("/ext/.int{rest}"),
        _ => path.into(),
    }
}

fn entry(name: &str, info: Info) -> Entry {
    Entry { name: name.into(), size: (!info.is_folder).then(|| u32::try_from(info.size).unwrap_or(u32::MAX)) }
}

const fn status(error: Error) -> Status {
    match error {
        Error::Gone => Status::ErrorStorageNotReady,
        Error::NotFound => Status::ErrorStorageNotExist,
        Error::Exists => Status::ErrorStorageExist,
        Error::BadName | Error::Inside => Status::ErrorStorageInvalidName,
        Error::NotEmpty => Status::ErrorStorageDirNotEmpty,
        Error::NotAFolder | Error::IsAFolder => Status::ErrorStorageInvalidParameter,
        Error::Protected => Status::ErrorStorageDenied,
        _ => Status::ErrorStorageInternal,
    }
}
