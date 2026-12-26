// SPDX-License-Identifier: GPL-3.0-only

mod ask;
mod biphase;
mod em4100;
mod fsk;
mod hid;
mod psk;

use oxiflipper_signal::bits;
use oxiflipper_stays::Stays;

use crate::Protocol;
use crate::code::Code;

pub use ask::{Gallagher, InstaFob, Noralsy, PacStanley, RadioKey, RadioKeyLength, Viking};
pub use biphase::{FdxB, GProx2, Jablotron, Temperature};
pub use em4100::{Clock, ELECTRA_ENDINGS, Em4100};
pub use fsk::{Awid, IoProx, Pyramid};
pub use hid::{FdxA, H10301, HidExtended, HidProx, Paradox};
pub use psk::{Idteck, Indala26, Keri, KeriNumbers, Nexwatch, NexwatchKind};

/// Place for the largest card. The bytes behind those of a smaller one are zero.
type Bytes = [u8; 12];

/// What a card is, as files keep it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Card {
    protocol: Protocol,
    data: Bytes,
}

/// What a card says, by the numbers that a person would look for. All of it comes from the card, and nothing here says
/// that it is true: a blank can say what another card does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Facts {
    Em4100(Clock, Em4100),
    /// An EM4100 card with 64 cycles, and the first three bytes of what it sends behind that.
    Electra(Em4100, [u8; 3]),
    H10301(H10301),
    Idteck(Idteck),
    Indala26(Indala26),
    IoProx(IoProx),
    Awid(Awid),
    FdxA(FdxA),
    FdxB(FdxB),
    HidProx(HidProx),
    HidExtended(HidExtended),
    Pyramid(Pyramid),
    Viking(Viking),
    Jablotron(Jablotron),
    Paradox(Paradox),
    PacStanley(PacStanley),
    Keri(Keri),
    Gallagher(Gallagher),
    Nexwatch(Nexwatch),
    RadioKey(RadioKey),
    GProx2(GProx2),
    Noralsy(Noralsy),
    InstaFob(InstaFob),
}

/// Whether a card adds up. Each is None where the data has nothing like it, because the protocol does not or because
/// it is made anew whenever the card is sent.
///
/// A card that was heard is right in what its protocol looks at, but some let a card through that is wrong in the rest.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Checks {
    /// Whether all of the parities are right.
    pub parity: Option<bool>,
    pub checksum: Option<Check>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Check {
    pub found: u16,
    pub right: u16,
}

impl Card {
    /// None when it is not as many bytes as the protocol has. A card made this way may be one that no reader takes:
    /// [`as_heard`](Self::as_heard) tells.
    pub fn new(protocol: Protocol, data: &[u8]) -> Option<Self> {
        let mut all = Bytes::default();
        all.get_mut(..data.len())?.copy_from_slice(data);
        (data.len() == protocol.size()).then_some(Self { protocol, data: all })
    }

    /// The card that says this. None when a number does not fit, or the protocol cannot say it.
    pub fn of(facts: &Facts) -> Option<Self> {
        let mut data = Bytes::default();
        let into = &mut data;
        let mut is_whole = true;
        let protocol = match facts {
            Facts::Em4100(clock, card) => {
                card.write(into);
                clock.protocol()
            }
            Facts::Electra(card, rest) => {
                card.write(into);
                into[5..8].copy_from_slice(rest);
                Protocol::Electra
            }
            Facts::H10301(card) => {
                card.write(into);
                Protocol::H10301
            }
            Facts::Idteck(card) => {
                card.write(into);
                Protocol::Idteck
            }
            Facts::Indala26(card) => {
                card.write(into);
                Protocol::Indala26
            }
            Facts::IoProx(card) => {
                card.write(into);
                Protocol::IoProx
            }
            Facts::Awid(card) => {
                is_whole = card.write(into);
                Protocol::Awid
            }
            Facts::FdxA(card) => {
                is_whole = card.write(into);
                Protocol::FdxA
            }
            Facts::FdxB(card) => {
                is_whole = card.write(into);
                Protocol::FdxB
            }
            Facts::HidProx(card) => {
                is_whole = card.write(into);
                Protocol::HidProx
            }
            Facts::HidExtended(card) => {
                is_whole = card.write(into);
                Protocol::HidExtended
            }
            Facts::Pyramid(card) => {
                card.write(into);
                Protocol::Pyramid
            }
            Facts::Viking(card) => {
                card.write(into);
                Protocol::Viking
            }
            Facts::Jablotron(card) => {
                is_whole = card.write(into);
                Protocol::Jablotron
            }
            Facts::Paradox(card) => {
                card.write(into);
                Protocol::Paradox
            }
            Facts::PacStanley(card) => {
                card.write(into);
                Protocol::PacStanley
            }
            Facts::Keri(card) => {
                is_whole = card.write(into);
                Protocol::Keri
            }
            Facts::Gallagher(card) => {
                is_whole = card.write(into);
                Protocol::Gallagher
            }
            Facts::Nexwatch(card) => {
                is_whole = card.write(into);
                Protocol::Nexwatch
            }
            Facts::RadioKey(card) => {
                is_whole = card.write(into);
                Protocol::RadioKey
            }
            Facts::GProx2(card) => {
                is_whole = card.write(into);
                Protocol::GProx2
            }
            Facts::Noralsy(card) => {
                is_whole = card.write(into);
                Protocol::Noralsy
            }
            Facts::InstaFob(card) => {
                card.write(into);
                Protocol::InstaFob
            }
        };
        is_whole.then_some(Self { protocol, data })
    }

    pub const fn protocol(&self) -> Protocol {
        self.protocol
    }

    /// As many bytes as the protocol has.
    pub fn data(&self) -> &[u8] {
        &self.data[..self.protocol.size()]
    }

    pub fn facts(&self) -> Facts {
        let data = &self.data;
        match self.protocol {
            Protocol::Em4100 => Facts::Em4100(Clock::Rf64, Em4100::read(data)),
            Protocol::Em4100Rf32 => Facts::Em4100(Clock::Rf32, Em4100::read(data)),
            Protocol::Em4100Rf16 => Facts::Em4100(Clock::Rf16, Em4100::read(data)),
            Protocol::Electra => Facts::Electra(Em4100::read(data), [data[5], data[6], data[7]]),
            Protocol::H10301 => Facts::H10301(H10301::read(data)),
            Protocol::Idteck => Facts::Idteck(Idteck::read(data)),
            Protocol::Indala26 => Facts::Indala26(Indala26::read(data)),
            Protocol::IoProx => Facts::IoProx(IoProx::read(data)),
            Protocol::Awid => Facts::Awid(Awid::read(data)),
            Protocol::FdxA => Facts::FdxA(FdxA::read(data)),
            Protocol::FdxB => Facts::FdxB(FdxB::read(data)),
            Protocol::HidProx => Facts::HidProx(HidProx::read(data)),
            Protocol::HidExtended => Facts::HidExtended(HidExtended::read(data)),
            Protocol::Pyramid => Facts::Pyramid(Pyramid::read(data)),
            Protocol::Viking => Facts::Viking(Viking::read(data)),
            Protocol::Jablotron => Facts::Jablotron(Jablotron::read(data)),
            Protocol::Paradox => Facts::Paradox(Paradox::read(data)),
            Protocol::PacStanley => Facts::PacStanley(PacStanley::read(data)),
            Protocol::Keri => Facts::Keri(Keri::read(data)),
            Protocol::Gallagher => Facts::Gallagher(Gallagher::read(data)),
            Protocol::Nexwatch => Facts::Nexwatch(Nexwatch::read(data)),
            Protocol::RadioKey => Facts::RadioKey(RadioKey::read(data)),
            Protocol::GProx2 => Facts::GProx2(GProx2::read(data)),
            Protocol::Noralsy => Facts::Noralsy(Noralsy::read(data)),
            Protocol::InstaFob => Facts::InstaFob(InstaFob::read(data)),
        }
    }

    pub fn checks(&self) -> Checks {
        let data = &self.data;
        let parity = match self.protocol {
            Protocol::Indala26 => Some(Indala26::has_parity(data)),
            Protocol::Awid => Awid::read(data).has_parity(),
            Protocol::FdxA => Some(FdxA::has_parity(data)),
            Protocol::Nexwatch => Some(Nexwatch::has_parity(data)),
            Protocol::GProx2 => GProx2::read(data).has_parity(),
            _ => None,
        };
        let checksum = match self.protocol {
            Protocol::Indala26 => Some(Indala26::check(data)),
            Protocol::Paradox => Some(Paradox::check(data)),
            Protocol::Noralsy => Some(Noralsy::check(data)),
            _ => None,
        };
        Checks { parity, checksum }
    }

    /// The card that a reader hears when this one is sent. Some protocols have no place for every bit of the data, so a
    /// file can have a card that comes back a little different, or as one of a narrower protocol. None when a reader would
    /// hear nothing.
    pub fn as_heard(&self) -> Option<Self> {
        Self::open(self.protocol, &self.code())
    }

    /// The card that a blank becomes, which is also what is read back from it. Mostly the one [that a reader
    /// hears](Self::as_heard).
    ///
    /// Two kinds are put right where their data breaks a rule of the card itself, as upstream does: an AWID card of a
    /// length that nobody has gets 26, and an FDX-A chip its parities. None for all others that no reader would hear.
    pub fn as_written(&self) -> Option<Self> {
        self.corrected().as_heard()
    }

    pub(crate) fn corrected(mut self) -> Self {
        match self.protocol {
            Protocol::Awid => Awid::correct(&mut self.data),
            Protocol::FdxA => FdxA::correct(&mut self.data),
            _ => {}
        }
        self
    }

    pub(crate) fn code(&self) -> Code {
        let mut code = Code::EMPTY;
        let (data, into) = (&self.data, &mut code);
        match self.protocol {
            Protocol::Em4100 | Protocol::Em4100Rf32 | Protocol::Em4100Rf16 => em4100::close(data, into),
            Protocol::Electra => em4100::close_electra(data, into),
            Protocol::H10301 => hid::close_h10301(data, into),
            Protocol::Idteck => psk::close_idteck(data, into),
            Protocol::Indala26 => psk::close_indala(data, into),
            Protocol::IoProx => fsk::close_ioprox(data, into),
            Protocol::Awid => fsk::close_awid(data, into),
            Protocol::FdxA => hid::close_fdx_a(data, into),
            Protocol::FdxB => biphase::close_fdx_b(data, into),
            Protocol::HidProx => hid::close_hid(data, into),
            Protocol::HidExtended => hid::close_extended(data, into),
            Protocol::Pyramid => fsk::close_pyramid(data, into),
            Protocol::Viking => ask::close_viking(data, into),
            Protocol::Jablotron => biphase::close_jablotron(data, into),
            Protocol::Paradox => hid::close_paradox(data, into),
            Protocol::PacStanley => ask::close_pac(data, into),
            Protocol::Keri => psk::close_keri(data, into),
            Protocol::Gallagher => ask::close_gallagher(data, into),
            Protocol::Nexwatch => psk::close_nexwatch(data, into),
            Protocol::RadioKey => ask::close_radio_key(data, into),
            Protocol::GProx2 | Protocol::Noralsy => close_whole(data, into),
            Protocol::InstaFob => ask::close_instafob(data, into),
        }
        code
    }

    /// The card with this code, if all of it adds up.
    pub(crate) fn open(protocol: Protocol, code: &Code) -> Option<Self> {
        let shape = protocol.shape();
        if code.get(0, shape.start_bits.into()) != shape.start {
            return None;
        }
        let mut data = Bytes::default();
        let into = &mut data;
        let is_right = match protocol {
            Protocol::Em4100 | Protocol::Em4100Rf32 | Protocol::Em4100Rf16 => em4100::open(code, into),
            Protocol::Electra => em4100::open_electra(code, into),
            Protocol::H10301 => hid::open_h10301(code, into),
            Protocol::Idteck => psk::open_idteck(code, into),
            Protocol::Indala26 => psk::open_indala(code, into),
            Protocol::IoProx => fsk::open_ioprox(code, into),
            Protocol::Awid => fsk::open_awid(code, into),
            Protocol::FdxA => hid::open_fdx_a(code, into),
            Protocol::FdxB => biphase::open_fdx_b(code, into),
            Protocol::HidProx | Protocol::Paradox => hid::open_hid(code, into),
            Protocol::HidExtended => hid::open_extended(code, into),
            Protocol::Pyramid => fsk::open_pyramid(code, into),
            Protocol::Viking => ask::open_viking(code, into),
            Protocol::Jablotron => biphase::open_jablotron(code, into),
            Protocol::PacStanley => ask::open_pac(code, into),
            Protocol::Keri => psk::open_keri(code, into),
            Protocol::Gallagher => ask::open_gallagher(code, into),
            Protocol::Nexwatch => psk::open_nexwatch(code, into),
            Protocol::RadioKey => ask::open_radio_key(code, into),
            Protocol::GProx2 => biphase::open_gprox(code, into),
            Protocol::Noralsy => ask::open_noralsy(code, into),
            Protocol::InstaFob => ask::open_instafob(code, into),
        };
        let (protocol, data) = match protocol {
            Protocol::HidProx if is_right => hid::narrower(&data).unwrap_or((protocol, data)),
            _ => (protocol, data),
        };
        is_right.then_some(Self { protocol, data })
    }
}

/// The data of some cards is all that they send.
fn close_whole(data: &Bytes, code: &mut Code) {
    code.set(0, 64, bits::read(data, 0, 64));
    code.set(64, 32, bits::read(data, 64, 32));
}

fn open_whole(code: &Code, data: &mut Bytes) {
    bits::write(data, 0, 64, code.get(0, 64));
    bits::write(data, 64, 32, code.get(64, 32));
}
