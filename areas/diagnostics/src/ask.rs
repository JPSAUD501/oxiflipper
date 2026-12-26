// SPDX-License-Identifier: GPL-3.0-only

//! What a paired program can ask for. Each opens the screen that does it, for a while that has an end.

use oxiflipper_design::Text;
use oxiflipper_ports::bench::{Level, Rgb};
use oxiflipper_protocol::oxi::{DisplayTestPattern, LogReadLevel, Operation, ProblemCode, RadioUsed, Request};
use oxiflipper_ui::Around;

use crate::{
    Options, Place, Screen,
    body::{Keys, Light, Sound, Vibration, is_silent},
    display::{Display, Speed},
    fields::{Nfc, Rfid},
    infrared::Pin,
    inside::{Live, Memory, Registers, Tasks},
    radios::{Bluetooth, Subghz},
    tune,
    usb::{Slot, SmartCard, Usb},
    work::{Lamp, Melody},
};

pub(crate) const OPERATIONS: &[Operation] = &[
    Operation::RegistersRead,
    Operation::MemoryRead,
    Operation::TasksRead,
    Operation::LogRead,
    Operation::LightSet,
    Operation::VibrationSet,
    Operation::SoundPlay,
    Operation::KeysFollow,
    Operation::DisplayTest,
    Operation::RadioListen,
    Operation::RadioSend,
    Operation::InfraredTest,
    Operation::FieldSet,
    Operation::UsbLook,
    Operation::UsbSet,
    Operation::CardFollow,
];

/// For what is read once.
const ONCE: u32 = 0;
const MINUTE: u32 = 60_000;

/// What was asked, or so much when nothing was said. It may not be more than the most.
fn lasts(asked: u32, usual: u32, most: u32) -> Result<u32, ProblemCode> {
    match asked {
        0 => Ok(usual),
        asked if asked <= most => Ok(asked),
        _ => Err(ProblemCode::Invalid),
    }
}

/// The screen for it, and after how many milliseconds it ends, when it does not know that itself.
pub(crate) fn screen(
    request: &Request<'_>,
    around: &Around<'_, '_, Options>,
) -> Result<(Place, Screen, Option<u32>), ProblemCode> {
    let byte = |number: u32| u8::try_from(number).map_err(|_| ProblemCode::Invalid);
    let (place, screen, limit) = match request {
        Request::RegistersRead(asked) => (Place::Registers, Screen::Registers(Registers::from(asked.first)), ONCE),
        Request::MemoryRead => (Place::Memory, Screen::Memory(Memory::new(0)), ONCE),
        Request::TasksRead(asked) => {
            (Place::Tasks, Screen::Tasks(Tasks::from(asked.first)), lasts(asked.over_ms, ONCE, 5000)?)
        }
        Request::LogRead(asked) => {
            let level = match asked.level {
                LogReadLevel::Any => Level::Trace,
                LogReadLevel::Error => Level::Error,
                LogReadLevel::Warning => Level::Warning,
                LogReadLevel::Info => Level::Info,
                LogReadLevel::Debug => Level::Debug,
            };
            let wait = lasts(asked.wait_ms, ONCE, MINUTE)?;
            (Place::Live, Screen::Live(Live::read(asked.after, level)), wait)
        }
        Request::LightSet(asked) => {
            let light = Rgb([byte(asked.red)?, byte(asked.green)?, byte(asked.blue)?]);
            let lamp = if asked.blinks { Lamp::Blinks(light) } else { Lamp::With(light, byte(asked.display)?) };
            (Place::Light, Screen::Light(Light::asked(lamp)), lasts(asked.lasts_ms, 1000, MINUTE)?)
        }
        Request::VibrationSet(_) if is_silent(around.settings()) => return Err(ProblemCode::Refused),
        Request::VibrationSet(asked) => {
            let lasts = lasts(asked.lasts_ms, 500, 5000)?;
            (Place::Vibration, Screen::Vibration(Vibration { is_on: true }), lasts)
        }
        Request::SoundPlay(_) if Sound::is_silent(around.settings()) => return Err(ProblemCode::Refused),
        Request::SoundPlay(asked) => {
            let volume = match asked.volume {
                0 => Sound::how_loud(around.settings()),
                volume if volume <= 100 => byte(volume)?,
                _ => return Err(ProblemCode::Invalid),
            };
            let melody = if asked.tune.is_empty() {
                let hertz = u16::try_from(asked.hertz).ok().filter(|hertz| (100..=10_000).contains(hertz));
                Melody::Tone(hertz.ok_or(ProblemCode::Invalid)?, lasts(asked.lasts_ms, 1000, Sound::LONGEST)?)
            } else {
                // The work reads it all before it plays, and says where a mistake is.
                if tune::length(asked.tune).is_ok_and(|length| length > Sound::LONGEST) {
                    return Err(ProblemCode::Invalid);
                }
                Melody::Text(Text::whole(asked.tune).ok_or(ProblemCode::Invalid)?)
            };
            return Ok((Place::Sound, Screen::Sound(Sound::play(melody, volume)), None));
        }
        Request::KeysFollow(asked) => {
            (Place::Keys, Screen::Keys(Keys::followed()), lasts(asked.longest_ms, MINUTE, MINUTE)?)
        }
        Request::DisplayTest(asked) => {
            let lasts = lasts(asked.lasts_ms, 10_000, MINUTE)?;
            if asked.pattern == DisplayTestPattern::Speed {
                (Place::Speed, Screen::Speed(Speed::new()), lasts)
            } else {
                let display = Display::asked(asked, around.options).ok_or(ProblemCode::Invalid)?;
                (Place::Display, Screen::Display(display), lasts)
            }
        }
        Request::RadioListen(asked) => {
            let lasts = lasts(asked.longest_ms, MINUTE, MINUTE)?;
            if asked.radio == RadioUsed::Bluetooth {
                (Place::Bluetooth, Screen::Bluetooth(Bluetooth::listen(asked)?), lasts)
            } else {
                (Place::Subghz, Screen::Subghz(Subghz::listen(asked)?), lasts)
            }
        }
        Request::RadioSend(asked) => {
            let lasts = lasts(asked.longest_ms, MINUTE, MINUTE)?;
            if asked.radio == RadioUsed::Bluetooth {
                (Place::Bluetooth, Screen::Bluetooth(Bluetooth::send(asked)?), lasts)
            } else {
                (Place::Subghz, Screen::Subghz(Subghz::send(asked)?), lasts)
            }
        }
        Request::InfraredTest => {
            return Ok((Place::Pin, Screen::Pin(Pin::asked()), None));
        }
        Request::FieldSet(asked) => {
            let lasts = lasts(asked.longest_ms, 5 * MINUTE, 5 * MINUTE)?;
            if asked.is_nfc {
                (Place::Nfc, Screen::Nfc(Nfc::asked(around.now, lasts)), lasts)
            } else {
                (Place::Rfid, Screen::Rfid(Rfid::asked(asked, around.now, lasts)?), lasts)
            }
        }
        Request::UsbLook => (Place::Usb, Screen::Usb(Usb::new(0)), ONCE),
        Request::UsbSet(asked) => {
            (Place::Usb, Screen::Usb(Usb::asked(asked)?), lasts(asked.lasts_ms, 10_000, 10 * MINUTE)?)
        }
        Request::CardFollow(asked) => {
            let lasts = lasts(asked.longest_ms, 10 * MINUTE, 10 * MINUTE)?;
            (Place::Card, Screen::Card(SmartCard::new(Slot::Card { takes_over: true })), lasts)
        }
        _ => return Err(ProblemCode::Unsupported),
    };
    Ok((place, screen, Some(limit)))
}
