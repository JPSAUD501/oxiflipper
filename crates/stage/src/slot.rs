// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;

use oxiflipper_design::{Line, is_same_name};
use oxiflipper_kit::{Card, Entry, Files, Over, Right, Rights, Trouble, shipped_name};

const TOP: &str = "/ext";
/// What the card changes as one.
const BLOCK: usize = 512;

/// The slot with a card in memory. What the card does wrong is a value, so a test can ask for it.
///
/// A name is one from the folder of the app, or one from the top of the card that starts with `/ext`.
#[derive(Clone, Default)]
pub struct Slot {
    files: BTreeMap<String, Vec<u8>>,
    /// Outside of the folder of the app, with their whole names.
    others: BTreeMap<String, Vec<u8>>,
    /// The folder of the app, once it is known which one that is.
    home: String,
    /// Every call gives this.
    pub trouble: Option<Trouble>,
    /// How many bytes can still be saved.
    pub room: Option<usize>,
    /// How many more times something is written to it, up to 512 bytes each, before somebody pulls the card out.
    pub writes: Option<usize>,
}

impl Slot {
    pub fn new(card: Card) -> Self {
        match card {
            Card::Out => Self { trouble: Some(Trouble::NoCard), ..Self::default() },
            Card::In(files) => {
                let mut slot = Self::default();
                files.iter().for_each(|(name, text)| slot.put(name, text.as_bytes()));
                slot
            }
        }
    }

    /// This is the slot of the app with this folder.
    pub(crate) fn give_to(&mut self, folder: &str) {
        self.home = format!("{TOP}/apps_data/{folder}");
        let others = std::mem::take(&mut self.others);
        others.into_iter().for_each(|(name, text)| self.put(&name, &text));
    }

    /// Puts a file where the app cannot look for it by itself.
    pub fn choose(&mut self, name: &str, text: &[u8]) {
        assert!(name.starts_with('/'), "it is in the folder of the app");
        self.put(name, text);
    }

    pub fn put(&mut self, name: &str, text: &[u8]) {
        let (name, is_own) = self.own(name).map_or((name, false), |own| (own, true));
        let files = if is_own { &mut self.files } else { &mut self.others };
        files.insert(name.to_owned(), text.to_vec());
    }

    pub fn bytes(&self, name: &str) -> Option<&[u8]> {
        self.files.get(name).or_else(|| self.others.get(name)).map(Vec::as_slice)
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        str::from_utf8(self.bytes(name)?).ok()
    }

    /// Those in the folder of the app.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    fn is_there(&self) -> Result<(), Trouble> {
        self.trouble.map_or(Ok(()), Err)
    }

    /// Something is written. After the last time that a test allows, the card is out.
    fn wear(&mut self) -> Result<(), Trouble> {
        self.is_there()?;
        if let Some(left) = &mut self.writes {
            let Some(less) = left.checked_sub(1) else {
                self.trouble = Some(Trouble::NoCard);
                return Err(Trouble::NoCard);
            };
            *left = less;
        }
        Ok(())
    }

    /// The same file by the name that it has from the folder of the app, when it is in there.
    fn own<'a>(&self, name: &'a str) -> Option<&'a str> {
        let is_whole = name.starts_with('/');
        if is_whole { inside(name, &self.home).filter(|_| !self.home.is_empty()) } else { Some(name) }
    }

    /// The name as the card has it, which finds "Home" by "home".
    fn find(&self, name: &str) -> Option<String> {
        let (files, name) = self.own(name).map_or((&self.others, name), |own| (&self.files, own));
        files.keys().find(|other| is_same_name(other, name)).cloned()
    }

    pub(crate) fn has(&self, name: &str) -> bool {
        self.find(name).is_some()
    }

    fn file(&mut self, name: &str) -> Result<&mut Vec<u8>, Trouble> {
        self.is_there()?;
        let name = self.find(name).ok_or(Trouble::Gone)?;
        let files = if name.starts_with('/') { &mut self.others } else { &mut self.files };
        files.get_mut(&name).ok_or(Trouble::Gone)
    }

    /// The name for a file that is made here.
    fn new_name(&self, name: &str) -> Result<String, Trouble> {
        let name = self.own(name).unwrap_or(name);
        let plain = if name.starts_with('/') { inside(name, TOP).ok_or(Trouble::BadName)? } else { name };
        let files = if name.starts_with('/') { &self.others } else { &self.files };
        if !is_name(plain) || files.keys().any(|file| inside(name, file).is_some()) {
            return Err(Trouble::BadName);
        }
        if files.keys().any(|file| inside(file, name).is_some()) {
            return Err(Trouble::Taken);
        }
        Ok(name.to_owned())
    }

    fn move_to(&mut self, name: &str, to: String) -> Result<(), Trouble> {
        let name = self.find(name).ok_or(Trouble::Gone)?;
        self.wear()?;
        let text = self.files.remove(&name).or_else(|| self.others.remove(&name)).ok_or(Trouble::Gone)?;
        self.put(&to, &text);
        Ok(())
    }
}

/// The rest of the name, when it is of something in this folder.
fn inside<'a>(name: &'a str, folder: &str) -> Option<&'a str> {
    let (start, rest) = name.split_at_checked(folder.len())?;
    rest.strip_prefix('/').filter(|_| is_same_name(start, folder))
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
        let own = if is_same_name(folder, &self.home) { Some("") } else { self.own(folder) };
        let found: Vec<(String, &Vec<u8>)> = match own {
            Some("") => self.files.iter().map(|(name, text)| (name.clone(), text)).collect(),
            Some(own) => {
                let inner = self.files.iter().filter_map(|(name, text)| Some((inside(name, own)?.to_owned(), text)));
                inner.collect()
            }
            None => {
                // The folder of the app is one of those on the card.
                let own = self.files.iter().map(|(name, text)| (format!("{}/{name}", self.home), text));
                let others = self.others.iter().map(|(name, text)| (name.clone(), text));
                own.chain(others).filter_map(|(name, text)| Some((inside(&name, folder)?.to_owned(), text))).collect()
            }
        };
        if found.is_empty() && own != Some("") && !is_same_name(folder, TOP) {
            return Err(Trouble::Gone);
        }
        let mut folders: Vec<&str> = Vec::new();
        for (name, text) in &found {
            let entry = match name.split_once('/') {
                Some((inner, _)) if folders.iter().any(|folder| is_same_name(folder, inner)) => continue,
                Some((inner, _)) => {
                    folders.push(inner);
                    Entry { name: inner, is_folder: true, size: 0 }
                }
                None => Entry { name, is_folder: false, size: text.len() as u32 },
            };
            if !each(entry) {
                break;
            }
        }
        Ok(())
    }

    fn read(&mut self, name: &str, from: u32, into: &mut [u8]) -> Result<usize, Trouble> {
        let rest = self.file(name)?.get(from as usize..).unwrap_or_default();
        let count = rest.len().min(into.len());
        into[..count].copy_from_slice(&rest[..count]);
        Ok(count)
    }

    fn save(&mut self, name: &str, over: Over, fill: &mut dyn FnMut(&mut [u8]) -> usize) -> Result<(), Trouble> {
        self.is_there()?;
        let new = self.new_name(name)?;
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
            self.wear()?;
            text.extend_from_slice(&piece[..count]);
            if self.room.is_some_and(|room| text.len() > room) {
                return Err(Trouble::Full);
            }
        }
        // Only this makes it a file.
        self.wear()?;
        self.put(&before.unwrap_or(new), &text);
        Ok(())
    }

    fn size(&mut self, name: &str) -> Result<u32, Trouble> {
        Ok(self.file(name)?.len() as u32)
    }

    fn write(&mut self, name: &str, at: u32, bytes: &[u8]) -> Result<usize, Trouble> {
        let (size, mut at) = (self.file(name)?.len(), at as usize);
        let count = bytes.len().min(size.saturating_sub(at));
        let mut rest = &bytes[..count];
        while !rest.is_empty() {
            let (piece, others) = rest.split_at(rest.len().min(BLOCK - at % BLOCK));
            self.wear()?;
            self.file(name)?[at..at + piece.len()].copy_from_slice(piece);
            at += piece.len();
            rest = others;
        }
        Ok(count)
    }

    fn add(&mut self, name: &str, bytes: &[u8]) -> Result<(), Trouble> {
        self.is_there()?;
        let name = match self.find(name) {
            Some(name) => name,
            None => {
                let new = self.new_name(name)?;
                self.wear()?;
                self.put(&new, &[]);
                new
            }
        };
        for piece in bytes.chunks(BLOCK) {
            if let Some(room) = &mut self.room {
                *room = room.checked_sub(piece.len()).ok_or(Trouble::Full)?;
            }
            self.wear()?;
            self.file(&name)?.extend_from_slice(piece);
        }
        Ok(())
    }

    fn make(&mut self, name: &str, size: u32) -> Result<(), Trouble> {
        self.is_there()?;
        let new = self.new_name(name)?;
        if self.has(name) {
            return Err(Trouble::Taken);
        }
        let size = size as usize;
        if let Some(room) = &mut self.room {
            *room = room.checked_sub(size).ok_or(Trouble::Full)?;
        }
        self.wear()?;
        // What was there before is anything but zeros.
        self.put(&new, &vec![0xE5; size]);
        Ok(())
    }

    fn replace(&mut self, name: &str, to: &str) -> Result<(), Trouble> {
        self.is_there()?;
        let new = self.new_name(to)?;
        let (from, over) = (self.find(name).ok_or(Trouble::Gone)?, self.find(to));
        if over.as_ref() == Some(&from) {
            return self.rename(name, to);
        }
        self.move_to(&from, over.unwrap_or(new))
    }

    fn rename(&mut self, name: &str, to: &str) -> Result<(), Trouble> {
        self.is_there()?;
        let new = self.new_name(to)?;
        let name = self.find(name).ok_or(Trouble::Gone)?;
        if self.find(to).is_some_and(|other| other != name) {
            return Err(Trouble::Taken);
        }
        self.move_to(&name, new)
    }

    fn delete(&mut self, name: &str) -> Result<(), Trouble> {
        self.is_there()?;
        let name = self.find(name).ok_or(Trouble::Gone)?;
        self.wear()?;
        self.files.remove(&name).or_else(|| self.others.remove(&name)).map(|_| ()).ok_or(Trouble::Gone)
    }
}

/// The card as far as an app gets.
pub(crate) struct Reach<'a> {
    pub slot: &'a mut Slot,
    pub rights: Rights,
    /// What the person chose last.
    pub chosen: Option<&'a Line>,
    /// What comes with the app.
    pub shipped: &'a mut Slot,
}

impl Reach<'_> {
    /// What comes with the app is read out of its package, which is on the card too. None is that the name is of
    /// something else.
    fn shipped<T>(
        &mut self,
        name: &str,
        read: impl FnOnce(&mut Slot, &str) -> Result<T, Trouble>,
    ) -> Option<Result<T, Trouble>> {
        let name = shipped_name(name)?;
        Some(self.slot.is_there().and_then(|()| read(self.shipped, name)))
    }

    fn can(&self, right: Right, name: &str) -> Result<(), Trouble> {
        if shipped_name(name).is_some() {
            return Err(Trouble::Protected);
        }
        let is_home = is_same_name(name, &self.slot.home);
        let can = is_home || self.slot.own(name).is_some() || self.rights.has(right);
        if can { Ok(()) } else { Err(Trouble::NotAllowed) }
    }

    fn can_read(&self, name: &str) -> Result<(), Trouble> {
        let is_chosen = self.chosen.is_some_and(|chosen| is_same_name(chosen.as_str(), name));
        if is_chosen { Ok(()) } else { self.can(Right::AllFiles, name) }
    }
}

impl Files for Reach<'_> {
    fn list(&mut self, folder: &str, each: &mut dyn FnMut(Entry<'_>) -> bool) -> Result<(), Trouble> {
        if let Some(listed) = self.shipped(folder, |shipped, folder| shipped.list(folder, each)) {
            return listed;
        }
        self.can(Right::AllFiles, folder)?;
        self.slot.list(folder, each)
    }

    fn read(&mut self, name: &str, from: u32, into: &mut [u8]) -> Result<usize, Trouble> {
        if let Some(count) = self.shipped(name, |shipped, name| shipped.read(name, from, into)) {
            return count;
        }
        self.can_read(name)?;
        self.slot.read(name, from, into)
    }

    fn save(&mut self, name: &str, over: Over, fill: &mut dyn FnMut(&mut [u8]) -> usize) -> Result<(), Trouble> {
        self.can(Right::Write, name)?;
        self.slot.save(name, over, fill)
    }

    fn size(&mut self, name: &str) -> Result<u32, Trouble> {
        if let Some(size) = self.shipped(name, Slot::size) {
            return size;
        }
        self.can_read(name)?;
        self.slot.size(name)
    }

    fn write(&mut self, name: &str, at: u32, bytes: &[u8]) -> Result<usize, Trouble> {
        self.can(Right::Write, name)?;
        self.slot.write(name, at, bytes)
    }

    fn add(&mut self, name: &str, bytes: &[u8]) -> Result<(), Trouble> {
        self.can(Right::Write, name)?;
        self.slot.add(name, bytes)
    }

    fn make(&mut self, name: &str, size: u32) -> Result<(), Trouble> {
        self.can(Right::Write, name)?;
        self.slot.make(name, size)
    }

    fn replace(&mut self, name: &str, to: &str) -> Result<(), Trouble> {
        self.can(Right::Write, name)?;
        self.can(Right::Write, to)?;
        self.slot.replace(name, to)
    }

    fn rename(&mut self, name: &str, to: &str) -> Result<(), Trouble> {
        self.can(Right::Write, name)?;
        self.can(Right::Write, to)?;
        self.slot.rename(name, to)
    }

    fn delete(&mut self, name: &str) -> Result<(), Trouble> {
        self.can(Right::Write, name)?;
        self.slot.delete(name)
    }
}
