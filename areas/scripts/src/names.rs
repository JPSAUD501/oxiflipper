// SPDX-License-Identifier: GPL-3.0-only

//! What a script can do, by what is written in it. Nothing of it runs for that.

use oxiflipper_ports::PlainFiles;
use oxiflipper_storage::File;

use crate::engine::{Halt, cut};
use crate::work::{Short, Use, Uses};

/// How much is looked at in one go, and how long what names a module can be after that.
const STEP: usize = 256;
const AHEAD: usize = 96;

/// What a script can do, by the modules that it names.
pub fn uses(files: PlainFiles<'_>, file: &mut File) -> Result<Uses, Halt> {
    let mut names = Names::default();
    let mut bytes = [0; STEP + AHEAD];
    let mut at = 0;
    loop {
        let count = files.read(file, at, &mut bytes)?;
        let is_last = count < bytes.len();
        names.look(&bytes[..count], if is_last { count } else { STEP });
        if is_last {
            return Ok(names.uses);
        }
        at += STEP as u64;
    }
}

/// The same for a line that was typed, after others that did this.
pub fn uses_of(line: &str, before: Uses) -> Uses {
    let mut names = Names { uses: before, ..Names::default() };
    names.look(line.as_bytes(), line.len());
    names.uses
}

const fn is_in_name(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$')
}

/// What the names of a script say, one after the other.
#[derive(Default)]
struct Names {
    uses: Uses,
    /// The one before, and what the script calls the radio, if that is known.
    last: Short,
    radio: Short,
    /// The byte before.
    before: u8,
}

impl Names {
    /// Goes over so many of these bytes. The others are there for the name that begins last.
    fn look(&mut self, bytes: &[u8], count: usize) {
        for start in 0..count {
            let before = core::mem::replace(&mut self.before, bytes[start]);
            if !is_in_name(before) && is_in_name(bytes[start]) {
                self.name(&bytes[start..], before == b'.');
            }
        }
    }

    fn name(&mut self, bytes: &[u8], is_member: bool) {
        let length = bytes.iter().position(|byte| !is_in_name(*byte)).unwrap_or(bytes.len());
        let (name, rest) = bytes.split_at(length);
        let rest = rest.trim_ascii_start();
        let quoted = || rest.first().filter(|byte| matches!(byte, b'"' | b'\'')).map(|_| rest);
        let called = || rest.strip_prefix(b"(").map(<[u8]>::trim_ascii_start);
        match name {
            b"require" | b"import" if !is_member => {
                if let Some(module) = called() {
                    self.module(module, true);
                } else if let Some(module) = quoted() {
                    self.module(module, false);
                }
            }
            // Of an `import` or an `export`.
            b"from" if !is_member => quoted().into_iter().for_each(|module| self.module(module, false)),
            // Whatever is in the other file.
            b"load" if !is_member && called().is_some() => self.uses = self.uses.with(Use::Unsaid),
            // This is how the radio on the pins gets its power.
            b"setup" if self.uses.have(Use::Listening) => {
                if !is_member || self.radio.as_str().is_empty() || self.last == self.radio {
                    self.uses = self.uses.with(Use::Power);
                }
            }
            // Nothing else has a function with this name, and nothing else of the radio sends.
            b"transmitFile" => self.uses = self.uses.with(Use::Radio),
            b"virtualMount" => self.uses = self.uses.with_image(),
            _ => {}
        }
        self.last = cut(name);
    }

    /// The module that is named here, or a file, or something that the script puts together.
    fn module(&mut self, bytes: &[u8], is_call: bool) {
        let name = bytes.split_first().and_then(|(quote, rest)| {
            let end = rest.iter().position(|byte| byte == quote).filter(|_| matches!(quote, b'"' | b'\''))?;
            let is_whole = !is_call || rest.get(end + 1..)?.trim_ascii_start().first() == Some(&b')');
            str::from_utf8(rest.get(..end)?).ok().filter(|name| is_whole && !name.starts_with(['.', '/']))
        });
        let one = name.map_or(Some(Use::Unsaid), |name| Use::of(plain(name)));
        self.uses = one.map_or(self.uses, |one| self.uses.with(one));
        if one == Some(Use::Listening) {
            self.radio = self.last.clone();
        }
    }
}

/// The name of a module as this firmware says it. The tools for scripts write it with the package that it is in.
pub fn plain(name: &str) -> &str {
    let packages = ["oxiflipper/", "@flipperdevices/fz-sdk/", "@next-flip/fz-sdk-mntm/"];
    packages.into_iter().find_map(|package| name.strip_prefix(package)).unwrap_or(name)
}
