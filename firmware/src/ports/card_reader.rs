// SPDX-License-Identifier: GPL-3.0-only

//! A reader of smart cards at the cable, with a card in it that is a program.

use core::pin::pin;

use embassy_futures::select::select;
use embassy_time::Timer;
use oxiflipper_hid::UsbIdentity;
use oxiflipper_usb::{CardPort, CardReader, CardReaderState, CardRooms, Cards, Commands, KNOWN_READER, LAST_WORDS};

use crate::{
    arena::Arena,
    placed::Placed,
    platform::cable::{Role, Stage, Users},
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
    fn play<'s>(&'s self, stage: Stage<'s>, arena: &'s Arena) -> Option<Placed<'s>> {
        Placed::new(arena, || async move { read(&stage, &KNOWN_READER, &self.0).await })
    }
}

/// Is this reader until the cable is somebody else's.
pub async fn read(stage: &Stage<'_>, identity: &UsbIdentity, cards: &Cards) {
    let room = stage.room(CardReaderState::new(identity, cards));
    let job = async {
        let mut reader = CardReader::new(&room);
        // The last answer, and that the card is out.
        let ends = async {
            stage.users.recalled().await;
            Timer::after(LAST_WORDS).await;
        };
        select(ends, reader.serve()).await;
    };
    stage.play(&room, pin!(job)).await;
}
