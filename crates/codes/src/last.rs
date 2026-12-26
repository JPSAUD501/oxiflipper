// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Data, Error, Fault, Field, Header, Kind, Line, Part, Value, header};

use crate::{Group, Protocol, Selection, Strength, is_frequency};

/// What a person chose last, which `subghz/assets/last_subghz.settings` keeps for both firmwares.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LastSettings {
    pub frequency: u32,
    /// Its place in [`Settings::presets`](crate::Settings::presets).
    pub preset: u32,
    pub analyzer_feedback: Feedback,
    /// What the frequency analyzer takes for a signal.
    pub analyzer_trigger: Strength,
    /// A file is named after its protocol, and not only after the time.
    pub are_files_named_by_protocol: bool,
    pub is_hopping: bool,
    /// It hops on where nothing is louder.
    pub hopping_threshold: Strength,
    pub hidden: Hidden,
    /// Signals that no protocol knows are kept as [`BinRaw`](crate::BinRaw).
    pub finds_bin_raw: bool,
    /// What is not louder is left out of a recording. None records everything.
    pub recording_threshold: Option<Strength>,
    pub forgets_oldest: bool,
    pub removes_repeats: bool,
    /// How fast a GPS module speaks. None when there is none.
    pub gps_speed: Option<u32>,
    pub repeater: Repeater,
    pub has_sound: bool,
    pub saves_by_itself: bool,
}

/// How the frequency analyzer says that it heard something.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Feedback {
    SoundAndVibration = 0,
    Vibration = 1,
    None = 2,
}

/// Whether each code that is heard is sent again at once, and for how long.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Repeater {
    Off = 0,
    On = 1,
    Long = 2,
    Short = 3,
}

/// The groups of protocols that a person does not want to see. It keeps those that only the other firmware has.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Hidden(u32);

/// Reads the file into [`LastSettings`].
#[derive(Debug)]
pub struct LastSettingsReader {
    header: Header<()>,
    has_header: bool,
}

const FILE: &str = "Flipper SubGhz Last Setting File";
const KINDS: &[Kind<()>] = &[Kind { name: FILE, versions: 3..=3, kind: () }];
/// The bits of upstream's `SubGhzProtocolFlag` that say which decoders listen.
const PROTOCOLS: u32 = 1 << 1;
const BIN_RAW: u32 = 1 << 10;
/// Upstream has a number for a recording without a threshold.
const EVERYTHING: Strength = Strength(-900);

impl Default for LastSettings {
    /// Those of a new Flipper.
    fn default() -> Self {
        Self {
            frequency: 433_920_000,
            preset: 1,
            analyzer_feedback: Feedback::None,
            analyzer_trigger: Strength(-930),
            are_files_named_by_protocol: false,
            is_hopping: false,
            hopping_threshold: Strength(-900),
            hidden: Hidden(0),
            finds_bin_raw: false,
            recording_threshold: None,
            forgets_oldest: false,
            removes_repeats: false,
            gps_speed: None,
            repeater: Repeater::Off,
            has_sound: false,
            saves_by_itself: false,
        }
    }
}

impl LastSettings {
    /// The whole file.
    pub fn lines(&self) -> impl Iterator<Item = Line<'static>> {
        let number = |key, number| Line::Field(key, Data::Number(number));
        let switch = |key, is_on| Line::Field(key, Data::Switch(is_on));
        let strength = |key, strength: Strength| Line::Field(key, Data::Decimal(Some(strength.decimal())));
        header(FILE, 3).into_iter().chain([
            number("Frequency", self.frequency),
            number("Preset", self.preset),
            number("FeedbackLevel", self.analyzer_feedback as u32),
            strength("FATrigger", self.analyzer_trigger),
            switch("ProtocolNames", self.are_files_named_by_protocol),
            switch("Hopping", self.is_hopping),
            number("IgnoreFilter", self.hidden.0),
            number("Filter", if self.finds_bin_raw { PROTOCOLS | BIN_RAW } else { PROTOCOLS }),
            strength("RSSI", self.recording_threshold.unwrap_or(EVERYTHING)),
            switch("DelOldSignals", self.forgets_oldest),
            number("GpsBaudrate", self.gps_speed.unwrap_or(0)),
            switch("RemoveDuplicates", self.removes_repeats),
            number("Repeater", self.repeater as u32),
            switch("Sound", self.has_sound),
            switch("Autosave", self.saves_by_itself),
            strength("HoppingThreshold", self.hopping_threshold),
        ])
    }
}

impl Hidden {
    pub const fn has(self, group: Group) -> bool {
        self.0 & 1 << group as u8 != 0
    }

    pub const fn set(self, group: Group, is_hidden: bool) -> Self {
        let bit = 1 << group as u8;
        Self(if is_hidden { self.0 | bit } else { self.0 & !bit })
    }

    /// The protocols that are left.
    pub fn selection(self) -> Selection {
        let is_seen = |protocol: &Protocol| protocol.group().is_none_or(|group| !self.has(group));
        Protocol::all().filter(is_seen).fold(Selection::NONE, Selection::with)
    }
}

impl Default for LastSettingsReader {
    fn default() -> Self {
        Self { header: Header::new(KINDS), has_header: false }
    }
}

impl LastSettingsReader {
    /// An error after the header is only about this one line, whose setting stays as it is.
    pub fn read(&mut self, part: &Part<'_>, settings: &mut LastSettings) -> Result<(), Error> {
        if !self.has_header {
            self.has_header = self.header.read(part)?.is_some();
            return Ok(());
        }
        let Some(Field { key, value }) = part.field else { return Ok(()) };
        let number = || value.numbers::<u32>().one();
        let switch = || value.switches().one();
        match key {
            "Frequency" => {
                let frequency = number()?;
                if !is_frequency(frequency) {
                    return Err(value.error(Fault::OutOfRange));
                }
                settings.frequency = frequency;
            }
            "Preset" => settings.preset = number()?,
            "FeedbackLevel" => {
                settings.analyzer_feedback = match number()? {
                    0 => Feedback::SoundAndVibration,
                    1 => Feedback::Vibration,
                    2 => Feedback::None,
                    _ => return Err(value.error(Fault::Unknown)),
                };
            }
            "FATrigger" => settings.analyzer_trigger = strength(value)?,
            "ProtocolNames" => settings.are_files_named_by_protocol = switch()?,
            "Hopping" => settings.is_hopping = switch()?,
            "IgnoreFilter" => settings.hidden = Hidden(number()?),
            "Filter" => settings.finds_bin_raw = number()? & BIN_RAW != 0,
            "RSSI" => {
                settings.recording_threshold = Some(strength(value)?).filter(|threshold| *threshold != EVERYTHING);
            }
            "DelOldSignals" => settings.forgets_oldest = switch()?,
            "GpsBaudrate" => settings.gps_speed = Some(number()?).filter(|speed| *speed != 0),
            "RemoveDuplicates" => settings.removes_repeats = switch()?,
            "Repeater" => {
                settings.repeater = match number()? {
                    0 => Repeater::Off,
                    1 => Repeater::On,
                    2 => Repeater::Long,
                    3 => Repeater::Short,
                    _ => return Err(value.error(Fault::Unknown)),
                };
            }
            "Sound" => settings.has_sound = switch()?,
            "Autosave" => settings.saves_by_itself = switch()?,
            "HoppingThreshold" => settings.hopping_threshold = strength(value)?,
            _ => {}
        }
        Ok(())
    }

    /// What is wrong with a file that ended here.
    pub const fn missing(&self) -> Option<Fault> {
        self.header.missing()
    }
}

fn strength(value: Value<'_>) -> Result<Strength, Error> {
    value.decimals().one()?.map(Strength::from_decimal).ok_or(value.error(Fault::NotNumber))
}
