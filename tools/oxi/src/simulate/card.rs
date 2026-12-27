// SPDX-License-Identifier: GPL-3.0-only

//! The files of the simulated device, in memory. They answer as Momentum does, by its source at `mntm-012`: what is an
//! error there is the same one here.

use std::collections::BTreeMap;

use md5::{Digest as _, Md5};
use oxiflipper_protocol::pb::CommandStatus as Status;

/// How much an SD card of 32 GB says that it has.
const TOTAL: u64 = 31_902_400 * 1024;
/// Names that FAT cannot keep.
const FORBIDDEN: &str = "\"*/:<>?\\|";

pub struct Card {
    /// By their path in small letters, as FAT does not tell them from large ones.
    files: BTreeMap<String, Node>,
    pub is_there: bool,
    /// How many bytes fit on it.
    size: u64,
}

struct Node {
    path: String,
    /// None for a folder.
    content: Option<Vec<u8>>,
}

pub struct Entry {
    pub name: String,
    /// None for a folder.
    pub size: Option<u32>,
}

impl Card {
    /// With what a person could have saved. All of it is made up.
    pub fn new() -> Self {
        let mut card = Self { files: BTreeMap::new(), is_there: true, size: TOTAL };
        for path in ["/ext", "/int", "/ext/infrared", "/ext/nfc", "/ext/subghz"] {
            card.put(path, None);
        }
        let remote = "Filetype: IR signals file\nVersion: 1\n#\nname: Power\ntype: parsed\nprotocol: NEC\n\
                      address: 04 00 00 00\ncommand: 08 00 00 00\n";
        card.put("/ext/infrared/Television.ir", Some(remote.into()));
        card
    }

    pub fn list(&self, path: &str) -> Result<Vec<Entry>, Status> {
        let inside = if path == "/" { "/".to_owned() } else { format!("{}/", self.folder(path)?.path) };
        let is_inside = |node: &&Node| {
            let rest = node.path.get(..inside.len()).filter(|start| start.eq_ignore_ascii_case(&inside));
            rest.is_some() && !node.path[inside.len()..].contains('/')
        };
        Ok(self.files.values().filter(is_inside).map(Node::entry).collect())
    }

    /// What is right in this folder, with the names as they are.
    pub fn files_in<'c>(&'c self, folder: &str) -> impl Iterator<Item = (&'c str, &'c [u8])> {
        let inside = format!("{}/", folder.to_lowercase());
        self.files.iter().filter_map(move |(path, node)| {
            path.strip_prefix(&inside).filter(|name| !name.contains('/'))?;
            Some((&node.path[inside.len()..], node.content.as_deref()?))
        })
    }

    pub fn stat(&self, path: &str) -> Result<Entry, Status> {
        self.find(path).map(Node::entry)
    }

    pub fn read(&self, path: &str) -> Result<&[u8], Status> {
        self.find(path)?.content.as_deref().ok_or(Status::ErrorStorageInvalidParameter)
    }

    pub fn md5(&self, path: &str) -> Result<String, Status> {
        Ok(data_encoding::HEXLOWER.encode(&Md5::digest(self.read(path)?)))
    }

    /// All of it, and what is free.
    pub fn space(&self) -> Result<(u64, u64), Status> {
        self.check_card("/ext")?;
        Ok((self.size, self.free()))
    }

    /// From now on there is no room for more.
    pub fn fill(&mut self) {
        self.size -= self.free();
    }

    pub fn has_room_for(&self, content: &[u8]) -> bool {
        content.len() as u64 <= self.free()
    }

    fn free(&self) -> u64 {
        let used: usize = self.files.values().filter_map(|node| node.content.as_ref()).map(Vec::len).sum();
        self.size - used as u64
    }

    /// Whether a file can be there, before any of it came.
    pub fn check_new(&self, path: &str) -> Result<(), Status> {
        let (folder, name) = path.rsplit_once('/').ok_or(Status::ErrorStorageInvalidName)?;
        self.folder(folder)?;
        let is_plain = |letter: char| matches!(letter, ' '..='~') && !FORBIDDEN.contains(letter);
        if name.is_empty() || !name.chars().all(is_plain) {
            return Err(Status::ErrorStorageInvalidName);
        }
        match self.find(path) {
            Ok(Node { content: None, .. }) => Err(Status::ErrorStorageExist),
            _ => Ok(()),
        }
    }

    /// On a full card, what fits stays there.
    pub fn write(&mut self, path: &str, mut content: Vec<u8>) -> Result<(), Status> {
        self.check_new(path)?;
        self.files.remove(&path.to_lowercase());
        let is_whole = self.has_room_for(&content);
        content.truncate(usize::try_from(self.free()).unwrap_or(usize::MAX));
        self.put(path, Some(content));
        if is_whole { Ok(()) } else { Err(Status::ErrorStorageInternal) }
    }

    pub fn create_folder(&mut self, path: &str) -> Result<(), Status> {
        if self.find(path).is_ok() {
            return Err(Status::ErrorStorageExist);
        }
        self.check_new(path)?;
        self.put(path, None);
        Ok(())
    }

    /// What is not there counts as deleted.
    pub fn delete(&mut self, path: &str, with_contents: bool) -> Result<(), Status> {
        self.check_card(path)?;
        let (path, inside) = (path.to_lowercase(), format!("{}/", path.to_lowercase()));
        if !with_contents && self.files.keys().any(|other| other.starts_with(&inside)) {
            return Err(Status::ErrorStorageDirNotEmpty);
        }
        self.files.retain(|other, _| *other != path && !other.starts_with(&inside));
        Ok(())
    }

    /// Over what has the new name. Unlike Momentum, and like `crates/storage`, it also changes only the case of a name.
    pub fn rename(&mut self, from: &str, to: &str) -> Result<(), Status> {
        self.find(from)?;
        let inside = format!("{}/", from.to_lowercase());
        if to.to_lowercase().starts_with(&inside) {
            return Err(Status::ErrorStorageInvalidName);
        }
        if !from.eq_ignore_ascii_case(to) {
            self.check_new(to)?;
        }
        let moved: Vec<_> =
            self.files.extract_if(.., |path, _| *path == from.to_lowercase() || path.starts_with(&inside)).collect();
        for (_, node) in moved {
            self.put(&format!("{to}{}", &node.path[from.len()..]), node.content);
        }
        Ok(())
    }

    fn put(&mut self, path: &str, content: Option<Vec<u8>>) {
        self.files.insert(path.to_lowercase(), Node { path: path.into(), content });
    }

    fn find(&self, path: &str) -> Result<&Node, Status> {
        self.check_card(path)?;
        self.files.get(&path.to_lowercase()).ok_or(Status::ErrorStorageNotExist)
    }

    fn folder(&self, path: &str) -> Result<&Node, Status> {
        self.find(path).and_then(|node| match node.content {
            None => Ok(node),
            Some(_) => Err(Status::ErrorStorageInvalidParameter),
        })
    }

    fn check_card(&self, path: &str) -> Result<(), Status> {
        let is_on_card = path.eq_ignore_ascii_case("/ext") || path.to_lowercase().starts_with("/ext/");
        if is_on_card && !self.is_there { Err(Status::ErrorStorageNotReady) } else { Ok(()) }
    }
}

impl Node {
    fn entry(&self) -> Entry {
        let name = self.path.rsplit('/').next().unwrap_or_default().to_owned();
        Entry { name, size: self.content.as_ref().map(|content| content.len() as u32) }
    }
}
