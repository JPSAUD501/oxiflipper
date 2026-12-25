// SPDX-License-Identifier: GPL-3.0-only

use crate::Both;

/// What an app is, for the list of apps, for the page about it, and for the program that packs it.
#[derive(Clone, Copy, Debug)]
pub struct About {
    /// The one that it has in Momentum, so that what points at it there still finds it.
    pub id: &'static str,
    pub name: Both<&'static str>,
    /// What for, in one sentence.
    pub purpose: Both<&'static str>,
    pub group: Group,
    /// Its folder in `/ext/apps_data`, which is the one of Momentum's app and not always the `id`. The names that it
    /// gives to [`Files`](crate::Files) start there.
    pub folder: &'static str,
    /// Where an older version of Momentum's app kept its files, from the root of the card. When this is there and
    /// `folder` is not, the platform gives it that name before the app opens, as Momentum does.
    pub old_folder: Option<&'static str>,
    pub origin: Origin,
}

/// The folder of `/ext/apps` that it is in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Bluetooth,
    Games,
    Gpio,
    IButton,
    Infrared,
    Media,
    Nfc,
    Rfid,
    SubGhz,
    Tools,
    Usb,
}

/// How it came to be, which decides what has to go with it.
#[derive(Clone, Copy, Debug)]
pub enum Origin {
    /// It follows the source of Momentum's app closely, so it is also the work of its authors.
    Follows {
        /// Where that source is.
        source: &'static str,
        authors: &'static str,
        license: License,
        /// `include_str!("../NOTICE")`: who has the rights, and the terms when they have to be passed on. It goes on
        /// the card beside the app.
        notice: &'static str,
    },
    /// It was written from what Momentum's app does and from its files, and nobody who wrote it read the source. This
    /// is the only way when its authors gave no license, or one that does not go with GPL 3.0.
    Behavior {
        /// Where it shows what it does.
        source: &'static str,
        authors: &'static str,
    },
}

/// The licenses that let a source be followed here.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum License {
    Gpl3,
    Lgpl3,
    Mit,
    Bsd2,
    Bsd3,
    Apache2,
    /// The Unlicense, CC0 and the like.
    PublicDomain,
}
