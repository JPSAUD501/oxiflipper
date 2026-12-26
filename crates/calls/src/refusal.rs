// SPDX-License-Identifier: GPL-3.0-only

//! Why the hardware does not do something, which is the same for every part of it.

use oxiflipper_kit::{Ban, By, Ending, Missing, Part, Refusal, Right, nfc::Trouble};

use crate::wire::crosses_as;

crosses_as!(Refusal {
    0 => InUse(by),
    1 => Missing(what),
    2 => NotAllowed(ban),
    3 => NotPossible,
    4 => Damaged,
    5 => Overloaded,
    6 => Card(trouble),
    7 => Broken,
});

crosses_as!(By { 0 => App(part), 1 => Module, 2 => Other });

crosses_as!(Missing { 0 => Radio, 1 => Card, 2 => Computer, 3 => Chip, 4 => File });

crosses_as!(Ban { 0 => Right(right), 1 => Key, 2 => Person, 3 => Region, 4 => Locked });

crosses_as!(Ending { 0 => Whole, 1 => Stopped, 2 => Refused(refusal) });

crosses_as!(Right {
    0 => Keyboard,
    1 => AllFiles,
    2 => Write,
    3 => Pins,
    4 => Radio,
    5 => Card,
    6 => Internet,
    7 => Accessory,
    8 => Terminal,
});

crosses_as!(Part {
    0 => Infrared,
    1 => SubGhz,
    2 => Nfc,
    3 => Rfid,
    4 => ContactKey,
    5 => Usb,
    6 => Bluetooth,
    7 => Pins,
    8 => I2c,
    9 => Spi,
    10 => Serial,
    11 => OneWire,
    12 => Power,
    13 => Terminal,
});

crosses_as!(Trouble {
    0 => Gone,
    1 => Silent,
    2 => Damaged,
    3 => Unexpected,
    4 => TooLong,
    5 => OtherCard,
    6 => OtherKind,
});
