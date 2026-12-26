// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    Backlight, Desktop, Infrared, Keys, Momentum, Name, Notification, Power, RadioLimits, SerialPort, Writing,
};

/// A file of Momentum's settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum File {
    Keys,
    Bluetooth,
    Modules,
    Notification,
    Desktop,
    Power,
    Infrared,
    Backlight,
    Momentum,
    Name,
    RadioLimits,
}

/// What one of the files says.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Old {
    Keys(Keys),
    /// Whether Bluetooth is on.
    Bluetooth(bool),
    /// Where to look for expansion modules. None is a person who turned it off.
    Modules(Option<SerialPort>),
    Notification(Notification),
    Desktop(Desktop),
    Power(Power),
    Infrared(Infrared),
    Backlight(Backlight),
    Momentum(Momentum),
    Name(Name),
    RadioLimits(RadioLimits),
}

impl File {
    pub const ALL: [Self; 11] = [
        Self::Keys,
        Self::Bluetooth,
        Self::Modules,
        Self::Notification,
        Self::Desktop,
        Self::Power,
        Self::Infrared,
        Self::Backlight,
        Self::Momentum,
        Self::Name,
        Self::RadioLimits,
    ];

    /// Where it is, from the root of the card. What Momentum calls `/int` is the folder `.int`.
    pub const fn path(self) -> &'static str {
        match self {
            Self::Keys => ".int/.input.settings",
            Self::Bluetooth => ".int/.bt.settings",
            Self::Modules => ".int/.expansion.settings",
            Self::Notification => ".int/.notification.settings",
            Self::Desktop => ".int/.desktop.settings",
            Self::Power => ".int/.power.settings",
            Self::Infrared => ".int/.infrared.settings",
            Self::Backlight => ".int/.rgb_backlight.settings",
            Self::Momentum => ".int/.momentum_settings.txt",
            Self::Name => "dolphin/name.settings",
            Self::RadioLimits => "subghz/assets/extend_range.txt",
        }
    }

    /// Where older versions, Xtreme and Unleashed had it. When there is nothing at [`path`](Self::path), Momentum moves
    /// the first of these there.
    pub const fn old_places(self) -> &'static [&'static str] {
        match self {
            Self::Keys | Self::RadioLimits => &[],
            Self::Bluetooth => &[".config/bt.settings"],
            Self::Modules => &[".config/expansion.settings"],
            Self::Notification => &[".config/notification.settings"],
            Self::Desktop => &[".config/desktop.settings"],
            Self::Power => &[".config/power.settings"],
            Self::Infrared => &["infrared/.infrared.settings"],
            Self::Backlight => &[".config/rgb_backlight.settings"],
            Self::Momentum => &[".config/momentum_settings.txt", ".config/xtreme_settings.txt"],
            Self::Name => &["dolphin/name.txt"],
        }
    }
}

impl Old {
    /// As it is on a device that has no such file.
    pub fn of_new_device(file: File) -> Self {
        match file {
            File::Keys => Self::Keys(Keys::default()),
            File::Bluetooth => Self::Bluetooth(false),
            File::Modules => Self::Modules(Some(SerialPort::Usart)),
            File::Notification => Self::Notification(Notification::default()),
            File::Desktop => Self::Desktop(Desktop::default()),
            File::Power => Self::Power(Power::default()),
            File::Infrared => Self::Infrared(Infrared::default()),
            File::Backlight => Self::Backlight(Backlight::default()),
            File::Momentum => Self::Momentum(Momentum::default()),
            File::Name => Self::Name(Name::default()),
            File::RadioLimits => Self::RadioLimits(RadioLimits::default()),
        }
    }

    pub const fn file(&self) -> File {
        match self {
            Self::Keys(_) => File::Keys,
            Self::Bluetooth(_) => File::Bluetooth,
            Self::Modules(_) => File::Modules,
            Self::Notification(_) => File::Notification,
            Self::Desktop(_) => File::Desktop,
            Self::Power(_) => File::Power,
            Self::Infrared(_) => File::Infrared,
            Self::Backlight(_) => File::Backlight,
            Self::Momentum(_) => File::Momentum,
            Self::Name(_) => File::Name,
            Self::RadioLimits(_) => File::RadioLimits,
        }
    }

    /// The whole file, as Momentum writes it.
    pub fn writing(&self) -> Writing<'_> {
        Writing::new(self)
    }
}
