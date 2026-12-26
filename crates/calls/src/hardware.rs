// SPDX-License-Identifier: GPL-3.0-only

//! The radios, the readers, the cable and the pins, as far as they cross. Both halves are here: [`Parts`] is what an app
//! has in its hands, and [`answer_hardware`] gives what it asks to the [`Hardware`] of the firmware. A request is answered
//! with a [`Refusal`] or none, and then with what there is to say.

mod bluetooth;
mod parts;
mod report;

pub use bluetooth::{LONGEST_ROLE, OnBluetooth, RoleBytes};
use oxiflipper_kit::{Ban, By, Ending, Hardware, Missing, News, Part, Refusal, Right};
pub(crate) use parts::Parts;

use crate::{
    Request,
    wire::{Bad, Crosses, Reader, Writer, crosses_as},
};

/// The most bytes in one [`News`], and in one request to send some. Bluetooth has no longer value, and what comes by a
/// cable or a wire can be told in several.
pub const LONGEST_BYTES: usize = 512;

/// Does what an app asked of the hardware, and writes the answer. False is that it was something else.
///
/// Whether the app may do it is for `hardware` to say, which knows its rights and the last key.
pub fn answer_hardware(hardware: &mut dyn Hardware, request: Request<'_>, to: &mut Writer<'_>) -> bool {
    match request {
        Request::Stop(part) => {
            hardware.stop(part);
            to.put(None::<Refusal>);
        }
        Request::Bluetooth(ask) => bluetooth::answer(hardware.bluetooth(), ask, to),
        _ => return false,
    }
    true
}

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
    14 => Beacon,
});

crosses_as!(Refusal {
    0 => InUse(by),
    1 => Missing(missing),
    2 => NotAllowed(ban),
    3 => NotPossible,
    4 => Damaged,
    5 => Overloaded,
});

crosses_as!(By { 0 => App(part), 1 => Module, 2 => Other });

crosses_as!(Missing { 0 => Radio, 1 => Card, 2 => Computer, 3 => Chip, 4 => File });

crosses_as!(Ban { 0 => Right(right), 1 => Key, 2 => Person, 3 => Region, 4 => Locked });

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
    9 => Identity,
});

crosses_as!(Ending { 0 => Whole, 1 => Stopped, 2 => Refused(refusal) });

/// Not all of them cross: what no request can begin has no news either.
impl<'a> Crosses<'a> for News<'a> {
    fn write(&self, to: &mut Writer<'_>) {
        match *self {
            Self::Ended(part, ending) => {
                to.put(0_u8);
                to.put(part);
                to.put(ending);
            }
            Self::Lost(part, refusal) => {
                to.put(1_u8);
                to.put(part);
                to.put(refusal);
            }
            Self::Connected(part, is_there) => {
                to.put(2_u8);
                to.put(part);
                to.put(is_there);
            }
            Self::Lamps(lamps) => {
                to.put(3_u8);
                to.put(lamps);
            }
            Self::Bytes(part, channel, bytes) if bytes.len() <= LONGEST_BYTES => {
                to.put(4_u8);
                to.put(part);
                to.put(channel);
                to.put(bytes);
            }
            Self::Broken(part, channel) => {
                to.put(5_u8);
                to.put(part);
                to.put(channel);
            }
            _ => to.refuse(),
        }
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        Ok(match from.take::<u8>()? {
            0 => Self::Ended(from.take()?, from.take()?),
            1 => Self::Lost(from.take()?, from.take()?),
            2 => Self::Connected(from.take()?, from.take()?),
            3 => Self::Lamps(from.take()?),
            4 => Self::Bytes(from.take()?, from.take()?, from.take()?),
            5 => Self::Broken(from.take()?, from.take()?),
            _ => return Err(Bad),
        })
    }
}
