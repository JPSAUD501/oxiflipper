// SPDX-License-Identifier: GPL-3.0-only

use core::hint::black_box;
use core::ops::{BitOr, BitOrAssign, Deref};

use oxiflipper_hid::{
    Address, BluetoothIdentity, Buttons, Bytes, Key, Lamps, Media, Modifiers, Name, RemoteSettings, Report, Slots,
    UsbIdentity, bluetooth, usb,
};

type Held = Slots<Key, 6>;

pub fn call() {
    keep![Report::bytes, Report::number, Bytes::deref, Lamps::read];
    keep![Held::default, Held::press, Held::release, Held::contains, Held::is_empty];
    keep![
        Address::chosen,
        BluetoothIdentity::of,
        BluetoothIdentity::of_remote,
        BluetoothIdentity::profile,
        UsbIdentity::default,
        Name::<31>::as_str
    ];
    keep![RemoteSettings::read, RemoteSettings::lines];
    keep![Key::new, Key::function, Key::keypad, Media::new, Buttons::contains, Buttons::without, Buttons::bitor];
    keep![Modifiers::new, Modifiers::contains, Modifiers::without, Modifiers::bitor, Modifiers::bitor_assign];
    black_box((&usb::REPORT_MAP, &bluetooth::REPORT_MAP, &bluetooth::SERVICE));
}
