// SPDX-License-Identifier: GPL-3.0-only

//! The light, the motor, the speaker and the voltages of the display.

use oxiflipper_kit::Pitch;
use oxiflipper_parts::identity::Voltages;
use oxiflipper_ports::bench::{Body, Panel, Refused, Rgb};
use oxiflipper_services::{
    colors::Rgb as Color,
    glow::{Comfort, Guest},
};

use crate::{display, light, shared::Motor, speaker::Tones};

/// The lights and the display are there for everybody, because each of them has a task of its own. The motor and the
/// speaker are there for who took them.
#[derive(Default)]
pub struct Parts<'b> {
    motor: Option<&'b mut Motor>,
    tones: Option<Tones<'b>>,
    /// What this test wants of the lights, once it wants anything.
    light: Option<Guest>,
    has_voltages: bool,
    /// The test wants what is not there.
    is_missing: bool,
}

impl<'b> Parts<'b> {
    pub fn motor(motor: &'b mut Motor) -> Self {
        Self { motor: Some(motor), ..Self::default() }
    }

    pub fn speaker(tones: Tones<'b>) -> Self {
        Self { tones: Some(tones), ..Self::default() }
    }

    /// Only the test sets the lights meanwhile, or what the person sees could be somebody else's.
    fn shine(&mut self, change: impl FnOnce(&mut Guest)) {
        let mut guest = self.light.unwrap_or(Guest { is_alone: true, ..light::NO_GUEST });
        change(&mut guest);
        self.light = Some(guest);
        light::lend(guest);
    }
}

impl Body for Parts<'_> {
    fn light(&mut self, Rgb(color): Rgb) {
        self.shine(|guest| (guest.color, guest.blinks) = (Some(Color::from(color)), false));
    }

    fn blink(&mut self, Rgb(color): Rgb) {
        self.shine(|guest| (guest.color, guest.blinks) = (Some(Color::from(color)), true));
    }

    fn display(&mut self, brightness: u8) {
        self.shine(|guest| guest.display = Some(brightness));
    }

    fn motor(&mut self, is_on: bool) {
        match &mut self.motor {
            // The LEDs that a person put behind the display have its pin.
            Some(motor) if !light::has_colors() => motor.0.set_level(is_on.into()),
            _ => self.is_missing = true,
        }
    }

    fn tone(&mut self, tone: Option<(u16, u8)>) {
        let Some(tones) = &mut self.tones else {
            self.is_missing = true;
            return;
        };
        match tone {
            // As loud as the test says, whatever the person chose for the sounds of the device.
            Some((hertz, volume)) => {
                let comfort = Comfort { volume, ..Comfort::MOST };
                tones.play(Pitch::hertz(hertz.into()), |most| comfort.push(most));
            }
            None => tones.play(SILENCE, |_| 0),
        }
    }

    fn panel(&mut self, Panel { contrast, ratio, is_bias_seventh }: Panel) {
        self.has_voltages = true;
        display::try_voltages(Some(Voltages { contrast, ratio, is_bias_seventh }));
    }

    fn check(&mut self) -> Result<(), Refused> {
        if self.is_missing {
            return Err(Refused::Unsupported);
        }
        if self.light.is_some() { light::check() } else { Ok(()) }
    }

    fn rest(&mut self) {
        if self.light.take().is_some() {
            light::lend(light::NO_GUEST);
        }
        if core::mem::take(&mut self.has_voltages) {
            display::try_voltages(None);
        }
        if let Some(motor) = &mut self.motor
            && !light::has_colors()
        {
            motor.0.set_low();
        }
        if let Some(tones) = &mut self.tones {
            tones.play(SILENCE, |_| 0);
        }
        self.is_missing = false;
    }
}

const SILENCE: Pitch = Pitch(0);
