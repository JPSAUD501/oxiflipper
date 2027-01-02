// SPDX-License-Identifier: GPL-3.0-only

//! The frequencies and presets to choose from. A person adds their own with `subghz/assets/setting_user`.

use core::iter;

use oxiflipper_files::{Error, Fault, Field, Header, Kind, Part};

use crate::file::{number, switch};
use crate::{Name, Preset, Registers, preset};

/// Upstream's list, which is for the whole world (`subghz_setting.c`).
const STANDARD: [u32; 62] = [
    300_000_000,
    302_757_000,
    303_000_000,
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
    312_200_000,
    313_000_000,
    313_850_000,
    314_000_000,
    314_350_000,
    314_980_000,
    315_000_000,
    318_000_000,
    320_000_000,
    320_150_000,
    330_000_000,
    345_000_000,
    348_000_000,
    350_000_000,
    387_000_000,
    390_000_000,
    418_000_000,
    430_000_000,
    430_500_000,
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
    434_190_000,
    434_390_000,
    434_420_000,
    434_620_000,
    434_775_000,
    438_900_000,
    440_175_000,
    462_750_000,
    464_000_000,
    467_750_000,
    779_000_000,
    868_350_000,
    868_400_000,
    868_460_000,
    868_800_000,
    868_950_000,
    906_400_000,
    915_000_000,
    925_000_000,
    928_000_000,
];
const STANDARD_HOPPING: [u32; 4] = [315_000_000, 433_920_000, 434_420_000, 868_350_000];
const DEFAULT: u32 = 433_920_000;

/// A preset has a name and nothing more.
const NO_REGISTERS: Fault = Fault::Missing(preset::REGISTERS);

const KINDS: &[Kind<()>] = &[Kind { name: "Flipper SubGhz Setting File", versions: 1..=1, kind: () }];

/// Whether the radio of the Flipper can be tuned to it, in hertz. It says nothing about whether one may send there.
pub fn is_frequency(frequency: u32) -> bool {
    matches!(frequency, 281_000_000..=361_000_000 | 378_000_000..=481_000_000 | 749_000_000..=962_000_000)
}

/// What the radio is really tuned to when it is asked for this, in Hz: it moves in steps of 397 Hz, which are its
/// crystal of 26 MHz divided by 65,536.
pub const fn real_frequency(frequency: u32) -> u32 {
    const CRYSTAL: u64 = 26_000_000;
    let steps = ((frequency as u64) << 16) / CRYSTAL;
    ((steps * CRYSTAL) >> 16) as u32
}

/// What there is to choose from, with room for so many frequencies, frequencies to hop through, and presets of the
/// person.
#[derive(Clone, Debug)]
pub struct Settings<const FREQUENCIES: usize = 32, const PRESETS: usize = 8> {
    /// What the file said first, here and in the next one, as upstream has it.
    has_standard: Option<bool>,
    default: Option<u32>,
    frequencies: List<u32, FREQUENCIES>,
    hopping: List<u32, FREQUENCIES>,
    presets: List<(Name, Registers), PRESETS>,
}

/// Reads a `setting_user` file into [`Settings`].
#[derive(Debug)]
pub struct SettingsReader {
    header: Header<()>,
    has_header: bool,
    /// The preset that is being read, with as many of its registers as came. Anything wrong ends it.
    preset: Option<(Name, Registers)>,
}

#[derive(Clone, Debug)]
struct List<T, const MOST: usize> {
    items: [T; MOST],
    count: usize,
}

impl<T: Copy, const MOST: usize> List<T, MOST> {
    /// With this in the places where nothing is yet.
    const fn of(nothing: T) -> Self {
        Self { items: [nothing; MOST], count: 0 }
    }

    fn add(&mut self, item: T) -> Result<(), Fault> {
        *self.items.get_mut(self.count).ok_or(Fault::TooMany)? = item;
        self.count += 1;
        Ok(())
    }

    fn take_last(&mut self) -> Option<T> {
        self.count = self.count.checked_sub(1)?;
        Some(self.items[self.count])
    }

    fn all(&self) -> &[T] {
        &self.items[..self.count]
    }
}

impl<const FREQUENCIES: usize, const PRESETS: usize> Default for Settings<FREQUENCIES, PRESETS> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const FREQUENCIES: usize, const PRESETS: usize> Settings<FREQUENCIES, PRESETS> {
    /// Without a file of the person.
    pub const fn new() -> Self {
        Self {
            has_standard: None,
            default: None,
            frequencies: List::of(0),
            hopping: List::of(0),
            presets: List::of((Name::NONE, Registers::NONE)),
        }
    }

    /// In hertz, those of the person after the standard ones.
    pub fn frequencies(&self) -> impl Iterator<Item = u32> {
        let missing = self.default.filter(|default| !self.listed().any(|frequency| frequency == *default));
        self.listed().chain(missing)
    }

    /// Where a new Flipper listens. It is always one of [`frequencies`](Self::frequencies).
    pub fn default_frequency(&self) -> u32 {
        let first = || self.listed().find(|frequency| *frequency == DEFAULT).or_else(|| self.listed().next());
        self.default.or_else(first).unwrap_or(DEFAULT)
    }

    pub fn hopping(&self) -> impl Iterator<Item = u32> {
        with_standard(&STANDARD_HOPPING, self.has_standard.unwrap_or(true), self.hopping.all())
    }

    /// The presets with their names. They are numbered in files, so those of the person stay between the others, where
    /// upstream has them.
    pub fn presets(&self) -> impl Iterator<Item = (&str, Preset)> {
        const FIRST: [(&str, Preset); 4] =
            [("AM270", Preset::Am270), ("AM650", Preset::Am650), ("FM238", Preset::Fm238), ("FM476", Preset::Fm476)];
        const LAST: [(&str, &Registers); 3] =
            [("FM95", &preset::FM95), ("FM15k", &preset::FM15K), ("Pagers", &preset::PAGERS)];
        let own = self.presets.all().iter().map(|(name, registers)| (name.as_str(), registers));
        FIRST.into_iter().chain(own.chain(LAST).map(|(name, registers)| (name, Preset::Custom(*registers))))
    }

    /// Takes out the last preset of the person that was read, for whoever has no room for all of them.
    pub fn take_preset(&mut self) -> Option<(Name, Registers)> {
        self.presets.take_last()
    }

    fn listed(&self) -> impl Iterator<Item = u32> {
        with_standard(&STANDARD, self.has_standard.unwrap_or(true), self.frequencies.all())
    }
}

/// The standard ones are also there when there would be none.
fn with_standard(standard: &'static [u32], has_standard: bool, own: &[u32]) -> impl Iterator<Item = u32> {
    let standard = if has_standard || own.is_empty() { standard } else { &[] };
    iter::chain(standard, own).copied()
}

impl Default for SettingsReader {
    fn default() -> Self {
        Self { header: Header::new(KINDS), has_header: false, preset: None }
    }
}

impl SettingsReader {
    /// An error after the header is only about this one line, and the rest of the file still counts.
    pub fn read<const FREQUENCIES: usize, const PRESETS: usize>(
        &mut self,
        part: &Part<'_>,
        settings: &mut Settings<FREQUENCIES, PRESETS>,
    ) -> Result<(), Error> {
        if !self.has_header {
            self.has_header = self.header.read(part)?.is_some();
            return Ok(());
        }
        let Some(Field { key, value }) = part.field else { return Ok(()) };
        match key {
            "Add_standard_frequencies" => {
                settings.has_standard.get_or_insert(switch(value)?);
            }
            "Default_frequency" | "Frequency" | "Hopper_frequency" => {
                let frequency = number(value, u32::MAX)?;
                if !is_frequency(frequency) {
                    return Err(value.error(Fault::OutOfRange));
                }
                match key {
                    "Frequency" => settings.frequencies.add(frequency),
                    "Hopper_frequency" => settings.hopping.add(frequency),
                    _ => {
                        settings.default.get_or_insert(frequency);
                        Ok(())
                    }
                }
                .map_err(|fault| value.error(fault))?;
            }
            "Custom_preset_name" => {
                let before = self.preset.take();
                let name = Name::new(value.text()?).ok_or(value.error(Fault::TooLong))?;
                self.preset = Some((name, Registers::NONE));
                if before.is_some() {
                    return Err(value.error(NO_REGISTERS));
                }
            }
            preset::REGISTERS => {
                let Some((name, mut registers)) = self.preset.take() else {
                    // What is not the first part is the rest of a line that was wrong before.
                    return if part.is_first { Err(value.error(Fault::Missing("Custom_preset_name"))) } else { Ok(()) };
                };
                registers.collect(part, value)?;
                if part.is_last {
                    let added = registers.check().and_then(|()| settings.presets.add((name, registers)));
                    added.map_err(|fault| value.error(fault))?;
                } else {
                    self.preset = Some((name, registers));
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// What is wrong with a file that ended here.
    pub const fn missing(&self) -> Option<Fault> {
        match self.header.missing() {
            None if self.preset.is_some() => Some(NO_REGISTERS),
            missing => missing,
        }
    }
}
