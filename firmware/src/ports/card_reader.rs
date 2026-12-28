// SPDX-License-Identifier: GPL-3.0-only

//! A reader of smart cards at the cable, with a card in it that is a program.

use embassy_futures::select::select;
use embassy_time::Timer;
use oxiflipper_hid::UsbIdentity;
use oxiflipper_usb::{CardPort, CardRooms, Cards, Commands, KNOWN_READER, LAST_WORDS};

use crate::{
    arena::Arena,
    placed::Placed,
    platform::cable::{Role, Stage, Users},
    usb,
};

/// By this name others hear of it when they want the cable. It is what Momentum calls the reader, in any language.
const NAME: &str = "CCID";

/// There is one, for as long as the device is on, and [one who has the card](Self::port).
pub struct CardRole(Cards);

impl CardRole {
    /// Whoever has the card takes commands as short as those of Momentum.
    pub fn new(rooms: &'static mut CardRooms) -> Self {
        Self(Cards::new(Commands::Short, rooms))
    }

    pub const fn cards(&self) -> &Cards {
        &self.0
    }

    pub const fn port(&'static self, users: &'static Users) -> CardPort<'static, &'static dyn Role> {
        CardPort::new(users, self, &self.0, NAME)
    }
}

impl Role for CardRole {
    fn play<'s>(&'s self, mut stage: Stage<'s>, arena: &'s Arena) -> Option<Placed<'s>> {
        Placed::new(arena, || async move { read(&mut stage, &KNOWN_READER, &self.0).await })
    }
}

/// Is this reader until the cable is somebody else's.
pub async fn read(stage: &mut Stage<'_>, identity: &UsbIdentity, cards: &Cards) {
    let users = stage.users;
    usb::card_reader(stage, identity, cards, async |mut reader: usb::CardReader<'_>| {
        // The last answer, and that the card is out.
        let ends = async {
            users.recalled().await;
            Timer::after(LAST_WORDS).await;
        };
        select(ends, reader.serve()).await;
    })
    .await;
}
