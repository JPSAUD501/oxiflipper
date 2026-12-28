// SPDX-License-Identifier: GPL-3.0-only

use core::task::{Context, Poll};

use embassy_time::{Duration, Instant};
use oxiflipper_cc1101::{self as cc1101, Board, Direct, Law, Path, Payload, Radio, Station, Strength, Trouble, Tuner};
use oxiflipper_ports::{Copies, Ear, Emitter, LONGEST_PACKET, Late, Limits, Meter, Packet, RadioGone, Unheard};
use oxiflipper_signal::{Carrier, Pulse};

use crate::{radios::subghz::tell, signals::wake_after};

const _: () = assert!(LONGEST_PACKET == cc1101::LONGEST_PACKET);

/// How often the chip is asked whether it still sends, and still may. A module that lost its power only goes quiet, and
/// the time of a band can end in the middle of a signal.
const CHECK: Duration = Duration::from_millis(250);
/// The chip says by itself when a packet came or went only on the data pin, which here belongs to the signals.
const LOOK: Duration = Duration::from_millis(1);

/// One of the two radios. Before the first call and after `off` its chip sleeps, and nobody drives its data pin.
pub trait Side {
    /// Whether the chip is there.
    fn answers(&mut self) -> bool;

    /// Which way signals go to the antenna from the next `tune` on. None is the one that fits the frequency.
    fn through(&mut self, path: Option<Path>);

    /// Goes there and is silent. [`Trouble::Absent`] is a chip that is not there.
    fn tune(&mut self, to: &Station<Direct>, copies: Copies) -> Result<(), Trouble>;

    /// Has the chip listen where it was tuned to.
    fn listen(&mut self) -> (&mut dyn Ear, &mut dyn Meter);

    /// The ear and the meter of the last [`listen`](Self::listen), which goes on.
    fn hearing(&mut self) -> (&mut dyn Ear, &mut dyn Meter);

    /// It asks the law again at each start.
    fn emitter(&mut self, limits: Limits) -> &mut dyn Emitter;

    fn listen_for_packets(&mut self, to: &Station<cc1101::Packets>) -> Result<(), Trouble>;

    fn poll_packet(&mut self, cx: &mut Context<'_>, into: &mut [u8; LONGEST_PACKET])
    -> Poll<Result<Packet, RadioGone>>;

    fn is_hearing(&mut self) -> bool;

    fn send_packet(&mut self, bytes: &[u8], limits: Limits) -> Result<(), Unheard>;

    fn poll_gone(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), RadioGone>>;

    fn off(&mut self);
}

/// The processor's end of the data pin of a chip, and what hears and drives it. As an ear it only reads the pin.
///
/// To send goes `ready`, the order to the chip, `drive`, pulses, `leave`, the end of the order, and `Ear::rest`. So the pin
/// always has one who holds it low when the chip is on the air, and never two who drive it.
pub trait Wire: Ear {
    /// Where the signal goes as well from the next time on that it listens or sends.
    fn copy_to(&mut self, copies: Copies);

    /// Stops to listen, and holds the pin low, but so weakly that the chip can still drive it. False when somebody else has
    /// what it takes to send.
    fn ready(&mut self) -> bool;

    /// The chip is on the air, and has let go of the pin.
    fn drive(&mut self);

    /// As [`Emitter::poll_play`].
    fn poll_play(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>>;

    /// As [`Emitter::poll_left`].
    fn poll_left(&mut self, cx: &mut Context<'_>, micros: u32) -> Poll<Result<(), Late>>;

    /// Ends the signal, also in the middle of a pulse, and holds the pin as `ready` does.
    fn leave(&mut self);
}

/// A chip with its wire.
pub struct Half<'b, B: Board, W: Wire> {
    /// "inside" or "outside", for the log.
    place: &'static str,
    wire: W,
    signals: Signals<'b, B>,
    packets: Tuner<'b, B, cc1101::Packets>,
    law: &'b Law,
    limits: Limits,
    signal: Option<Station<Direct>>,
    packet: Option<Station<cc1101::Packets>>,
    /// When to ask the chip next, while a signal goes out.
    check: Option<Instant>,
    /// Since when a packet goes out.
    since: Instant,
}

struct Signals<'b, B: Board>(Tuner<'b, B, Direct>);

impl<'b, B: Board, W: Wire> Half<'b, B, W> {
    pub fn new(place: &'static str, radio: Radio<B>, wire: W, law: &'b Law) -> Self {
        Self {
            place,
            wire,
            signals: Signals(Tuner::new(radio)),
            packets: Tuner::empty(),
            law,
            limits: Limits::Region,
            signal: None,
            packet: None,
            check: None,
            since: Instant::MIN,
        }
    }

    fn begin(&mut self, carrier: Carrier) -> Option<Instant> {
        let to = self.signal.as_ref().filter(|to| to.frequency.hertz() == carrier.frequency)?;
        if !self.wire.ready() {
            return None;
        }
        let (law, radio) = (self.law, &mut self.signals.0);
        if let Err(trouble) = law.with(self.limits, |rules| radio.send(to, rules, law.airtime())) {
            defmt::warn!("nothing goes out: {}", defmt::Debug2Format(&trouble));
            self.wire.rest();
            return None;
        }
        self.wire.drive();
        Some(Instant::now() + CHECK)
    }

    /// Whether the signal still goes out, and when to ask that again.
    fn check(&mut self) -> Result<Duration, Late> {
        let now = Instant::now();
        let mut next = self.check.ok_or(Late)?;
        if now >= next {
            if let Err(trouble) = self.signals.0.confirm() {
                defmt::warn!("the signal ended: {}", defmt::Debug2Format(&trouble));
                self.silence();
                return Err(Late);
            }
            next = now + CHECK;
            self.check = Some(next);
        }
        Ok(next.saturating_duration_since(now))
    }

    fn silence(&mut self) {
        if self.check.take().is_none() {
            return;
        }
        self.wire.leave();
        if let Err(trouble) = self.signals.0.stop() {
            defmt::warn!("the chip was reset after a signal: {}", defmt::Debug2Format(&trouble));
        }
        self.wire.rest();
    }
}

impl<B: Board, W: Wire> Side for Half<'_, B, W> {
    fn answers(&mut self) -> bool {
        self.off();
        self.packets.lend(&mut self.signals.0);
        // A chip that can be tuned remembers what it is told, and holds a frequency.
        let anywhere = Station::new(cc1101::Preset::AM650, ANYWHERE);
        let answers = self.signals.0.tune(&anywhere).is_ok();
        self.signals.0.rest();
        answers
    }

    fn through(&mut self, path: Option<Path>) {
        self.signals.0.through(path);
    }

    fn tune(&mut self, to: &Station<Direct>, copies: Copies) -> Result<(), Trouble> {
        self.silence();
        self.wire.copy_to(copies);
        self.packets.lend(&mut self.signals.0);
        // Not at each hop, which is only another frequency.
        if self.signal.is_none_or(|before| before.preset != to.preset) {
            tell(self.place, &to.preset);
        }
        self.signal = Some(*to);
        self.signals.0.tune(to)
    }

    fn listen(&mut self) -> (&mut dyn Ear, &mut dyn Meter) {
        self.silence();
        if let Some(Err(trouble)) = self.signal.as_ref().map(|to| self.signals.0.listen(to)) {
            // The meter says so.
            defmt::warn!("the chip does not listen: {}", defmt::Debug2Format(&trouble));
        }
        self.hearing()
    }

    fn hearing(&mut self) -> (&mut dyn Ear, &mut dyn Meter) {
        (&mut self.wire, &mut self.signals)
    }

    fn emitter(&mut self, limits: Limits) -> &mut dyn Emitter {
        self.limits = limits;
        self
    }

    fn listen_for_packets(&mut self, to: &Station<cc1101::Packets>) -> Result<(), Trouble> {
        self.silence();
        self.wire.rest();
        self.signals.0.lend(&mut self.packets);
        if self.packet.is_none_or(|before| before.preset != to.preset) {
            tell(self.place, &to.preset);
        }
        self.packet = Some(*to);
        self.packets.listen(to)
    }

    fn poll_packet(
        &mut self,
        cx: &mut Context<'_>,
        into: &mut [u8; LONGEST_PACKET],
    ) -> Poll<Result<Packet, RadioGone>> {
        match self.packets.look(into) {
            Ok(Some(packet)) => {
                let cc1101::Received { length, strength, quality } = packet;
                Poll::Ready(Ok(Packet { length, strength: tenths(strength), quality }))
            }
            Ok(None) => {
                wake_after(cx, LOOK);
                Poll::Pending
            }
            Err(trouble) => Poll::Ready(Err(gone(trouble))),
        }
    }

    fn is_hearing(&mut self) -> bool {
        // A chip in trouble hears nothing, and says so to whoever asks for a packet.
        self.packets.is_hearing().unwrap_or(false)
    }

    fn send_packet(&mut self, bytes: &[u8], limits: Limits) -> Result<(), Unheard> {
        let payload = Payload::new(bytes).ok_or(Unheard::Length)?;
        let to = self.packet.as_ref().ok_or(Unheard::Gone)?;
        let (law, radio) = (self.law, &mut self.packets);
        let sent = law.with(limits, |rules| radio.send(to, rules, law.airtime(), payload));
        self.since = Instant::now();
        sent.map_err(|trouble| match trouble {
            Trouble::Refused(refusal) => Unheard::Barred(refusal.into()),
            other => {
                gone(other);
                Unheard::Gone
            }
        })
    }

    fn poll_gone(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), RadioGone>> {
        /// More than any packet takes.
        const LONGEST: Duration = Duration::from_millis(Payload::SLOWEST_MS as u64);
        let time = self.since.elapsed();
        // Before that the chip may not be on the air yet, and it would look as if it was over.
        if time > LOOK {
            match self.packets.is_gone() {
                Ok(true) => return Poll::Ready(Ok(())),
                Ok(false) if time < LONGEST => {}
                Ok(false) => return Poll::Ready(Err(gone(Trouble::Stuck))),
                Err(trouble) => return Poll::Ready(Err(gone(trouble))),
            }
        }
        wake_after(cx, LOOK);
        Poll::Pending
    }

    fn off(&mut self) {
        self.silence();
        self.wire.rest();
        self.signals.0.rest();
        self.packets.rest();
    }
}

const ANYWHERE: cc1101::Frequency = match cc1101::Frequency::new(433_920_000) {
    Some(frequency) => frequency,
    None => panic!("the chip has it"),
};

fn gone(trouble: Trouble) -> RadioGone {
    defmt::warn!("no packets any more: {}", defmt::Debug2Format(&trouble));
    RadioGone
}

impl<B: Board, W: Wire> Emitter for Half<'_, B, W> {
    fn start(&mut self, carrier: Carrier) {
        self.silence();
        self.check = self.begin(carrier);
    }

    fn poll_play(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>> {
        let next = self.check()?;
        let taken = self.wire.poll_play(cx, pulses);
        if taken.is_pending() {
            wake_after(cx, next);
        }
        taken
    }

    fn poll_left(&mut self, cx: &mut Context<'_>, microseconds: u32) -> Poll<Result<(), Late>> {
        let next = self.check()?;
        let left = self.wire.poll_left(cx, microseconds);
        if left.is_pending() {
            wake_after(cx, next);
        }
        left
    }

    fn rest(&mut self) {
        self.silence();
    }
}

impl<B: Board> Meter for Signals<'_, B> {
    fn strength(&mut self) -> Option<i16> {
        self.0.strength().map(tenths)
    }
}

const fn tenths(strength: Strength) -> i16 {
    strength.half_dbm() * 5
}

/// The chips go to rest by themselves. The wire has to let go of the pin before.
impl<B: Board, W: Wire> Drop for Half<'_, B, W> {
    fn drop(&mut self) {
        self.silence();
    }
}
