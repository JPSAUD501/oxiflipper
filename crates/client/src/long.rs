// SPDX-License-Identifier: GPL-3.0-only

//! What is longer than one message. A long text goes to the card in a file, and a long screen comes in several answers.
//! Whoever asks notices neither.

use md5::{Digest as _, Md5};
use serde_json::{Map, Value};

use crate::{
    Device, Error, Save, json,
    keys::hex,
    oxi::{
        Job, Screen, ScreenLook,
        problem::Code,
        reply::Result as Said,
        request::Operation as Ask,
        screen::{Content, Kind},
    },
};

/// BadUSB takes only what is in its folder, and the others take any. No list shows a name that starts with a dot.
const FOLDER: &str = "/ext/badusb/.oxi";

/// So many rows or lines of a screen come in one go. Whoever wants more asks for them with `first`.
const MOST: usize = 50;

impl Device {
    /// Puts the texts that are too long for a message on the card, and says in the arguments where they are. It gives the
    /// paths, for [`Self::forget`].
    pub(crate) fn put_long(&self, operation: &str, arguments: &mut Value) -> Result<Vec<String>, Error> {
        let mut paths = Vec::new();
        let Some(arguments) = arguments.as_object_mut() else { return Ok(paths) };
        for text in json::texts(operation) {
            if let Some(long) = take_long(arguments, &text) {
                // The same text has the same name, so a second program does not change what the first one still uses.
                let path = format!("{FOLDER}/{}.txt", hex(&Md5::digest(&long)));
                self.put(&path, long.as_bytes())?;
                arguments.insert(text.file, Value::String(path.clone()));
                paths.push(path);
            }
        }
        Ok(paths)
    }

    fn put(&self, path: &str, content: &[u8]) -> Result<(), Error> {
        let unless_there = |done: Result<(), Error>| match done {
            Err(error) if error.is(Code::Exists) => Ok(()),
            done => done,
        };
        for folder in ["/ext/badusb", FOLDER] {
            unless_there(self.make_folder(folder))?;
        }
        unless_there(self.save(path, content, Save::New))
    }

    /// Nothing uses these any more. One that cannot be deleted does no harm, and what was asked for is done.
    pub(crate) fn forget(&self, paths: Vec<String>) {
        for path in paths {
            let _ = self.delete(&path);
        }
    }

    /// The rest of a screen that is longer than one answer, for as long as it stays the same one.
    pub(crate) fn read_on(&self, mut screen: Screen) -> Screen {
        while let Some(first) = goes_on(&screen) {
            match self.ask(Ask::ScreenLook(ScreenLook { first }), true) {
                Ok((Said::ScreenLook(more), _)) if more.revision == screen.revision => {
                    if !add(&mut screen, more) {
                        break;
                    }
                }
                // What it has says that there is more.
                _ => break,
            }
        }
        screen
    }
}

/// A text of an operation that can go in a file.
pub(crate) struct Long {
    pub text: String,
    /// The most bytes of it that a message has room for.
    pub bytes: usize,
    /// The field that says where the file is.
    pub file: String,
}

fn take_long(arguments: &mut Map<String, Value>, long: &Long) -> Option<String> {
    let is_long = arguments.get(&long.text)?.as_str()?.len() > long.bytes;
    // With a file too it makes no sense, and the device says so.
    let is_file = arguments.get(&long.file).is_some_and(|file| file != "");
    match (is_long && !is_file).then(|| arguments.remove(&long.text))? {
        Some(Value::String(text)) => Some(text),
        _ => None,
    }
}

/// The first row or line that is not here yet.
fn goes_on(screen: &Screen) -> Option<u32> {
    match screen.content.as_ref()? {
        Content::Rows(rows) if rows.rows.len() < MOST => {
            Some(rows.first + rows.rows.len() as u32).filter(|next| *next < rows.count)
        }
        Content::Lines(lines) if lines.lines.len() < MOST && screen.kind() == Kind::Page => {
            Some(lines.next).filter(|next| *next > 0)
        }
        _ => None,
    }
}

/// False when there was nothing new.
fn add(screen: &mut Screen, more: Screen) -> bool {
    match (&mut screen.content, more.content) {
        (Some(Content::Rows(rows)), Some(Content::Rows(more))) if !more.rows.is_empty() => {
            rows.rows.extend(more.rows);
            true
        }
        (Some(Content::Lines(lines)), Some(Content::Lines(more))) if more.next == 0 || more.next > lines.next => {
            lines.next = more.next;
            lines.lines.extend(more.lines);
            true
        }
        _ => false,
    }
}

/// The files of the jobs that still run.
pub(crate) type Given = Vec<(u32, Vec<String>)>;

pub(crate) fn take_given(given: &mut Given, job: &Job) -> Vec<String> {
    given.extract_if(.., |(number, _)| *number == job.job).flat_map(|(_, paths)| paths).collect()
}
