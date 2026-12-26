// SPDX-License-Identifier: GPL-3.0-only

use core::iter;

use oxiflipper_app::Tell;
use oxiflipper_gps::{Receiver, SPEEDS};
use oxiflipper_ports::codes::Cipher;
use oxiflipper_ports::{Barred, Clock, Files, Gps, Limits, Radio, Receiving, Region};

use super::air::TENTH;
use super::{Trouble, secrets};
use crate::{Found, Held, Serial, Sky, Watching, Where};

/// In milliseconds, as all here. A module speaks once a second, so a whole line of it comes in this time.
const ONE_SPEED: u64 = 1_300;
/// So long without a good line, and it is not there any more.
const SILENT: u64 = 5_000;
const SECOND: u64 = 1_000;

/// Follows what the GPS says, beside other work.
pub struct Watcher<'g> {
    gps: Receiving<'g>,
    receiver: Receiver,
    speed: u32,
    /// The person did not say how fast it is.
    tries: bool,
    /// How many speeds had their time already.
    tried: usize,
    since: u64,
    said_at: Option<u64>,
}

impl<'g> Watcher<'g> {
    /// `known` is the speed that it had the last time.
    pub fn new(gps: &'g mut dyn Gps, on: Serial, known: Option<u32>, now: u64) -> Self {
        let speed = on.speed.or(known).unwrap_or(SPEEDS[0]);
        Self {
            gps: Receiving::new(gps, on.pins, speed),
            receiver: Receiver::new(),
            speed,
            tries: on.speed.is_none(),
            tried: 0,
            since: now,
            said_at: None,
        }
    }

    pub fn place(&self, now: u64) -> Option<Where> {
        self.receiver.here(now).position.and_then(Where::of_gps)
    }

    /// The speed at which it is understood.
    pub fn speed(&self, now: u64) -> Option<u32> {
        self.is_heard(now).then_some(self.speed)
    }

    fn is_heard(&self, now: u64) -> bool {
        self.receiver.heard_at().is_some_and(|at| now.saturating_sub(at) < SILENT)
    }

    /// Reads what came by now, and says once a second how it goes.
    pub fn look(&mut self, now: u64) -> Option<Sky> {
        let mut bytes = [0; 64];
        loop {
            match self.gps.read(&mut bytes) {
                0 => break,
                count => self.receiver.feed(&bytes[..count], now),
            }
        }
        if self.is_heard(now) {
            (self.tried, self.since) = (0, now);
        } else if now.saturating_sub(self.since) >= if self.tries { ONE_SPEED } else { SILENT } {
            (self.tried, self.since) = (self.tried.saturating_add(1), now);
            if self.tries {
                self.speed = self.next_speed();
                self.gps.set_speed(self.speed);
            }
        }
        if self.said_at.is_some_and(|at| now.saturating_sub(at) < SECOND) {
            return None;
        }
        self.said_at = Some(now);
        let here = self.receiver.here(now);
        Some(if self.is_heard(now) {
            Sky::Speaks { place: self.place(now), satellites: here.satellites, time: here.time, speed: self.speed }
        } else if self.tried >= if self.tries { SPEEDS.len() } else { 1 } {
            Sky::NoAnswer
        } else {
            Sky::Looking
        })
    }

    fn next_speed(&self) -> u32 {
        let after = SPEEDS.iter().position(|speed| *speed == self.speed).map_or(0, |at| at + 1);
        iter::repeat(SPEEDS).flatten().nth(after).unwrap_or(self.speed)
    }
}

/// How long each of the bands is closed because its time is used up.
pub fn waits(region: &Region, radio: &dyn Radio) -> [u8; Region::BANDS] {
    region.bands.map(|band| {
        let middle = band.map(|band| band.from + (band.to - band.from) / 2);
        match middle.map(|middle| radio.may_send(middle, Limits::Region)) {
            Some(Err(Barred::TimeUp { minutes })) => minutes,
            _ => 0,
        }
    })
}

/// Says how it goes with the GPS and the radio outside. A program also hears what else the radio needs.
#[allow(clippy::too_many_arguments, reason = "each is a part of the device")]
pub async fn watch(
    how: &Watching,
    files: &mut Files<'_>,
    clock: &dyn Clock,
    radio: &mut dyn Radio,
    gps: &mut dyn Gps,
    cipher: &mut dyn Cipher,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    if how.seconds.is_some() {
        tell.fact(Found::Region(radio.region())).await;
        tell.fact(Found::Tables(secrets::tables(files, cipher).await)).await;
    }
    let began = clock.now();
    let mut watcher = how.gps.map(|on| Watcher::new(gps, on, held.gps_speed, began));
    let mut had_module = None;
    let mut looks_at = began;
    loop {
        let now = clock.now();
        if how.looks_outside && now >= looks_at {
            looks_at = now + SECOND;
            let has_module = Some(radio.has_module());
            if has_module != had_module {
                had_module = has_module;
                tell.fact(Found::HasModule(has_module == Some(true))).await;
            }
        }
        if let Some(watcher) = &mut watcher
            && let Some(sky) = watcher.look(now)
        {
            held.gps_speed = watcher.speed(now).or(held.gps_speed);
            tell.fact(Found::Sky(sky)).await;
        }
        let knows_all = watcher.as_ref().is_none_or(|watcher| watcher.place(now).is_some());
        if how.seconds.is_some_and(|seconds| knows_all || now - began >= u64::from(seconds) * SECOND) {
            return Ok(());
        }
        clock.sleep(TENTH).await;
    }
}
