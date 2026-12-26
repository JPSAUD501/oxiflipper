// SPDX-License-Identifier: GPL-3.0-only

//! Makes the index of a library of infrared signals. See [`Index`] for what is in it.

use std::collections::BTreeMap;

use oxiflipper_files::{Header, Place, parts};
use oxiflipper_infrared::{Code, File, Group, Index, KINDS, Message, Raw, Signal, SignalReader, Spot, model, name};

/// Why there is no index: the line, and what is wrong with it.
#[derive(Debug)]
pub struct Flaw {
    pub line: u32,
    pub what: &'static str,
}

impl std::fmt::Display for Flaw {
    fn fmt(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(to, "line {}: {}", self.line, self.what)
    }
}

impl std::error::Error for Flaw {}

impl From<oxiflipper_files::Error> for Flaw {
    fn from(error: oxiflipper_files::Error) -> Self {
        Self { line: error.line, what: "it is not as it should be" }
    }
}

struct Entry {
    name: String,
    place: Place,
    model: u32,
    /// All that it says, without its name.
    text: Vec<u8>,
    /// What it is, when a protocol knows it.
    message: Option<Message>,
}

/// A library that comes with the firmware has no signal that is damaged, so one is a mistake.
pub fn index(library: &[u8]) -> Result<Vec<u8>, Flaw> {
    let entries = read(library)?;
    let mut names: Vec<&str> = Vec::new();
    for entry in &entries {
        if !names.iter().any(|name| name.eq_ignore_ascii_case(&entry.name)) {
            names.push(&entry.name);
        }
    }

    let mut groups = Vec::new();
    let mut spots: Vec<Spot> = Vec::new();
    // How often each code has each name. A few remotes were recorded with a mistake.
    let mut codes: BTreeMap<_, (Message, BTreeMap<u8, u32>)> = BTreeMap::new();
    for (at, name) in (0_u8..).zip(&names) {
        let first = spots.len();
        let mut last: Option<&Entry> = None;
        for entry in entries.iter().filter(|entry| entry.name.eq_ignore_ascii_case(name)) {
            match spots.last_mut().filter(|_| last.is_some_and(|last| last.text == entry.text)) {
                Some(spot) => spot.times += 1,
                None => spots.push(Spot { place: entry.place, model: entry.model, times: 1 }),
            }
            last = Some(entry);
            if let Some(message) = entry.message {
                let (_, names) = codes.entry(Code::order(&message)).or_insert((message, BTreeMap::new()));
                *names.entry(at).or_default() += 1;
            }
        }
        let count = spots.len() - first;
        let group = Group::new(name, first as u32, count as u32);
        groups.push(group.ok_or(Flaw { line: 0, what: "a name is too long for an index" })?);
    }
    let codes: Vec<Code> = codes
        .into_values()
        .map(|(message, names)| {
            // Of two that are there as often, the one that comes first in the library.
            let best = names.iter().max_by_key(|(at, count)| (**count, u8::MAX - **at)).map_or(0, |(at, _)| *at);
            Code { message, name: best }
        })
        .collect();

    let head = Index {
        library: library.len() as u32,
        names: u8::try_from(groups.len()).map_err(|_| Flaw { line: 0, what: "too many names for an index" })?,
        spots: spots.len() as u32,
        codes: codes.len() as u32,
    };
    let mut bytes = head.to_bytes().to_vec();
    groups.iter().for_each(|group| bytes.extend(group.to_bytes()));
    spots.iter().for_each(|spot| bytes.extend(spot.to_bytes()));
    codes.iter().for_each(|code| bytes.extend(code.to_bytes()));
    Ok(bytes)
}

fn read(library: &[u8]) -> Result<Vec<Entry>, Flaw> {
    let mut header = Header::new(KINDS);
    let mut kind = None;
    let mut lengths = [0; Raw::MOST];
    let mut reader = SignalReader::new(&mut lengths);
    let mut entries: Vec<Entry> = Vec::new();
    let mut last_model = 0;
    parts(library, |part| {
        if let Some((found, _)) = header.read(&part)? {
            kind = Some(found);
        }
        // The signals before this one are over, so what is wrong is said before the next one begins.
        let message = match reader.read(&part)? {
            Some(Signal::Known(message)) => Some(message),
            Some(Signal::Raw(raw)) => raw.message(),
            None => None,
        };
        if model(part.raw).is_some() {
            last_model = part.place.offset;
        }
        if let Some(name) = name(&part) {
            entries.push(Entry {
                name: name.to_owned(),
                place: part.place,
                model: last_model,
                text: Vec::new(),
                message: None,
            });
        } else if let Some(entry) = entries.last_mut() {
            if part.field.is_some() {
                entry.text.extend(part.raw.trim_ascii_end());
                entry.text.push(b'\n');
            }
            entry.message = message.or(entry.message);
        }
        Ok::<_, Flaw>(())
    })?;
    if let Some(error) = reader.finish() {
        return Err(error.into());
    }
    if kind != Some(File::Library) {
        return Err(Flaw { line: 1, what: "it is not a library" });
    }
    Ok(entries)
}
