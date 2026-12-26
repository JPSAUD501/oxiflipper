// SPDX-License-Identifier: GPL-3.0-only

//! What each setting of Momentum is here. A number that is no choice here becomes the closest one.
//!
//! Two things have no place here: that the light behind a menu goes down, and that learning a remote names the buttons by
//! itself.

use core::num::{NonZeroU8, NonZeroU32};

use oxiflipper_design::Text;
use oxiflipper_old_settings::{
    Backlight, BatteryIcon, BrowserPath, Color, Desktop, DeviceColor, Infrared, Keys, MenuStyle, Momentum, Name,
    Notification, Number, Old, Output, Percent, Power, RadioLimits, Rainbow, ScreenColor, ScreenColorMode, SelectPin,
    SerialPort,
};

type Give<'a> = dyn FnMut(&'static str, &str) + 'a;

/// Gives each setting that is not as on a new device with Momentum, by its name here. A name that this build does not have
/// is for an area that is not in it.
pub fn each_choice(old: &Old, give: &mut Give<'_>) {
    let first = Old::of_new_device(old.file());
    each(old, &mut |name, value| {
        let mut is_choice = true;
        each(&first, &mut |other, first| is_choice &= other != name || first != value);
        if is_choice {
            give(name, value);
        }
    });
}

fn each(old: &Old, give: &mut Give<'_>) {
    match old {
        Old::Keys(keys) => of_keys(*keys, give),
        Old::Bluetooth(is_on) => give("connection.bluetooth", switch(*is_on)),
        Old::Modules(port) => give("pins.modules_listen", port.map_or("off", pins)),
        Old::Notification(notification) => of_notification(notification, give),
        Old::Desktop(desktop) => of_desktop(desktop, give),
        Old::Power(power) => of_power(power, give),
        Old::Infrared(infrared) => of_infrared(infrared, give),
        Old::Backlight(backlight) => of_backlight(backlight, give),
        Old::Momentum(options) => {
            of_look(options, give);
            of_lock(options, give);
            of_line(options, give);
            of_files(options, give);
            of_header(options, give);
            of_device(options, give);
        }
        Old::Name(Name { name }) => give("identity.name", name.as_str()),
        Old::RadioLimits(RadioLimits { goes_beyond_chip, ignores_region }) => {
            give("subghz.wider", switch(*goes_beyond_chip));
            give("subghz.beyond", switch(*ignores_region));
        }
    }
}

const fn switch(is_on: bool) -> &'static str {
    if is_on { "on" } else { "off" }
}

const fn pins(port: SerialPort) -> &'static str {
    match port {
        SerialPort::Usart => "13_14",
        SerialPort::Lpuart => "15_16",
    }
}

fn number(number: impl Into<i32>) -> Text<12> {
    Text::from_format(format_args!("{}", number.into()))
}

/// In steps of 5.
fn percent(percent: Percent) -> Text<12> {
    number((percent.get() + 2) / 5 * 5)
}

const SECOND: u32 = 1_000;
const MINUTE: u32 = 60 * SECOND;
const HOUR: u32 = 60 * MINUTE;

/// The closest of those that can be chosen, which go up.
fn closest(value: u32, choices: &[(u32, &'static str)]) -> &'static str {
    choices.iter().min_by_key(|(choice, _)| choice.abs_diff(value)).map_or("", |(_, key)| key)
}

fn time(time: Option<NonZeroU32>, none: &'static str, choices: &[(u32, &'static str)]) -> &'static str {
    time.map_or(none, |time| closest(time.get(), choices))
}

fn of_keys(Keys { vibrate_for, on_press, on_release }: Keys, give: &mut Give<'_>) {
    /// Those that Momentum lets a person choose, in milliseconds.
    const LEVELS: [u8; 9] = [13, 16, 19, 21, 24, 27, 30, 33, 36];
    let when = match (on_press, on_release) {
        (true, true) => Some("both"),
        (true, false) => Some("press"),
        (false, true) => Some("release"),
        (false, false) => None,
    };
    let level = vibrate_for.map(NonZeroU8::get).filter(|_| when.is_some()).and_then(|time| {
        (1..).zip(LEVELS).min_by_key(|(_, level)| level.abs_diff(time)).map(|(number, _): (i32, _)| number)
    });
    give("vibration.keys", number(level.unwrap_or(0)).as_str());
    give("vibration.when", when.unwrap_or("both"));
}

fn of_notification(settings: &Notification, give: &mut Give<'_>) {
    const LIT: &[(u32, &str)] = &[
        (SECOND, "1s"),
        (5 * SECOND, "5s"),
        (10 * SECOND, "10s"),
        (15 * SECOND, "15s"),
        (30 * SECOND, "30s"),
        (MINUTE, "1min"),
        (90 * SECOND, "90s"),
        (2 * MINUTE, "2min"),
        (5 * MINUTE, "5min"),
        (10 * MINUTE, "10min"),
        (30 * MINUTE, "30min"),
    ];
    let Notification { display, lamp, volume, lit_for, contrast, vibrates } = settings;
    give("display.light", percent(*display).as_str());
    give("display.status_light", percent(*lamp).as_str());
    give("speaker.volume", percent(*volume).as_str());
    give("display.stays_lit", time(*lit_for, "always", LIT));
    give("display.contrast", number(*contrast).as_str());
    give("vibration.on", switch(*vibrates));
}

fn of_desktop(settings: &Desktop, give: &mut Give<'_>) {
    const AFTER: &[(u32, &str)] = &[
        (10 * SECOND, "10s"),
        (15 * SECOND, "15s"),
        (30 * SECOND, "30s"),
        (MINUTE, "1min"),
        (90 * SECOND, "90s"),
        (2 * MINUTE, "2min"),
        (5 * MINUTE, "5min"),
        (10 * MINUTE, "10min"),
    ];
    let Desktop { locks_after, with_passcode, not_while_connected, shows_clock } = settings;
    give("lock.after", time(*locks_after, "never", AFTER));
    give("lock.asks", switch(*with_passcode));
    give("lock.waits_for_link", switch(*not_while_connected));
    give("line.clock", switch(*shows_clock));
}

fn of_power(Power { off_after, charges_to }: &Power, give: &mut Give<'_>) {
    const OFF: &[(u32, &str)] = &[
        (5 * MINUTE, "5min"),
        (10 * MINUTE, "10min"),
        (15 * MINUTE, "15min"),
        (30 * MINUTE, "30min"),
        (45 * MINUTE, "45min"),
        (HOUR, "1h"),
        (90 * MINUTE, "90min"),
        (2 * HOUR, "2h"),
        (6 * HOUR, "6h"),
        (12 * HOUR, "12h"),
        (24 * HOUR, "24h"),
        (48 * HOUR, "48h"),
    ];
    give("power.off_after", time(*off_after, "never", OFF));
    let full = charges_to.map_or(Percent::FULL, |percent| Percent::new(percent.get()).unwrap_or(Percent::FULL));
    give("power.charge_up_to", percent(full.max(Percent::new(5).unwrap_or(full))).as_str());
}

fn of_infrared(Infrared { output, feeds_module, .. }: &Infrared, give: &mut Give<'_>) {
    give(
        "infrared.send_from",
        match output {
            Output::Inside => "inside",
            Output::Pin2 => "pin_2",
            Output::Detect => "automatic",
        },
    );
    give("infrared.power_module", switch(*feeds_module));
}

fn hex(Color { red, green, blue }: Color) -> Text<12> {
    Text::from_format(format_args!("#{red:02X}{green:02X}{blue:02X}"))
}

fn of_backlight(Backlight { colors, rainbow, speed, every, saturation }: &Backlight, give: &mut Give<'_>) {
    const EVERY: &[(u32, &str)] = &[
        (100, "100ms"),
        (200, "200ms"),
        (250, "250ms"),
        (500, "500ms"),
        (750, "750ms"),
        (1_000, "1s"),
        (1_250, "1250ms"),
        (1_500, "1500ms"),
        (1_750, "1750ms"),
        (2_000, "2s"),
        (2_500, "2500ms"),
        (3_000, "3s"),
        (4_000, "4s"),
        (5_000, "5s"),
    ];
    for (name, color) in ["look.light_1", "look.light_2", "look.light_3"].into_iter().zip(colors) {
        give(name, hex(*color).as_str());
    }
    give(
        "look.rainbow",
        match rainbow {
            Rainbow::Off => "off",
            Rainbow::Wave => "wave",
            Rainbow::Solid => "one_color",
        },
    );
    give("look.step", number((*speed).clamp(1, 25)).as_str());
    give("look.every", closest(*every, EVERY));
    give("look.strength", number((*saturation).max(1)).as_str());
}

fn of_look(options: &Momentum, give: &mut Give<'_>) {
    const NEXT: &[(u32, &str)] = &[
        (15, "15s"),
        (30, "30s"),
        (60, "1min"),
        (120, "2min"),
        (300, "5min"),
        (600, "10min"),
        (900, "15min"),
        (1_800, "30min"),
        (3_600, "1h"),
        (7_200, "2h"),
        (21_600, "6h"),
        (43_200, "12h"),
        (86_400, "24h"),
    ];
    give("look.theme", options.pack.as_str());
    give(
        "look.menu",
        match options.menu {
            MenuStyle::List => "list",
            MenuStyle::Wii => "wii",
            MenuStyle::Dsi => "dsi",
            MenuStyle::Ps4 => "ps4",
            MenuStyle::Vertical => "vertical",
            MenuStyle::C64 => "c64",
            MenuStyle::Compact => "compact",
            MenuStyle::Mntm => "mntm",
            MenuStyle::CoverFlow => "cover_flow",
        },
    );
    give("look.speed", number((options.animation_speed.get() + 12) / 25 * 25).as_str());
    give(
        "look.next",
        match u32::try_from(options.animation_time.get()) {
            Err(_) => "never",
            Ok(0) => "due",
            Ok(seconds) => closest(seconds, NEXT),
        },
    );
    give("look.show_all", switch(options.has_all_animations));
    give("look.has_color", switch(options.has_colored_light));
    give("display.dark", switch(options.is_dark));
}

fn of_lock(options: &Momentum, give: &mut Give<'_>) {
    for (name, is_on) in [
        ("lock.erase_after_ten", options.wrong_passcodes_erase),
        ("lock.usb", options.is_open_to_cable_when_locked),
        ("lock.bluetooth", options.is_open_to_bluetooth_when_locked),
        ("lock.at_start", options.starts_locked),
        ("lock.turns_off", options.can_turn_off_when_locked),
        ("lock_shows.time", options.lock_shows_time),
        ("lock_shows.seconds", options.lock_shows_seconds),
        ("lock_shows.date", options.lock_shows_date),
        ("lock_shows.line", options.lock_shows_status),
        ("lock_shows.hint", options.lock_shows_hint),
        ("lock_shows.dolphin", options.lock_is_clear),
        ("lock_shows.motion", !options.lock_comes_at_once),
    ] {
        give(name, switch(is_on));
    }
}

fn of_line(options: &Momentum, give: &mut Give<'_>) {
    give(
        "line.battery",
        match options.battery {
            BatteryIcon::Off => "hidden",
            BatteryIcon::Bar => "bar",
            BatteryIcon::Percent => "number",
            BatteryIcon::InvertedPercent => "number_on_black",
            BatteryIcon::Retro3 => "three_blocks",
            BatteryIcon::Retro5 => "five_blocks",
            BatteryIcon::BarAndPercent => "bar_and_number",
        },
    );
    give("line.marks", switch(options.has_status_icons));
    give("line.frame", switch(options.bar_has_borders));
    give("line.dark_band", switch(options.bar_has_background));
}

fn of_files(options: &Momentum, give: &mut Give<'_>) {
    give("files.order", if options.folders_come_first { "folders_first" } else { "by_name" });
    give("files.hidden", switch(options.shows_hidden_files));
    give("files.internal", switch(options.shows_internal));
    give(
        "files.path",
        match options.path {
            BrowserPath::Off => "none",
            BrowserPath::Current => "folder",
            BrowserPath::Brief => "short",
            BrowserPath::Full => "whole",
        },
    );
    give("files.closes_after", number(options.favorite_time.get()).as_str());
    give("names.word_first", switch(!options.names_end_with_kind));
}

fn of_header(options: &Momentum, give: &mut Give<'_>) {
    const fn select(pin: SelectPin) -> &'static str {
        match pin {
            SelectPin::Pin4 => "4",
            SelectPin::Pin7 => "7",
        }
    }
    give("subghz.module_pin", select(options.cc1101_select));
    give("pins.modules_nrf24", select(options.nrf24_select));
    give("pins.modules_wifi", pins(options.esp_port));
    give(
        "subghz.gps_pins",
        match options.gps_port {
            SerialPort::Usart => "13, 14",
            SerialPort::Lpuart => "15, 16",
        },
    );
    for (name, name_of_color, ScreenColor { mode, color }) in [
        ("pins.tv_drawing", "pins.tv_drawing_color", options.ink),
        ("pins.tv_background", "pins.tv_background_color", options.paper),
    ] {
        give(
            name,
            match mode {
                ScreenColorMode::Usual => "own",
                ScreenColorMode::Custom => "typed",
                ScreenColorMode::Rainbow => "rainbow",
                ScreenColorMode::AsBacklight => "backlight",
            },
        );
        give(name_of_color, hex(color).as_str());
    }
}

fn of_device(options: &Momentum, give: &mut Give<'_>) {
    const ANGER: &[(u32, &str)] = &[
        (1_800, "30min"),
        (3_600, "1h"),
        (7_200, "2h"),
        (14_400, "4h"),
        (21_600, "6h"),
        (28_800, "8h"),
        (43_200, "12h"),
        (86_400, "24h"),
        (172_800, "48h"),
    ];
    give("advanced.long_names", if options.scrolls_around { "go_around" } else { "to_and_fro" });
    let anger = NonZeroU32::new(seconds(options.anger_time));
    give("dolphin.angrier_after", time(anger, "never", ANGER));
    give("clock.midnight", if options.midnight_is_zero { "00" } else { "12" });
    give(
        "advanced.case_color",
        match options.device_color {
            DeviceColor::Real => "real",
            DeviceColor::Black => "black",
            DeviceColor::White => "white",
            DeviceColor::Transparent => "clear",
        },
    );
}

fn seconds<const MOST: i32>(time: Number<0, MOST>) -> u32 {
    time.get().unsigned_abs()
}

#[cfg(test)]
mod tests {
    extern crate std;

    use std::{format, string::String};

    use oxiflipper_golden::{open, unquote};
    use oxiflipper_old_settings::{File, Reading};

    use super::*;

    /// From files where a person changed everything that Momentum has.
    #[test]
    fn every_setting_of_momentum_has_its_place() {
        const CHANGED: &str = "all is changed";
        let mut all = String::new();
        for (file, golden, case) in [
            (File::Keys, "keys", CHANGED),
            (File::Bluetooth, "bluetooth", CHANGED),
            (File::Modules, "modules", CHANGED),
            (File::Notification, "notification", CHANGED),
            (File::Desktop, "desktop", CHANGED),
            (File::Power, "power", CHANGED),
            (File::Infrared, "infrared", CHANGED),
            (File::Backlight, "backlight", CHANGED),
            (File::Momentum, "momentum", CHANGED),
            (File::Name, "name", "a name"),
            (File::RadioLimits, "radio-limits", CHANGED),
        ] {
            let recorded = open(&format!("old-settings/{golden}"));
            let case = recorded.cases().iter().find(|one| one.name() == case).expect("a case");
            let is_text = matches!(file, File::Momentum | File::Name | File::RadioLimits);
            let bytes = if is_text { unquote(case.get("file")) } else { case.hex("file") };
            let mut reading = Reading::new(file);
            reading.read(&bytes, &mut |name, fault| panic!("{name}: {fault:?}"));
            let old = reading.finish(&mut |name, fault| panic!("{name}: {fault:?}")).expect("a file");
            each_choice(&old, &mut |name, value| all += &format!("{name}: {value}\n"));
            each_choice(&Old::of_new_device(file), &mut |name, _| panic!("nobody chose {name}"));
        }
        assert_eq!(all, include_str!("../tests/momentum.txt"));
    }
}
