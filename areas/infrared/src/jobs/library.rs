// SPDX-License-Identifier: GPL-3.0-only

//! What a library has, found by its index or by reading all of it.

use core::cmp::Ordering;

use oxiflipper_design::{Line, is_same_name};
use oxiflipper_files::Place;
use oxiflipper_infrared::{Code, Group, Index, Message, Spot};
use oxiflipper_ports::Files;
use oxiflipper_storage::{File, Stamp};

use super::{Entry, Result, next, path_of};

/// The index of a library, which is a file beside it.
pub(super) struct Shelf {
    file: File,
    pub(super) index: Index,
}

impl Shelf {
    /// There is none for a library of the person, nor for one of ours that they changed.
    pub(super) async fn of(files: &mut Files<'_>, path: &str) -> Option<Self> {
        let library = files.stat(path_of(path).ok()?).await.ok()?;
        let shelf = Self::any(files, path, Some(library.modified)).await?;
        (u64::from(shelf.index.library) == library.size).then_some(shelf)
    }

    /// The one that has this name, whatever became of the library. `at_least` is how new it has to be.
    pub(super) async fn any(files: &mut Files<'_>, path: &str, at_least: Option<Stamp>) -> Option<Self> {
        let beside = Line::from_format(format_args!("{path}{}", Index::TYPE));
        let there = files.stat(path_of(beside.as_str()).ok()?).await.ok()?;
        let mut file = files.open(path_of(beside.as_str()).ok()?).await.ok()?;
        let index = Index::of(&record(files, &mut file, 0).await?)?;
        let is_whole = index.end() == there.size && at_least.is_none_or(|stamp| stamp <= there.modified);
        is_whole.then_some(Self { file, index })
    }

    pub(super) async fn group(&mut self, files: &mut Files<'_>, at: u8) -> Option<Group> {
        if at >= self.index.names {
            return None;
        }
        Some(Group::of(&record(files, &mut self.file, self.index.name_at(at.into())).await?))
    }

    pub(super) async fn named(&mut self, files: &mut Files<'_>, name: &str) -> Option<Group> {
        for at in 0..self.index.names {
            let group = self.group(files, at).await?;
            if is_same_name(group.name(), name) {
                return Some(group);
            }
        }
        None
    }

    /// The name of the signals that say this.
    pub(super) async fn code(&mut self, files: &mut Files<'_>, message: &Message) -> Option<Group> {
        let wanted = Code::order(message);
        let (mut start, mut end) = (0, self.index.codes);
        while start < end {
            let middle = start + (end - start) / 2;
            let code = Code::of(&record(files, &mut self.file, self.index.code_at(middle)).await?)?;
            match Code::order(&code.message).cmp(&wanted) {
                Ordering::Less => start = middle + 1,
                Ordering::Equal => return self.group(files, code.name).await,
                Ordering::Greater => end = middle,
            }
        }
        None
    }

    pub(super) async fn spot(&mut self, files: &mut Files<'_>, at: u32) -> Option<Spot> {
        Some(Spot::of(&record(files, &mut self.file, self.index.spot_at(at)).await?))
    }
}

pub(super) async fn record<const SIZE: usize>(files: &mut Files<'_>, file: &mut File, at: u64) -> Option<[u8; SIZE]> {
    let mut bytes = [0; SIZE];
    let count = files.read(file, at, &mut bytes).await.ok()?;
    (count == SIZE).then_some(bytes)
}

/// The signals of a library with one name. The first one is number 1.
pub(super) struct Signals<'a> {
    pub(super) path: &'a str,
    name: &'a str,
    /// The first one that is wanted.
    from: u32,
    pub(super) number: u32,
    last: Option<u32>,
    /// Where the file says which device this one is of. 0 when it does not.
    pub(super) model: u32,
    place: Option<Place>,
    way: Way,
}

/// How the next signal is found.
pub(super) enum Way {
    Unknown,
    /// By the index. `left` is how often this one still goes out.
    Index {
        shelf: Shelf,
        group: Group,
        place: Place,
        left: u8,
    },
    /// By reading all that is before it.
    Reading,
}

impl<'a> Signals<'a> {
    pub(super) const fn new(path: &'a str, name: &'a str, from: u32) -> Self {
        Self { path, name, from, number: 0, last: None, model: 0, place: Some(Place::START), way: Way::Unknown }
    }

    /// The next one, and whether it is the one before again.
    pub(super) async fn next(
        &mut self,
        files: &mut Files<'_>,
        file: &mut File,
        lengths: &mut [u32],
    ) -> Result<Option<(Entry, bool)>> {
        if let Way::Unknown = self.way {
            self.way = self.by_index(files).await.unwrap_or(Way::Reading);
        }
        if let Way::Index { .. } = self.way {
            match self.next_spot(files).await {
                Some(None) => return Ok(None),
                Some(Some((place, is_again))) => {
                    let entry = next(files, file, place, lengths).await?;
                    if let Some(entry) = entry.filter(|entry| is_same_name(entry.name.as_str(), self.name)) {
                        return Ok(Some((entry, is_again)));
                    }
                }
                None => {}
            }
            // It is not the index of this file, whatever it says. The number is still the one that is wanted.
            (self.from, self.number, self.way) = (self.number.max(1), 0, Way::Reading);
        }
        while let Some(place) = self.place {
            let Some(entry) = next(files, file, place, lengths).await? else { break };
            self.place = entry.next;
            let [before, after] = entry.models;
            self.model = if before > 0 { before } else { self.model };
            let is_it = is_same_name(entry.name.as_str(), self.name);
            let is_again = self.last == Some(entry.digest);
            if is_it {
                (self.number, self.last) = (self.number + u32::from(!is_again), Some(entry.digest));
            }
            if is_it && self.number >= self.from {
                return Ok(Some((entry, is_again)));
            }
            self.model = if after > 0 { after } else { self.model };
        }
        Ok(None)
    }

    async fn by_index(&self, files: &mut Files<'_>) -> Option<Way> {
        let mut shelf = Shelf::of(files, self.path).await?;
        let group = shelf.named(files, self.name).await?;
        Some(Way::Index { shelf, group, place: Place::START, left: 0 })
    }

    /// Where the next one is, and whether it is the one before again. There is none after the last one, and no answer
    /// when the index has none.
    async fn next_spot(&mut self, files: &mut Files<'_>) -> Option<Option<(Place, bool)>> {
        let Way::Index { shelf, group, place, left } = &mut self.way else { return None };
        if let Some(less) = left.checked_sub(1) {
            *left = less;
            return Some(Some((*place, true)));
        }
        self.number = (self.number + 1).max(self.from);
        if self.number > group.count {
            return Some(None);
        }
        let spot = shelf.spot(files, group.first + self.number - 1).await?;
        (*place, *left, self.model) = (spot.place, spot.times.saturating_sub(1), spot.model);
        Some(Some((spot.place, false)))
    }
}
