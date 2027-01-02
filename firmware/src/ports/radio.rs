// SPDX-License-Identifier: GPL-3.0-only

//! Sub-GHz as the radio of a job: the chip inside, and the one of a module on the header where there is one.
//!
//! A [`Half`] is one of the two at work: the chip, and a [`wire::DataWire`], which is what hears and drives its data pin.
//! [`SubGhz`] says which one that is. Which wires the module has, and why there may be none, is in
//! [`outside`](crate::radios::outside).

#![expect(dead_code, reason = "no job uses the radio yet")]

use core::{
    cell::Cell,
    task::{Context, Poll},
};

use embassy_time::{Duration, Instant};
use oxiflipper_cc1101::{self as cc1101, Direct, Station, Trouble};
use oxiflipper_ports::{
    Antenna, Barred, Ear, Emitter, LONGEST_PACKET, Limits, Meter, Packet, Packets, Radio, RadioGone, Region, Tuning,
    Unheard, Untuned, Used,
};

pub mod half;
pub mod wire;

use half::{Half, Resting};

/// The radio of one job, for signals and for packets. It is at rest when this is dropped, wherever the job was.
pub struct SubGhz<'b> {
    /// With the chip that the last tuning was for.
    half: Half<'b>,
    /// The other one. There is none while the header is somebody else's.
    other: Option<Resting<'b>>,
    used: Used,
    /// What the job last asked [`Radio::may_send`] about. Nothing else tells how far it wants to go, and who never asks has
    /// the narrowest.
    limits: Cell<Limits>,
    /// Until then nobody asks the module again, unless it is the only one that will do.
    asks_at: Instant,
}

/// How long after a module did not answer. It is 2 ms each time that nobody does, and who looks at one frequency after
/// another would lose them at each.
const ASKS_AGAIN: Duration = Duration::from_millis(250);

impl<'b> SubGhz<'b> {
    /// `outside` is there while the header is this job's, also when no module is.
    pub fn new(inside: Half<'b>, outside: Option<Resting<'b>>) -> Self {
        let limits = Cell::new(Limits::Region);
        Self { half: inside, other: outside, used: Used::Inside, limits, asks_at: Instant::MIN }
    }

    /// Has the side that the person chose do it, and the other one rest.
    fn choose(&mut self, from: Antenna, tune: &dyn Fn(&mut Half<'b>) -> Result<(), Trouble>) -> Result<Used, Untuned> {
        let is_asked = match from {
            Antenna::Automatic => Instant::now() >= self.asks_at,
            Antenna::Inside => false,
            Antenna::Outside => true,
        };
        if is_asked {
            match self.go(Used::Outside, tune) {
                Err(Untuned::NoModule) if from == Antenna::Automatic => {}
                other => return other,
            }
        }
        self.go(Used::Inside, tune)
    }

    fn go(&mut self, to: Used, tune: &dyn Fn(&mut Half<'b>) -> Result<(), Trouble>) -> Result<Used, Untuned> {
        if self.used != to {
            self.half.change(self.other.as_mut().ok_or(Untuned::NoModule)?);
            self.used = to;
        }
        let Err(trouble) = tune(&mut self.half) else { return Ok(to) };
        if to == Used::Outside && matches!(trouble, Trouble::Absent | Trouble::Stranger { .. }) {
            // It is what most devices are like, so it is no news.
            self.asks_at = Instant::now() + ASKS_AGAIN;
            return Err(Untuned::NoModule);
        }
        defmt::warn!("the radio is not tuned: {}", trouble.word());
        Err(Untuned::NoRadio)
    }
}

impl Radio for SubGhz<'_> {
    fn tune(&mut self, to: &Tuning<'_>) -> Result<Used, Untuned> {
        let station = Station::<Direct>::of(to)?;
        self.choose(to.from, &|side| side.tune(&station, to.copies))
    }

    fn may_send(&self, hertz: u32, limits: Limits) -> Result<(), Barred> {
        self.limits.set(limits);
        self.half.law().may_send(hertz, limits)
    }

    fn region(&self) -> Option<Region> {
        self.half.law().region().map(Into::into)
    }

    fn listen(&mut self) -> (&mut dyn Ear, &mut dyn Meter) {
        self.half.listen()
    }

    fn has_module(&mut self) -> bool {
        let has_module = match (self.used, &mut self.other) {
            (Used::Outside, _) => self.half.answers(),
            (Used::Inside, other) => other.as_mut().is_some_and(Resting::answers),
        };
        self.asks_at = if has_module { Instant::MIN } else { Instant::now() + ASKS_AGAIN };
        has_module
    }

    fn emitter(&mut self) -> &mut dyn Emitter {
        let limits = self.limits.get();
        self.half.emitter(limits)
    }
}

impl Packets for SubGhz<'_> {
    fn listen(&mut self, to: &Tuning<'_>) -> Result<Used, Untuned> {
        let station = Station::<cc1101::Packets>::of(to)?;
        self.choose(to.from, &|side| side.listen_for_packets(&station))
    }

    fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [u8; LONGEST_PACKET]) -> Poll<Result<Packet, RadioGone>> {
        self.half.poll_packet(cx, into)
    }

    fn is_hearing(&mut self) -> bool {
        self.half.is_hearing()
    }

    fn send(&mut self, bytes: &[u8], limits: Limits) -> Result<(), Unheard> {
        self.half.send_packet(bytes, limits)
    }

    fn poll_gone(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), RadioGone>> {
        self.half.poll_gone(cx)
    }

    fn rest(&mut self) {
        self.half.off();
    }
}
