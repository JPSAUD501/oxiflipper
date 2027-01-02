// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_header::Line;
use oxiflipper_ports::{Gps, SerialPins};

use crate::{
    header::{
        five_volts::Feed,
        serial::{Came, Seat, Which},
    },
    shared::{Shared, Supply},
    turns::Turn,
};

/// A GPS module, heard beside whatever else goes on. An expansion module on its pins and the log let go of them, and come
/// back after it. When a job wants the pins it lets go itself, with its power on, and is back when they are free.
pub struct Receiver {
    shared: &'static Shared,
    heard: Option<Heard>,
}

struct Heard {
    seat: Seat,
    /// Most of them live from pin 1. The seat is not fed itself, because a fault there says nothing of one that does not.
    _feed: Feed,
    /// The others live from pin 9, which goes off when a card hangs, and one that starts anew has to find the satellites
    /// again.
    supply: Option<Turn<'static, Supply>>,
}

impl Receiver {
    pub const fn new(shared: &'static Shared) -> Self {
        Self { shared, heard: None }
    }
}

impl Gps for Receiver {
    fn listen(&mut self, on: SerialPins, speed: u32) {
        let port = match on {
            SerialPins::Pins13And14 => Which::Usart,
            SerialPins::Pins15And16 => Which::Lpuart,
        };
        let line = Line::at(speed.clamp(*Line::SPEEDS.start(), *Line::SPEEDS.end()));
        match &mut self.heard {
            Some(heard) if heard.seat.which() == port => heard.seat.change(line),
            Some(heard) => heard.seat = Seat::beside(port, line, "GPS"),
            None => {
                let seat = Seat::beside(port, line, "GPS");
                self.heard = Some(Heard { seat, _feed: Feed::new(), supply: None });
            }
        }
        // It hears from here on when the port is free, and not from the first time that somebody reads.
        self.read(&mut []);
    }

    fn read(&mut self, into: &mut [u8]) -> usize {
        let Some(heard) = &mut self.heard else { return 0 };
        if heard.supply.is_none() {
            heard.supply = self.shared.supply.try_take();
        }
        // Whoever reads comes again soon anyway.
        let Some((port, _)) = heard.seat.own(None) else { return 0 };
        let mut count = 0;
        while count < into.len() {
            match port.look(&mut into[count..]) {
                Some(Came::Bytes(more)) => count += more,
                // The checksum of a sentence says that something of it is missing.
                Some(Came::Late(_) | Came::Wrong(_) | Came::Quiet) => {}
                None => break,
            }
        }
        count
    }

    fn rest(&mut self) {
        self.heard = None;
    }
}
