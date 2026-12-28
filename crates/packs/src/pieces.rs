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

/// The names of the icons that take the place of one of ours, the best first. The first that a pack has is the one.
///
/// Each has a name of its own, for whoever makes a pack for this firmware: Momentum passes over the folder `Oxi`. After it
/// come those of Momentum that stand for the same thing, where there are any. Only those that have up to 10 by 10 dots there
/// are here. A larger one, cut to our 9 by 9, says nothing.
pub const fn icon_names(icon: Icon) -> &'static [&'static str] {
    match icon {
        Icon::Star => &["Oxi/Star"],
        Icon::Read => &["Oxi/Read"],
        Icon::All => &["Oxi/All"],
        Icon::Gate => &["Oxi/Gate"],
        Icon::Door => &["Oxi/Door"],
        Icon::Power => &["Oxi/Power"],
        Icon::House => &["Oxi/House"],
        Icon::Car => &["Oxi/Car"],
        Icon::Radio => &["Oxi/Radio", "Archive/sub1_10px", "Archive/subrem_10px"],
        Icon::Remote => &["Oxi/Remote", "Archive/ir_10px"],
        Icon::Tv => &["Oxi/Tv"],
        Icon::Air => &["Oxi/Air"],
        Icon::Fan => &["Oxi/Fan"],
        Icon::Projector => &["Oxi/Projector"],
        Icon::Light => &["Oxi/Light"],
        Icon::Card => &["Oxi/Card", "Archive/Nfc_10px"],
        Icon::Badge => &["Oxi/Badge"],
        Icon::Fob => &["Oxi/Fob", "Archive/125_10px"],
        Icon::Key => &["Oxi/Key"],
        Icon::Contact => &["Oxi/Contact", "Archive/ibutt_10px"],
        Icon::Shield => &["Oxi/Shield", "Archive/u2f_10px"],
        Icon::Usb => &["Oxi/Usb"],
        Icon::Keyboard => &["Oxi/Keyboard", "Archive/keyboard_10px", "Archive/badusb_10px"],
        Icon::Pins => &["Oxi/Pins"],
        Icon::Bluetooth => &["Oxi/Bluetooth", "StatusBar/Bluetooth_Idle_5x8"],
        Icon::SdCard => &["Oxi/SdCard"],
        Icon::Mod => &["Oxi/Mod", "Archive/Apps_10px", "Archive/js_script_10px"],
        Icon::App => &["Oxi/App"],
        Icon::Game => &["Oxi/Game"],
        Icon::Folder => &["Oxi/Folder", "Archive/dir_10px"],
        Icon::Settings => &["Oxi/Settings", "Archive/settings_10px"],
        Icon::Globe => &["Oxi/Globe"],
        Icon::Clock => &["Oxi/Clock"],
        Icon::Lock => &["Oxi/Lock", "SubGhz/Lock_7x8"],
        Icon::Turn => &["Oxi/Turn"],
        Icon::Sound => &["Oxi/Sound"],
        Icon::Mute => &["Oxi/Mute", "StatusBar/Muted_8x8"],
        Icon::Update => &["Oxi/Update", "Archive/update_10px"],
        Icon::Info => &["Oxi/Info"],
        Icon::Warning => &["Oxi/Warning"],
        Icon::Check => &["Oxi/Check"],
        Icon::Cross => &["Oxi/Cross"],
        Icon::Plus => &["Oxi/Plus"],
        Icon::Pencil => &["Oxi/Pencil"],
        Icon::Move => &["Oxi/Move"],
        Icon::Trash => &["Oxi/Trash"],
        Icon::Eye => &["Oxi/Eye"],
        Icon::Play => &["Oxi/Play"],
        Icon::Stop => &["Oxi/Stop"],
        Icon::Computer => &["Oxi/Computer"],
        Icon::Phone => &["Oxi/Phone"],
        Icon::Devices => &["Oxi/Devices"],
        Icon::Mouse => &["Oxi/Mouse"],
        Icon::Dolphin => &["Oxi/Dolphin"],
        Icon::Dark => &["Oxi/Dark"],
        Icon::Tools => &["Oxi/Tools"],
        Icon::Program => &["Oxi/Program", "Archive/js_script_10px"],
        Icon::File => &["Oxi/File", "Archive/unknown_10px"],
        Icon::Disk => &["Oxi/Disk"],
        Icon::Battery => &["Oxi/Battery"],
    }
}
