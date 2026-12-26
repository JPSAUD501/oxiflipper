// SPDX-License-Identifier: GPL-3.0-only

//! The same files here and in Momentum's own code: what each value is after reading, and the file that is written then.

use oxiflipper_files::Fault;
use oxiflipper_golden::{Case, Golden, open, unquote};
use oxiflipper_old_settings::{File, Old, Output, Rainbow, Reading, SerialPort, Unusable};

const NEVER_WRITTEN: &str = "values that it never writes";

/// Where we say something else on purpose.
const DIFFERENT: &[(File, &str)] = &[
    // Momentum takes numbers that none of its screens can choose, and then does something that nobody asked for: a lamp
    // that stays dark, a timer with no time, a pin that is not there. Here each of them is as on a new device.
    (File::Keys, NEVER_WRITTEN),
    (File::Notification, NEVER_WRITTEN),
    (File::Power, NEVER_WRITTEN),
    (File::Infrared, NEVER_WRITTEN),
    (File::Backlight, NEVER_WRITTEN),
    // For it any word but `true` is false, and here a word that is neither changes nothing.
    (File::Momentum, "a switch that is neither"),
    // It looks for an option from where the last one was, and misses each one that is before it.
    (File::Momentum, "another order"),
    (File::RadioLimits, "another order"),
    (File::RadioLimits, "only the second"),
    // It cannot read the colors that it writes when there is any blue in them.
    (File::Momentum, "the first colors, as it writes them"),
    (File::Momentum, "a color with blue"),
    (File::Momentum, "a color with no mode"),
];

fn recorded(file: File) -> Golden {
    open(match file {
        File::Keys => "old-settings/keys",
        File::Bluetooth => "old-settings/bluetooth",
        File::Modules => "old-settings/modules",
        File::Notification => "old-settings/notification",
        File::Desktop => "old-settings/desktop",
        File::Power => "old-settings/power",
        File::Infrared => "old-settings/infrared",
        File::Backlight => "old-settings/backlight",
        File::Momentum => "old-settings/momentum",
        File::Name => "old-settings/name",
        File::RadioLimits => "old-settings/radio-limits",
    })
}

/// The bytes that a case has, of a file of text or of another.
fn bytes(file: File, case: &Case, key: &str) -> Option<Vec<u8>> {
    let is_text = matches!(file, File::Momentum | File::Name | File::RadioLimits);
    case.find(key).map(|text| if is_text { unquote(text) } else { case.hex(key) })
}

type Said = Vec<(String, Fault)>;
type Named<'a> = &'a [(&'a str, Fault)];

fn read(file: File, bytes: &[u8], piece: usize) -> (Result<Old, Unusable>, Said) {
    let mut said = Vec::new();
    let mut say = |name: &str, fault| said.push((name.to_owned(), fault));
    let mut reading = Reading::new(file);
    bytes.chunks(piece).for_each(|piece| reading.read(piece, &mut say));
    let old = reading.finish(&mut say);
    (old, said)
}

fn written(old: &Old) -> Vec<u8> {
    let mut writing = old.writing();
    let mut all = Vec::new();
    let mut piece = [0; 7];
    loop {
        match writing.fill(&mut piece) {
            0 => return all,
            length => all.extend_from_slice(&piece[..length]),
        }
    }
}

/// The values by the names of Momentum's code. The files of text have the names in them.
fn described(old: &Old) -> Vec<String> {
    let part = |percent: oxiflipper_old_settings::Percent| f32::from(percent.get()) / 100.0;
    let time = |time: Option<core::num::NonZeroU32>| time.map_or(0, core::num::NonZeroU32::get);
    match old {
        Old::Keys(keys) => vec![
            format!("vibro_touch_level {}", keys.vibrate_for.map_or(0, core::num::NonZeroU8::get)),
            format!("vibro_touch_trigger_mask {}", u8::from(keys.on_press) + 2 * u8::from(keys.on_release)),
        ],
        Old::Bluetooth(is_on) => vec![format!("enabled {is_on}")],
        Old::Modules(port) => vec![format!(
            "uart_index {}",
            match port {
                Some(SerialPort::Usart) => 0,
                Some(SerialPort::Lpuart) => 1,
                None => 2,
            }
        )],
        Old::Notification(settings) => vec![
            format!("contrast {}", settings.contrast),
            format!("display_brightness {}", part(settings.display)),
            format!("display_off_delay_ms {}", time(settings.lit_for)),
            format!("led_brightness {}", part(settings.lamp)),
            format!("speaker_volume {}", part(settings.volume)),
            format!("vibro_on {}", settings.vibrates),
        ],
        Old::Desktop(settings) => vec![
            format!("auto_lock_delay_ms {}", time(settings.locks_after)),
            format!("auto_lock_with_pin {}", u8::from(settings.with_passcode)),
            format!("display_clock {}", u8::from(settings.shows_clock)),
            format!("usb_inhibit_auto_lock {}", u8::from(settings.not_while_connected)),
        ],
        Old::Power(settings) => vec![
            format!("auto_poweroff_delay_ms {}", time(settings.off_after)),
            format!("charge_supress_percent {}", settings.charges_to.map_or(0, core::num::NonZeroU8::get)),
        ],
        Old::Infrared(settings) => vec![
            format!("easy_mode {}", settings.is_easy),
            format!("otg_enabled {}", settings.feeds_module),
            format!(
                "tx_pin {}",
                match settings.output {
                    Output::Inside => 0,
                    Output::Pin2 => 1,
                    Output::Detect => 2,
                }
            ),
        ],
        Old::Backlight(settings) => {
            let colors = settings.colors.map(|color| format!("{:02X}{:02X}{:02X}", color.red, color.green, color.blue));
            vec![
                format!("colors {}", colors.join(" ")),
                format!("rainbow_interval {}", settings.every),
                format!(
                    "rainbow_mode {}",
                    match settings.rainbow {
                        Rainbow::Off => 0,
                        Rainbow::Wave => 1,
                        Rainbow::Solid => 2,
                    }
                ),
                format!("rainbow_saturation {}", settings.saturation),
                format!("rainbow_speed {}", settings.speed),
            ]
        }
        Old::Momentum(_) | Old::Name(_) | Old::RadioLimits(_) => Vec::new(),
    }
}

#[test]
fn each_file_is_read_and_written_as_momentum_does() {
    for file in File::ALL {
        for case in recorded(file).cases() {
            let whose = format!("{file:?}, {}", case.name());
            let content = bytes(file, case, "file").unwrap_or_default();
            let (old, said) = read(file, &content, content.len().max(1));
            for piece in [1, 5] {
                assert_eq!(read(file, &content, piece), (old.clone(), said.clone()), "{whose}, in pieces of {piece}");
            }
            // A file that is of no use is for Momentum as if there was none.
            let old = old.unwrap_or(Old::of_new_device(file));
            assert_eq!(old.file(), file);
            let saved = bytes(file, case, "saved");
            if DIFFERENT.contains(&(file, case.name())) {
                assert_ne!(Some(written(&old)), saved, "{whose} is not different any more");
                continue;
            }
            let theirs: Vec<&str> = case.all("is").collect();
            // More than the third port is none too, and Momentum keeps the number.
            if (file, case.name()) == (File::Modules, NEVER_WRITTEN) {
                assert_eq!(old, Old::Modules(None));
                continue;
            }
            assert_eq!(described(&old), theirs, "{whose}");
            match (saved, &old) {
                (None, Old::Name(name)) => assert_eq!(name.name.as_str(), "", "{whose}"),
                (saved, old) => {
                    let ours = written(old);
                    assert_eq!(
                        ours.escape_ascii().to_string(),
                        saved.expect("it is saved").escape_ascii().to_string(),
                        "{whose}"
                    );
                }
            }
        }
    }
}

#[test]
fn what_cannot_be_used_is_named() {
    let ask = |file: File, name: &str| {
        let golden = recorded(file);
        let case = golden.cases().iter().find(|case| case.name() == name).expect("it was recorded");
        read(file, &bytes(file, case, "file").expect("there is a file"), 512)
    };
    for file in File::ALL.into_iter().take(8) {
        let newer =
            recorded(file).cases().iter().find(|case| case.name() == "a newer version").map(|case| case.hex("file")[1]);
        for (name, wanted) in [
            ("one byte less", Unusable::Cut),
            ("half a header", Unusable::Cut),
            ("empty", Unusable::Cut),
            ("another sum", Unusable::Damaged),
            ("another kind", Unusable::OtherKind),
            ("a newer version", Unusable::OtherVersion(newer.expect("each has it").into())),
        ] {
            assert_eq!(ask(file, name), (Err(wanted), Vec::new()), "{file:?}, {name}");
        }
    }
    for (name, wanted) in [
        ("only the first line", Unusable::Cut),
        ("another kind", Unusable::OtherKind),
        ("a newer version", Unusable::OtherVersion(2)),
    ] {
        assert_eq!(ask(File::Name, name), (Err(wanted), Vec::new()), "{name}");
    }

    use Fault::{NotNumber, NotSwitch, OutOfRange, TooFew, TooLong, TooMany, Unknown};
    let named: &[(File, &str, Named<'_>)] = &[
        (File::Keys, NEVER_WRITTEN, &[("vibro_touch_trigger_mask", OutOfRange)]),
        (
            File::Notification,
            NEVER_WRITTEN,
            &[
                ("display_brightness", OutOfRange),
                ("led_brightness", OutOfRange),
                ("speaker_volume", OutOfRange),
                ("contrast", OutOfRange),
            ],
        ),
        (File::Power, NEVER_WRITTEN, &[("charge_supress_percent", OutOfRange)]),
        (File::Infrared, NEVER_WRITTEN, &[("tx_pin", OutOfRange)]),
        (
            File::Backlight,
            NEVER_WRITTEN,
            &[("rainbow_mode", OutOfRange), ("rainbow_interval", OutOfRange), ("rainbow_saturation", OutOfRange)],
        ),
        (File::Momentum, "all is changed", &[]),
        (File::Momentum, "too low", &[("anim_speed", OutOfRange), ("cycle_anims", OutOfRange)]),
        (
            File::Momentum,
            "no value of its kind",
            &[
                ("anim_speed", NotNumber),
                ("cycle_anims", TooFew),
                ("menu_style", NotNumber),
                ("favorite_timeout", OutOfRange),
            ],
        ),
        (File::Momentum, "a switch that is neither", &[("lock_on_boot", NotSwitch), ("dark_mode", NotSwitch)]),
        (File::Momentum, "more than one value", &[("anim_speed", TooMany), ("unlock_anims", TooMany)]),
        (File::Momentum, "the same option twice", &[("anim_speed", TooMany)]),
        (File::Momentum, "an option that is not there", &[("lcd_style", Unknown)]),
        (File::Momentum, "a comment and an empty line", &[]),
        (File::Momentum, "a longer name of a pack", &[("asset_pack", TooLong)]),
        (File::Momentum, "a color with blue", &[]),
        (File::Momentum, "a color with no mode", &[("rpc_color_fg", OutOfRange)]),
        (File::Name, "too long", &[("Name", TooLong)]),
    ];
    for (file, name, wanted) in named {
        let wanted: Said = wanted.iter().map(|(name, fault)| ((*name).to_owned(), *fault)).collect();
        assert_eq!(ask(*file, name).1, wanted, "{file:?}, {name}");
    }
}

/// What Momentum writes is read here with nothing lost, also where it loses something itself.
#[test]
fn neither_the_order_nor_a_color_loses_anything() {
    let of = |file: File, name: &str, key: &str| {
        let golden = recorded(file);
        let case = golden.cases().iter().find(|case| case.name() == name).expect("it was recorded");
        let content = bytes(file, case, key).expect("it is there");
        let (old, said) = read(file, &content, 512);
        assert_eq!(said, [], "{file:?}, {name}");
        old.expect("it is good")
    };
    for file in [File::Momentum, File::RadioLimits] {
        assert_eq!(of(file, "another order", "file"), of(file, "all is changed", "file"));
    }
    assert_eq!(of(File::Momentum, "no file", "saved"), Old::of_new_device(File::Momentum));

    let Old::Momentum(colored) = of(File::Momentum, "a color with blue", "file") else { panic!("it is that file") };
    use oxiflipper_old_settings::{Color, ScreenColor, ScreenColorMode};
    let blue = Color { red: 0, green: 0, blue: 255 };
    assert_eq!(colored.ink, ScreenColor { mode: ScreenColorMode::Custom, color: blue });
    let gray = Color { red: 0, green: 0, blue: 100 };
    assert_eq!(colored.paper, ScreenColor { mode: ScreenColorMode::AsBacklight, color: gray });
}
