// SPDX-License-Identifier: GPL-3.0-only

use core::future::Future;

use oxiflipper_calls::{Bad, Computer, KeyUse, NfcRequest, OnAir, OnBluetooth, RfidUse, WireUse, Wired, Writer};
use oxiflipper_kit::{Came, Part, Refusal, nfc::Frame};

/// Which questions of an app get to the [`Drivers`]. All others are [not possible](Refusal::NotPossible), whatever is in
/// them, and the code that reads them is not with who serves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Can(u16);

impl Can {
    pub const NOTHING: Self = Self(0);
    /// The infrared light, both ways.
    pub const LIGHT: Self = Self(1);
    /// To hear codes and pulses with the radio, and how loud it is.
    pub const HEARS: Self = Self(1 << 1);
    pub const PACKETS: Self = Self(1 << 2);
    /// To send all else with the radio.
    pub const SENDS: Self = Self(1 << 3);
    /// To answer what takes no radio: where it may send, and what there is to choose from.
    pub const KNOWS_AIR: Self = Self(1 << 4);
    /// To be a card of 13.56 MHz.
    pub const NFC_TAG: Self = Self(1 << 5);
    /// To be a reader of them.
    pub const NFC_READS: Self = Self(1 << 13);
    /// What belongs to neither: to look for cards and fields, and each step of whoever reads. A reader does it, and a tag
    /// that is at work says what comes of it.
    pub const NFC_ASKS: Self = Self(1 << 14);
    pub const RFID: Self = Self(1 << 6);
    pub const CONTACT_KEY: Self = Self(1 << 7);
    pub const WIRED: Self = Self(1 << 8);
    pub const ONE_WIRE: Self = Self(1 << 9);
    pub const BLUETOOTH: Self = Self(1 << 10);
    pub const COMPUTER: Self = Self(1 << 11);
    /// To [type](crate::TypeDesk) for the app. The person began that, and no call of the app gets there.
    pub const TYPES: Self = Self(1 << 12);
    pub const ALL: Self = Self(u16::MAX);

    /// What does something with the radio. One of them at a time has it.
    pub const RADIO: Self = Self::HEARS.or(Self::PACKETS).or(Self::SENDS);
    pub const AIR: Self = Self::LIGHT.or(Self::RADIO).or(Self::KNOWS_AIR);
    pub const NFC: Self = Self::NFC_TAG.or(Self::NFC_READS).or(Self::NFC_ASKS);
    /// What an app could [keep sending](Drivers::keep_sending) with.
    pub(crate) const KEEPS: Self = Self::LIGHT.or(Self::RADIO).or(Self::NFC).or(Self::RFID).or(Self::CONTACT_KEY);

    pub const fn or(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub(crate) const fn and(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    pub(crate) const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    pub const fn has(self, other: Self) -> bool {
        self.and(other).0 != 0
    }

    /// Who does this with the light or the radio.
    pub const fn for_air(ask: &OnAir<'_>) -> Self {
        match ask {
            OnAir::SendInfrared { .. }
            | OnAir::SendRaw { .. }
            | OnAir::MakeInfrared { .. }
            | OnAir::ListenInfrared
            | OnAir::ListenInfraredRaw { .. } => Self::LIGHT,
            OnAir::SendPacket { .. } | OnAir::ListenForPackets { .. } => Self::PACKETS,
            OnAir::SendCode { .. }
            | OnAir::SendPulses { .. }
            | OnAir::MakeRadio { .. }
            | OnAir::SendFile { .. }
            | OnAir::PressFile { .. }
            | OnAir::Buttons { .. } => Self::SENDS,
            OnAir::Listen { .. } | OnAir::ListenRaw { .. } | OnAir::Strength { .. } | OnAir::Has(_) => Self::HEARS,
            OnAir::MaySend { .. }
            | OnAir::Region
            | OnAir::Frequency { .. }
            | OnAir::Preset { .. }
            | OnAir::Mirror(_) => Self::KNOWS_AIR,
        }
    }

    /// The same by the number with which it crosses, for whoever does not read the rest.
    pub(crate) const fn on_air(number: u8) -> Result<Self, Bad> {
        Ok(match number {
            0..=4 => Self::LIGHT,
            7 | 14 => Self::PACKETS,
            5..=11 => Self::SENDS,
            12 | 13 | 15 | 20 => Self::HEARS,
            16..=21 => Self::KNOWS_AIR,
            _ => return Err(Bad),
        })
    }

    /// Who does this with cards of 13.56 MHz.
    pub const fn for_nfc(ask: &NfcRequest<'_>) -> Self {
        match ask {
            NfcRequest::Be(_) | NfcRequest::Prepare { .. } | NfcRequest::Pages(_) | NfcRequest::Blocks(_) => {
                Self::NFC_TAG
            }
            NfcRequest::BeReader | NfcRequest::HoldField => Self::NFC_READS,
            NfcRequest::Look | NfcRequest::WatchField | NfcRequest::Send { .. } | NfcRequest::Reset(_) => {
                Self::NFC_ASKS
            }
        }
    }

    /// The same by its number.
    pub(crate) const fn on_nfc(number: u8) -> Result<Self, Bad> {
        Ok(match number {
            1 | 5 => Self::NFC_READS,
            0..=4 => Self::NFC_ASKS,
            6..=9 => Self::NFC_TAG,
            _ => return Err(Bad),
        })
    }

    /// Who may have something of this part.
    pub(crate) const fn of(part: Part) -> Self {
        match part {
            Part::Infrared => Self::LIGHT,
            Part::SubGhz => Self::RADIO,
            Part::Nfc => Self::NFC,
            Part::Rfid => Self::RFID,
            Part::ContactKey => Self::CONTACT_KEY,
            Part::Pins | Part::I2c | Part::Spi | Part::Serial | Part::Power => Self::WIRED,
            Part::OneWire => Self::ONE_WIRE,
            Part::Usb | Part::Terminal | Part::Session => Self::COMPUTER,
            Part::Bluetooth | Part::Beacon => Self::BLUETOOTH,
        }
    }
}

/// The radios, the readers, the cable and the pins, as whoever has their drivers gives them to an app. The app names what
/// it wants as a value, and only what it may do, and what can be done at all, gets here.
///
/// Whether something else has the part is for whoever is here to know, and so are the limits of the place and of the time.
/// Whoever is here also ends what goes on when the person leaves it, as [`Nature`](oxiflipper_kit::Nature) says, which
/// [`Window::watch`](crate::Window::watch) tells. When this is dropped, all that the app did is over.
///
/// A file in a message is a whole path from the root of the card, as [`Files::place`](crate::Files::place) gives it, and one
/// that the app may have.
///
/// What an answer has besides, as each message says, goes into `to`.
pub trait Drivers {
    const CAN: Can = Can::ALL;

    /// Ends all that the app does with this part, also what it listens to.
    fn stop(&mut self, _part: Part) -> impl Future<Output = ()> {
        async {}
    }

    /// See [`Hardware::keep_sending`](oxiflipper_kit::Hardware::keep_sending). Whether the next signal takes a key is not to
    /// know here, only that the display says all that time that it sends.
    fn keep_sending(&mut self, _part: Part) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    /// The infrared light and the radio below 1 GHz. What `goes_on` is kept here until the last piece.
    ///
    /// An app that makes its signal meanwhile is asked for the pulses of it with [`Window::pulses`](crate::Window::pulses).
    fn air(&mut self, _ask: OnAir<'_>, _to: &mut Writer<'_>) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    /// Begins something with cards of 13.56 MHz, or gives what the app has ready. Who [reads](Can::NFC_READS) never gets one
    /// of the two that have a call of their own here.
    fn nfc(&mut self, _ask: NfcRequest<'_>) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    /// [`NfcRequest::Send`] and [`NfcRequest::Reset`]. The step is one that [is done](Came::is_done), and `then` hears what
    /// came of it, with the frame where there is one.
    fn nfc_step(
        &mut self,
        _ask: NfcRequest<'_>,
        _then: &mut dyn FnMut(Came, &Frame),
    ) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    /// The antenna of 125 kHz. What comes in pieces is kept here, up to [`WAVES`](oxiflipper_kit::WAVES), and goes out with
    /// the last one. What locks something of a blank was asked for before, as far as the gaps of one call say it: so the
    /// field is on for longer than any chip counts before the first of them.
    fn rfid(&mut self, _ask: RfidUse<'_>) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    /// The keys that are held to a reader.
    fn contact_key(&mut self, _ask: KeyUse<'_>, _to: &mut Writer<'_>) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    /// The pins on top, the buses on them and the 5 V.
    fn wired(&mut self, _ask: Wired<'_>, _to: &mut Writer<'_>) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    /// The chips on one wire, and the one that the device is.
    fn one_wire(&mut self, _ask: WireUse<'_>, _to: &mut Writer<'_>) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    /// The cable, the terminal, the remote control and the program that leads the app. See
    /// [`answer_computer`](oxiflipper_calls::answer_computer).
    fn computer(&mut self, _ask: Computer<'_>, _to: &mut Writer<'_>) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    /// See [`answer_bluetooth`](oxiflipper_calls::answer_bluetooth).
    fn bluetooth(&mut self, _ask: OnBluetooth<'_>, _to: &mut Writer<'_>) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }
}

#[cfg(test)]
mod tests {
    use oxiflipper_calls::{Reader, Row, Wave};
    use oxiflipper_kit::{
        Lasts, Radio, Tuning,
        infrared::{Message, Protocol},
        nfc::{Blocks, Cycles, Front, Receive, Technology},
        signal::Carrier,
        subghz::{Code, Key, Preset, Protocol as Waves, Step},
    };

    use super::*;

    #[test]
    fn who_does_something_is_the_same_by_its_number() {
        let carrier = Carrier { frequency: 38_000, duty: 330_000 };
        let on = Tuning { frequency: 433_920_000, preset: Preset::Am650, radio: Radio::Chosen };
        let (lasts, radio, file) = (Lasts::Once, Radio::Chosen, "a");
        let message = Message::new(Protocol::Nec, 1, 2).expect("it is one");
        let (lengths, pulses) = (Row::new(&[1]).expect("one"), Row::new(&[]).expect("none"));
        let asks = [
            OnAir::SendInfrared { message, lasts },
            OnAir::SendRaw { carrier, lengths, lasts, goes_on: false },
            OnAir::MakeInfrared { carrier, lasts },
            OnAir::ListenInfrared,
            OnAir::ListenInfraredRaw { silence: 1 },
            OnAir::SendCode { code: Code::heard(Waves::Princeton, 24, 1), on, lasts },
            OnAir::SendPulses { pulses, on, lasts, goes_on: false },
            OnAir::SendPacket { bytes: &[], on, lasts },
            OnAir::MakeRadio { on, lasts },
            OnAir::SendFile { file, radio, lasts },
            OnAir::PressFile { file, key: Key::Ok, step: Step::By(1), radio, lasts },
            OnAir::Buttons { file },
            OnAir::Listen { on },
            OnAir::ListenRaw { on, silence: 1 },
            OnAir::ListenForPackets { on },
            OnAir::Strength { on },
            OnAir::MaySend { frequency: 1 },
            OnAir::Region,
            OnAir::Frequency { at: 1 },
            OnAir::Preset { at: 1 },
            OnAir::Has(radio),
            OnAir::Mirror(None),
        ];
        for ask in asks {
            let mut bytes = [0; 128];
            Writer::new(&mut bytes).put(ask);
            let number = Reader::new(&bytes).take().expect("its number");
            assert_eq!(Can::on_air(number), Ok(Can::for_air(&ask)), "{ask:?}");
        }
        assert_eq!(Can::on_air(asks.len() as u8), Err(Bad), "all of them are here");

        let (frame, time) = (Frame::new(), Cycles(1));
        let wave = Wave::new(&frame).expect("it is not cut");
        let asks = [
            NfcRequest::Look,
            NfcRequest::BeReader,
            NfcRequest::Send {
                technology: Technology::A,
                frame: wave,
                gap: time,
                within: time,
                receive: Receive::Checked,
            },
            NfcRequest::Reset(time),
            NfcRequest::WatchField,
            NfcRequest::HoldField,
            NfcRequest::Be(Front::V),
            NfcRequest::Prepare { start: &[], answer: None, is_once: false },
            NfcRequest::Pages(&[]),
            NfcRequest::Blocks(Blocks { start: &[], first: 0, head: &[], size: 1, memory: &[] }),
        ];
        for ask in asks {
            let mut bytes = [0; 128];
            Writer::new(&mut bytes).put(ask);
            let number = Reader::new(&bytes).take().expect("its number");
            assert_eq!(Can::on_nfc(number), Ok(Can::for_nfc(&ask)), "{ask:?}");
        }
        assert_eq!(Can::on_nfc(asks.len() as u8), Err(Bad), "all of them are here");
    }
}
