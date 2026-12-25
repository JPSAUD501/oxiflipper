// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_bluetooth::Name;
use oxiflipper_files::{Data, Error, Header, Kind, Line, header, parts};

const KIND: &str = "Flipper BT Remote Settings File";
const KINDS: &[Kind<()>] = &[Kind { name: KIND, versions: 1..=1, kind: () }];

/// `.bt_hid.cfg`: how the remote is called by Bluetooth. An empty name is the usual one, as in
/// [`BluetoothIdentity::of_remote`](crate::BluetoothIdentity::of_remote).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RemoteSettings {
    pub name: Name<19>,
}

impl RemoteSettings {
    pub fn read(text: &[u8]) -> Result<Self, Error> {
        let mut settings = Self { name: Name::EMPTY };
        let mut file = Header::new(KINDS);
        let mut last = 0;
        parts(text, |part| {
            last = part.place.line;
            if file.missing().is_some() {
                return file.read(&part).map(|_| ());
            }
            if let Some(field) = part.field.filter(|field| field.key == "name") {
                settings.name = Name::new(field.value.beginning());
            }
            Ok(())
        })?;
        match file.missing() {
            Some(fault) => Err(Error { line: last, fault }),
            None => Ok(settings),
        }
    }

    pub fn lines(&self) -> [Line<'_>; 3] {
        let [kind, version] = header(KIND, 1);
        [kind, version, Line::Field("name", Data::Text(self.name.as_str()))]
    }
}
