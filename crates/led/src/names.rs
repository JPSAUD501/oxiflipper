// SPDX-License-Identifier: GPL-3.0-only

//! The apps that a program can start by name, and the area that does the same here. An area that this device does not
//! have yet answers as an app that does not exist, so a line can be here before its area is.

/// What a program does with a file in one of these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// The device is the card or the key from when the file is loaded: `tag.use`.
    Card,
    /// Each button of the file sends: `signal.send` with its name or its position.
    Remote,
    /// The file is one signal: `signal.send`.
    Signal,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct App {
    /// As upstream shows it, which is what the phone app says, and as upstream calls the app itself.
    names: &'static [&'static str],
    pub area: &'static str,
    /// There is none for one that only opens.
    pub leads: Option<Kind>,
}

const fn app(names: &'static [&'static str], area: &'static str, leads: Option<Kind>) -> App {
    App { names, area, leads }
}

const APPS: &[App] = &[
    app(&["NFC", "nfc"], "nfc", Some(Kind::Card)),
    app(&["125 kHz RFID", "lfrfid"], "rfid", Some(Kind::Card)),
    app(&["iButton", "ibutton"], "ibutton", Some(Kind::Card)),
    app(&["Infrared", "infrared"], "infrared", Some(Kind::Remote)),
    app(&["Sub-GHz", "subghz"], "subghz", Some(Kind::Signal)),
    app(&["Bad KB", "Bad USB", "bad_kb", "bad_usb"], "badusb", None),
    app(&["GPIO", "gpio"], "pins", None),
    app(&["U2F", "u2f"], "login", None),
    app(&["Archive", "archive"], "files", None),
];

impl App {
    pub fn named(name: &str) -> Option<&'static Self> {
        APPS.iter().find(|app| app.names.contains(&name))
    }
}
