// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_bluetooth::Beacon;
use oxiflipper_signal::{Carrier, Level, Pulse};

use crate::{
    Band, BitShape, Bluetooth, BluetoothRole, Buttons, Came, ContactKeys, Drive, Frequency, Hardware, I2c, I2cAddress,
    I2cStep, Infrared, Lasts, Leader, Mistake, Nfc, OnCoil, OneWire, Part, Pin, Pins, Power, Pull, Radio, Refusal,
    Region, Rfid, Sent, Serial, SerialPort, SerialSettings, Session, Shift, Spi, SpiSettings, SubGhz, Terminal, Tuning,
    Usb, UsbRole, Which, WireChip, WireTalk,
    ccid::Status,
    hid::Report,
    ibutton::Speed,
    infrared::Signal,
    nfc,
    rfid::Waves,
    subghz::{Key, Name, Preset, Step, Strength},
};

/// For where no driver answers: nothing is there, and all that begins something is [`Refusal::NotPossible`].
pub struct NoHardware;

const REFUSED: Result<(), Refusal> = Err(Refusal::NotPossible);

impl Hardware for NoHardware {
    fn stop(&mut self, _: Part) {}

    fn keep_sending(&mut self, _: Part) -> Result<(), Refusal> {
        REFUSED
    }

    fn infrared(&mut self) -> &mut dyn Infrared {
        self
    }

    fn subghz(&mut self) -> &mut dyn SubGhz {
        self
    }

    fn nfc(&mut self) -> &mut dyn Nfc {
        self
    }

    fn rfid(&mut self) -> &mut dyn Rfid {
        self
    }

    fn contact_keys(&mut self) -> &mut dyn ContactKeys {
        self
    }

    fn usb(&mut self) -> &mut dyn Usb {
        self
    }

    fn bluetooth(&mut self) -> &mut dyn Bluetooth {
        self
    }

    fn pins(&mut self) -> &mut dyn Pins {
        self
    }

    fn i2c(&mut self) -> &mut dyn I2c {
        self
    }

    fn spi(&mut self) -> &mut dyn Spi {
        self
    }

    fn serial(&mut self) -> &mut dyn Serial {
        self
    }

    fn one_wire(&mut self) -> &mut dyn OneWire {
        self
    }

    fn power(&mut self) -> &mut dyn Power {
        self
    }

    fn terminal(&mut self) -> &mut dyn Terminal {
        self
    }

    fn session(&mut self) -> &mut dyn Session {
        self
    }

    fn leader(&mut self) -> &mut dyn Leader {
        self
    }
}

impl Infrared for NoHardware {
    fn send(&mut self, _: Signal<'_>, _: Lasts) -> Result<(), Refusal> {
        REFUSED
    }

    fn listen(&mut self) -> Result<(), Refusal> {
        REFUSED
    }

    fn listen_raw(&mut self, _: u32) -> Result<(), Refusal> {
        REFUSED
    }

    fn send_made(&mut self, _: Carrier, _: Lasts) -> Result<(), Refusal> {
        REFUSED
    }
}

impl SubGhz for NoHardware {
    fn send(&mut self, _: Sent<'_>, _: &Tuning, _: Lasts) -> Result<(), Refusal> {
        REFUSED
    }

    fn send_file(&mut self, _: &str, _: Radio, _: Lasts) -> Result<(), Refusal> {
        REFUSED
    }

    fn listen(&mut self, _: &Tuning) -> Result<(), Refusal> {
        REFUSED
    }

    fn listen_raw(&mut self, _: &Tuning, _: u32) -> Result<(), Refusal> {
        REFUSED
    }

    fn listen_for_packets(&mut self, _: &Tuning) -> Result<(), Refusal> {
        REFUSED
    }

    fn strength(&mut self, _: &Tuning) -> Result<Strength, Refusal> {
        Err(Refusal::NotPossible)
    }

    fn may_send(&mut self, _: u32) -> Result<Band, Refusal> {
        Err(Refusal::NotPossible)
    }

    fn frequency(&mut self, _: usize) -> Option<Frequency> {
        None
    }

    fn preset(&mut self, _: usize) -> Option<(Name, Preset)> {
        None
    }

    fn has(&mut self, _: Radio) -> bool {
        false
    }

    fn region(&mut self) -> Option<Region> {
        None
    }

    fn send_made(&mut self, _: &Tuning, _: Lasts) -> Result<(), Refusal> {
        REFUSED
    }

    fn buttons(&mut self, _: &str) -> Result<Buttons, Refusal> {
        Err(Refusal::NotPossible)
    }

    fn press_file(&mut self, _: &str, _: Key, _: Step, _: Radio, _: Lasts) -> Result<(), Refusal> {
        REFUSED
    }

    fn mirror(&mut self, _: Option<Pin>) -> Result<(), Refusal> {
        REFUSED
    }
}

impl Nfc for NoHardware {
    fn look(&mut self) -> Result<(), Refusal> {
        REFUSED
    }

    fn be_reader(&mut self) -> Result<(), Refusal> {
        REFUSED
    }

    fn step(&mut self, _: nfc::Step<'_>, _: &mut nfc::Frame) -> Result<Came, Refusal> {
        Err(Refusal::NotPossible)
    }

    fn watch_field(&mut self) -> Result<(), Refusal> {
        REFUSED
    }

    fn hold_field(&mut self) -> Result<(), Refusal> {
        REFUSED
    }

    fn be(&mut self, _: nfc::Front) -> Result<(), Refusal> {
        REFUSED
    }

    fn prepare(&mut self, _: &[u8], _: Option<&nfc::Frame>) -> Result<(), Refusal> {
        REFUSED
    }

    fn prepare_once(&mut self, _: &[u8], _: &nfc::Frame) -> Result<(), Refusal> {
        REFUSED
    }

    fn prepare_pages(&mut self, _: &[u8]) -> Result<(), Refusal> {
        REFUSED
    }

    fn prepare_blocks(&mut self, _: nfc::Blocks<'_>) -> Result<(), Refusal> {
        REFUSED
    }
}

impl Rfid for NoHardware {
    fn watch_field(&mut self) -> Result<(), Refusal> {
        REFUSED
    }

    fn listen(&mut self, _: Carrier) -> Result<(), Refusal> {
        REFUSED
    }

    fn send(&mut self, _: OnCoil, _: &mut dyn Iterator<Item = Waves>) -> Result<(), Refusal> {
        REFUSED
    }
}

impl ContactKeys for NoHardware {
    fn listen(&mut self) -> Result<(), Refusal> {
        REFUSED
    }

    fn talk(&mut self, _: WireTalk, _: &[u8], _: &mut [u8]) -> Result<(), Refusal> {
        REFUSED
    }

    fn bit(&mut self, _: bool, _: Speed) -> Result<bool, Refusal> {
        Err(Refusal::NotPossible)
    }

    fn say(&mut self, _: &mut dyn Iterator<Item = Waves>) -> Result<(), Refusal> {
        REFUSED
    }

    fn be(&mut self, _: [u8; 8], _: &[u8]) -> Result<(), Refusal> {
        REFUSED
    }

    fn memory(&mut self, _: u16, _: &mut [u8]) -> Result<usize, Refusal> {
        Err(Refusal::NotPossible)
    }
}

impl Usb for NoHardware {
    fn be(&mut self, _: UsbRole<'_>) -> Result<(), Refusal> {
        REFUSED
    }

    fn press(&mut self, _: Report) -> Result<(), Refusal> {
        REFUSED
    }

    fn send(&mut self, _: u8, _: &[u8]) -> Result<usize, Refusal> {
        Err(Refusal::NotPossible)
    }

    fn answer(&mut self, _: Option<&[u8]>) -> Result<(), Refusal> {
        REFUSED
    }

    fn put_card(&mut self, _: bool) -> Result<(), Refusal> {
        REFUSED
    }

    fn answer_card(&mut self, _: &[u8], _: Status) -> Result<(), Refusal> {
        REFUSED
    }
}

impl Bluetooth for NoHardware {
    fn be(&mut self, _: BluetoothRole<'_>) -> Result<(), Refusal> {
        REFUSED
    }

    fn press(&mut self, _: Report) -> Result<(), Refusal> {
        REFUSED
    }

    fn send(&mut self, _: u8, _: &[u8]) -> Result<usize, Refusal> {
        Err(Refusal::NotPossible)
    }

    fn forget(&mut self) -> Result<(), Refusal> {
        REFUSED
    }

    fn beacon(&mut self, _: &Beacon) -> Result<(), Refusal> {
        REFUSED
    }
}

impl Pins for NoHardware {
    fn watch(&mut self, _: Pin, _: Pull) -> Result<(), Refusal> {
        REFUSED
    }

    fn listen(&mut self, _: Pin, _: Pull, _: u32) -> Result<(), Refusal> {
        REFUSED
    }

    fn ask(&mut self, _: Pin, _: u32, _: u32) -> Result<(), Refusal> {
        REFUSED
    }

    fn level(&mut self, _: Pin) -> Result<Level, Refusal> {
        Err(Refusal::NotPossible)
    }

    fn millivolts(&mut self, _: Pin) -> Result<u16, Refusal> {
        Err(Refusal::NotPossible)
    }

    fn sample(&mut self, _: &[Pin], _: u32) -> Result<(), Refusal> {
        REFUSED
    }

    fn drive(&mut self, _: Pin, _: Drive, _: Level) -> Result<(), Refusal> {
        REFUSED
    }

    fn set(&mut self, _: Pin, _: Level) -> Result<(), Refusal> {
        REFUSED
    }

    fn oppose(&mut self, _: Pin, _: Pin) -> Result<(), Refusal> {
        REFUSED
    }

    fn pulses(&mut self, _: Pin, _: &[Pulse], _: Lasts) -> Result<(), Refusal> {
        REFUSED
    }

    fn bits(&mut self, _: Pin, _: BitShape, _: &[u8]) -> Result<(), Refusal> {
        REFUSED
    }

    fn wave(&mut self, _: Pin, _: u32, _: u32) -> Result<u32, Refusal> {
        Err(Refusal::NotPossible)
    }

    fn sound(&mut self, _: Pin) -> Result<(), Refusal> {
        REFUSED
    }

    fn shift(&mut self, _: Pin, _: u32, _: &[Shift], _: &mut [u32]) -> Result<(), Refusal> {
        REFUSED
    }

    fn release(&mut self, _: Pin) {}
}

impl I2c for NoHardware {
    fn open(&mut self, _: u32) -> Result<(), Refusal> {
        REFUSED
    }

    fn exchange(&mut self, _: u8, _: &[u8], _: &mut [u8]) -> Result<(), Refusal> {
        REFUSED
    }

    fn steps(&mut self, _: I2cAddress, _: &mut [I2cStep<'_>]) -> Result<(), Refusal> {
        REFUSED
    }

    fn overhear(&mut self) -> Result<(), Refusal> {
        REFUSED
    }
}

impl Spi for NoHardware {
    fn open(&mut self, _: SpiSettings) -> Result<(), Refusal> {
        REFUSED
    }

    fn exchange(&mut self, _: &[u8], _: &mut [u8]) -> Result<(), Refusal> {
        REFUSED
    }

    fn transfer(&mut self, _: &mut [u8]) -> Result<(), Refusal> {
        REFUSED
    }

    fn follow(&mut self, _: SpiSettings) -> Result<(), Refusal> {
        REFUSED
    }

    fn reply(&mut self, _: &[u8]) -> Result<usize, Refusal> {
        Err(Refusal::NotPossible)
    }
}

impl Serial for NoHardware {
    fn listen(&mut self, _: SerialPort, _: SerialSettings) -> Result<(), Refusal> {
        REFUSED
    }

    fn open(&mut self, _: SerialPort, _: SerialSettings) -> Result<(), Refusal> {
        REFUSED
    }

    fn talk(&mut self, _: SerialPort, _: SerialSettings) -> Result<(), Refusal> {
        REFUSED
    }

    fn write(&mut self, _: SerialPort, _: &[u8]) -> Result<usize, Refusal> {
        Err(Refusal::NotPossible)
    }

    fn close(&mut self, _: SerialPort) {}
}

impl OneWire for NoHardware {
    fn open(&mut self, _: Pin) -> Result<(), Refusal> {
        REFUSED
    }

    fn exchange(&mut self, _: &[u8], _: &mut [u8]) -> Result<(), Refusal> {
        REFUSED
    }

    fn next(&mut self, _: Option<[u8; 8]>) -> Result<Option<[u8; 8]>, Refusal> {
        Err(Refusal::NotPossible)
    }

    fn talk(&mut self, _: WireTalk, _: &[u8], _: &mut [u8]) -> Result<(), Refusal> {
        REFUSED
    }

    fn bit(&mut self, _: bool, _: Speed) -> Result<bool, Refusal> {
        Err(Refusal::NotPossible)
    }

    fn next_of(&mut self, _: Which, _: Option<[u8; 8]>) -> Result<Option<[u8; 8]>, Refusal> {
        Err(Refusal::NotPossible)
    }

    fn be(&mut self, _: Pin, _: WireChip<'_>) -> Result<(), Refusal> {
        REFUSED
    }

    fn answer(&mut self, _: u8, _: &[u8]) -> Result<(), Refusal> {
        REFUSED
    }
}

impl Power for NoHardware {
    fn turn_on(&mut self) -> Result<(), Refusal> {
        REFUSED
    }

    fn restart(&mut self, _: u32) -> Result<(), Refusal> {
        REFUSED
    }

    fn is_on(&mut self) -> bool {
        false
    }
}

impl Terminal for NoHardware {
    fn open(&mut self, _: &str) -> Result<(), Refusal> {
        REFUSED
    }

    fn print(&mut self, _: &str) -> Result<usize, Refusal> {
        Err(Refusal::NotPossible)
    }

    fn take_keys(&mut self) -> Result<(), Refusal> {
        REFUSED
    }

    fn done(&mut self) -> Result<(), Refusal> {
        REFUSED
    }
}

impl Session for NoHardware {
    fn open(&mut self) -> Result<(), Refusal> {
        REFUSED
    }

    fn feed(&mut self, _: &[u8]) -> Result<usize, Refusal> {
        Err(Refusal::NotPossible)
    }

    fn take(&mut self, _: &mut [u8]) -> Result<usize, Refusal> {
        Err(Refusal::NotPossible)
    }
}

impl Leader for NoHardware {
    fn answer(&mut self, _: Result<(), Mistake<'_>>) -> Result<(), Refusal> {
        REFUSED
    }

    fn send(&mut self, _: &[u8]) -> Result<(), Refusal> {
        REFUSED
    }
}
