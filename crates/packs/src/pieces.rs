// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Icon;

/// The letters that a pack may have. Each takes the place of some of ours.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Letters {
    Bold,
    Regular,
    /// On the keys of the keyboard. Ours are the regular ones.
    Keyboard,
    /// The large digits.
    Numerals,
    /// The percent of the battery. Ours are the regular ones.
    Percent,
}

impl Letters {
    pub const ALL: [Self; 5] = [Self::Bold, Self::Regular, Self::Keyboard, Self::Numerals, Self::Percent];

    /// The name of the file, without `.u8f`.
    pub const fn file(self) -> &'static str {
        match self {
            Self::Bold => "Primary",
            Self::Regular => "Secondary",
            Self::Keyboard => "Keyboard",
            Self::Numerals => "BigNumbers",
            Self::Percent => "BatteryPercent",
        }
    }
}

/// The icons of Momentum that stand for the same thing as one of ours, the best first. The first that a pack has is the
/// one. There is none for what Momentum has no icon for.
///
/// Only those that have up to 10 by 10 dots in Momentum are here. A larger one, cut to our 9 by 9, says nothing.
pub const fn icon_names(icon: Icon) -> &'static [&'static str] {
    match icon {
        Icon::Radio => &["Archive/sub1_10px", "Archive/subrem_10px"],
        Icon::Remote => &["Archive/ir_10px"],
        Icon::Card => &["Archive/Nfc_10px"],
        Icon::Fob => &["Archive/125_10px"],
        Icon::Contact => &["Archive/ibutt_10px"],
        Icon::Shield => &["Archive/u2f_10px"],
        Icon::Keyboard => &["Archive/keyboard_10px", "Archive/badusb_10px"],
        Icon::Bluetooth => &["StatusBar/Bluetooth_Idle_5x8"],
        Icon::Mod => &["Archive/Apps_10px", "Archive/js_script_10px"],
        Icon::Program => &["Archive/js_script_10px"],
        Icon::File => &["Archive/unknown_10px"],
        Icon::Folder => &["Archive/dir_10px"],
        Icon::Settings => &["Archive/settings_10px"],
        Icon::Lock => &["SubGhz/Lock_7x8"],
        Icon::Mute => &["StatusBar/Muted_8x8"],
        Icon::Update => &["Archive/update_10px"],
        Icon::Star
        | Icon::Read
        | Icon::All
        | Icon::Gate
        | Icon::Door
        | Icon::Power
        | Icon::House
        | Icon::Car
        | Icon::Tv
        | Icon::Air
        | Icon::Light
        | Icon::Badge
        | Icon::Key
        | Icon::Usb
        | Icon::Pins
        | Icon::SdCard
        | Icon::Game
        | Icon::Globe
        | Icon::Clock
        | Icon::Turn
        | Icon::Sound
        | Icon::Info
        | Icon::Warning
        | Icon::Check
        | Icon::Cross
        | Icon::Plus
        | Icon::Pencil
        | Icon::Move
        | Icon::Trash
        | Icon::Eye
        | Icon::Play
        | Icon::Stop
        | Icon::Computer
        | Icon::Phone
        | Icon::Devices
        | Icon::Mouse
        | Icon::Dolphin
        | Icon::Dark
        | Icon::Tools
        | Icon::Disk => &[],
    }
}
