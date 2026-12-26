// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;

use oxiflipper_golden::{Case, quote};
use oxiflipper_oracle::Oracle;
use serde::Deserialize;
use serde_json::Value;

use crate::{Book, bytes};

#[derive(Deserialize)]
struct Again {
    /// What the values are after reading, by their names in Momentum's code.
    is: BTreeMap<String, Value>,
    /// None when Momentum has no file for them.
    saved: Option<String>,
}

/// A file, or none, with what is special about it.
type File = (&'static str, Option<Vec<u8>>);

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    let checked = [
        (
            "keys",
            checked(0x29, 2, &[27, 0b01], &[("the version before", 0x29, 1, &[33]), other(0x29, 2, &[13, 0b1000])]),
        ),
        ("bluetooth", checked(0x19, 0, &[1], &[])),
        ("modules", checked(0xEA, 0, &[1], &[("none", 0xEA, 0, &[2]), other(0xEA, 0, &[9])])),
        ("notification", notification()),
        (
            "desktop",
            checked(0x13, 12, &[0x60, 0xEA, 0, 0, 1, 0, 1, 0], &[("the official firmware", 0x17, 14, &[0; 12])]),
        ),
        (
            "power",
            checked(
                0x21,
                2,
                &[0x80, 0x4F, 0x12, 0, 85, 0, 0, 0],
                &[("the version before", 0x21, 1, &[0x80, 0x4F, 0x12, 0]), other(0x21, 2, &[0, 0, 0, 0, 130, 0, 0, 0])],
            ),
        ),
        (
            "infrared",
            checked(0x1F, 2, &[1, 1, 1], &[("the version before", 0x1F, 1, &[2, 1]), other(0x1F, 2, &[7, 0, 0])]),
        ),
        ("backlight", backlight()),
    ];
    let checked = checked.into_iter().map(|(name, files)| (name, files, hex as fn(&[u8]) -> String));
    let text = [("momentum", momentum()), ("name", name()), ("radio-limits", radio_limits()), ("badusb", badusb())];
    let text =
        text.into_iter().chain([("remote", remote())]).map(|(name, files)| (name, files, quote as fn(&[u8]) -> String));
    for (kind, files, show) in checked.chain(text) {
        let cases = files.into_iter().map(|(name, file)| {
            let mut case = Case::new(name);
            let question = file.as_deref().map(|file| format!(" {}", quote(file))).unwrap_or_default();
            let again: Again = oracle.ask(&format!("old-settings {kind}{question}")).expect("it is read or not");
            if let Some(file) = file {
                case.add("file", show(&file));
            }
            for (name, value) in again.is {
                case.add("is", format!("{name} {}", shown(&value)));
            }
            if let Some(saved) = again.saved {
                case.add("saved", show(&bytes(&saved)));
            }
            case
        });
        let cases = cases.collect();
        book.write(&format!("old-settings/{kind}"), cases);
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

/// A number with a point is one of 32 bits in Momentum, so it is written as short as that allows.
fn shown(value: &Value) -> String {
    match value {
        Value::Number(number) if number.is_f64() => (number.as_f64().expect("it is one") as f32).to_string(),
        Value::String(text) => text.clone(),
        Value::Array(values) => values.iter().map(shown).collect::<Vec<_>>().join(" "),
        value => value.to_string(),
    }
}

/// A value of memory as `saved_struct_save` writes it.
fn saved(kind: u8, version: u8, data: &[u8]) -> Vec<u8> {
    let sum = data.iter().fold(0, |sum: u8, byte| sum.wrapping_add(*byte));
    [&[kind, version, sum, 0, 0, 0, 0, 0], data].concat()
}

type Special<'a> = (&'static str, u8, u8, &'a [u8]);

fn other(kind: u8, version: u8, data: &[u8]) -> Special<'_> {
    ("values that it never writes", kind, version, data)
}

/// The same file, good and with each thing that can be wrong with it.
fn checked(kind: u8, version: u8, data: &[u8], special: &[Special<'_>]) -> Vec<File> {
    let good = saved(kind, version, data);
    let with = |at: usize, byte: u8| {
        let mut file = good.clone();
        file[at] = byte;
        file
    };
    let mut files = vec![
        ("no file", None),
        ("all is changed", Some(good.clone())),
        ("more bytes than it needs", Some([&good, &[0xAA; 40][..]].concat())),
        ("one byte less", Some(good[..good.len() - 1].to_vec())),
        ("half a header", Some(good[..4].to_vec())),
        ("empty", Some(Vec::new())),
        ("another sum", Some(with(2, good[2] ^ 1))),
        ("another kind", Some(with(0, kind ^ 1))),
        ("a newer version", Some(with(1, version + 1))),
    ];
    files.extend(special.iter().map(|(name, kind, version, data)| (*name, Some(saved(*kind, *version, data)))));
    files
}

fn notification() -> Vec<File> {
    let data = |[display, lamp, volume]: [f32; 3], lit: u32, contrast: i8, vibrates: bool| {
        let parts = [display, lamp, volume].map(f32::to_le_bytes).concat();
        [&[2, 0, 0, 0], &parts[..], &lit.to_le_bytes(), &[contrast as u8, vibrates.into(), 0, 0]].concat()
    };
    let steps: Vec<f32> = (0..=20u8).map(|step| f32::from(step) * 5.0 / 100.0).collect();
    let mut files = checked(
        0x16,
        2,
        &data([0.35, 0.05, 0.7], 5_000, -8, false),
        &[
            ("always lit", 0x16, 2, &data([0.0; 3], 0, 8, true)),
            other(0x16, 2, &data([1.5, -0.5, f32::NAN], 5_000, 100, true)),
        ],
    );
    // Each step that a person can choose is one of these.
    let names = ["steps 1", "steps 2", "steps 3", "steps 4", "steps 5", "steps 6", "steps 7"];
    files.extend(names.into_iter().zip(steps.chunks(3)).map(|(name, steps)| {
        let steps = steps.try_into().expect("there are three of each");
        (name, Some(saved(0x16, 2, &data(steps, 30_000, 0, true))))
    }));
    files
}

fn backlight() -> Vec<File> {
    let data = |rainbow: u8, every: u32, saturation: u32| {
        let colors = [255, 0, 0, 0, 200, 10, 1, 2, 3];
        [&colors[..], &[rainbow, 20, 0], &every.to_le_bytes(), &saturation.to_le_bytes()].concat()
    };
    checked(0x15, 6, &data(2, 1000, 128), &[("a wave", 0x15, 6, &data(1, 100, 255)), other(0x15, 6, &data(7, 0, 300))])
}

const MOMENTUM: &str = "asset_pack: Watch Dogs
anim_speed: 125
cycle_anims: -1
unlock_anims: true
menu_style: 8
bad_pins_format: true
allow_locked_rpc_usb: true
allow_locked_rpc_ble: true
lock_on_boot: false
lockscreen_poweroff: false
lockscreen_time: false
lockscreen_seconds: true
lockscreen_date: false
lockscreen_statusbar: false
lockscreen_prompt: false
lockscreen_transparent: true
lockscreen_skip_animation: true
battery_icon: 4
status_icons: false
bar_borders: false
bar_background: true
sort_dirs_first: false
show_hidden_files: true
show_internal_tab: true
browser_path_mode: 3
favorite_timeout: 15
scroll_marquee: true
dark_mode: true
rgb_backlight: true
butthurt_timer: 43200
midnight_format_00: false
popup_overlay: false
spi_cc1101_handle: 1
spi_nrf24_handle: 1
uart_esp_channel: 1
uart_nmea_channel: 1
file_naming_prefix_after: true
spoof_color: 2
rpc_color_fg: 8585217
rpc_color_bg: 2
";

/// The same lines, the last one first.
fn turned(text: &str) -> String {
    text.lines().rev().map(|line| format!("{line}\n")).collect()
}

fn text(files: Vec<(&'static str, String)>) -> Vec<File> {
    let files = files.into_iter().map(|(name, text)| (name, Some(text.into_bytes())));
    [("no file", None)].into_iter().chain(files).collect()
}

fn momentum() -> Vec<File> {
    let with = |from: &str, to: &str| {
        assert!(MOMENTUM.contains(from), "{from} is in the file");
        MOMENTUM.replace(from, to)
    };
    let defaults = "rpc_color_fg: 0\nrpc_color_bg: 4286709760\n";
    text(vec![
        ("empty", String::new()),
        ("all is changed", MOMENTUM.to_owned()),
        (
            "too high",
            "anim_speed: 301\ncycle_anims: 86401\nmenu_style: 9\nbattery_icon: 7\nbrowser_path_mode: 4
favorite_timeout: 61\nbutthurt_timer: 172801\nspi_cc1101_handle: 2\nuart_esp_channel: 2\nspoof_color: 4\n"
                .to_owned(),
        ),
        ("too low", "anim_speed: 24\ncycle_anims: -2\n".to_owned()),
        (
            "no value of its kind",
            "anim_speed: fast\ncycle_anims: \nmenu_style: -1\nfavorite_timeout: 4294967296
butthurt_timer: 60\n"
                .to_owned(),
        ),
        ("a switch that is neither", "lock_on_boot: yes\nstatus_icons: TRUE\ndark_mode: 1\n".to_owned()),
        ("more than one value", "anim_speed: 50 75\nunlock_anims: true false\n".to_owned()),
        ("the same option twice", "anim_speed: 50\nanim_speed: 75\n".to_owned()),
        ("an option that is not there", "lcd_style: 3\nanim_speed: 50\n".to_owned()),
        ("a comment and an empty line", "# mine\n\nanim_speed: 50\n".to_owned()),
        ("only some options", "menu_style: 0\ndark_mode: true\n".to_owned()),
        ("another order", turned(MOMENTUM)),
        ("lines of Windows", MOMENTUM.replace('\n', "\r\n")),
        ("no end of the last line", MOMENTUM.trim_end().to_owned()),
        ("the longest name of a pack", with("Watch Dogs", "A pack with a name of 31 letter")),
        ("a longer name of a pack", with("Watch Dogs", "A pack with a name of more than 31 letters")),
        ("the first colors, as it writes them", defaults.to_owned()),
        ("a color with blue", "rpc_color_fg: 4278190081\nrpc_color_bg: 1677721603\n".to_owned()),
        ("a color with no mode", "rpc_color_fg: 16777215\n".to_owned()),
    ])
}

fn name() -> Vec<File> {
    let file = |rest: &str| format!("Filetype: Flipper Name File\nVersion: 1\n{rest}");
    text(vec![
        ("a name", file("Name: Sofa\n")),
        ("the longest", file("Name: Flipper0\n")),
        ("too long", file("Name: Flipperzinho\n")),
        ("an empty one", file("Name: \n")),
        ("no line with it", file("")),
        ("a comment first", format!("# mine\n{}", file("Name: Sofa\n"))),
        ("only the first line", "Filetype: Flipper Name File\n".to_owned()),
        ("another kind", file("Name: Sofa\n").replace("Name File", "Names File")),
        ("a newer version", file("Name: Sofa\n").replace("Version: 1", "Version: 2")),
    ])
}

fn radio_limits() -> Vec<File> {
    let file = |rest: &str| format!("Filetype: Flipper SubGhz Setting File\nVersion: 1\n{rest}");
    text(vec![
        ("all is changed", file("use_ext_range_at_own_risk: true\nignore_default_tx_region: true\n")),
        ("only the first", file("use_ext_range_at_own_risk: true\nignore_default_tx_region: false\n")),
        ("only the second", file("ignore_default_tx_region: true\n")),
        ("no header", "use_ext_range_at_own_risk: true\n".to_owned()),
        ("another order", file("ignore_default_tx_region: true\nuse_ext_range_at_own_risk: true\n")),
    ])
}

const BADUSB: &str = "Filetype: Flipper BadUSB Settings File
Version: 1
layout: /ext/badusb/assets/layouts/pt-BR.kl
interface: 1
ble_bonding: false
ble_pairing: 1
ble_name: Teclado da sala
ble_mac: 01 02 03 04 05 C6
usb_manuf: Acme
usb_product: Keyboard 104
usb_vid: 1133
usb_pid: 50475
";

fn badusb() -> Vec<File> {
    let with = |from: &str, to: &str| {
        assert!(BADUSB.contains(from), "{from} is in the file");
        BADUSB.replace(from, to)
    };
    let (header, options) = BADUSB.split_at(BADUSB.find("layout").expect("it is the first option"));
    text(vec![
        ("all is changed", BADUSB.to_owned()),
        ("no options", header.to_owned()),
        ("too high", with("interface: 1", "interface: 2").replace("ble_pairing: 1", "ble_pairing: 3")),
        ("the other way to pair", with("ble_pairing: 1", "ble_pairing: 0")),
        ("no value of its kind", with("ble_mac: 01", "ble_mac: x").replace("usb_vid: 1133", "usb_vid: many")),
        ("an address with more bytes", with("05 C6", "05 C6 07")),
        (
            "names that are too long",
            with("Teclado da sala", "A keyboard with a long name")
                .replace("Acme", "A maker with a name of more than 31 letters"),
        ),
        ("empty names", with("ble_name: Teclado da sala", "ble_name: ").replace("Acme", "")),
        ("the same option twice", format!("{BADUSB}ble_name: Another\n")),
        ("an option that is not there", with("usb_vid", "color: 3\nusb_vid")),
        ("another order", format!("{header}{}", turned(options))),
        ("another kind", with("BadUSB Settings", "BadUSB Options")),
        ("a newer version", with("Version: 1", "Version: 2")),
    ])
}

fn remote() -> Vec<File> {
    let file = |rest: &str| format!("Filetype: Flipper BT Remote Settings File\nVersion: 1\n{rest}");
    text(vec![
        ("a name", file("name: Sofa remote\n")),
        ("the longest", file("name: A remote of 19 byte\n")),
        ("too long", file("name: A remote with a long name\n")),
        ("cut in the middle of a letter", file("name: Controle da televi\u{e7}\u{e3}o\n")),
        ("an empty one", file("name: \n")),
        ("no line with it", file("")),
        ("another kind", file("name: Sofa remote\n").replace("Remote", "Other")),
        ("a newer version", file("name: Sofa remote\n").replace("Version: 1", "Version: 2")),
    ])
}
