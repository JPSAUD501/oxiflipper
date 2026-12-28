// SPDX-License-Identifier: GPL-3.0-only

//! What the firmware brings for the SD card: see [`card`]. It makes the index of a library of infrared signals, and takes
//! out what the library has twice. See [`Index`] for what is in it.

mod card;

use std::collections::BTreeMap;

use oxiflipper_files::{Header, Place, parts};
use oxiflipper_infrared::{Code, File, Group, Index, KINDS, Message, Raw, Signal, SignalReader, Spot, model, name};

pub use card::{Files, LIBRARIES, card};

/// The buttons that a library may have twice with the same signal. Most projectors ask for Power once more before they
/// turn off.
const SENT_TWICE: [(&str, &str); 1] = [("projectors.ir", "Power")];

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

/// A signal that its library had already, under the same name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Repeat {
    pub line: u32,
    pub name: String,
    /// The device that it was there for, when the library says that.
    pub model: Option<String>,
    /// The line of the first one, which stays.
    pub first: u32,
}

struct Entry {
    name: String,
    place: Place,
    /// Where the signal before it ends, so what is between is said about this one.
    begin: u32,
    end: u32,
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

/// The library without its repeats, and what these were. `file` is its name, because [some buttons](SENT_TWICE) keep one.
pub fn tidy(file: &str, library: &[u8]) -> Result<(Vec<u8>, Vec<Repeat>), Flaw> {
    let entries = read(library)?;
    let mut seen = BTreeMap::new();
    let mut stays = Vec::new();
    let mut goes = Vec::new();
    for entry in &entries {
        let (first, times) =
            seen.entry((entry.name.to_ascii_lowercase(), &entry.text)).or_insert((entry.place.line, 0));
        *times += 1;
        let is_sent_twice =
            SENT_TWICE.iter().any(|(library, name)| *library == file && name.eq_ignore_ascii_case(&entry.name));
        if *times <= if is_sent_twice { 2 } else { 1 } {
            stays.push(entry);
        } else {
            goes.push((entry, *first));
        }
    }

    let mut tidied = Vec::with_capacity(library.len());
    let mut from = 0;
    for (entry, _) in &goes {
        // The comments before it go too, unless they name a device that still has a signal.
        let names_device = entry.model >= entry.begin;
        let is_needed = names_device && stays.iter().any(|other| other.model == entry.model);
        let to = if is_needed { entry.place.offset } else { entry.begin };
        tidied.extend(&library[from..to as usize]);
        from = entry.end as usize;
    }
    tidied.extend(&library[from..]);

    let repeats = goes.into_iter().map(|(entry, first)| Repeat {
        line: entry.place.line,
        name: entry.name.clone(),
        model: library[entry.model as usize..].split(|byte| *byte == b'\n').next().and_then(model).map(str::to_owned),
        first,
    });
    Ok((tidied, repeats.collect()))
}

fn read(library: &[u8]) -> Result<Vec<Entry>, Flaw> {
    let mut header = Header::new(KINDS);
    let mut kind = None;
    let mut lengths = [0; Raw::MOST];
    let mut reader = SignalReader::new(&mut lengths);
    let mut entries: Vec<Entry> = Vec::new();
    let (mut last_model, mut end) = (0, 0);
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
        let begin = end;
        if part.field.is_some() {
            end = part.end();
        }
        if let Some(name) = name(&part) {
            entries.push(Entry {
                name: name.to_owned(),
                place: part.place,
                begin,
                end,
                model: last_model,
                text: Vec::new(),
                message: None,
            });
        } else if let Some(entry) = entries.last_mut() {
            if part.field.is_some() {
                entry.text.extend(part.raw.trim_ascii_end());
                entry.text.push(b'\n');
            }
            entry.end = end;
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
