// SPDX-License-Identifier: GPL-3.0-only

//! What a paired program can ask for. Each opens the screen that does it, for a while that has an end.

use oxiflipper_design::Text;
use oxiflipper_ports::bench::{Level, Rgb};
use oxiflipper_protocol::oxi::{DisplayTestPattern, LogReadLevel, Operation, ProblemCode, RadioUsed, Request};
use oxiflipper_ui::{Around, Wrong};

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
fn lasts(field: &'static str, asked: u32, usual: u32, most: u32) -> Result<u32, Wrong> {
    match asked {
        0 => Ok(usual),
        asked if asked <= most => Ok(asked),
        _ => Err(Wrong::value(field)),
    }
}

/// Puts the screen for it in place of this one, and says where that is, and after how many milliseconds it ends, when it does
/// not know that itself.
pub(crate) fn open(
    request: &Request<'_>,
    around: &Around<'_, '_, Options>,
    screen: &mut Screen,
) -> Result<(Place, Option<u32>), Wrong> {
    let byte = |field, number: u32| u8::try_from(number).map_err(|_| Wrong::value(field));
    let (place, limit) = match request {
        Request::RegistersRead(asked) => {
            *screen = Screen::Registers(Registers::from(asked.first));
            (Place::Registers, ONCE)
        }
        Request::MemoryRead => {
            *screen = Screen::Memory(Memory::new(0));
            (Place::Memory, ONCE)
        }
        Request::TasksRead(asked) => {
            let lasts = lasts("over_ms", asked.over_ms, ONCE, 5000)?;
            *screen = Screen::Tasks(Tasks::from(asked.first));
            (Place::Tasks, lasts)
        }
        Request::LogRead(asked) => {
            let level = match asked.level {
                LogReadLevel::Any => None,
                LogReadLevel::Error => Some(Level::Error),
                LogReadLevel::Warning => Some(Level::Warning),
                LogReadLevel::Info => Some(Level::Info),
                LogReadLevel::Debug => Some(Level::Debug),
                LogReadLevel::Trace => Some(Level::Trace),
            };
            let wait = lasts("wait_ms", asked.wait_ms, ONCE, MINUTE)?;
            *screen = Screen::Live(Live::read(asked.after, level));
            (Place::Live, wait)
        }
        Request::LightSet(asked) => {
            let light = Rgb([byte("red", asked.red)?, byte("green", asked.green)?, byte("blue", asked.blue)?]);
            let lamp =
                if asked.blinks { Lamp::Blinks(light) } else { Lamp::With(light, byte("display", asked.display)?) };
            let lasts = lasts("lasts_ms", asked.lasts_ms, 1000, MINUTE)?;
            *screen = Screen::Light(Light::asked(lamp));
            (Place::Light, lasts)
        }
        Request::VibrationSet(_) if is_silent(around.settings()) => return Err(Wrong::VIBRATION_OFF),
        Request::VibrationSet(asked) => {
            let lasts = lasts("lasts_ms", asked.lasts_ms, 500, 5000)?;
            *screen = Screen::Vibration(Vibration { is_on: true });
            (Place::Vibration, lasts)
        }
        Request::SoundPlay(_) if Sound::is_silent(around.settings()) => return Err(Wrong::SOUND_OFF),
        Request::SoundPlay(asked) => {
            let volume = match asked.volume {
                0 => Sound::how_loud(around.settings()),
                volume if volume <= 100 => byte("volume", volume)?,
                _ => return Err(Wrong::value("volume")),
            };
            let melody = if asked.tune.is_empty() {
                let hertz = u16::try_from(asked.hertz).ok().filter(|hertz| (100..=10_000).contains(hertz));
                Melody::Tone(
                    hertz.ok_or(Wrong::value("hertz"))?,
                    lasts("lasts_ms", asked.lasts_ms, 1000, Sound::LONGEST)?,
                )
            } else {
                // The work reads it all before it plays, and says where a mistake is.
                if tune::length(asked.tune).is_ok_and(|length| length > Sound::LONGEST) {
                    return Err(Wrong::value("tune"));
                }
                Melody::Text(Text::whole(asked.tune).ok_or(Wrong::too_long("tune"))?)
            };
            *screen = Screen::Sound(Sound::play(melody, volume));
            return Ok((Place::Sound, None));
        }
        Request::KeysFollow(asked) => {
            let lasts = lasts("longest_ms", asked.longest_ms, MINUTE, MINUTE)?;
            *screen = Screen::Keys(Keys::followed());
            (Place::Keys, lasts)
        }
        Request::DisplayTest(asked) => {
            let lasts = lasts("lasts_ms", asked.lasts_ms, 10_000, MINUTE)?;
            if asked.pattern == DisplayTestPattern::Speed {
                *screen = Screen::Speed(Speed::new());
                (Place::Speed, lasts)
            } else {
                let display = Display::asked(asked, around.options)?;
                *screen = Screen::Display(display);
                (Place::Display, lasts)
            }
        }
        Request::RadioListen(asked) => {
            let lasts = lasts("longest_ms", asked.longest_ms, MINUTE, MINUTE)?;
            if asked.radio == RadioUsed::Bluetooth {
                *screen = Screen::Bluetooth(Bluetooth::listen(asked)?);
                (Place::Bluetooth, lasts)
            } else {
                *screen = Screen::Subghz(Subghz::listen(asked)?);
                (Place::Subghz, lasts)
            }
        }
        Request::RadioSend(asked) => {
            let lasts = lasts("longest_ms", asked.longest_ms, MINUTE, MINUTE)?;
            if asked.radio == RadioUsed::Bluetooth {
                *screen = Screen::Bluetooth(Bluetooth::send(asked)?);
                (Place::Bluetooth, lasts)
            } else {
                *screen = Screen::Subghz(Subghz::send(asked)?);
                (Place::Subghz, lasts)
            }
        }
        Request::InfraredTest => {
            *screen = Screen::Pin(Pin::asked());
            return Ok((Place::Pin, None));
        }
        Request::FieldSet(asked) => {
            let lasts = lasts("longest_ms", asked.longest_ms, 5 * MINUTE, 5 * MINUTE)?;
            if asked.is_nfc {
                *screen = Screen::Nfc(Nfc::asked(around.now, lasts));
                (Place::Nfc, lasts)
            } else {
                *screen = Screen::Rfid(Rfid::asked(asked, around.now, lasts)?);
                (Place::Rfid, lasts)
            }
        }
        Request::UsbLook => {
            *screen = Screen::Usb(Usb::new(0));
            (Place::Usb, ONCE)
        }
        Request::UsbSet(asked) => {
            let lasts = lasts("lasts_ms", asked.lasts_ms, 10_000, 10 * MINUTE)?;
            *screen = Screen::Usb(Usb::asked(asked)?);
            (Place::Usb, lasts)
        }
        Request::CardFollow(asked) => {
            let lasts = lasts("longest_ms", asked.longest_ms, 10 * MINUTE, 10 * MINUTE)?;
            *screen = Screen::Card(SmartCard::new(Slot::Card { takes_over: true }));
            (Place::Card, lasts)
        }
        _ => return Err(ProblemCode::Unsupported.into()),
    };
    Ok((place, Some(limit)))
}
