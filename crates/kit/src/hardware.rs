// SPDX-License-Identifier: GPL-3.0-only

mod bluetooth;
mod buses;
mod contact_key;
mod infrared;
mod leader;
mod making;
mod news;
mod nfc;
mod none;
mod ntag;
mod pins;
mod refusal;
mod rfid;
mod session;
mod subghz;
mod terminal;
mod usb;
mod wire_talk;

pub use bluetooth::{AppIdentity, Bluetooth, BluetoothProfile, BluetoothRole, BluetoothService};
pub use buses::{
    DataBits, Flaw, I2C_STEPS, I2c, I2cAddress, I2cStep, ON_BUS, OnBus, OneWire, Parity, Power, Serial, SerialPort,
    SerialSettings, Spi, SpiMode, SpiSettings, Stops,
};
pub use contact_key::ContactKeys;
pub use infrared::Infrared;
pub use leader::{Button, Leader, Led, MESSAGE, Mistake};
pub use making::{MADE, Making};
pub use news::{Ending, News};
pub use nfc::{Came, Family, Nfc};
pub use none::NoHardware;
pub use ntag::{LONGEST_NTAG, be_ntag};
pub use oxiflipper_hid::DiskIdentity;
pub use pins::{BitShape, Drive, PULSES, Pin, Pins, Pull, Shift};
pub use refusal::{Ban, By, Missing, Refusal};
pub use rfid::{OnCoil, Rfid, WAVES};
pub use session::Session;
pub use subghz::{Band, Buttons, Frequency, Radio, Region, Sent, SubGhz, Tuning};
pub use terminal::Terminal;
pub use usb::{CARD_ANSWER, Endpoint, EndpointKind, Request, SmartCard, Usb, UsbClass, UsbInterface, UsbRole, Way};
pub use wire_talk::{Which, WireChip, WireTalk};

use crate::{Right, Rights};

/// The radios, the readers, the cable and the pins.
///
/// There is one way for all of them. A use begins with a call that says all of it, and is answered at once: it goes on
/// now, or a [`Refusal`] says why not. From then on it is the firmware's, which has the driver and does the exact timing.
/// What comes of it gets to [`App::news`](crate::App::news), and what an app asks a chip or a card is answered by the
/// call itself. A second call for the same thing takes the place of the first. It ends with [`stop`](Self::stop), or by
/// itself, as [`Nature`] says.
///
/// An app names the rights of what it uses in [`App::RIGHTS`](crate::App::RIGHTS): see [`Part::rights`]. What it does
/// not name is refused, and is not a part of its program either.
pub trait Hardware {
    /// Ends all that the app does with this part, also what it listens to. No news comes of that.
    fn stop(&mut self, part: Part);

    /// From a key that sends: until [`stop`](Self::stop) the app may send with this part again and again, and be one card
    /// after the other, without a key for each. It is for a list of signals, or one in every hour. The device says all
    /// that time that it sends, and Back ends it. Without this each signal takes a key of its own.
    fn keep_sending(&mut self, part: Part) -> Result<(), Refusal>;

    fn infrared(&mut self) -> &mut dyn Infrared;
    fn subghz(&mut self) -> &mut dyn SubGhz;
    fn nfc(&mut self) -> &mut dyn Nfc;
    fn rfid(&mut self) -> &mut dyn Rfid;
    fn contact_keys(&mut self) -> &mut dyn ContactKeys;
    fn usb(&mut self) -> &mut dyn Usb;
    fn bluetooth(&mut self) -> &mut dyn Bluetooth;
    fn pins(&mut self) -> &mut dyn Pins;
    fn i2c(&mut self) -> &mut dyn I2c;
    fn spi(&mut self) -> &mut dyn Spi;
    fn serial(&mut self) -> &mut dyn Serial;
    fn one_wire(&mut self) -> &mut dyn OneWire;
    fn power(&mut self) -> &mut dyn Power;
    fn terminal(&mut self) -> &mut dyn Terminal;
    fn session(&mut self) -> &mut dyn Session;
    fn leader(&mut self) -> &mut dyn Leader;
}

/// What an app can use. There is one of each, so an app has it or something else does.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Part {
    Infrared,
    SubGhz,
    Nfc,
    /// The cards of 125 kHz.
    Rfid,
    /// The keys that are held to a reader, such as an iButton.
    ContactKey,
    Usb,
    Bluetooth,
    Pins,
    I2c,
    Spi,
    Serial,
    OneWire,
    /// The 5 V on pin 1.
    Power,
    Terminal,
    /// The signal of [`Bluetooth::beacon`], which goes on beside [`Part::Bluetooth`].
    Beacon,
    /// The remote control of the device, which the app carries.
    Session,
}

impl Part {
    pub const ALL: [Self; 16] = [
        Self::Infrared,
        Self::SubGhz,
        Self::Nfc,
        Self::Rfid,
        Self::ContactKey,
        Self::Usb,
        Self::Bluetooth,
        Self::Pins,
        Self::I2c,
        Self::Spi,
        Self::Serial,
        Self::OneWire,
        Self::Power,
        Self::Terminal,
        Self::Beacon,
        Self::Session,
    ];

    /// One of these lets an app use it. Which one, for the cable and Bluetooth, depends on what the device is there: a
    /// keyboard takes another than a disk.
    pub const fn rights(self) -> Rights {
        match self {
            Self::Infrared | Self::SubGhz => Rights::NONE.with(Right::Radio),
            Self::Nfc | Self::Rfid | Self::ContactKey => Rights::NONE.with(Right::Card),
            Self::Usb | Self::Bluetooth => Rights::NONE.with(Right::Keyboard).with(Right::Accessory),
            Self::Pins | Self::I2c | Self::Spi | Self::Serial | Self::OneWire | Self::Power => {
                Rights::NONE.with(Right::Pins)
            }
            Self::Terminal => Rights::NONE.with(Right::Terminal),
            Self::Beacon => Rights::NONE.with(Right::Accessory),
            Self::Session => Rights::NONE.with(Right::Remote),
        }
    }
}

/// What begins a use and what ends it. Each call of [`Hardware`] says which it is. When the app closes, all of them are
/// over.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Nature {
    /// It only takes what comes. It begins at any time, also as the app opens. It goes on after Back and under the panel.
    /// Under the lock nothing comes and every call is refused with [`Ban::Locked`], and then it goes on by itself.
    Listens,
    /// The device is there for something else: it drives a pin, or is a serial port. A key begins it whose
    /// [`Action`](oxiflipper_design::Action) `sends` on the picture. It goes on after Back and under the panel, so an app
    /// has as many screens as it wants meanwhile. The lock ends it. Until then a change takes no key on the pins, on SPI and
    /// on the serial ports: one pin more, or another rate.
    Serves,
    /// The 5 V. The same, and the lock leaves them on, because a board may be at work.
    Powers,
    /// It sends, writes, or is a card. A key begins it whose action `sends`. Back ends it before it does anything else,
    /// and so do the panel, the lock and a question of the app.
    Sends,
}

impl Nature {
    /// Whether it takes a key whose action `sends` on the picture, or [`Hardware::keep_sending`]. From a timer, an
    /// answer or another key it is refused with [`Ban::Key`].
    pub const fn needs_key(self) -> bool {
        !matches!(self, Self::Listens)
    }

    pub const fn ends_with(self, what: Leaves) -> bool {
        match what {
            Leaves::Back | Leaves::Panel => matches!(self, Self::Sends),
            Leaves::Lock => matches!(self, Self::Sends | Self::Serves),
        }
    }
}

/// What a person does that can end a use.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Leaves {
    Back,
    Panel,
    Lock,
}

/// How often something goes out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lasts {
    /// Once, or as often as its protocol asks for to be heard.
    Once,
    /// So many times that. With 0 it is once.
    Times(u16),
    /// For as long as the key is down that began it, as with any remote. It is for an
    /// [`Action::at_once`](oxiflipper_design::Action::at_once).
    WhileHeld,
    /// Until the app or the person stops it.
    UntilStopped,
}
