// SPDX-License-Identifier: GPL-3.0-only

//! Where the light goes out: the LED inside, or a module on pin 2 of the header.

use core::cell::Cell;

use oxiflipper_app::Tell;
use oxiflipper_design::Line;
use oxiflipper_infrared::Signal;
use oxiflipper_ports::{Clock, Drives, Fault, HeldPins, Permit, Pin, Pins, Power, Pull, Sender, Supply, Taken, Unsent};
use oxiflipper_signal::Repeat;

use crate::{
    Found, Reason,
    jobs::{Failure, Result},
    work::Through,
};

/// What the emitter lights.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Light {
    #[default]
    Inside,
    /// Whatever hangs on pin 2.
    Module,
}

/// All that it takes to send. Whoever has the drivers gives it only with a permit.
pub struct Out<'p> {
    pub sender: Sender<'p>,
    /// The emitter looks at it each time that it starts.
    pub light: &'p Cell<Light>,
    pub power: &'p mut dyn Power,
    pub permit: &'p dyn Permit,
}

/// How a work sends, before anything is taken or turned on.
pub(crate) struct Unlit<'p> {
    pub out: Out<'p>,
    pub from: Through,
    pub pins: &'p mut dyn Pins,
    pub clock: &'p dyn Clock,
}

/// It can send until this is dropped.
pub(crate) struct Lit<'p> {
    sender: Sender<'p>,
    light: &'p Cell<Light>,
    pin: Option<HeldPins<'p>>,
    /// There is none for a light that needs no 5 V.
    power: Option<&'p mut dyn Power>,
    /// Only when they were off before: what the person turned on stays on.
    turns_off: bool,
}

impl<'p> Unlit<'p> {
    pub async fn choose(self, tell: &Tell<'_, Found>) -> Result<Lit<'p>> {
        let Self { out: Out { sender, light, power, permit }, from, pins, clock } = self;
        let (pin, is_powered) = match from {
            Through::Inside => (None, false),
            Through::Pin2 { is_powered, takes_over } => match HeldPins::take(pins, Pin::A7.bit(), takes_over) {
                Ok(pin) => (Some(pin), is_powered),
                Err(taken) => return Err(held_by(taken, tell).await),
            },
            Through::Automatic => (find(pins, clock, tell).await, true),
        };
        let mut lit = Lit { sender, light, pin, power: None, turns_off: false };
        if let Some(pin) = &mut lit.pin {
            light.set(Light::Module);
            // The module stays dark until a signal begins, and this level is how to know that the pin is still ours.
            pin.drive(Pin::A7, Drives::Low, permit);
            if is_powered {
                lit.turns_off = power.supply() != Supply::On;
                let power = lit.power.insert(power);
                if lit.turns_off {
                    power.turn_on(permit).await.map_err(Reason::NoPower)?;
                }
            }
        }
        Ok(lit)
    }
}

impl Lit<'_> {
    /// Sends it once, and then as often as it is wanted.
    pub async fn play(
        &mut self,
        signal: &Signal<'_>,
        is_toggled: bool,
        mut is_wanted: impl FnMut() -> bool,
        tell: &Tell<'_, Found>,
    ) -> Result<()> {
        let Self { sender, pin, power, .. } = self;
        let mut codes = Repeat::new(signal.play(is_toggled), signal.least_sends(), || {
            is_wanted() && fault(power.as_deref()).is_none()
        });
        let sent = sender.play(signal.carrier(), &mut codes).await;
        if let Some(fault) = fault(power.as_deref()) {
            return Err(Reason::NoPower(fault).into());
        }
        match sent {
            Ok(()) => Ok(()),
            Err(Unsent::Stopped) => Err(Failure::Stopped),
            Err(Unsent::Late) => match pin {
                Some(pin) if pin.is_high(Pin::A7) => {
                    let by = pin.user().unwrap_or_default();
                    Err(held_by(Taken { by, is_cable: false }, tell).await)
                }
                _ => Err(Reason::Late.into()),
            },
            Err(Unsent::Source(never)) => match never {},
        }
    }
}

/// Why the 5 V went away.
fn fault(power: Option<&dyn Power>) -> Option<Fault> {
    match power?.supply() {
        Supply::Failed(fault) => Some(fault),
        Supply::Off | Supply::On => None,
    }
}

async fn held_by(taken: Taken, tell: &Tell<'_, Found>) -> Failure {
    tell.fact(Found::HeldBy(Line::of(taken.by.as_str()))).await;
    Reason::PinInUse.into()
}

impl Drop for Lit<'_> {
    fn drop(&mut self) {
        self.light.set(Light::Inside);
        self.pin = None;
        if let Some(power) = self.power.as_mut().filter(|_| self.turns_off) {
            power.turn_off();
        }
    }
}

/// Looks for a module, and keeps the pin when there is one. What a module has there pulls the pin down harder than the
/// device pulls it up, and with nothing there it stays high. When something else has the pin nobody looks.
///
/// Read in Momentum, which looks after one millisecond and before there are any 5 V.
pub(crate) async fn find<'p>(
    pins: &'p mut dyn Pins,
    clock: &dyn Clock,
    tell: &Tell<'_, Found>,
) -> Option<HeldPins<'p>> {
    let mut pin = HeldPins::take(pins, Pin::A7.bit(), false).ok();
    if let Some(pin) = &mut pin {
        pin.listen(Pin::A7, Pull::Up);
        // The first one can be almost over.
        clock.sleep(2).await;
    }
    let pin = pin.filter(|pin| !pin.is_high(Pin::A7));
    tell.fact(Found::Module(pin.is_some())).await;
    pin
}
