// SPDX-License-Identifier: GPL-3.0-only

//! The files that both firmwares read and write, as the shell knows them. What is in them is for [`crate::shared`].

/// One of the files.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Which {
    BadUsb,
    Remote,
}

impl Which {
    pub const ALL: [Self; 2] = [Self::BadUsb, Self::Remote];

    /// From the root of the card.
    pub const fn path(self) -> &'static str {
        match self {
            Self::BadUsb => "badusb/.badkb.settings",
            Self::Remote => "apps_data/hid_ble/.bt_hid.cfg",
        }
    }

    /// The name in the store of what it was when both sides were the same.
    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::BadUsb => "badusb_file",
            Self::Remote => "remote_file",
        }
    }

    /// The file that has this setting.
    pub(crate) fn of(group: &str, key: &str) -> Option<Self> {
        match (group, key) {
            ("badusb", _) => Some(Self::BadUsb),
            ("computer", "name") => Some(Self::Remote),
            _ => None,
        }
    }
}
