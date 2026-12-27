// SPDX-License-Identifier: GPL-3.0-only

//! Sub-GHz as the radio of a job: the chip inside, and the one of a module on the header where there is one.
//!
//! Each of the two is a [`Side`], and [`SubGhz`] says which one works. A side is a [`half::Half`]: the chip, which is the
//! same for both, and a [`half::Wire`], which is what hears and drives its data pin. Which wires the module has, and why there
//! may be none, is in [`outside`](crate::radios::outside).

#![expect(dead_code, reason = "no job uses the radio yet")]

use core::{
    cell::Cell,
    task::{Context, Poll},
};

use embassy_time::{Duration, Instant};
use oxiflipper_cc1101::{self as cc1101, Direct, Frequency, Law, Preset, Refusal, Station, Trouble};
use oxiflipper_ports::{
    Antenna, Band, Barred, Ear, Emitter, LONGEST_PACKET, Limits, Meter, Packet, Packets, Radio, Region, Tuning,
    Unheard, Untuned, Used, packets::Gone,
};

pub mod half;
pub mod wire;

use half::Side;

const fn asked(limits: Limits) -> cc1101::Limits {
    match limits {
        Limits::Region => cc1101::Limits::Region,
        Limits::Beyond => cc1101::Limits::Beyond,
        Limits::Wider => cc1101::Limits::Wider,
    }

    /// Whether a signal could start there now. What sends asks again.
    pub fn may_send(&self, hertz: u32, limits: Limits) -> Result<(), Barred> {
        let frequency = Frequency::new(hertz).ok_or(Barred::OutOfReach)?;
        self.airtime.allows(&self.rules(limits), frequency).map_err(barred)
    }

    pub fn region(&self) -> Option<Region> {
        let region = self.region?;
        let mut bands = [None; Region::BANDS];
        for (place, band) in bands.iter_mut().zip(region.bands()) {
            let cc1101::Band { from, to, power, duty } = *band;
            *place = Some(Band { from, to, power, duty });
        }
        Some(Region { country: region.country, bands })
    }
}

const fn barred(refusal: Refusal) -> Barred {
    match refusal {
        Refusal::OutsideUsualRange => Barred::Usual,
        Refusal::UnknownPlace => Barred::NoRegion,
        Refusal::OutsideBands => Barred::Region,
        Refusal::TimeUp { minutes } => Barred::TimeUp { minutes },
    }
}

/// Whether a signal could start there now. The drivers ask the same again as it does.
pub fn may_send(law: &Law, hertz: u32, limits: Limits) -> Result<(), Barred> {
    let frequency = Frequency::new(hertz).ok_or(Barred::OutOfReach)?;
    law.allows(frequency, asked(limits)).map_err(barred)
}

pub fn region(law: &Law) -> Option<Region> {
    let region = law.region()?;
    let mut bands = [None; Region::BANDS];
    for (place, band) in bands.iter_mut().zip(region.bands()) {
        let cc1101::Band { from, to, power, duty } = *band;
        *place = Some(Band { from, to, power, duty });
    }
    Some(Region { country: region.country, bands })
}

/// The radio of one job, for signals and for packets. It is at rest when this is dropped, wherever the job was.
pub struct SubGhz<'b> {
    inside: &'b mut dyn Side,
    outside: Option<&'b mut dyn Side>,
    /// Which one the last tuning was for. The other one rests.
    used: Used,
    /// The one of the device, whichever of the two is on the air.
    law: &'b Law,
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
    pub fn new(inside: &'b mut dyn Side, outside: Option<&'b mut dyn Side>, law: &'b Law) -> Self {
        let limits = Cell::new(Limits::Region);
        Self { inside, outside, used: Used::Inside, law, limits, asks_at: Instant::MIN }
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
        let is_asked = match from {
            Antenna::Automatic => Instant::now() >= self.asks_at,
            Antenna::Inside => false,
            Antenna::Outside => true,
        };
        if is_asked {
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
        let Err(trouble) = tune(self.side()) else { return Ok(to) };
        if to == Used::Outside && matches!(trouble, Trouble::Absent | Trouble::Stranger) {
            // It is what most devices are like, so it is no news.
            self.asks_at = Instant::now() + ASKS_AGAIN;
            return Err(Untuned::NoModule);
        }
        defmt::warn!("the radio is not tuned: {}", defmt::Debug2Format(&trouble));
        Err(Untuned::NoRadio)
    }
}

/// A preset that the chip cannot use counts as a place that it cannot reach, because [`Untuned`] has no word for it.
fn station<M>(to: &Tuning<'_>, read: fn(&[u8]) -> Result<Preset<M>, cc1101::Problem>) -> Result<Station<M>, Untuned> {
    let frequency = Frequency::new(to.hertz).ok_or(Untuned::OutOfReach)?;
    let preset = read(to.registers).map_err(|problem| {
        defmt::warn!("no preset: {}", defmt::Debug2Format(&problem));
        Untuned::OutOfReach
    })?;
    Ok(Station { preset, frequency })
}

impl Radio for SubGhz<'_> {
    fn tune(&mut self, to: &Tuning<'_>) -> Result<Used, Untuned> {
        let station = station(to, Preset::<Direct>::read)?;
        self.choose(to.from, |side| side.tune(&station, to.has_sound))
    }

    fn may_send(&self, hertz: u32, limits: Limits) -> Result<(), Barred> {
        self.limits.set(limits);
        may_send(self.law, hertz, limits)
    }

    fn region(&self) -> Option<Region> {
        region(self.law)
    }

    fn listen(&mut self) -> (&mut dyn Ear, &mut dyn Meter) {
        self.side().listen()
    }

    fn has_module(&mut self) -> bool {
        let has_module = self.outside.as_mut().is_some_and(|outside| outside.answers());
        self.asks_at = if has_module { Instant::MIN } else { Instant::now() + ASKS_AGAIN };
        has_module
    }

    fn emitter(&mut self) -> &mut dyn Emitter {
        let limits = self.limits.get();
        self.side().emitter(limits)
    }
}

impl Packets for SubGhz<'_> {
    fn listen(&mut self, to: &Tuning<'_>) -> Result<Used, Untuned> {
        let station = station(to, Preset::<cc1101::Packets>::read)?;
        self.choose(to.from, |side| side.listen_for_packets(&station))
    }

    fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [u8; LONGEST_PACKET]) -> Poll<Result<Packet, Gone>> {
        self.side().poll_packet(cx, into)
    }

    fn is_hearing(&mut self) -> bool {
        self.side().is_hearing()
    }

    fn send(&mut self, bytes: &[u8], limits: Limits) -> Result<(), Unheard> {
        self.side().send_packet(bytes, limits)
    }

    fn poll_gone(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Gone>> {
        self.side().poll_gone(cx)
    }

    fn rest(&mut self) {
        self.side().off();
    }
}
