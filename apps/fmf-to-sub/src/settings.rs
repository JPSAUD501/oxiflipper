// SPDX-License-Identifier: GPL-3.0-only

//! What the recording is made for: the radio that sends it, and the keys of a FlipBoard that do.

use oxiflipper_design::Line;
use oxiflipper_files::{Data, Line as FileLine, header};
use oxiflipper_kit::{Files, Language, Over, name_of, read_lines, save_lines};
use oxiflipper_subghz::{Preset, Radio};

const FILE: &str = "settings.txt";

/// In hertz.
const FREQUENCIES: [u32; 51] = [
    300_000_000,
    302_757_000,
    303_875_000,
    303_900_000,
    304_250_000,
    307_000_000,
    307_500_000,
    307_800_000,
    309_000_000,
    310_000_000,
    312_000_000,
    312_100_000,
    313_000_000,
    313_850_000,
    314_000_000,
    314_350_000,
    314_980_000,
    315_000_000,
    318_000_000,
    330_000_000,
    345_000_000,
    348_000_000,
    387_000_000,
    390_000_000,
    418_000_000,
    430_000_000,
    431_000_000,
    431_500_000,
    433_075_000,
    433_220_000,
    433_420_000,
    433_657_070,
    433_889_000,
    433_920_000,
    434_075_000,
    434_176_948,
    434_390_000,
    434_420_000,
    434_775_000,
    438_900_000,
    440_175_000,
    464_000_000,
    779_000_000,
    868_350_000,
    868_400_000,
    868_800_000,
    868_950_000,
    906_400_000,
    915_000_000,
    925_000_000,
    928_000_000,
];
const PRESETS: [(Preset, &str); 4] =
    [(Preset::Am270, "AM270"), (Preset::Am650, "AM650"), (Preset::Fm238, "FM238"), (Preset::Fm476, "FM476")];
/// Every way to press some of the four keys of a FlipBoard. A key is a bit, and the first one is the lowest.
const COMBINATIONS: usize = 15;

/// Each is a place in its list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    frequency: usize,
    preset: usize,
    /// Which of the [`COMBINATIONS`] sends it, from 1 on, or 0 for none of them.
    combination: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Setting {
    Frequency,
    Modulation,
    Keys,
}

impl Default for Settings {
    fn default() -> Self {
        Self { frequency: 33, preset: 1, combination: 0 }
    }
}

impl Settings {
    /// What is not there, or makes no sense, is as it is at first.
    pub fn read(files: &mut dyn Files) -> Self {
        let mut settings = Self::default();
        let _ = read_lines::<128>(files, FILE, |part| {
            let Some(field) = part.field else { return Ok(()) };
            match field.key {
                "Frequency" => {
                    let frequency: u32 = field.value.numbers().one()?;
                    find(&mut settings.frequency, FREQUENCIES.iter().position(|known| *known == frequency));
                }
                "Preset" => {
                    let name = field.value.text()?;
                    find(&mut settings.preset, PRESETS.iter().position(|(preset, _)| preset.name() == name));
                }
                "FlipBoard" => {
                    let number: usize = field.value.numbers().one()?;
                    find(&mut settings.combination, Some(number).filter(|number| *number <= COMBINATIONS));
                }
                _ => {}
            }
            Ok(())
        });
        settings
    }

    /// When the card does not take them, they are only those of the next time.
    pub fn save(&self, files: &mut dyn Files) {
        let radio = self.radio();
        let lines = [
            FileLine::Field("Frequency", Data::Number(radio.frequency)),
            FileLine::Field("Preset", Data::Text(radio.preset.name())),
            FileLine::Field("FlipBoard", Data::Number(self.combination as u32)),
        ];
        let _ = save_lines(files, FILE, Over::Itself, header("Music to Sub-GHz", 1).into_iter().chain(lines));
    }

    pub fn change(&mut self, setting: Setting, goes_back: bool) {
        let (place, count) = match setting {
            Setting::Frequency => (&mut self.frequency, FREQUENCIES.len()),
            Setting::Modulation => (&mut self.preset, PRESETS.len()),
            Setting::Keys => (&mut self.combination, COMBINATIONS + 1),
        };
        *place = (*place + if goes_back { count - 1 } else { 1 }) % count;
    }

    pub fn radio(&self) -> Radio {
        Radio { frequency: FREQUENCIES[self.frequency], preset: PRESETS[self.preset].0, position: None }
    }

    pub fn megahertz(&self, language: Language) -> Line {
        let kilohertz = FREQUENCIES[self.frequency] / 1000;
        language.number(format_args!("{}.{:03}", kilohertz / 1000, kilohertz % 1000))
    }

    pub const fn modulation(&self) -> &'static str {
        PRESETS[self.preset].1
    }

    /// The name of the recording, without its ending: that of its song, or the one that the FlipBoard app looks for when
    /// keys of a FlipBoard send it.
    pub fn name(&self, song: &str) -> Line {
        if self.combination > 0 {
            return Line::from_format(format_args!("Flip{}", self.combination));
        }
        let file = name_of(song, "");
        Line::from_format(format_args!("{}", file.rsplit_once('.').map_or(file, |(name, _)| name)))
    }

    /// The keys, as `1+2+4`, when it is for any.
    pub fn keys(&self) -> Option<Line> {
        let mut keys = Line::default();
        for (key, letter) in ['1', '2', '3', '4'].into_iter().enumerate() {
            if self.combination >> key & 1 == 1 {
                let _ = keys.as_str().is_empty() || keys.push('+');
                keys.push(letter);
            }
        }
        (self.combination > 0).then_some(keys)
    }
}

fn find(place: &mut usize, found: Option<usize>) {
    *place = found.unwrap_or(*place);
}
