// SPDX-License-Identifier: GPL-3.0-only

//! The packages that are on the card, as the screens need them.

use oxiflipper_design::Text;
use oxiflipper_ui::{Language, Stays};
use oxiflipper_update::Reason;

/// Where a file is on the card, from its root: "update/oxiflipper-1.3.0/update.fuf". It is as long as a program can name
/// it, without the "/ext/" before it.
pub type Place = Text<96>;

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Package {
    /// Of its description.
    pub place: Place,
    /// As a person knows it: "Oxiflipper 1.3.0". It is the name of its folder when it does not say it.
    pub name: Text<40>,
    /// A language that it says what is new in, in a file beside the description.
    pub news: Option<Language>,
    pub radio: RadioStack,
    /// It expects other option bytes than those of the chip. They stay as they are.
    pub has_other_options: bool,
    /// What is wrong with its description, or that it is for another model.
    pub wrong: Option<Reason>,
}

/// What becomes of the radio stack. Nothing here writes one, so the one that is there stays, whichever it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum RadioStack {
    /// The package has none, or the one that is there.
    AsItIs,
    /// The package has another one, and the rest of it goes without. A firmware that knows neither starts all the same,
    /// and only has no Bluetooth (**Read** in upstream's `furi_hal_bt.c`, which writes that to its log and goes on).
    Stays {
        /// None when the second core did not say it.
        there: Option<[u8; 6]>,
        brings: [u8; 6],
    },
}

/// The number of a version of ours.
pub type Version = [u16; 3];

impl Package {
    /// The path of its folder on the card, or nothing at the root.
    pub fn folder(&self) -> &str {
        self.place.as_str().rsplit_once('/').map_or("", |(folder, _)| folder)
    }

    /// Which version of ours it is. None for another firmware.
    pub fn version(&self) -> Option<Version> {
        version_of(self.name.as_str())
    }
}

const OURS: &str = "Oxiflipper";

/// The version of ours in the name of a package. None for another firmware.
pub fn version_of(name: &str) -> Option<Version> {
    version(name.strip_prefix(OURS)?.trim_start())
}

/// The first three numbers of "1.3.0-beta".
pub fn version(text: &str) -> Option<Version> {
    let text = text.split(['-', '+', ' ']).next()?;
    let mut numbers = [0; 3];
    for (at, part) in text.split('.').enumerate() {
        *numbers.get_mut(at)? = part.parse().ok()?;
    }
    Some(numbers)
}

/// The name of the file that says what is new.
pub const fn news_in(language: Language) -> &'static str {
    match language {
        Language::English => "news.en.txt",
        Language::Portuguese => "news.pt.txt",
    }
}

/// What a package says about itself, as a person knows it. Momentum calls itself "mntm-012" there.
pub fn called(info: &str) -> Text<40> {
    match info.strip_prefix("mntm-") {
        Some(rest) => Text::from_format(format_args!("Momentum {}", rest.trim_start_matches('0'))),
        None => Text::of(info),
    }
}

/// The newest ones that were found, those of ours before others.
#[derive(Clone, Debug, Stays)]
pub struct Packages {
    each: [Option<Package>; Self::MOST],
    /// There were more.
    pub is_cut: bool,
}

impl Default for Packages {
    fn default() -> Self {
        Self { each: [const { None }; Self::MOST], is_cut: false }
    }
}

impl Packages {
    /// More than anybody keeps on a card. The oldest ones are left out.
    pub const MOST: usize = 8;

    pub fn push(&mut self, package: Package) {
        let version = package.version();
        let is_before = |there: &Package| match (version, there.version()) {
            (None, None) => package.name.as_str() > there.name.as_str(),
            (version, there) => version > there,
        };
        let place = self.each.iter().position(|there| there.as_ref().is_none_or(is_before));
        let Some(place) = place else {
            self.is_cut = true;
            return;
        };
        self.is_cut |= self.each[Self::MOST - 1].is_some();
        self.each[place..].rotate_right(1);
        self.each[place] = Some(package);
    }

    pub fn iter(&self) -> impl Iterator<Item = &Package> {
        self.each.iter().flatten()
    }

    pub fn count(&self) -> usize {
        self.iter().count()
    }

    pub fn get(&self, at: usize) -> Option<&Package> {
        self.each.get(at)?.as_ref()
    }

    /// The newest one of ours that can be installed.
    pub fn newest(&self) -> Option<&Package> {
        self.iter().find(|package| package.wrong.is_none() && package.version().is_some())
    }

    /// The one with this version of ours.
    pub fn of(&self, version: Version) -> Option<&Package> {
        self.iter().find(|package| package.version() == Some(version))
    }
}
