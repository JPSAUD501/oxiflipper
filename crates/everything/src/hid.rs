// SPDX-License-Identifier: GPL-3.0-only

use core::ops::{BitOr, BitOrAssign, Deref};

use oxiflipper_hid::{
    Address, BluetoothIdentity, Buttons, Bytes, Key, Lamps, Media, Modifiers, Name, Report, Slots, UsbIdentity,
};

type Held = Slots<Key, 6>;

pub fn call() {
    keep![Report::bytes, Report::number, Bytes::deref, Lamps::read];
    keep![Held::default, Held::press, Held::release, Held::contains, Held::is_empty];
    keep![Address::chosen, BluetoothIdentity::of, UsbIdentity::default, Name::<31>::as_str];
    keep![Key::new, Key::function, Key::keypad, Media::new, Buttons::contains, Buttons::without, Buttons::bitor];
    keep![Modifiers::new, Modifiers::contains, Modifiers::without, Modifiers::bitor, Modifiers::bitor_assign];
}
