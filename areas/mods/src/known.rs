// SPDX-License-Identifier: GPL-3.0-only

//! All that is known about one mod: for its own screens, and for a program that asks.

use core::fmt::Write as _;

use oxiflipper_design::{Fact, Line, Text};
use oxiflipper_ports::mods::{About, Key, Refusal, Right, Trust};
use oxiflipper_protocol::oxi::{AppGetResult, AppGetResultRight, AppGetResultRightName, AppGetResultTrust, AppRefusal};
use oxiflipper_ui::{Language, Stays, Target};

use crate::words::*;

/// Where the mods are, and where each keeps its files.
const APPS: &str = "/ext/apps";
const DATA: &str = "/ext/apps_data";

/// The most that a screen says about one.
const FACTS: usize = 10;

#[derive(Stays)]
pub(crate) struct Known {
    pub about: About,
    /// The answers as a program gets them.
    rights: [AppGetResultRight; Right::ALL.len()],
    asked: usize,
    pins: Text<24>,
}

/// What a favorite, the menu or an arrow leads to. There is always room for the path of a script.
pub(crate) fn target(key: &Key) -> Target {
    match key {
        Key::Mod(id) => Target::Mod(id.clone()),
        Key::Script(path) => Target::File(script(path)),
    }
}

pub(crate) fn script(path: &Text<64>) -> Line {
    Line::from_format(format_args!("{APPS}/{}", path.as_str()))
}

impl Known {
    pub fn new(about: About) -> Self {
        let mut known =
            Self { rights: [AppGetResultRight::default(); Right::ALL.len()], asked: 0, pins: Text::default(), about };
        for pin in known.about.wiring.pins.into_iter().filter(|pin| *pin != 0) {
            let space = if known.pins.as_str().is_empty() { "" } else { " " };
            // Six numbers of one or two digits fit.
            let _ = write!(known.pins, "{space}{pin}");
        }
        known.count_rights();
        known
    }

    fn count_rights(&mut self) {
        self.asked = 0;
        for ((right, is_allowed), told) in self.about.rights.asked().zip(&mut self.rights) {
            let name = match right {
                Right::Keyboard => AppGetResultRightName::Keyboard,
                Right::AllFiles => AppGetResultRightName::AllFiles,
                Right::Write => AppGetResultRightName::Write,
                Right::Pins => AppGetResultRightName::Pins,
                Right::Radio => AppGetResultRightName::Radio,
                Right::Card => AppGetResultRightName::Card,
                Right::Internet => AppGetResultRightName::Internet,
                Right::Accessory => AppGetResultRightName::Accessory,
                Right::Terminal => AppGetResultRightName::Terminal,
                Right::Identity => AppGetResultRightName::Identity,
            };
            *told = AppGetResultRight { name, is_allowed };
            self.asked += 1;
        }
    }

    pub fn allow(&mut self, right: Right, is_allowed: bool) {
        self.about.rights.set(right, is_allowed);
        self.count_rights();
    }

    /// The folder with its files, when it has any.
    pub fn files(&self) -> Option<Line> {
        let Key::Mod(id) = &self.about.key else { return None };
        self.about.file_bytes.map(|_| Line::from_format(format_args!("{DATA}/{}", id.as_str())))
    }

    /// The mod and what goes with it when it is deleted: "Snake, 12 KB of files".
    pub fn whole(&self, language: Language) -> Line {
        let name = self.about.name.as_str();
        let Some(bytes) = self.about.file_bytes else { return Line::of(name) };
        let size = size(bytes, language);
        match language {
            Language::English => Line::from_format(format_args!("{name}, {} of files", size.as_str())),
            Language::Portuguese => Line::from_format(format_args!("{name}, {} de arquivos", size.as_str())),
        }
    }

    /// Everything that a person can know about it. What nobody knows is left out.
    pub fn details(&self, language: Language, show: impl FnOnce(&[Fact<'_>])) {
        let about = &self.about;
        let is_mod = matches!(about.key, Key::Mod(_));
        let maker = match about.trust {
            Trust::Checked => match language {
                Language::English => Line::from_format(format_args!("{} (checked)", about.maker.as_str())),
                Language::Portuguese => Line::from_format(format_args!("{} (checado)", about.maker.as_str())),
            },
            // Whoever wrote the file can put any name there, so nobody is told one that was not checked.
            Trust::Accepted | Trust::Unknown if is_mod => Line::of(UNKNOWN.of(language)),
            Trust::Accepted | Trust::Unknown => Line::default(),
        };
        let mut takes = Line::of(size(about.bytes, language).as_str());
        if let Some(files) = about.file_bytes {
            let files = size(files, language);
            // Two sizes and three words fit.
            let _ = match language {
                Language::English => write!(takes, ", {} of files", files.as_str()),
                Language::Portuguese => write!(takes, ", {} de arquivos", files.as_str()),
            };
        }
        let mut may = Line::default();
        for (at, (right, _)) in about.rights.asked().filter(|(_, is_allowed)| *is_allowed).enumerate() {
            // All of the words fit.
            let _ = write!(may, "{}{}", if at > 0 { ", " } else { "" }, crate::words::right(right).of(language));
        }
        let may = match may.as_str() {
            "" if is_mod => ONLY_ITS_OWN.of(language),
            may => may,
        };
        let pins = wiring(&about.wiring, language);
        let facts = [
            (WHAT_FOR, about.purpose.as_str()),
            (VERSION, about.version.as_str()),
            (MADE_BY, maker.as_str()),
            (SIZE, takes.as_str()),
            (MAY_DO, may),
            (SENDS, if about.transmits { ON_A_KEY.of(language) } else { "" }),
            (PINS, pins.as_str()),
            (MADE_FOR, about.made_for.as_str()),
            (LICENSE, about.license.as_str()),
            (FILE, about.path.as_str()),
        ];
        some(facts.map(|(name, value)| (name.of(language), value)), show);
    }

    /// Why it does not open. The person can read it to somebody else, so the code is there too.
    pub fn problem(known: Option<&Self>, refusal: Refusal, language: Language, show: impl FnOnce(&[Fact<'_>])) {
        let versions = matches!(refusal, Refusal::TooOld | Refusal::TooNew | Refusal::Missing);
        let about = known.map(|known| &known.about);
        let differs = about.filter(|_| versions);
        let made_for = differs.map_or("", |about| about.made_for.as_str());
        let here = differs.map_or("", |about| about.here.as_str());
        let facts = [
            (REASON, reason(refusal).of(language)),
            (ERROR, code(refusal)),
            (FILE, about.map(|about| about.path.as_str()).unwrap_or_default()),
            (MADE_FOR, made_for),
            (THIS_ONE_HAS, here),
        ];
        some(facts.map(|(name, value)| (name.of(language), value)), show);
    }

    pub fn found(&self) -> AppGetResult<'_> {
        let about = &self.about;
        let id = match &about.key {
            Key::Mod(id) => id.as_str(),
            Key::Script(path) => path.as_str(),
        };
        AppGetResult {
            id,
            name: about.name.as_str(),
            purpose: about.purpose.as_str(),
            version: about.version.as_str(),
            maker: about.maker.as_str(),
            trust: match about.trust {
                Trust::Checked => AppGetResultTrust::Signed,
                Trust::Accepted => AppGetResultTrust::Accepted,
                Trust::Unknown => AppGetResultTrust::Unsigned,
            },
            license: about.license.as_str(),
            made_for: about.made_for.as_str(),
            path: about.path.as_str(),
            bytes: about.bytes,
            file_bytes: about.file_bytes.unwrap_or_default(),
            rights: &self.rights[..self.asked],
            pins: self.pins.as_str(),
            transmits: about.transmits,
            refusal: about.refused.map_or(AppRefusal::Runs, |refusal| match refusal {
                Refusal::Gone => AppRefusal::Gone,
                Refusal::Damaged => AppRefusal::Broken,
                Refusal::Untold => AppRefusal::NoManifest,
                Refusal::TooOld => AppRefusal::TooOld,
                Refusal::TooNew => AppRefusal::TooNew,
                Refusal::OtherFirmware => AppRefusal::OtherFirmware,
                Refusal::Missing => AppRefusal::Missing,
                Refusal::NoFiles => AppRefusal::NeedsFiles,
                Refusal::OtherDevice => AppRefusal::OtherDevice,
                Refusal::Part => AppRefusal::NotAlone,
                Refusal::TooBig => AppRefusal::TooBig,
                Refusal::Broke => AppRefusal::Stopped,
            }),
        }
    }
}

/// Shows those that have a value.
fn some<'a, const COUNT: usize>(all: [(&'a str, &'a str); COUNT], show: impl FnOnce(&[Fact<'a>])) {
    let mut facts = [const { Fact::new("", "") }; FACTS];
    let mut count = 0;
    for ((name, value), fact) in all.into_iter().filter(|(_, value)| !value.is_empty()).zip(&mut facts) {
        *fact = Fact::new(name, value);
        count += 1;
    }
    show(&facts[..count]);
}
