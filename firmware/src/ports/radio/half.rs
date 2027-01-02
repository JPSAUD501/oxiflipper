// SPDX-License-Identifier: GPL-3.0-only

use core::task::{Context, Poll};

use embassy_time::{Duration, Instant};
use oxiflipper_cc1101::{self as cc1101, Direct, Law, Packets, Path, Payload, Received, Station, Trouble};
use oxiflipper_ports::{Copies, Ear, Emitter, LONGEST_PACKET, Late, Limits, Meter, Packet, RadioGone, Unheard};
use oxiflipper_signal::{Carrier, Pulse};

use super::wire::DataWire;
use crate::{
    radios::{
        outside::{Keeps, Module},
        subghz::{Radio, tell},
    },
    signals::wake_after,
};

const _: () = assert!(LONGEST_PACKET == cc1101::LONGEST_PACKET);

/// How often the chip is asked whether it still sends, and still may. A module that lost its power only goes quiet, and
/// the time of a band can end in the middle of a signal.
const CHECK: Duration = Duration::from_millis(250);
/// The chip says by itself when a packet came or went only on the data pin, which here belongs to the signals.
const LOOK: Duration = Duration::from_millis(1);

/// One of the two radios: a chip with the wire of its data pin. Before the first call and after `off` the chip sleeps, and
/// nobody drives the pin.
pub struct Half<'b> {
    /// "inside" or "outside", for the log.
    place: &'static str,
    wire: DataWire<'b>,
    /// It goes to rest by itself when this is dropped.
    radio: Radio<'b>,
    law: &'b Law,
    limits: Limits,
    /// When to ask the chip next, while a signal goes out.
    check: Option<Instant>,
    /// Since when a packet goes out.
    since: Instant,
    /// What the chip lives on, which goes after it.
    _keeps: Option<Keeps<'b>>,
}

impl<'b> Half<'b> {
    pub fn inside(radio: Radio<'b>, wire: DataWire<'b>, law: &'b Law) -> Self {
        Self::new("inside", radio, None, wire, law)
    }

    pub fn outside(Module { radio, keeps }: Module<'b>, wire: DataWire<'b>, law: &'b Law) -> Self {
        Self::new("outside", radio, Some(keeps), wire, law)
    }

    fn new(place: &'static str, radio: Radio<'b>, keeps: Option<Keeps<'b>>, wire: DataWire<'b>, law: &'b Law) -> Self {
        let (limits, check, since) = (Limits::Region, None, Instant::MIN);
        Self { place, wire, radio, law, limits, check, since, _keeps: keeps }
    }

    fn warn(&self, what: &'static str, trouble: Trouble) {
        defmt::warn!("{}: {}: {}", self.place, what, trouble.word());
    }

    /// The only way to send. The law is asked here, each time.
    fn send(&mut self, limits: Limits, payload: Option<Payload<'_>>) -> Result<(), Trouble> {
        let (law, radio) = (self.law, &mut self.radio);
        law.with(limits, |rules| match payload {
            None => radio.send(rules, law.airtime()),
            Some(payload) => radio.send_packet(rules, law.airtime(), payload),
        })
    }

    fn begin(&mut self, carrier: Carrier) -> Option<Instant> {
        self.radio.frequency().filter(|to| to.hertz() == carrier.frequency)?;
        if !self.wire.ready() {
            return None;
        }
        if let Err(trouble) = self.send(self.limits, None) {
            self.warn("nothing goes out", trouble);
            self.wire.rest();
            return None;
        }
        self.wire.drive();
        Some(Instant::now() + CHECK)
    }

    /// Whether the signal still goes out. The task is woken when that is to be asked again.
    fn goes_on(&mut self, cx: &Context<'_>) -> Result<(), Late> {
        let now = Instant::now();
        let mut next = self.check.ok_or(Late)?;
        if now >= next {
            if let Err(trouble) = self.radio.confirm() {
                self.warn("the signal ended", trouble);
                self.silence();
                return Err(Late);
            }
            next = now + CHECK;
            self.check = Some(next);
        }
        wake_after(cx, next.saturating_duration_since(now));
        Ok(())
    }

    fn silence(&mut self) {
        if self.check.take().is_none() {
            return;
        }
        self.wire.leave();
        if let Err(trouble) = self.radio.stop() {
            self.warn("the chip was reset after a signal", trouble);
        }
        self.wire.rest();
    }

    /// Whether the chip is there.
    pub fn answers(&mut self) -> bool {
        self.off();
        self.radio.answers()
    }

    /// Which way signals go to the antenna from the next `tune` on. None is the one that fits the frequency.
    pub fn through(&mut self, path: Option<Path>) {
        self.radio.through(path);
    }

    /// Goes there and is silent. [`Trouble::Absent`] is a chip that is not there.
    pub fn tune(&mut self, to: &Station<Direct>, copies: Copies) -> Result<(), Trouble> {
        self.silence();
        self.wire.copy_to(copies);
        self.tell(to);
        self.radio.tune(to)
    }

    /// Not at each hop, which is only another frequency.
    fn tell<M>(&self, to: &Station<M>) {
        if !self.radio.has(&to.preset) {
            tell(self.place, to.preset.changes(), to.preset.power());
        }
    }

    /// Has the chip listen where it was tuned to.
    pub fn listen(&mut self) -> (&mut dyn Ear, &mut dyn Meter) {
        self.silence();
        if let Err(trouble) = self.radio.listen() {
            // The meter says so.
            self.warn("the chip does not listen", trouble);
        }
        self.hearing()
    }

    /// The ear and the meter of the last [`listen`](Self::listen), which goes on.
    pub fn hearing(&mut self) -> (&mut dyn Ear, &mut dyn Meter) {
        (&mut self.wire, &mut self.radio)
    }

    /// It asks the law again at each start.
    pub fn emitter(&mut self, limits: Limits) -> &mut dyn Emitter {
        self.limits = limits;
        self
    }

    pub fn listen_for_packets(&mut self, to: &Station<Packets>) -> Result<(), Trouble> {
        self.silence();
        self.wire.rest();
        self.tell(to);
        self.radio.wait_at(to)
    }

    pub fn poll_packet(
        &mut self,
        cx: &mut Context<'_>,
        into: &mut [u8; LONGEST_PACKET],
    ) -> Poll<Result<Packet, RadioGone>> {
        Poll::Ready(match self.radio.look(into) {
            Ok(Some(Received { length, strength, quality })) => {
                Ok(Packet { length, strength: strength.tenths(), quality })
            }
            Ok(None) => {
                wake_after(cx, LOOK);
                return Poll::Pending;
            }
            Err(trouble) => Err(self.gone(trouble)),
        })
    }

    pub fn is_hearing(&mut self) -> bool {
        // A chip in trouble hears nothing, and says so to whoever asks for a packet.
        self.radio.is_hearing().unwrap_or(false)
    }

    pub fn send_packet(&mut self, bytes: &[u8], limits: Limits) -> Result<(), Unheard> {
        let payload = Payload::new(bytes).ok_or(Unheard::Length)?;
        let sent = self.send(limits, Some(payload));
        self.since = Instant::now();
        sent.map_err(|trouble| match trouble {
            Trouble::Refused(refusal) => Unheard::Barred(refusal.into()),
            other => {
                self.gone(other);
                Unheard::Gone
            }
        })
    }

    pub fn poll_gone(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), RadioGone>> {
        /// More than any packet takes.
        const LONGEST: Duration = Duration::from_millis(Payload::SLOWEST_MS as u64);
        let time = self.since.elapsed();
        // Before that the chip may not be on the air yet, and it would look as if it was over.
        if time > LOOK {
            match self.radio.is_gone() {
                Ok(true) => return Poll::Ready(Ok(())),
                Ok(false) if time < LONGEST => {}
                Ok(false) => return Poll::Ready(Err(self.gone(Trouble::Stuck))),
                Err(trouble) => return Poll::Ready(Err(self.gone(trouble))),
            }
        }
        wake_after(cx, LOOK);
        Poll::Pending
    }

    fn gone(&self, trouble: Trouble) -> RadioGone {
        self.warn("no packets any more", trouble);
        RadioGone
    }

    pub fn off(&mut self) {
        self.silence();
        self.wire.rest();
        self.radio.rest();
    }
}

impl Emitter for Half<'_> {
    fn start(&mut self, carrier: Carrier) {
        self.silence();
        self.check = self.begin(carrier);
    }

    fn poll_play(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>> {
        self.goes_on(cx)?;
        self.wire.poll_play(cx, pulses)
    }

    fn poll_left(&mut self, cx: &mut Context<'_>, microseconds: u32) -> Poll<Result<(), Late>> {
        self.goes_on(cx)?;
        self.wire.poll_left(cx, microseconds)
    }

    fn rest(&mut self) {
        self.silence();
    }
}

/// The chip goes to rest by itself. The wire has to let go of the pin before.
impl Drop for Half<'_> {
    fn drop(&mut self) {
        self.silence();
    }
}
