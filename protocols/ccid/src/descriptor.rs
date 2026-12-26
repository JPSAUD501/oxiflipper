// SPDX-License-Identifier: GPL-3.0-only

use crate::message::{HEAD, LONGEST};

/// The class of the interface, with no subclass, and with the protocol of bulk messages.
pub const CLASS: [u8; 3] = [0x0B, 0, 0];
/// The kind of the class's own descriptor.
pub const DESCRIPTOR: u8 = 0x21;
/// How long the packets of both bulk endpoints are.
pub const PACKET: usize = 64;

/// The bulk endpoint that brings the messages of the computer.
pub const FROM_COMPUTER: u8 = 1;
/// The bulk endpoint for the answers.
pub const TO_COMPUTER: u8 = 2;
/// The interrupt endpoint for the news of the card, of two bytes. Momentum has none.
pub const NEWS: u8 = 3;
/// How often the computer looks for news, in milliseconds. A person notices no delay in that.
pub const NEWS_MS: u8 = 16;

/// The request of the class that stops a command, for [`Reader::abort`](crate::Reader::abort).
pub const ABORT: u8 = 0x01;
const GET_CLOCKS: u8 = 0x02;
const GET_DATA_RATES: u8 = 0x03;

/// In kHz, and in bits a second. The card is a program, so both are only told. They are Momentum's.
const CLOCK: [u8; 4] = 16_000_u32.to_le_bytes();
const DATA_RATE: [u8; 4] = 307_200_u32.to_le_bytes();

const T0: u8 = 1 << 0;
const T1: u8 = 1 << 1;

/// The reader chooses the parameters (0x02), the power (0x04) and the voltage (0x08).
const BY_ITSELF: u8 = 0x02 | 0x04 | 0x08;

/// What a reader can carry between the computer and the card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Commands {
    /// Commands with up to 255 bytes and answers with up to 256, by T=0, as Momentum.
    Short,
    /// The long ones too, in as many blocks as it takes, by T=0 and T=1. Programs send long commands by T=1, so the card
    /// has to offer that in its [`Atr`](crate::Atr).
    Long,
}

impl Commands {
    /// The class's own descriptor, whole. It goes between those of the interface and of the endpoints.
    #[rustfmt::skip]
    pub const fn descriptor(self) -> [u8; 54] {
        let (protocols, exchange) = match self {
            Self::Short => (T0, 0x02),
            Self::Long => (T0 | T1, 0x04),
        };
        let [longest_low, longest_high] = (LONGEST as u16).to_le_bytes();
        [
            54, DESCRIPTOR,
            0x10, 0x01, // version 1.10
            0, // the number of the last slot
            1, // 5 V
            protocols, 0, 0, 0,
            CLOCK[0], CLOCK[1], CLOCK[2], CLOCK[3], // the usual clock
            CLOCK[0], CLOCK[1], CLOCK[2], CLOCK[3], // the fastest one
            0, // which has no others
            DATA_RATE[0], DATA_RATE[1], DATA_RATE[2], DATA_RATE[3], // the usual speed
            DATA_RATE[0], DATA_RATE[1], DATA_RATE[2], DATA_RATE[3], // the fastest one
            0, // which has no others
            0xF6, 0x07, 0, 0, // 2,038 bytes in a block of T=1, which only the reader and the card would see
            0, 0, 0, 0, // no card with a clock of its own
            0, 0, 0, 0, // no moving parts
            BY_ITSELF, 0, exchange, 0,
            longest_low, longest_high, 0, 0,
            0xFF, 0xFF, // GET RESPONSE and ENVELOPE have the class of the command
            0, 0, // no display
            0, // no keys for a PIN
            1, // cards at work at once
        ]
    }

    /// The most that one message of the computer brings for the card.
    pub(crate) const fn longest_block(self) -> usize {
        match self {
            Self::Short => 4 + 1 + 255 + 1,
            Self::Long => LONGEST - HEAD,
        }
    }
}

/// What the computer asks the interface by a request of the class. None is for one to refuse.
pub const fn asked(request: u8) -> Option<[u8; 4]> {
    match request {
        GET_CLOCKS => Some(CLOCK),
        GET_DATA_RATES => Some(DATA_RATE),
        _ => None,
    }
}
