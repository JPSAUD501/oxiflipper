// SPDX-License-Identifier: GPL-3.0-only

//! Does what the screens want done, over the ports. Whoever has the drivers runs it, and it knows none of them. Each part
//! has its own works: these are of the pins themselves, and [`wired`] has the ones of what is wired to them.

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

pub mod wired;

/// How often it looks at what nobody tells it of, in milliseconds. All of these are starting points.
const NEXT_LOOK: u64 = 250;
const NEXT_LEVEL: u64 = 100;
/// How long a pin has to get to its level. What is longer than that is not a slow wire, but something that holds it.
const SETTLES: u64 = 10;
/// How long a card has to wake up once it has power again. SD needs a millisecond, and the voltage takes a while to rise.
const CARD_WAKES: u64 = 50;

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
    stop.race(async || give_power(power, permit, clock, tell).await).await.unwrap_or(Ok(()))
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
        Does::Power { is_on } => turn(power, *is_on, permit?, tell).await,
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
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let (supply, done) = if is_on {
        match power.turn_on(permit).await {
            Ok(()) => (Supply::On, Ok(())),
            Err(fault) => (Supply::Failed(fault), Err(ProblemCode::Failed)),
        }
    } else {
        power.turn_off();
        (Supply::Off, Ok(()))
    };
    tell.fact(Found::Supply(supply)).await;
    if supply == Supply::On
        && let Some(volts) = power.volts().await
    {
        tell.fact(Found::Volts(volts)).await;
    }
    done
}

/// Until nobody wants it any more, or until it goes away by itself.
async fn give_power(
    power: &mut dyn Power,
    permit: &dyn Permit,
    clock: &dyn Clock,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    if let Err(fault) = power.turn_on(permit).await {
        tell.fact(Found::Supply(Supply::Failed(fault))).await;
        return Err(ProblemCode::Failed);
    }
    let given = Given(power);
    loop {
        clock.sleep(NEXT_LOOK).await;
        let supply = given.0.supply();
        if supply != Supply::On {
            tell.fact(Found::Supply(supply)).await;
            return Err(ProblemCode::Failed);
        }
    }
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
        match slot.unmount().await {
            // What is not there loses nothing.
            Ok(()) | Err(Error::Gone | Error::Unknown | Error::Corrupt | Error::Damaged) => {}
            Err(error) => return Err(card_code(error)),
        }
    }
    power.turn_low_rail(is_on, permit);
    tell.fact(Found::LowRail(is_on)).await;
    if is_on {
        clock.sleep(CARD_WAKES).await;
        // Whoever looks after the card says how it is.
        let _ = slot.mount().await;
    }
    Ok(())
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
        let is_shorted = |pin: &Pin| drive.level(*pin).is_some_and(|is_high| pins.is_high(*pin) != is_high);
        if let Some(pin) = every().find(is_shorted) {
            tell.fact(Found::Shorted(pin)).await;
            return Err(ProblemCode::Failed);
        }
        if let Some(input) = drive.reads {
            if input.times {
                loop {
                    let mut stays = [0; Lengths::MOST];
                    let count = pins.stays(input.pin, &mut stays);
                    if count == 0 {
                        break;
                    }
                    tell.fact(Found::Stays(Lengths { us: stays, count })).await;
                }
            }
            let volts = if input.pin.measures() { pins.volts(input.pin).await } else { None };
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

impl Drop for Given<'_> {
    fn drop(&mut self) {
        if self.0.supply() == Supply::On {
            self.0.turn_off();
        }
    }
}
