// SPDX-License-Identifier: GPL-3.0-only

//! Gives what comes as it comes, for a command that prints it. Nothing of it is kept, neither in memory nor on the card.

use oxiflipper_app::Tell;
use oxiflipper_files::Place;
use oxiflipper_ports::codes::{BinRaw, Cipher, Code, Codes, Player, Radio as Tuned, SILENCE, Selection, Signal};
use oxiflipper_ports::{Clock, Files, Radio};
use oxiflipper_signal::{Level, Pulse, Source as _};
use oxiflipper_storage::Stamp;

use super::air::{News, OnCard, There, tune};
use super::{Trouble, card, place, read, secret};
use crate::{Burst, Found, Gives, Hearing, Kind, Meaning, Opened, Setting, Stream};

#[allow(clippy::too_many_arguments, reason = "each is lent for itself, as in `send_file`")]
pub async fn follow(
    from: &Stream,
    gives: Gives,
    files: &mut Files<'_>,
    clock: &dyn Clock,
    radio: &mut dyn Radio,
    cipher: &mut dyn Cipher,
    codes: &mut dyn Codes,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    match from {
        Stream::Air(setting) => air(setting, gives, files, clock, radio, cipher, codes, tell).await,
        Stream::File(path) => file(path.as_str(), gives, files, cipher, codes, tell).await,
    }
}

#[allow(clippy::too_many_arguments, reason = "each is lent for itself, as in `send_file`")]
async fn air(
    setting: &Setting,
    gives: Gives,
    files: &mut Files<'_>,
    clock: &dyn Clock,
    radio: &mut dyn Radio,
    cipher: &mut dyn Cipher,
    codes: &mut dyn Codes,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let frequency = setting.frequency;
    let preset = card::preset_of(&setting.modulation, files).await?;
    let used = tune(radio, setting, &preset, frequency)?;
    let tuned = Tuned { frequency, preset, position: None };
    let mut hearing = Hearing::new(codes, Selection::ALL);
    let mut there = There::new(radio, clock, used);
    loop {
        match (there.news().await, gives) {
            (News::Pulses(count), Gives::Codes) => {
                for pulse in &there.pulses[..count] {
                    if let Some(code) = hearing.hear(codes, *pulse, clock.now()) {
                        give(code, &tuned, clock.date(), files, cipher, codes, tell).await;
                    }
                }
            }
            (News::Silence, Gives::Codes) => {
                if let Some(code) = hearing.silence(codes, clock.now()) {
                    give(code, &tuned, clock.date(), files, cipher, codes, tell).await;
                }
            }
            (News::Pulses(count), Gives::Pulses) => {
                tell.fact(Found::Pulses(Burst::of(&there.pulses[..count]))).await;
            }
            (News::Loud(strength), Gives::Strength) => tell.fact(Found::Louder { strength, tenths: 0 }).await,
            (News::Lost, Gives::Codes | Gives::Pulses) => {
                hearing.reset(codes);
                tell.fact(Found::Lost).await;
            }
            (News::Gone, _) => return Err(there.gone.into()),
            (News::Pulses(_) | News::Silence | News::Loud(_) | News::Lost, _) => {}
        }
    }
}

/// A recording as if it came now. First it says that there is one, of which nobody knows yet how long it is.
async fn file(
    path: &str,
    gives: Gives,
    files: &mut Files<'_>,
    cipher: &mut dyn Cipher,
    codes: &mut dyn Codes,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let when = files.stat(place(path)?).await?.modified;
    let (tuned, from, mut file) = open(files, path).await?;
    tell.fact(Found::Opened(Opened::new(&tuned, Kind::Recording { milliseconds: 0, pulses: 0 }, when))).await;

    let mut hearing = Hearing::new(codes, Selection::ALL);
    let mut player = Player::new(OnCard { files, file: &mut file, at: from.offset.into(), tell }, from);
    let mut pulses = [Pulse::low(0); 32];
    // In microseconds.
    let mut at = 0;
    loop {
        let count = player.fill(&mut pulses).await?;
        match gives {
            Gives::Codes => {
                for pulse in &pulses[..count] {
                    // As the ear of the radio says it, or the end of a press would count as another one.
                    let is_silent = pulse.level() == Level::Low && pulse.length() >= SILENCE;
                    let last = if is_silent { hearing.silence(codes, at / 1_000) } else { None };
                    if let Some(code) = last.or(hearing.hear(codes, *pulse, at / 1_000)) {
                        give(code, &tuned, when, player.recording_mut().files, cipher, codes, tell).await;
                    }
                    at += u64::from(pulse.length());
                }
                if count == 0
                    && let Some(code) = hearing.silence(codes, at / 1_000)
                {
                    give(code, &tuned, when, player.recording_mut().files, cipher, codes, tell).await;
                }
            }
            Gives::Pulses if count > 0 => tell.fact(Found::Pulses(Burst::of(&pulses[..count]))).await,
            // A file does not say how loud it was.
            Gives::Pulses | Gives::Strength => {}
        }
        if count == 0 {
            return Ok(());
        }
    }
}

/// Apart, so that the memory for the bits of an unknown signal is free again after it.
async fn open(files: &mut Files<'_>, path: &str) -> Result<(Tuned, Place, oxiflipper_storage::File), Trouble> {
    let mut bits = BinRaw::EMPTY;
    let (saved, file) = read(files, place(path)?, &mut bits).await?;
    match saved.signal {
        Signal::Raw(from) => Ok((saved.radio, from, file)),
        Signal::Code(_) | Signal::BinRaw => Err(Trouble::Invalid),
    }
}

async fn give(
    code: Code,
    tuned: &Tuned,
    when: Stamp,
    files: &mut Files<'_>,
    cipher: &mut dyn Cipher,
    codes: &dyn Codes,
    tell: &Tell<'_, Found>,
) {
    let (code, secret) = secret(files, cipher, codes, code).await;
    let means = Meaning::read(codes, &code, &secret);
    tell.fact(Found::Opened(Opened::new(tuned, Kind::Code { code, means, mode: 0 }, when))).await;
}
