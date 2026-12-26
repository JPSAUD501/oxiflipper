// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_bluetooth::Name;
use oxiflipper_files::{Data, Error, Fault, Header, Kind, Line, Part, Reader, header};

const KIND: &str = "Flipper BT Remote Settings File";
const KINDS: &[Kind<()>] = &[Kind { name: KIND, versions: 1..=1, kind: () }];

/// `.bt_hid.cfg`: how the remote is called by Bluetooth. An empty name is the usual one, as in
/// [`BluetoothIdentity::of_remote`](crate::BluetoothIdentity::of_remote).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RemoteSettings {
    pub name: Name<19>,
}

/// Reads the file in pieces of any size. The key of a line that could not be used, or not all of it, is said with what
/// is wrong. [`Fault::Unknown`] is an option that Momentum does not have, and [`Fault::TooMany`] is a second name, which
/// does not count.
#[derive(Debug)]
pub struct RemoteSettingsReading {
    lines: Reader,
    header: Header<()>,
    line: u32,
    name: Option<Name<19>>,
    error: Option<Error>,
}

impl RemoteSettings {
    /// Reads a file that is in memory as a whole.
    pub fn read(text: &[u8]) -> Result<Self, Error> {
        let mut file = RemoteSettingsReading::default();
        file.read(text, &mut |_, _| {});
        file.finish(&mut |_, _| {})
    }

    pub fn lines(&self) -> [Line<'_>; 3] {
        let [kind, version] = header(KIND, 1);
        [kind, version, Line::Field("name", Data::Text(self.name.as_str()))]
    }
}

impl Default for RemoteSettingsReading {
    fn default() -> Self {
        Self { lines: Reader::new(), header: Header::new(KINDS), line: 0, name: None, error: None }
    }
}

impl RemoteSettingsReading {
    pub fn read(&mut self, mut piece: &[u8], say: &mut dyn FnMut(&str, Fault)) {
        while let Some(part) = self.lines.next(&mut piece) {
            self.line = part.place.line;
            take(&mut self.header, &mut self.name, &mut self.error, &part, say);
        }
    }

    /// The file is over. With an error it is not one of these files, and Momentum goes on as if there was none.
    pub fn finish(mut self, say: &mut dyn FnMut(&str, Fault)) -> Result<RemoteSettings, Error> {
        if let Some(part) = self.lines.finish() {
            self.line = part.place.line;
            take(&mut self.header, &mut self.name, &mut self.error, &part, say);
        }
        let missing = self.header.missing().map(|fault| Error { line: self.line, fault });
        let settings = RemoteSettings { name: self.name.unwrap_or(Name::EMPTY) };
        self.error.or(missing).map_or(Ok(settings), Err)
    }
}

fn take(
    header: &mut Header<()>,
    name: &mut Option<Name<19>>,
    error: &mut Option<Error>,
    part: &Part<'_>,
    say: &mut dyn FnMut(&str, Fault),
) {
    if error.is_some() {
        return;
    }
    if header.missing().is_some() {
        *error = header.read(part).err();
        return;
    }
    let Some(field) = part.field.filter(|_| part.is_first) else { return };
    let fault = match (field.key, &name) {
        ("name", None) => {
            let kept = name.insert(Name::new(field.value.beginning()));
            match field.value.text() {
                Ok(text) if text == kept.as_str() => return,
                Ok(_) => Fault::TooLong,
                Err(error) => error.fault,
            }
        }
        ("name", Some(_)) => Fault::TooMany,
        _ => Fault::Unknown,
    };
    say(field.key, fault);
}
