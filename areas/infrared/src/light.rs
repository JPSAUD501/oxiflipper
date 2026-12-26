// SPDX-License-Identifier: GPL-3.0-only

//! Where the light goes out: the LED inside, or a module on pin 2 of the header.

use core::cell::Cell;

use oxiflipper_app::Tell;
use oxiflipper_design::Line;
use oxiflipper_ports::{Clock, HeldPins, Permit, Pin, Pins, Power, Pull, Sender, Supply};

use crate::{Found, Reason, jobs::Result, work::Through};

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
    pub sender: Sender<'p>,
    light: &'p Cell<Light>,
    pin: Option<HeldPins<'p>>,
    /// Only when it was off before: what the person turned on stays on.
    power: Option<&'p mut dyn Power>,
}

impl<'p> Unlit<'p> {
    pub async fn choose(self, tell: &Tell<'_, Found>) -> Result<Lit<'p>> {
        let Self { out: Out { sender, light, power, permit }, from, pins, clock } = self;
        let (pin, is_powered) = match from {
            Through::Inside => (None, false),
            Through::Pin2 { is_powered, takes_over } => match HeldPins::take(pins, Pin::A7.bit(), takes_over) {
                Ok(pin) => (Some(pin), is_powered),
                Err(taken) => {
                    tell.fact(Found::HeldBy(Line::of(taken.by.as_str()))).await;
                    return Err(Reason::PinInUse.into());
                }
            },
            Through::Automatic => (find(pins, clock, tell).await, true),
        };
        let mut lit = Lit { sender, light, pin, power: None };
        if lit.pin.is_some() {
            light.set(Light::Module);
            if is_powered && power.supply() != Supply::On {
                lit.power.insert(power).turn_on(permit).await.map_err(Reason::NoPower)?;
            }
        }
        Ok(lit)
    }
}

impl Drop for Lit<'_> {
    fn drop(&mut self) {
        self.light.set(Light::Inside);
        self.pin = None;
        if let Some(power) = &mut self.power {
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
