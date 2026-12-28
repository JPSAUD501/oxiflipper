// SPDX-License-Identifier: GPL-3.0-only

//! All that the device says, as files to listen to. They are for whoever designs a sound, so they stay out of git. The
//! notes, their lengths and how loud they are next to each other are those of the device. How its speaker colors them is
//! not here: only that it gives little of what is low.

use std::{error::Error, f64::consts::TAU, fs, path::Path};

use oxiflipper_design::{Cue, Signal, Tone, system::ASKING};
use oxiflipper_services::glow::Comfort;

const RATE: u32 = 48_000;
/// How often the pin is looked at for one sample, so that a wave that ends within one is not rounded.
const LOOKS: u32 = 16;
/// Of silence between one sound and the next in the file with all of them.
const PAUSE: usize = RATE as usize / 2;

pub fn write(folder: &Path) -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(folder)?;
    let signals = Signal::ALL.map(|signal| (format!("{signal:?}"), signal.pattern().tones));
    let cues = Cue::ALL.map(|cue| (format!("{cue:?}"), cue.pattern().tones));
    let mut all = vec![];
    for (name, tones) in signals.into_iter().chain([("Asking".to_owned(), ASKING.tones)]).chain(cues) {
        if tones.is_empty() {
            continue;
        }
        let samples = play(tones);
        save(&folder.join(format!("{}.wav", dashed(&name))), &samples)?;
        all.extend(samples);
        all.extend([0; PAUSE]);
    }
    save(&folder.join("all.wav"), &all)?;
    println!("{}", folder.display());
    Ok(())
}

/// "CardIn" is "card-in".
fn dashed(name: &str) -> String {
    let part = |(at, letter): (usize, char)| {
        let dash = (at > 0 && letter.is_uppercase()).then_some('-');
        dash.into_iter().chain(letter.to_lowercase())
    };
    name.chars().enumerate().flat_map(part).collect()
}

/// What the pin does, as the firmware has it, at full volume.
fn play(tones: &[Tone]) -> Vec<i16> {
    /// Under this many hertz so small a speaker gives less and less. Assumed.
    const LOW: f64 = 600.0;
    const LOUDEST: f64 = 20_000.0;
    let keeps = 1.0 / (1.0 + TAU * LOW / f64::from(RATE));
    let (mut phase, mut before, mut heard) = (0.0, 0.0, 0.0);
    let mut samples = vec![];
    for tone in tones {
        for at in 0..u32::from(tone.time) * RATE / 1000 {
            let age = at * 1000 / RATE;
            let now = tone.at(age - age % Tone::STEP);
            // The part of each wave where the pin is high. At its most, that is half.
            let push = f64::from(Comfort::MOST.push_part(now.loud, u16::MAX / 2)) / f64::from(u16::MAX);
            let mut high = 0;
            for _ in 0..LOOKS {
                phase = (phase + f64::from(now.hertz) / f64::from(RATE * LOOKS)) % 1.0;
                high += u32::from(now.hertz != 0 && phase < push);
            }
            let pin = f64::from(high) / f64::from(LOOKS);
            heard = keeps * (heard + pin - before);
            before = pin;
            samples.push((heard * LOUDEST) as i16);
        }
    }
    samples
}

fn save(path: &Path, samples: &[i16]) -> Result<(), Box<dyn Error>> {
    const MONO: u16 = 1;
    const PLAIN: u16 = 1;
    const BYTES: u16 = 2;
    let length = u32::try_from(samples.len() * usize::from(BYTES))?;
    let mut file = b"RIFF".to_vec();
    file.extend((36 + length).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16u32.to_le_bytes());
    file.extend([PLAIN, MONO].map(u16::to_le_bytes).concat());
    file.extend([RATE, RATE * u32::from(BYTES)].map(u32::to_le_bytes).concat());
    file.extend([BYTES, 8 * BYTES].map(u16::to_le_bytes).concat());
    file.extend(b"data");
    file.extend(length.to_le_bytes());
    file.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
    Ok(fs::write(path, file)?)
}
