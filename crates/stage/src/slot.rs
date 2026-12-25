// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;

use oxiflipper_design::is_same_name;
use oxiflipper_kit::{Card, Entry, Files, Over, Trouble};

/// The slot with a card in memory. What the card does wrong is a value, so a test can ask for it.
#[derive(Clone, Default)]
pub struct Slot {
    files: BTreeMap<String, Vec<u8>>,
    /// Outside of the folder of the app. Their names start with `/`, and they can only be read.
    chosen: BTreeMap<String, Vec<u8>>,
    /// Every call gives this.
    pub trouble: Option<Trouble>,
    /// How many bytes can still be saved.
    pub room: Option<usize>,
}

impl Slot {
    pub fn new(card: Card) -> Self {
        match card {
            Card::Out => Self { trouble: Some(Trouble::NoCard), ..Self::default() },
            Card::In(files) => {
                let files = files.iter().map(|(name, text)| ((*name).to_owned(), text.as_bytes().to_vec())).collect();
                Self { files, ..Self::default() }
            }
        }
    }

    /// Puts a file where the app cannot look for it by itself.
    pub fn choose(&mut self, name: &str, text: &[u8]) {
        assert!(name.starts_with('/'), "it is in the folder of the app");
        self.chosen.insert(name.to_owned(), text.to_vec());
    }

    pub fn put(&mut self, name: &str, text: &[u8]) {
        self.files.insert(name.to_owned(), text.to_vec());
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        str::from_utf8(self.files.get(name)?).ok()
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    fn is_there(&self) -> Result<(), Trouble> {
        self.trouble.map_or(Ok(()), Err)
    }

    /// The name as the card has it, which finds "Home" by "home".
    fn find(&self, name: &str) -> Option<String> {
        self.names().find(|other| is_same_name(other, name)).map(str::to_owned)
    }

    pub(crate) fn has(&self, name: &str) -> bool {
        self.find(name).is_some()
    }
}

/// What FAT and Momentum refuse, and what leads out of the folder.
pub(crate) fn is_name(name: &str) -> bool {
    name.split('/').all(|part| {
        let is_clear = |letter: char| !letter.is_control() && !r#"\:*?"<>|"#.contains(letter);
        !part.is_empty() && part.chars().all(is_clear) && !part.ends_with(['.', ' '])
    })
}

impl Files for Slot {
    fn list(&mut self, folder: &str, each: &mut dyn FnMut(Entry<'_>) -> bool) -> Result<(), Trouble> {
        self.is_there()?;
        let mut folders = Vec::new();
        for (name, text) in &self.files {
            let rest = if folder.is_empty() {
                name.as_str()
            } else {
                let rest = name.strip_prefix(folder).and_then(|rest| rest.strip_prefix('/'));
                let Some(rest) = rest else { continue };
                rest
            };
            let entry = match rest.split_once('/') {
                Some((inner, _)) if folders.contains(&inner) => continue,
                Some((inner, _)) => {
                    folders.push(inner);
                    Entry { name: inner, is_folder: true, size: 0 }
                }
                None => Entry { name: rest, is_folder: false, size: text.len() as u32 },
            };
            if !each(entry) {
                break;
            }
        }
        Ok(())
    }

    fn read(&mut self, name: &str, from: u32, into: &mut [u8]) -> Result<usize, Trouble> {
        self.is_there()?;
        let text = match self.find(name) {
            Some(name) => self.files.get(&name),
            None => self.chosen.get(name),
        };
        let rest = text.ok_or(Trouble::Gone)?.get(from as usize..).unwrap_or_default();
        let count = rest.len().min(into.len());
        into[..count].copy_from_slice(&rest[..count]);
        Ok(count)
    }

    fn save(&mut self, name: &str, over: Over, fill: &mut dyn FnMut(&mut [u8]) -> usize) -> Result<(), Trouble> {
        self.is_there()?;
        if !is_name(name) {
            return Err(Trouble::BadName);
        }
        let before = self.find(name);
        if over == Over::Nothing && before.is_some() {
            return Err(Trouble::Taken);
        }
        let mut text = Vec::new();
        loop {
            // An odd size, because an app may not count on one.
            let mut piece = [0; 37];
            let count = fill(&mut piece);
            if count == 0 {
                break;
            }
            text.extend_from_slice(&piece[..count]);
            if self.room.is_some_and(|room| text.len() > room) {
                return Err(Trouble::Full);
            }
        }
        self.files.insert(before.unwrap_or_else(|| name.to_owned()), text);
        Ok(())
    }

    fn rename(&mut self, name: &str, to: &str) -> Result<(), Trouble> {
        self.is_there()?;
        if !is_name(to) {
            return Err(Trouble::BadName);
        }
        let name = self.find(name).ok_or(Trouble::Gone)?;
        if self.find(to).is_some_and(|other| other != name) {
            return Err(Trouble::Taken);
        }
        let text = self.files.remove(&name).ok_or(Trouble::Gone)?;
        self.files.insert(to.to_owned(), text);
        Ok(())
    }

    fn delete(&mut self, name: &str) -> Result<(), Trouble> {
        self.is_there()?;
        let name = self.find(name).ok_or(Trouble::Gone)?;
        self.files.remove(&name);
        Ok(())
    }
}
