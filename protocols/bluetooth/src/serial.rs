// SPDX-License-Identifier: GPL-3.0-only

//! The service over which a phone and the device talk, as the phone apps expect it. What goes through it is up to
//! `crates/protocol`: here it is bytes, and how many of them there is room for.

use oxiflipper_parts::identity::Case;

use crate::{Address, Characteristic, Name, Pairing, Profile, Properties, Security, Service, Size, Uuid};

/// The most bytes in one message, either way.
pub const LONGEST: u16 = 486;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    /// From the phone.
    Receive,
    /// To the phone, that answers each message.
    Send,
    /// How much the phone may still send. See [`Room`].
    Room,
    /// See [`session`] and [`wants_restart`].
    Session,
}

pub const SERVICE: Service<Part> = {
    use Properties as P;
    /// The four differ in one byte.
    const fn part(number: u8, properties: Properties, size: Size) -> Characteristic {
        let uuid = Uuid::Long(0x19ed82ae_ed21_4c9d_4145_228e00fe0000 | (number as u128) << 24);
        Characteristic { uuid, properties, security: Security::Authenticated, size, report: None }
    }
    const PARTS: &[(Part, Characteristic)] = &[
        (Part::Receive, part(0x62, P::READ.and(P::WRITE_WITHOUT_RESPONSE).and(P::WRITE), Size::UpTo(LONGEST))),
        (Part::Send, part(0x61, P::READ.and(P::INDICATE), Size::UpTo(LONGEST))),
        (Part::Room, part(0x63, P::READ.and(P::NOTIFY), Size::Always(4))),
        (Part::Session, part(0x64, P::READ.and(P::WRITE).and(P::NOTIFY), Size::Always(4))),
    ];
    Service::new(Uuid::Long(0x8fe5b3d5_2e7f_4a98_2a48_7acc60fe0000), PARTS)
};

/// The device as the phone apps look for it.
pub fn profile(address: Address, name: &str, case: Option<Case>) -> Profile {
    Profile {
        address,
        name: Name::new(if name.is_empty() { "Flipper" } else { name }),
        service: 0x3080
            | match case {
                None => 0,
                Some(Case::Black) => 1,
                Some(Case::White) => 2,
                Some(Case::Transparent) => 3,
            },
        // Upstream's own. Bluetooth has given this number to nothing.
        appearance: 0x8600,
        pairing: Pairing::ShowCode,
        keeps_devices: true,
    }
}

/// The room that the device has for what the phone sends.
///
/// The phone takes from it what it sends, and starts over from the number when it hears a new one. It does not know what
/// is still on its way, so it can hear a new one only when it cannot send any more and all it sent has been read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Room {
    size: u16,
    left: u16,
}

/// The phone sent more than there was room for, and some of it is lost. The session has to start over.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Overrun;

impl Room {
    pub const fn new(size: u16) -> Self {
        Self { size, left: size }
    }

    /// The value of [`Part::Room`].
    pub const fn value(&self) -> [u8; 4] {
        (self.left as u32).to_be_bytes()
    }

    pub const fn receive(&mut self, bytes: u16) -> Result<(), Overrun> {
        match self.left.checked_sub(bytes) {
            Some(left) => {
                self.left = left;
                Ok(())
            }
            None => {
                self.left = 0;
                Err(Overrun)
            }
        }
    }

    /// Everything that came was read. Gives the value to send, when the phone waits for it.
    pub const fn emptied(&mut self) -> Option<[u8; 4]> {
        if self.left != 0 {
            return None;
        }
        self.left = self.size;
        Some(self.value())
    }
}

/// The value of [`Part::Session`].
pub const fn session(is_open: bool) -> [u8; 4] {
    [is_open as u8, 0, 0, 0]
}

/// Whether what the phone wrote to [`Part::Session`] starts the session over. Its apps write one byte or four.
pub fn wants_restart(written: &[u8]) -> bool {
    written.first() == Some(&0)
}

/// The most bytes that fit in one message, from what the two agreed for a packet (MTU). Until they did, it is 23.
pub const fn longest(packet: u16) -> u16 {
    let fits = packet.saturating_sub(3);
    if fits < LONGEST { fits } else { LONGEST }
}
