// SPDX-License-Identifier: GPL-3.0-only

//! Texts between devices, in packets that the chip builds. Momentum's own understand them, and are understood: it is the
//! same radio setting, and the same packets with a part of the text in each.
//!
//! No screen has this, so its job is here and in no area.

use core::cell::{Cell, RefCell};
use core::future::{Future, poll_fn};
use core::pin::pin;
use core::task::{Context, Poll};

use oxiflipper_app::Tell;
use oxiflipper_ports::{
    Antenna, Clock, Exchange, LONGEST_PACKET, Limits, Packet, Packets, Radio, RadioGone, Stop, Tuning, Unheard,
    WakerSlot,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Ending, Permit};

use crate::Doing;

/// Momentum's preset for it: 9.99 kbit/s, GFSK with a deviation of 19 kHz, and a checksum. The register and its value,
/// two zeros, and the power (Read, `subghz_device_cc1101_preset_gfsk_9_99kb_async_regs`).
const REGISTERS: [u8; 46] = [
    0x02, 0x06, 0x03, 0x47, 0x08, 0x05, 0x0B, 0x06, 0x04, 0x46, 0x05, 0x4C, 0x09, 0x00, 0x06, 0x00, 0x10, 0xC8, 0x11,
    0x93, 0x12, 0x12, 0x15, 0x34, 0x18, 0x18, 0x19, 0x16, 0x1B, 0x43, 0x1C, 0x40, 0x1D, 0x91, 0x20, 0xFB, 0, 0, 0xC0,
    0, 0, 0, 0, 0, 0, 0,
];
/// How much of a text goes in one packet (Read, `SUBGHZ_TX_RX_WORKER_MAX_TXRX_SIZE`).
const PIECE: usize = 60;
/// Between two packets of a text, in milliseconds, so that a receiver has read the first when the second comes. In it
/// this one listens. Assumed: a device looks for the next packet every millisecond.
const GAP: u64 = 10;
/// What comes after a longer silence is a new message, in milliseconds (Read,
/// `SUBGHZ_CHAT_WORKER_TIMEOUT_BETWEEN_MESSAGES`).
const PAUSE: u64 = 500;

/// Talks with others on a frequency until it is stopped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Chat {
    pub(crate) hertz: u32,
    pub(crate) from: Antenna,
    pub(crate) limits: Limits,
}

pub(crate) enum Talk {
    /// It listens, and takes texts from now on.
    Begins,
    /// It may not send there.
    Barred,
    /// A text is out.
    Said,
    Heard(Heard),
}

pub(crate) struct Heard {
    bytes: [u8; LONGEST_PACKET],
    length: u8,
    /// Nobody said anything for a while before it.
    pub is_new: bool,
}

impl Heard {
    pub fn bytes(&self) -> &[u8] {
        self.bytes.get(..self.length.into()).unwrap_or_default()
    }
}

/// The text that waits for the radio. There is one, and who types waits for it.
pub(crate) struct Texts {
    text: RefCell<[u8; Self::ROOM]>,
    length: Cell<usize>,
    radio: WakerSlot,
}

impl Texts {
    /// A name, and the longest line that somebody can type.
    const ROOM: usize = 256;

    pub const fn new() -> Self {
        Self { text: RefCell::new([0; Self::ROOM]), length: Cell::new(0), radio: WakerSlot::new() }
    }

    pub fn has_any(&self) -> bool {
        self.length.get() > 0
    }

    pub fn clear(&self) {
        self.length.set(0);
    }

    /// Says false when there is one already.
    pub fn put(&self, text: &[u8]) -> bool {
        if self.has_any() {
            return false;
        }
        for (place, byte) in self.text.borrow_mut().iter_mut().zip(text) {
            *place = *byte;
        }
        self.length.set(text.len().min(Self::ROOM));
        self.radio.wake();
        true
    }

    /// Ready when there is one.
    fn poll(&self, cx: &mut Context<'_>) -> Poll<()> {
        if self.has_any() {
            return Poll::Ready(());
        }
        self.radio.register(cx.waker());
        Poll::Pending
    }

    /// What of it goes from `at` on in one packet, and how much that is.
    fn piece(&self, at: usize) -> ([u8; PIECE], usize) {
        let text = self.text.borrow();
        let rest = text.get(at..self.length.get()).unwrap_or_default();
        let (mut piece, count) = ([0; PIECE], rest.len().min(PIECE));
        piece[..count].copy_from_slice(&rest[..count]);
        (piece, count)
    }
}

/// What happens next.
enum Next {
    Heard(Result<Packet, RadioGone>),
    Say,
}

impl Doing<'_, Chat> {
    pub async fn run<R: Radio + Packets>(&self, radio: &mut R, clock: &dyn Clock) {
        self.go(clock, || async {
            chat(&self.work, radio, self.permit(), self.texts(), clock, self.stop(), &self.tell()).await
        })
        .await;
    }
}

async fn chat<R: Radio + Packets>(
    how: &Chat,
    radio: &mut R,
    permit: Option<&Permit>,
    texts: &Texts,
    clock: &dyn Clock,
    stop: &Stop,
    tell: &Tell<'_, Talk>,
) -> Ending {
    let Some(permit) = permit else { return Ending::Failed(ProblemCode::Refused) };
    if radio.may_send(how.hertz, how.limits).is_err() {
        tell.fact(Talk::Barred).await;
        return Ending::Failed(ProblemCode::Region);
    }
    let to = Tuning { hertz: how.hertz, registers: &REGISTERS, from: how.from, has_sound: false };
    let Ok(there) = Exchange::new(radio, to) else { return Ending::Failed(ProblemCode::Failed) };
    let mut room = Room { there, last: None, clock, tell };
    tell.fact(Talk::Begins).await;
    let talking = async || {
        loop {
            let mut bytes = [0; LONGEST_PACKET];
            match room.next(texts, &mut bytes).await {
                Next::Heard(packet) => room.give(packet, &bytes).await?,
                Next::Say => {
                    let mut at = 0;
                    while let (piece, count @ 1..) = texts.piece(at) {
                        at += count;
                        room.there.send(&piece[..count], how.limits, permit, stop).await.map_err(|unheard| {
                            match unheard {
                                Unheard::Barred(_) => ProblemCode::Region,
                                Unheard::Stopped | Unheard::Length | Unheard::Gone => ProblemCode::Failed,
                            }
                        })?;
                        if let Some(packet) = clock.within(GAP, || room.there.hear(&mut bytes)).await {
                            room.give(packet, &bytes).await?;
                        }
                    }
                    texts.clear();
                    tell.fact(Talk::Said).await;
                }
            }
        }
    };
    let talked: Result<Result<core::convert::Infallible, ProblemCode>, _> = stop.race(talking).await;
    match talked {
        Ok(Err(code)) => Ending::Failed(code),
        Err(_) => Ending::Stopped,
    }
}

struct Room<'r> {
    there: Exchange<'r>,
    /// When the last packet came.
    last: Option<u64>,
    clock: &'r dyn Clock,
    tell: &'r Tell<'r, Talk>,
}

impl Room<'_> {
    /// A text to say goes first.
    async fn next(&mut self, texts: &Texts, bytes: &mut [u8; LONGEST_PACKET]) -> Next {
        let mut hears = pin!(self.there.hear(bytes));
        poll_fn(|cx| match texts.poll(cx) {
            Poll::Ready(()) => Poll::Ready(Next::Say),
            Poll::Pending => hears.as_mut().poll(cx).map(Next::Heard),
        })
        .await
    }

    async fn give(
        &mut self,
        packet: Result<Packet, RadioGone>,
        bytes: &[u8; LONGEST_PACKET],
    ) -> Result<(), ProblemCode> {
        let Packet { length, .. } = packet.map_err(|RadioGone| ProblemCode::Failed)?;
        let now = self.clock.now();
        let is_new = self.last.is_none_or(|last| now.saturating_sub(last) > PAUSE);
        self.last = Some(now);
        self.tell.fact(Talk::Heard(Heard { bytes: *bytes, length: length.min(LONGEST_PACKET) as u8, is_new })).await;
        Ok(())
    }
}
