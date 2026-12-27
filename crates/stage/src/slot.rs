// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, BTreeSet};

use oxiflipper_design::{Line, is_same_name};
use oxiflipper_kit::{Card, DateTime, Entry, Files, Over, Right, Rights, Space, Trouble, shipped_name};

const TOP: &str = "/ext";
/// What the card changes as one.
const BLOCK: usize = 512;
/// How large the card is.
const TOTAL: u64 = 32_000_000_000;

/// The slot with a card in memory. What the card does wrong is a value, so a test can ask for it.
///
/// A name is one from the folder of the app, or one from the top of the card that starts with `/ext`.
#[derive(Clone, Default)]
pub struct Slot {
    files: BTreeMap<String, Vec<u8>>,
    /// Outside of the folder of the app, with their whole names.
    others: BTreeMap<String, Vec<u8>>,
    /// Those that were made or that had a file once, each by a name as the files have it.
    folders: BTreeSet<String>,
    /// When a file or a folder was changed, for those that did it at a time that was known.
    changed: BTreeMap<String, DateTime>,
    /// What the clock says, which is what a file gets that is changed now.
    pub now: Option<DateTime>,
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

    /// This folder as a person finds it on the card. `folder` is as an app names it, so "" is its own.
    pub(crate) fn place(&self, folder: &str) -> String {
        let whole = if folder.starts_with('/') { folder.to_owned() } else { format!("{}/{folder}", self.home) };
        whole.trim_start_matches(TOP).trim_matches('/').to_owned()
    }

    /// This is the slot of the app with this folder.
    pub(crate) fn give_to(&mut self, folder: &str) {
        self.home = format!("{TOP}/apps_data/{folder}");
        let (others, folders) = (std::mem::take(&mut self.others), std::mem::take(&mut self.folders));
        for (name, text) in others {
            let changed = self.changed.remove(&name);
            self.put_as(&name, text, changed);
        }
        for name in folders {
            let name = self.own(&name).unwrap_or(&name).to_owned();
            self.add_folder(&name);
        }
    }

    /// Puts a file where the app cannot look for it by itself.
    pub fn choose(&mut self, name: &str, text: &[u8]) {
        assert!(name.starts_with('/'), "it is in the folder of the app");
        self.put(name, text);
    }

    pub fn put(&mut self, name: &str, text: &[u8]) {
        self.put_as(name, text.to_vec(), self.now);
    }

    fn put_as(&mut self, name: &str, text: Vec<u8>, changed: Option<DateTime>) {
        let (name, is_own) = self.own(name).map_or((name, false), |own| (own, true));
        let name = name.to_owned();
        if let Some((folder, _)) = name.rsplit_once('/') {
            self.add_folder(folder);
        }
        self.date(&name, changed);
        let files = if is_own { &mut self.files } else { &mut self.others };
        files.insert(name, text);
    }

    fn date(&mut self, name: &str, changed: Option<DateTime>) {
        match changed {
            Some(time) => self.changed.insert(name.to_owned(), time),
            None => self.changed.remove(name),
        };
    }

    /// With those that it is in.
    fn add_folder(&mut self, name: &str) {
        let ends = name.match_indices('/').map(|(at, _)| at).chain([name.len()]);
        for folder in ends.map(|end| &name[..end]).filter(|folder| !matches!(*folder, "" | TOP)) {
            if !self.folders.iter().any(|other| is_same_name(other, folder)) {
                self.folders.insert(folder.to_owned());
            }
        }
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

    fn find_folder(&self, name: &str) -> Option<String> {
        let name = self.own(name).unwrap_or(name);
        self.folders.iter().find(|other| is_same_name(other, name)).cloned()
    }

    /// Whether the card itself or the folder of the app is what this name is for.
    fn is_top(&self, name: &str) -> bool {
        name.is_empty() || is_same_name(name, TOP) || is_same_name(name, &self.home)
    }

    pub(crate) fn has(&self, name: &str) -> bool {
        self.find(name).is_some() || self.find_folder(name).is_some()
    }

    fn file(&mut self, name: &str) -> Result<&mut Vec<u8>, Trouble> {
        self.is_there()?;
        let is_folder = self.is_top(name) || self.find_folder(name).is_some();
        let name = self.find(name).ok_or(if is_folder { Trouble::BadName } else { Trouble::Gone })?;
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
        if self.find_folder(name).is_some() {
            return Err(Trouble::Taken);
        }
        Ok(name.to_owned())
    }

    fn move_to(&mut self, name: &str, to: &str) -> Result<(), Trouble> {
        let name = self.find(name).ok_or(Trouble::Gone)?;
        self.wear()?;
        let text = self.files.remove(&name).or_else(|| self.others.remove(&name)).ok_or(Trouble::Gone)?;
        let changed = self.changed.remove(&name);
        self.put_as(to, text, changed);
        Ok(())
    }

    /// A folder goes with all that is in it.
    fn move_folder(&mut self, folder: &str, to: &str) -> Result<(), Trouble> {
        if inside(to, folder).is_some() {
            return Err(Trouble::BadName);
        }
        self.wear()?;
        self.folders.remove(folder);
        let in_it = |name: &String| inside(name, folder).map(|rest| (name.clone(), format!("{to}/{rest}")));
        let files: Vec<_> = self.files.keys().chain(self.others.keys()).filter_map(in_it).collect();
        let folders: Vec<_> = self.folders.iter().filter_map(in_it).collect();
        self.add_folder(to);
        for (name, to) in folders {
            self.folders.remove(&name);
            self.add_folder(&to);
        }
        for (name, to) in files {
            let text = self.files.remove(&name).or_else(|| self.others.remove(&name)).unwrap_or_default();
            let changed = self.changed.remove(&name);
            self.put_as(&to, text, changed);
        }
        Ok(())
    }

    /// All files and folders by their names, and the folders with a `/` at the end.
    fn all(&self, is_own: bool) -> Vec<(String, u32)> {
        let files = if is_own { &self.files } else { &self.others };
        let folders = self.folders.iter().filter(|name| name.starts_with('/') != is_own);
        let mut all: Vec<_> = folders.map(|name| (format!("{name}/"), 0)).collect();
        all.extend(files.iter().map(|(name, text)| (name.clone(), text.len() as u32)));
        all.sort();
        all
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
        // What is in the folder, and by which name the card has it.
        let found: Vec<(String, String, u32)> = match own {
            Some("") => self.all(true).into_iter().map(|(name, size)| (name.clone(), name, size)).collect(),
            Some(own) => {
                let inner = |(name, size): (String, u32)| Some((inside(&name, own)?.to_owned(), name, size));
                self.all(true).into_iter().filter_map(inner).collect()
            }
            None => {
                // The folder of the app is one of those on the card.
                let own = self.all(true).into_iter().map(|(name, size)| (format!("{}/{name}", self.home), name, size));
                let others = self.all(false).into_iter().map(|(name, size)| (name.clone(), name, size));
                let inner = |(name, own, size): (String, _, _)| Some((inside(&name, folder)?.to_owned(), own, size));
                own.chain(others).filter_map(inner).collect()
            }
        };
        if found.is_empty() && !self.is_top(folder) {
            return Err(Trouble::Gone);
        }
        let mut folders: Vec<&str> = Vec::new();
        let mut place = 0;
        for (name, own, size) in &found {
            let (name, is_folder) = match name.split_once('/') {
                // It is the folder itself.
                Some(("", _)) => continue,
                Some((inner, _)) if folders.iter().any(|folder| is_same_name(folder, inner)) => continue,
                Some((inner, _)) => {
                    folders.push(inner);
                    (inner, true)
                }
                None if name.is_empty() => continue,
                None => (name.as_str(), false),
            };
            let changed = self.changed.get(own).copied().filter(|_| !is_folder);
            if !each(Entry { name, is_folder, size: if is_folder { 0 } else { *size }, changed, place }) {
                break;
            }
            place += 1;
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
            self.date(&self.find(name).unwrap_or_default(), self.now);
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
            self.date(&name, self.now);
        }
        Ok(())
    }

    fn shorten(&mut self, name: &str, size: u32) -> Result<(), Trouble> {
        if self.file(name)?.len() > size as usize {
            self.wear()?;
            self.file(name)?.truncate(size as usize);
            self.date(&self.find(name).unwrap_or_default(), self.now);
        }
        Ok(())
    }

    fn lengthen(&mut self, name: &str, size: u32) -> Result<u32, Trouble> {
        /// What the device does in one call.
        const PART: usize = 1 << 18;
        let length = self.file(name)?.len();
        let more = (size as usize).saturating_sub(length).min(PART);
        if more > 0 {
            if let Some(room) = &mut self.room {
                *room = room.checked_sub(more).ok_or(Trouble::Full)?;
            }
            self.wear()?;
            self.file(name)?.resize(length + more, 0);
            self.date(&self.find(name).unwrap_or_default(), self.now);
        }
        Ok((length + more) as u32)
    }

    fn replace(&mut self, name: &str, to: &str) -> Result<(), Trouble> {
        self.is_there()?;
        let new = self.new_name(to)?;
        let (from, over) = (self.find(name).ok_or(Trouble::Gone)?, self.find(to));
        if over.as_ref() == Some(&from) {
            return self.rename(name, to);
        }
        self.move_to(&from, &over.unwrap_or(new))
    }

    fn rename(&mut self, name: &str, to: &str) -> Result<(), Trouble> {
        self.is_there()?;
        let new = self.new_name(to)?;
        let folder = self.find_folder(name);
        let name = self.find(name).or(folder.clone()).ok_or(Trouble::Gone)?;
        if self.find(to).is_some_and(|other| other != name) {
            return Err(Trouble::Taken);
        }
        if folder.is_some() { self.move_folder(&name, &new) } else { self.move_to(&name, &new) }
    }

    fn delete(&mut self, name: &str) -> Result<(), Trouble> {
        self.is_there()?;
        if self.is_top(name) {
            return Err(Trouble::BadName);
        }
        if let Some(folder) = self.find_folder(name) {
            let mut is_empty = true;
            self.list(name, &mut |_| {
                is_empty = false;
                false
            })?;
            if !is_empty {
                return Err(Trouble::Protected);
            }
            self.wear()?;
            self.folders.remove(&folder);
            return Ok(());
        }
        let name = self.find(name).ok_or(Trouble::Gone)?;
        self.wear()?;
        self.changed.remove(&name);
        self.files.remove(&name).or_else(|| self.others.remove(&name)).map(|_| ()).ok_or(Trouble::Gone)
    }

    fn make_folder(&mut self, name: &str) -> Result<(), Trouble> {
        self.is_there()?;
        if self.is_top(name) || self.find_folder(name).is_some() {
            return Ok(());
        }
        let new = self.new_name(name)?;
        if self.find(name).is_some() {
            return Err(Trouble::Taken);
        }
        self.wear()?;
        self.add_folder(&new);
        Ok(())
    }

    fn space(&mut self) -> Result<Space, Trouble> {
        self.is_there()?;
        let used: usize = self.files.values().chain(self.others.values()).map(Vec::len).sum();
        let free = self.room.map_or(TOTAL - used as u64, |room| room as u64);
        Ok(Space { total: TOTAL, free })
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

    fn lengthen(&mut self, name: &str, size: u32) -> Result<u32, Trouble> {
        self.can(Right::Write, name)?;
        self.slot.lengthen(name, size)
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

    fn shorten(&mut self, name: &str, size: u32) -> Result<(), Trouble> {
        self.can(Right::Write, name)?;
        self.slot.shorten(name, size)
    }

    fn make_folder(&mut self, name: &str) -> Result<(), Trouble> {
        self.can(Right::Write, name)?;
        self.slot.make_folder(name)
    }

    fn space(&mut self) -> Result<Space, Trouble> {
        self.slot.space()
    }
}
