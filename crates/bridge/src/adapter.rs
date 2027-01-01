// SPDX-License-Identifier: GPL-3.0-only

use core::{
    pin::pin,
    task::{Context, Poll},
};

use embassy_time::{Duration, Instant, Timer};
use oxiflipper_header::Line;
use oxiflipper_ports::Bridge;
use oxiflipper_usb::Serial;

use crate::{Came, Own, START, Tally, Wire, line::line};

/// This many bytes leave without a pause between them, when they come together. A message of Modbus has no more.
pub const MOST: usize = 256;
/// What the computer sends at once.
const PACKET: usize = 64;
/// How many of them the hardware keeps until somebody reads.
const KEPT: usize = 2;
/// How long to wait for the next packet after a whole one, because a message that is longer than one has more. A computer
/// sends several in each millisecond.
const FOLLOWS: Duration = Duration::from_millis(2);
/// How long the computer may take for a packet. The port keeps what comes meanwhile, as far as it has room. After that
/// nobody listens there, and what comes is lost at once until somebody does, so that a person sees it.
const PATIENCE: Duration = Duration::from_secs(1);

pub(crate) struct Adapter<'a, 'd> {
    pub port: &'a mut Serial<'d>,
    pub wire: &'a mut dyn Wire,
    pub how: &'a Bridge,
    pub tally: &'a Tally,
    pub own: &'a Own,
    pub to_pin: ToPin,
    pub from_pin: FromPin,
}

/// What the computer said, until it leaves.
pub(crate) struct ToPin {
    /// With a place for what the hardware still has when the computer wants another line.
    bytes: [u8; MOST + KEPT * PACKET],
    count: usize,
    /// The last packet was a whole one, and until then another one belongs to the same message.
    follows_until: Option<Instant>,
    /// The device says this itself, so nothing of the computer goes along.
    is_own: bool,
    /// So many of those before are on their way out.
    going: usize,
    /// The line that the computer asked for last.
    asked: Option<Line>,
    /// It wants another one, and all that is here is from before that.
    is_last: bool,
}

/// What came from the pins, until the computer gets it.
pub(crate) struct FromPin {
    /// One less than a whole packet, so that the computer gets it without an empty one after it.
    packet: [u8; PACKET - 1],
    count: usize,
    gives_up_at: Instant,
    is_ignored: bool,
}

impl ToPin {
    pub const fn new() -> Self {
        Self {
            bytes: [0; _],
            count: 0,
            follows_until: None,
            is_own: false,
            going: 0,
            asked: Some(START),
            is_last: false,
        }
    }

    const fn is_full(&self) -> bool {
        self.is_own || self.count > MOST - PACKET
    }
}

impl FromPin {
    pub const fn new() -> Self {
        Self { packet: [0; _], count: 0, gives_up_at: Instant::MIN, is_ignored: false }
    }
}

impl Adapter<'_, '_> {
    /// Does all that can be done now. The lines come first, so that a board that starts over does so before it hears
    /// anything.
    pub fn go_on(&mut self, cx: &mut Context<'_>) {
        while let Poll::Ready(raised) = self.port.signals.poll_raised(cx) {
            self.wire.raise(raised);
            self.tally.raised(raised);
        }
        self.tally.asked_for(self.port.signals.wanted().coding.speed);
        self.pass_to_pin(cx);
        self.pass_from_pin(cx);
    }

    fn pass_to_pin(&mut self, cx: &mut Context<'_>) {
        loop {
            let to_pin = &mut self.to_pin;
            if to_pin.going > 0 && self.wire.poll_said(cx).is_ready() {
                self.tally.reached_pin(core::mem::take(&mut to_pin.going) as u32);
            }
            // One that asks for the same again disturbs nothing.
            let wanted = line(self.how, self.port.signals.wanted().coding);
            if !to_pin.is_last && wanted != to_pin.asked {
                to_pin.is_last = true;
                for _ in 0..KEPT {
                    self.read(cx);
                }
            }
            while !self.to_pin.is_last && !self.to_pin.is_full() && self.read(cx) {}
            let to_pin = &mut self.to_pin;
            if !to_pin.is_last
                && to_pin.count == 0
                && let Poll::Ready(said) = self.own.poll_next(cx)
            {
                to_pin.bytes[..Own::MOST].copy_from_slice(&said.bytes);
                (to_pin.count, to_pin.follows_until, to_pin.is_own) = (said.count, None, true);
            }

            if to_pin.going > 0 {
                return;
            }
            if to_pin.count == 0 {
                if !to_pin.is_last {
                    return;
                }
                (to_pin.is_last, to_pin.asked) = (false, wanted);
                if let Some(line) = wanted {
                    self.wire.change(line);
                }
                continue;
            }
            if let Some(until) = to_pin.follows_until.filter(|_| !to_pin.is_last && !to_pin.is_full())
                && is_before(cx, until)
            {
                return;
            }
            to_pin.going = self.wire.say(&to_pin.bytes[..to_pin.count]);
            if to_pin.going == 0 {
                return;
            }
            to_pin.bytes.copy_within(to_pin.going..to_pin.count, 0);
            to_pin.count -= to_pin.going;
            to_pin.is_own = false;
        }
    }

    /// False when nothing more came.
    fn read(&mut self, cx: &mut Context<'_>) -> bool {
        let to_pin = &mut self.to_pin;
        let Some(room) = to_pin.bytes.get_mut(to_pin.count..).and_then(<[u8]>::first_chunk_mut) else { return false };
        let Poll::Ready(Ok(count)) = self.port.reader.poll_read(cx, room) else { return false };
        to_pin.count += count;
        to_pin.follows_until = (count == PACKET).then(|| Instant::now() + FOLLOWS);
        self.tally.computer_spoke();
        true
    }

    fn pass_from_pin(&mut self, cx: &mut Context<'_>) {
        let from_pin = &mut self.from_pin;
        loop {
            if from_pin.count == 0 {
                match self.wire.poll_hear(cx, &mut from_pin.packet) {
                    Poll::Ready(Came::Bytes(count)) => {
                        from_pin.count = count;
                        let patience = if from_pin.is_ignored { Duration::MIN } else { PATIENCE };
                        from_pin.gives_up_at = Instant::now() + patience;
                    }
                    Poll::Ready(Came::Lost(count)) => self.tally.lost_from_pin(count),
                    Poll::Ready(Came::Quiet) => {}
                    Poll::Pending => return,
                }
                continue;
            }
            from_pin.is_ignored = match self.port.writer.poll_write(cx, &from_pin.packet[..from_pin.count]) {
                Poll::Ready(written) => written.is_err(),
                Poll::Pending if is_before(cx, from_pin.gives_up_at) => return,
                Poll::Pending => true,
            };
            let count = core::mem::take(&mut from_pin.count) as u32;
            if from_pin.is_ignored {
                self.tally.lost_from_pin(count);
            } else {
                self.tally.reached_computer(count);
            }
        }
    }
}

impl Drop for Adapter<'_, '_> {
    /// Some of what was on its way may be on the wire. Nobody knows how much, so all of it counts.
    fn drop(&mut self) {
        self.tally.lost_to_pin((self.to_pin.going + self.to_pin.count) as u32);
        self.tally.lost_from_pin(self.from_pin.count as u32);
    }
}

/// Then it is asked again at that moment.
fn is_before(cx: &mut Context<'_>, moment: Instant) -> bool {
    // A timer is never over the first time that it is asked.
    Instant::now() < moment && pin!(Timer::at(moment)).poll(cx).is_pending()
}
