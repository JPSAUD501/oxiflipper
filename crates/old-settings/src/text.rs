// SPDX-License-Identifier: GPL-3.0-only

//! What the files of text hold.

use oxiflipper_design::Text;
use oxiflipper_files::{Data, Fault, Kind, Value};

use crate::options::{Kept, first, numbered, options};
use crate::{Color, Number, SerialPort};

/// The first lines of the file of the name.
pub(crate) const NAME: Kind<()> = Kind { name: "Flipper Name File", versions: 1..=1, kind: () };
/// The first lines of the file of the limits, which Momentum writes and never looks at.
pub(crate) const RADIO_LIMITS: &str = "Flipper SubGhz Setting File";

options! {
    /// `.momentum_settings.txt`: the options that Momentum added. The file has no line that says what it is.
    pub struct Momentum {
        /// The folder of the pack in `asset_packs`. Empty is the pictures of the firmware.
        "asset_pack" pack: Text<31> = Text::default(),
        /// In percent.
        "anim_speed" animation_speed: Number<25, 300> = Number::nearest(100),
        /// For how many seconds one animation stays. 0 is as each of them says, and -1 is for ever.
        "cycle_anims" animation_time: Number<-1, 86_400> = Number::nearest(0),
        /// Whether there are also animations that the dolphin has not the level for.
        "unlock_anims" has_all_animations: bool = false,
        "menu_style" menu: MenuStyle = MenuStyle::Dsi,
        /// Whether ten wrong passcodes erase the card and the device.
        "bad_pins_format" wrong_passcodes_erase: bool = false,
        "allow_locked_rpc_usb" is_open_to_cable_when_locked: bool = false,
        "allow_locked_rpc_ble" is_open_to_bluetooth_when_locked: bool = false,
        "lock_on_boot" starts_locked: bool = true,
        "lockscreen_poweroff" can_turn_off_when_locked: bool = true,
        "lockscreen_time" lock_shows_time: bool = true,
        "lockscreen_seconds" lock_shows_seconds: bool = false,
        "lockscreen_date" lock_shows_date: bool = true,
        "lockscreen_statusbar" lock_shows_status: bool = true,
        /// Whether it says how to unlock.
        "lockscreen_prompt" lock_shows_hint: bool = true,
        "lockscreen_transparent" lock_is_clear: bool = false,
        "lockscreen_skip_animation" lock_comes_at_once: bool = false,
        "battery_icon" battery: BatteryIcon = BatteryIcon::BarAndPercent,
        "status_icons" has_status_icons: bool = true,
        "bar_borders" bar_has_borders: bool = true,
        "bar_background" bar_has_background: bool = false,
        "sort_dirs_first" folders_come_first: bool = true,
        "show_hidden_files" shows_hidden_files: bool = false,
        "show_internal_tab" shows_internal: bool = false,
        "browser_path_mode" path: BrowserPath = BrowserPath::Off,
        /// For how many seconds a favorite sends. 0 is until Back.
        "favorite_timeout" favorite_time: Number<0, 60> = Number::nearest(0),
        /// Whether a long name goes around, and not back and forth.
        "scroll_marquee" scrolls_around: bool = false,
        "dark_mode" is_dark: bool = false,
        /// Whether the light of the display was changed for one with colors, which are in [`Backlight`](crate::Backlight).
        "rgb_backlight" has_colored_light: bool = false,
        /// Seconds until the dolphin gets a little angrier. 0 is never.
        "butthurt_timer" anger_time: Number<0, 172_800> = Number::nearest(21_600),
        /// Whether the hour after midnight is 00, and not 12, on a clock of 12 hours.
        "midnight_format_00" midnight_is_zero: bool = true,
        /// Whether what is behind a menu stays to be seen.
        "popup_overlay" dims_behind: bool = true,
        "spi_cc1101_handle" cc1101_select: SelectPin = SelectPin::Pin4,
        "spi_nrf24_handle" nrf24_select: SelectPin = SelectPin::Pin4,
        "uart_esp_channel" esp_port: SerialPort = SerialPort::Usart,
        "uart_nmea_channel" gps_port: SerialPort = SerialPort::Usart,
        /// Whether a new name has what the thing is at its end, and not at its beginning.
        "file_naming_prefix_after" names_end_with_kind: bool = false,
        "spoof_color" device_color: DeviceColor = DeviceColor::Real,
        /// Of the display as a computer or a video module shows it.
        "rpc_color_fg" ink: ScreenColor = ScreenColor { mode: ScreenColorMode::Usual, color: Color::new([0; 3]) },
        // The bytes of the orange are the other way around in Momentum's code, and nobody sees it: the mode has another.
        "rpc_color_bg" paper: ScreenColor =
            ScreenColor { mode: ScreenColorMode::Usual, color: Color::new([0x00, 0x82, 0xFF]) },
    }
}

options! {
    /// `name.settings`: how a person called the device. An empty name is none, and Momentum then has no file.
    pub struct Name {
        "Name" name: Text<8> = Text::default(),
    }
}

options! {
    /// `extend_range.txt`: which limits of Sub-GHz a person took away.
    #[derive(Copy)]
    pub struct RadioLimits {
        /// Whether it tunes to frequencies that the chip was not made for.
        "use_ext_range_at_own_risk" goes_beyond_chip: bool = false,
        /// Whether it sends where the region does not allow it.
        "ignore_default_tx_region" ignores_region: bool = false,
    }
}

numbered! {
    /// How the main menu looks.
    pub enum MenuStyle {
        List,
        Wii,
        Dsi,
        Ps4,
        Vertical,
        C64,
        Compact,
        Mntm,
        CoverFlow,
    }

    /// How the home screen shows the battery.
    pub enum BatteryIcon {
        Off,
        Bar,
        Percent,
        InvertedPercent,
        Retro3,
        Retro5,
        BarAndPercent,
    }

    /// What the files show at the top of a folder.
    pub enum BrowserPath {
        /// The name of the tab.
        Off,
        /// The name of the folder.
        Current,
        /// All of the path, with one letter for each folder but the last.
        Brief,
        Full,
    }

    /// The pin that selects a radio module on the header.
    pub enum SelectPin {
        Pin4,
        Pin7,
    }

    /// Of what color the device says it is.
    pub enum DeviceColor {
        /// As it left the factory.
        Real,
        Black,
        White,
        Transparent,
    }
}

/// A color of the display on another screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ScreenColor {
    pub mode: ScreenColorMode,
    /// The one that a person made, which stays when another mode is chosen.
    pub color: Color,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ScreenColorMode {
    Usual,
    Custom,
    Rainbow,
    /// The one of the light behind the display.
    AsBacklight,
}

/// The file has the four bytes as one number. Momentum puts a color with any blue into it, and when it reads the same
/// number it takes it for one that is too high and has neither the mode nor the color any more. Here it is what was
/// written. What Momentum leaves after that, which is 16777215, has no mode, and stays as on a new device.
impl Kept for ScreenColor {
    fn take(&mut self, value: Value<'_>) -> Result<(), Fault> {
        let (number, more) = first(value.numbers::<u32>())?;
        let [mode, color @ ..] = number.to_le_bytes();
        let mode = match mode {
            0 => ScreenColorMode::Usual,
            1 => ScreenColorMode::Custom,
            2 => ScreenColorMode::Rainbow,
            3 => ScreenColorMode::AsBacklight,
            _ => return Err(Fault::OutOfRange),
        };
        *self = Self { mode, color: Color::new(color) };
        more
    }

    fn data(&self) -> Data<'_> {
        let mode = match self.mode {
            ScreenColorMode::Usual => 0,
            ScreenColorMode::Custom => 1,
            ScreenColorMode::Rainbow => 2,
            ScreenColorMode::AsBacklight => 3,
        };
        let [red, green, blue] = self.color.bytes();
        Data::Number(u32::from_le_bytes([mode, red, green, blue]))
    }
}

/// Another number than 0 and 1 is the second, as in Momentum.
impl Kept for SerialPort {
    fn take(&mut self, value: Value<'_>) -> Result<(), Fault> {
        let (number, more) = first(value.numbers::<u32>())?;
        *self = if number == 0 { Self::Usart } else { Self::Lpuart };
        if number > 1 { Err(Fault::OutOfRange) } else { more }
    }

    fn data(&self) -> Data<'_> {
        Data::Number(match self {
            Self::Usart => 0,
            Self::Lpuart => 1,
        })
    }
}
