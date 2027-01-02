// SPDX-License-Identifier: GPL-3.0-only

//! Does what the screens want done, over the ports. Whoever has the drivers runs it, and it knows none of them. Each part
//! has its own works: these are of the pins themselves, [`wired`] has the ones of what is wired to them, and [`uart`] those of the serial ports.

use core::future::{Future, poll_fn};
use core::pin::{Pin as Pinned, pin};
use core::task::Poll;

use oxiflipper_app::Tell;
use oxiflipper_ports::{Clock, Drives, HeldPins, Modules, Permit, PinSet, Pins, Power, Slot, Stop};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_storage::Error;
use oxiflipper_ui::{Work as _, card_code};

use crate::work::{
    Connected, Does, Drive, Expansion, Found, Lengths, Look, Pin, Reading, Supply, Taken, Until, Wave, Work,
};

pub mod uart;
pub mod wired;

/// How often it looks at what nobody tells it of, in milliseconds. All of these are starting points.
const NEXT_LOOK: u64 = 250;
const NEXT_LEVEL: u64 = 100;
/// How long a pin has to get to its level. What is longer than that is not a slow wire, but something that holds it.
const SETTLES: u64 = 10;
/// How long a card has to wake up once it has power again. SD needs a millisecond, and the voltage takes a while to rise.
const CARD_WAKES: u64 = 50;
/// 5 V that take longer than this are worth a word.
const POWER_COMES: u64 = 150;

/// What [`perform`] needs of the device.
pub struct Parts<'p> {
    pub pins: &'p mut dyn Pins,
    pub power: &'p mut dyn Power,
    pub modules: &'p dyn Modules,
    /// The card itself, which has no other power than pin 9.
    pub slot: Slot<'p>,
    pub clock: &'p dyn Clock,
}

/// Does one work of the first part, until its end or until nobody wants it any more. What it took is free again after
/// that, however it ended.
pub async fn perform(
    work: &Work,
    parts: Parts<'_>,
    permit: Option<&dyn Permit>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let clock = parts.clock;
    let goes_on = pin!(go_on(work, parts, permit, tell));
    if let Does::LowRail { .. } = work.does {
        // It is over in a moment, and half of it would leave a card that has power without its files.
        return goes_on.await;
    }
    until_over(work, goes_on, clock, stop).await
}

/// Until it is over, or its time is, or nobody wants it any more.
async fn until_over(
    work: &Work,
    mut goes_on: Pinned<&mut dyn Future<Output = Result<(), ProblemCode>>>,
    clock: &dyn Clock,
    stop: &Stop,
) -> Result<(), ProblemCode> {
    // A pin that is held has no code to send to its end, so it goes back with the key. The shortest tap still counts.
    let least = clock.now() + SETTLES;
    let end = match work.until {
        Until::After(milliseconds) => clock.now().saturating_add(milliseconds.into()),
        Until::Stopped | Until::Once | Until::Found(_) => u64::MAX,
    };
    let done = stop.race(|| {
        poll_fn(|cx| match goes_on.as_mut().poll(cx) {
            Poll::Pending => {
                let is_let_go = work.effect() == Effect::Sends && !stop.is_wanted();
                let end = if is_let_go { least.min(end) } else { end };
                if end == u64::MAX { Poll::Pending } else { clock.poll_until(cx, end).map(Ok) }
            }
            done => done,
        })
    });
    done.await.unwrap_or(Ok(()))
}

/// Does [`Does::FiveVolts`], which goes on whatever is open. So it has nothing that a work keeps.
pub async fn keep_five_volts(
    power: &mut dyn Power,
    permit: Option<&dyn Permit>,
    stop: &Stop,
    clock: &dyn Clock,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let permit = permit.ok_or(ProblemCode::Refused)?;
    stop.race(|| give_power(power, permit, clock, tell)).await.unwrap_or(Ok(()))
}

async fn go_on(
    work: &Work,
    Parts { pins, power, modules, slot, clock }: Parts<'_>,
    permit: Option<&dyn Permit>,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    // The shell gives one with all that needs it.
    let permit = permit.ok_or(ProblemCode::Refused);
    let is_once = work.until == Until::Once;
    match &work.does {
        Does::Look => {
            let look = || Found::Header(Look { supply: power.supply(), uses: pins.uses(), user: pins.user() });
            watch(look, is_once, clock, tell).await;
            Ok(())
        }
        Does::LookForModules => {
            let since = |since| u32::try_from(clock.now().saturating_sub(since) / 1000).unwrap_or(u32::MAX);
            let look = || {
                let connected = modules.connected();
                let connected = connected.map(|one| Connected { speed: one.speed, seconds: since(one.since) });
                Found::Modules(Expansion { connected, last_end: modules.last_end() })
            };
            watch(look, is_once, clock, tell).await;
            Ok(())
        }
        Does::Power { is_on } => turn(power, *is_on, permit?, clock, tell).await,
        Does::FiveVolts => give_power(power, permit?, clock, tell).await,
        Does::LowRail { is_on } => turn_low_rail(power, slot, *is_on, permit?, clock, tell).await,
        Does::Drive(drive) => {
            let permit = if drive.is_driving() { Some(permit?) } else { None };
            match HeldPins::take(pins, drive.pins(), work.takes_over) {
                Ok(pins) => self::drive(drive, pins, permit, is_once, clock, tell).await,
                Err(taken) => in_use(taken, tell).await,
            }
        }
        // These are of the other part.
        Does::Bridge { .. } | Does::Hear { .. } | Does::Talk(_) | Does::HearDoor { .. } => {
            Err(ProblemCode::Unsupported)
        }
        Does::FindChips | Does::ReadChip(_) | Does::WriteChip { .. } | Does::FindSfp => Err(ProblemCode::Unsupported),
        Does::FreeName { .. } | Does::Save { .. } => Err(ProblemCode::Unsupported),
    }
}

async fn in_use(taken: Taken, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    tell.fact(Found::Taken(taken)).await;
    Err(ProblemCode::Busy)
}

/// Tells of something each time that it is another one.
async fn watch(look: impl Fn() -> Found, is_once: bool, clock: &dyn Clock, tell: &Tell<'_, Found>) {
    let mut told = None;
    loop {
        let now = look();
        if told.as_ref() != Some(&now) {
            tell.fact(now.clone()).await;
            told = Some(now);
        }
        if is_once {
            return;
        }
        clock.sleep(NEXT_LOOK).await;
    }
}

async fn turn(
    power: &mut dyn Power,
    is_on: bool,
    permit: &dyn Permit,
    clock: &dyn Clock,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    if !is_on {
        power.turn_off();
        tell_supply(tell, Supply::Off).await;
        return Ok(());
    }
    let given = Given::turn_on(power, permit, clock, tell).await?;
    tell_supply(tell, Supply::On).await;
    if let Some(volts) = given.0.volts().await {
        tell.fact(Found::Volts(volts)).await;
    }
    // They stay after this.
    core::mem::forget(given);
    Ok(())
}

/// Until nobody wants it any more, or until it goes away by itself.
async fn give_power(
    power: &mut dyn Power,
    permit: &dyn Permit,
    clock: &dyn Clock,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let given = Given::turn_on(power, permit, clock, tell).await?;
    while given.is_there() {
        clock.sleep(NEXT_LOOK).await;
    }
    tell_supply(tell, given.0.supply()).await;
    Err(ProblemCode::Failed)
}

/// As [`Tell::fact`]. The 5 V go on for hours, so what waits here is no larger than this.
fn tell_supply(tell: &Tell<'_, Found>, supply: Supply) -> impl Future<Output = ()> {
    poll_fn(move |cx| tell.poll_fact(cx, &mut Some(Found::Supply(supply))))
}

async fn turn_low_rail(
    power: &mut dyn Power,
    mut slot: Slot<'_>,
    is_on: bool,
    permit: &dyn Permit,
    clock: &dyn Clock,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    if !is_on {
        if power.needs_low_rail() {
            tell.fact(Found::LowRail(true)).await;
            return Err(ProblemCode::Busy);
        }
        match slot.unmount().await {
            // What is not there loses nothing.
            Ok(()) | Err(Error::Gone | Error::Unknown | Error::Corrupt | Error::Damaged) => {}
            Err(error) => return Err(card_code(error)),
        }
    }
    let is_so = power.turn_low_rail(is_on, permit);
    let has_power = is_on == is_so;
    tell.fact(Found::LowRail(has_power)).await;
    if has_power {
        clock.sleep(CARD_WAKES).await;
        // Whoever looks after the card says how it is.
        let _ = slot.mount().await;
    }
    if is_so { Ok(()) } else { Err(ProblemCode::Busy) }
}

impl Drive {
    /// All that it needs, as a set of [`Pin::bit`].
    fn pins(&self) -> PinSet {
        let of = |pin: Option<Pin>| pin.map_or(0, Pin::bit);
        self.high | self.low | of(self.wave.map(|wave| wave.pin)) | of(self.reads.map(|input| input.pin))
    }

    /// The level that a pin has to have.
    const fn level(&self, pin: Pin) -> Option<bool> {
        match (self.high & pin.bit() != 0, self.low & pin.bit() != 0) {
            (true, _) => Some(true),
            (false, true) => Some(false),
            (false, false) => None,
        }
    }
}

async fn drive(
    drive: &Drive,
    mut pins: HeldPins<'_>,
    permit: Option<&dyn Permit>,
    is_once: bool,
    clock: &dyn Clock,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let every = || Pin::ALL.into_iter().chain(Pin::RESERVED);
    if let Some(permit) = permit {
        for pin in every() {
            if let Some(is_high) = drive.level(pin) {
                pins.drive(pin, if is_high { Drives::High } else { Drives::Low }, permit);
            }
        }
        if let Some(Wave { pin, hertz, pulse }) = drive.wave {
            pins.drive(pin, Drives::Wave { hertz, pulse }, permit);
        }
    }
    if let Some(input) = drive.reads {
        pins.listen(input.pin, input.pull);
    }
    clock.sleep(SETTLES).await;
    let mut told = None;
    loop {
        let mut volts = None;
        if let Some(input) = drive.reads {
            let mut has_more = input.times;
            while has_more {
                let mut stays = [0; Lengths::MOST];
                let count = pins.stays(input.pin, &mut stays);
                has_more = count > 0;
                if has_more {
                    tell.fact(Found::Stays(Lengths { us: stays, count })).await;
                }
            }
            if input.pin.measures() {
                volts = pins.volts(input.pin).await;
            }
        }
        // Somebody else has them after a loss, so what they read is not about this.
        if let Some(taken) = pins.lost() {
            return in_use(taken, tell).await;
        }
        let is_shorted = |pin: &Pin| drive.level(*pin).is_some_and(|is_high| pins.is_high(*pin) != is_high);
        if let Some(pin) = every().find(is_shorted) {
            tell.fact(Found::Shorted(pin)).await;
            return Err(ProblemCode::Failed);
        }
        if let Some(input) = drive.reads {
            let now = Reading { is_high: pins.is_high(input.pin), changes: pins.changes(input.pin), volts };
            // The graph of a voltage goes on while nothing changes.
            if volts.is_some() || told != Some(now) {
                tell.fact(Found::Level(now)).await;
                told = Some(now);
            }
            if is_once {
                return Ok(());
            }
        }
        clock.sleep(NEXT_LEVEL).await;
    }
}

/// 5 V until this is dropped. What went off by itself still says why.
struct Given<'p>(&'p mut dyn Power);

impl<'p> Given<'p> {
    /// What does not come was told of already when this fails.
    async fn turn_on(
        power: &'p mut dyn Power,
        permit: &dyn Permit,
        clock: &dyn Clock,
        tell: &Tell<'_, Found>,
    ) -> Result<Self, ProblemCode> {
        // Nobody may want them any more before they are there.
        let given = Self(power);
        let came = match clock.within(POWER_COMES, || given.0.turn_on(permit)).await {
            Some(came) => came,
            None => {
                tell_supply(tell, Supply::Comes).await;
                given.0.turn_on(permit).await
            }
        };
        match came {
            Ok(()) => Ok(given),
            Err(fault) => {
                tell_supply(tell, Supply::Failed(fault)).await;
                Err(ProblemCode::Failed)
            }
        }
    }

    /// Also for the moment between the cable and the battery.
    fn is_there(&self) -> bool {
        matches!(self.0.supply(), Supply::On | Supply::Comes)
    }
}

impl Drop for Given<'_> {
    fn drop(&mut self) {
        if self.is_there() {
            self.0.turn_off();
        }
    }
}
