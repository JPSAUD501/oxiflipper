// SPDX-License-Identifier: GPL-3.0-only

//! Sub-GHz as the radio of a job: the chip inside, and the one of a module on the header where there is one.
//!
//! Each of the two is a [`Side`], and [`SubGhz`] says which one works. A side is a [`half::Half`]: the chip, which is the
//! same for both, and a [`half::Wire`], which is what hears and drives its data pin.

#![expect(dead_code, reason = "no job uses the radio yet")]

use core::{
    cell::Cell,
    task::{Context, Poll},
};

pub use oxiflipper_cc1101::Law;
use oxiflipper_cc1101::{self as cc1101, Direct, Station, Trouble};
use oxiflipper_ports::{
    Antenna, Barred, Ear, Emitter, LONGEST_PACKET, Limits, Meter, Packet, Packets, Radio, RadioGone, Region, Tuning,
    Unheard, Untuned, Used,
};

pub mod half;
pub mod inside;

use half::Side;

/// The radio of one job, for signals and for packets. It is at rest when this is dropped, wherever the job was.
pub struct SubGhz<'b> {
    inside: &'b mut dyn Side,
    outside: Option<&'b mut dyn Side>,
    /// Which one the last tuning was for. The other one rests.
    used: Used,
    law: Law<'b>,
    /// What the job last asked [`Radio::may_send`] about. Nothing else tells how far the person lets it go, and who never
    /// asks has the narrowest.
    limits: Cell<Limits>,
}

impl<'b> SubGhz<'b> {
    /// `outside` is there while the header is this job's.
    pub fn new(inside: &'b mut dyn Side, outside: Option<&'b mut dyn Side>, law: Law<'b>) -> Self {
        Self { inside, outside, used: Used::Inside, law, limits: Cell::new(Limits::Region) }
    }

    fn side(&mut self) -> &mut (dyn Side + 'b) {
        match (self.used, &mut self.outside) {
            (Used::Outside, Some(outside)) => &mut **outside,
            _ => self.inside,
        }
    }

    /// Has the side that the person chose do it, and the other one rest.
    fn choose(
        &mut self,
        from: Antenna,
        tune: impl Fn(&mut (dyn Side + 'b)) -> Result<(), Trouble>,
    ) -> Result<Used, Untuned> {
        if from != Antenna::Inside {
            match self.go(Used::Outside, &tune) {
                Err(Untuned::NoModule) if from == Antenna::Automatic => {}
                other => return other,
            }
        }
        self.go(Used::Inside, &tune)
    }

    fn go(&mut self, to: Used, tune: impl Fn(&mut (dyn Side + 'b)) -> Result<(), Trouble>) -> Result<Used, Untuned> {
        if to == Used::Outside && self.outside.is_none() {
            return Err(Untuned::NoModule);
        }
        if self.used != to {
            self.side().off();
            self.used = to;
        }
        tune(self.side()).map(|()| to).map_err(|trouble| {
            defmt::warn!("the radio is not tuned: {}", defmt::Debug2Format(&trouble));
            match (to, trouble) {
                (Used::Outside, Trouble::Absent) => Untuned::NoModule,
                _ => Untuned::NoRadio,
            }
        })
    }
}

impl Radio for SubGhz<'_> {
    fn tune(&mut self, to: &Tuning<'_>) -> Result<Used, Untuned> {
        let station = Station::<Direct>::of(to)?;
        self.choose(to.from, |side| side.tune(&station, to.copies))
    }

    fn may_send(&self, hertz: u32, limits: Limits) -> Result<(), Barred> {
        self.limits.set(limits);
        self.law.may_send(hertz, limits)
    }

    fn region(&self) -> Option<Region> {
        self.law.region()
    }

    fn listen(&mut self) -> (&mut dyn Ear, &mut dyn Meter) {
        self.side().listen()
    }

    fn has_module(&mut self) -> bool {
        self.outside.as_mut().is_some_and(|outside| outside.answers())
    }

    fn emitter(&mut self) -> &mut dyn Emitter {
        let limits = self.limits.get();
        self.side().emitter(limits)
    }
}

impl Packets for SubGhz<'_> {
    fn listen(&mut self, to: &Tuning<'_>) -> Result<Used, Untuned> {
        let station = Station::<cc1101::Packets>::of(to)?;
        self.choose(to.from, |side| side.listen_for_packets(&station))
    }

    fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [u8; LONGEST_PACKET]) -> Poll<Result<Packet, RadioGone>> {
        self.side().poll_packet(cx, into)
    }

    fn send(&mut self, bytes: &[u8], limits: Limits) -> Result<(), Unheard> {
        self.side().send_packet(bytes, limits)
    }

    fn poll_gone(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), RadioGone>> {
        self.side().poll_gone(cx)
    }

    fn rest(&mut self) {
        self.side().off();
    }
}
