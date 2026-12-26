// SPDX-License-Identifier: GPL-3.0-only

//! The hardware as an app behind the wall has it: each call asks the firmware.

use core::marker::PhantomData;

use oxiflipper_kit::{
    App, Bluetooth, By, ContactKeys, Hardware, I2c, Infrared, KeyRole, Lasts, Nfc, NoHardware, OneWire, PULSES, Part,
    Pin, Pins, Power, Refusal, Rfid, Right, Rights, Serial, Spi, SubGhz, Terminal, Trouble, Usb, Which, WireChip,
    WireTalk,
    ibutton::{Chip, Speed},
    rfid::{Card, Demodulation, em4305, t5577},
    signal::{Carrier, Pulse},
};

use crate::{
    REQUEST, Request,
    inside::{Shared, ask, send},
    many::Many,
    packed::Packed,
    uses::{KeyUse, RfidUse, TRAIN, Use, WireAnswer, WireUse},
    wire::{Bad, Reader, Writer},
};

/// What the app names no right for is not in its program, which would be a tenth of it or more.
pub(crate) struct Reach<'a, 'f, A> {
    firmware: &'a Shared<'f>,
    /// For the parts that do not cross yet. Each needs a [`Use`] of its own, and a driver in the firmware that answers it.
    others: NoHardware,
    app: PhantomData<A>,
}

type Done = Result<(), Refusal>;

/// Whether an app with these rights has a part that crosses.
pub(crate) const fn crosses(rights: Rights) -> bool {
    rights.has(Right::Card) || rights.has(Right::Pins)
}

impl<'a, 'f, A: App> Reach<'a, 'f, A> {
    pub const fn new(firmware: &'a Shared<'f>) -> Self {
        Self { firmware, others: NoHardware, app: PhantomData }
    }

    fn begin(&mut self, work: Use<'_>) -> Done {
        self.say(work, |_| Ok(()))
    }

    fn rfid_use(&mut self, work: RfidUse<'_>) -> Done {
        self.begin(Use::Rfid(work))
    }

    /// A use with pulses after it.
    fn train(&mut self, work: impl FnOnce(u16) -> RfidUse<'static>, pulses: &[Pulse]) -> Done {
        if pulses.len() > PULSES {
            return Err(Refusal::NotPossible);
        }
        self.rfid_use(work(pulses.len() as u16))?;
        pulses.chunks(TRAIN).try_for_each(|piece| {
            let mut firmware = self.firmware.try_borrow_mut().map_err(|_| BUSY)?;
            began(ask(&mut **firmware, Request::Pulses(Many::new(piece)))).map(drop)
        })
    }

    /// Asks, and gives what the answer has besides the refusal. Nothing comes of it while a call of
    /// [`Files`](oxiflipper_kit::Files) runs, because the desk has what that one is about.
    fn say<T>(&mut self, work: Use<'_>, hear: impl FnOnce(&mut Reader<'_>) -> Result<T, Bad>) -> Result<T, Refusal> {
        let mut firmware = self.firmware.try_borrow_mut().map_err(|_| BUSY)?;
        let mut to = Writer::new(&mut firmware.desk()[..REQUEST]);
        to.put(Request::Use(Packed::NOTHING));
        to.put(work);
        // Only a name is longer than there is room for.
        let length = to.finish().ok_or(Refusal::File(Trouble::BadName))?;
        let mut answer = began(send(&mut **firmware, length))?;
        hear(&mut answer).map_err(|Bad| Refusal::Damaged)
    }

    fn wire(&mut self, work: WireUse<'_>, read: &mut [u8]) -> Result<WireAnswer, Refusal> {
        self.say(Use::OneWire(work), |answer| {
            let given = answer.take()?;
            read.copy_from_slice(answer.raw(read.len())?);
            Ok(given)
        })
    }
}

const BUSY: Refusal = Refusal::InUse(By::Other);

/// Whether what was asked for goes on now. The answer may have more.
fn began(answer: Result<Reader<'_>, Trouble>) -> Result<Reader<'_>, Refusal> {
    let mut answer = answer.map_err(|trouble| match trouble {
        Trouble::Damaged => Refusal::Damaged,
        trouble => Refusal::File(trouble),
    })?;
    match answer.take() {
        Ok(None) => Ok(answer),
        Ok(Some(refusal)) => Err(refusal),
        Err(Bad) => Err(Refusal::Damaged),
    }
}

impl<A: App> Hardware for Reach<'_, '_, A> {
    fn stop(&mut self, part: Part) {
        if crosses(A::RIGHTS) {
            // It has nothing to say, and there is nobody to tell that it went wrong.
            let _ = self.begin(Use::Stop(part));
        }
    }

    fn keep_sending(&mut self, part: Part) -> Done {
        if !crosses(A::RIGHTS) {
            return Err(Refusal::NotPossible);
        }
        self.begin(Use::KeepSending(part))
    }

    fn infrared(&mut self) -> &mut dyn Infrared {
        &mut self.others
    }

    fn subghz(&mut self) -> &mut dyn SubGhz {
        &mut self.others
    }

    fn nfc(&mut self) -> &mut dyn Nfc {
        &mut self.others
    }

    fn rfid(&mut self) -> &mut dyn Rfid {
        if A::RIGHTS.has(Right::Card) { self } else { &mut self.others }
    }

    fn contact_keys(&mut self) -> &mut dyn ContactKeys {
        if A::RIGHTS.has(Right::Card) { self } else { &mut self.others }
    }

    fn usb(&mut self) -> &mut dyn Usb {
        &mut self.others
    }

    fn bluetooth(&mut self) -> &mut dyn Bluetooth {
        &mut self.others
    }

    fn pins(&mut self) -> &mut dyn Pins {
        &mut self.others
    }

    fn i2c(&mut self) -> &mut dyn I2c {
        &mut self.others
    }

    fn spi(&mut self) -> &mut dyn Spi {
        &mut self.others
    }

    fn serial(&mut self) -> &mut dyn Serial {
        &mut self.others
    }

    fn one_wire(&mut self) -> &mut dyn OneWire {
        if A::RIGHTS.has(Right::Pins) { self } else { &mut self.others }
    }

    fn power(&mut self) -> &mut dyn Power {
        &mut self.others
    }

    fn terminal(&mut self) -> &mut dyn Terminal {
        &mut self.others
    }
}

impl<A: App> Rfid for Reach<'_, '_, A> {
    fn read(&mut self) -> Done {
        self.rfid_use(RfidUse::Read)
    }

    fn be(&mut self, card: &Card) -> Done {
        self.rfid_use(RfidUse::Be(*card))
    }

    fn write(&mut self, card: &Card) -> Done {
        self.rfid_use(RfidUse::Write(*card))
    }

    fn write_t5577(&mut self, image: &t5577::Image, old: t5577::Password, new: t5577::Password) -> Done {
        self.rfid_use(RfidUse::WriteT5577 { image: *image, old, new })
    }

    fn watch_field(&mut self) -> Done {
        self.rfid_use(RfidUse::WatchField)
    }

    fn hold_field(&mut self, frequency: u32) -> Done {
        self.rfid_use(RfidUse::HoldField(frequency))
    }

    fn send_pulses(&mut self, pulses: &[Pulse], lasts: Lasts) -> Done {
        self.train(|count| RfidUse::SendPulses { count, lasts }, pulses)
    }

    fn read_only(&mut self, how: Demodulation) -> Done {
        self.rfid_use(RfidUse::ReadOnly(how))
    }

    fn record(&mut self, file: &str, field: Carrier) -> Done {
        self.rfid_use(RfidUse::Record { file, field })
    }

    fn play(&mut self, file: &str, lasts: Lasts) -> Done {
        self.rfid_use(RfidUse::Play { file, lasts })
    }

    fn listen(&mut self, field: Carrier) -> Done {
        self.rfid_use(RfidUse::Listen(field))
    }

    fn ask(&mut self, field: Carrier, pulses: &[Pulse]) -> Done {
        self.train(|count| RfidUse::Ask { field, count }, pulses)
    }

    fn be_pulses(&mut self, pulses: &[Pulse], lasts: Lasts) -> Done {
        self.train(|count| RfidUse::BePulses { count, lasts }, pulses)
    }

    fn write_em4305(&mut self, image: &em4305::Image) -> Done {
        self.rfid_use(RfidUse::WriteEm4305(*image))
    }

    fn write_blocks(&mut self, blocks: &[t5577::Block], password: t5577::Password) -> Done {
        // What does not make a write would not be a message either.
        t5577::write_blocks(blocks, password).ok_or(Refusal::NotPossible)?;
        self.rfid_use(RfidUse::WriteBlocks { blocks: Many::new(blocks), password })
    }

    fn lock_block(&mut self, block: t5577::Block, password: t5577::Password) -> Done {
        self.rfid_use(RfidUse::LockBlock { block, password })
    }
}

impl<A: App> ContactKeys for Reach<'_, '_, A> {
    fn read(&mut self) -> Done {
        self.begin(Use::ContactKey(KeyUse::Read))
    }

    fn save(&mut self, file: &str) -> Done {
        self.begin(Use::ContactKey(KeyUse::Save(file)))
    }

    fn be(&mut self, key: KeyRole<'_>) -> Done {
        self.begin(Use::ContactKey(KeyUse::Be(key)))
    }

    fn write(&mut self, key: KeyRole<'_>) -> Done {
        self.begin(Use::ContactKey(KeyUse::Write(key)))
    }
}

impl<A: App> OneWire for Reach<'_, '_, A> {
    fn open(&mut self, pin: Pin) -> Done {
        self.wire(WireUse::Open(pin), &mut []).map(drop)
    }

    fn exchange(&mut self, write: &[u8], read: &mut [u8]) -> Done {
        self.talk(WireTalk::default(), write, read)
    }

    fn next(&mut self, after: Option<[u8; 8]>) -> Result<Option<[u8; 8]>, Refusal> {
        self.next_of(Which::All, after)
    }

    fn talk(&mut self, how: WireTalk, write: &[u8], read: &mut [u8]) -> Done {
        let WireTalk { speed, mut has_reset, pause } = how;
        if pause > WireTalk::LONGEST_PAUSE {
            return Err(Refusal::NotPossible);
        }
        // A chip waits for as long as it takes, so what is long goes in pieces. The pause is where it was.
        let last = write.len().saturating_sub(1) / WireUse::PIECE * WireUse::PIECE;
        let (before, write) = write.split_at(last);
        let mut piece = |write: &[u8], pause: u32, read: &mut [u8]| {
            let how = WireTalk { speed, has_reset, pause };
            has_reset = false;
            self.wire(WireUse::Talk { how, write, read: read.len() as u16 }, read).map(drop)
        };
        before.chunks(WireUse::PIECE).try_for_each(|write| piece(write, 0, &mut []))?;
        let (first, rest) = read.split_at_mut(read.len().min(WireUse::PIECE));
        piece(write, pause, first)?;
        rest.chunks_mut(WireUse::PIECE).try_for_each(|read| piece(&[], 0, read))
    }

    fn bit(&mut self, bit: bool, speed: Speed) -> Result<bool, Refusal> {
        match self.wire(WireUse::Bit { bit, speed }, &mut [])? {
            WireAnswer::Bit(bit) => Ok(bit),
            WireAnswer::Done | WireAnswer::Chip(_) => Err(Refusal::Damaged),
        }
    }

    fn next_of(&mut self, which: Which, after: Option<[u8; 8]>) -> Result<Option<[u8; 8]>, Refusal> {
        match self.wire(WireUse::Next { which, after }, &mut [])? {
            WireAnswer::Chip(number) => Ok(number),
            WireAnswer::Done | WireAnswer::Bit(_) => Err(Refusal::Damaged),
        }
    }

    fn be(&mut self, pin: Pin, chip: WireChip<'_>) -> Done {
        let WireChip { number, knows_overdrive, commands } = chip;
        // What does not make a chip would not be a message either.
        let says = commands.iter().map(|command| command.says.len()).sum::<usize>();
        if commands.len() > Chip::COMMANDS || says > Chip::SAYS {
            return Err(Refusal::NotPossible);
        }
        let commands = Many::new(commands);
        self.wire(WireUse::Be { pin, number, knows_overdrive, commands }, &mut []).map(drop)
    }

    fn answer(&mut self, code: u8, says: &[u8]) -> Done {
        if says.len() > Chip::SAYS {
            return Err(Refusal::NotPossible);
        }
        self.wire(WireUse::Answer { code, says }, &mut []).map(drop)
    }
}
