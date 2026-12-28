// SPDX-License-Identifier: GPL-3.0-only

//! What the screens keep of what was found: the names of the themes, and the files that were left out.

use core::fmt::Write as _;
use oxiflipper_ui::Stays;

use oxiflipper_design::Text;
use oxiflipper_protocol::oxi::{LookCheckResult, LookCheckResultLeft, LookThemesResult, LookThemesResultTheme};
use oxiflipper_theme::{Summary, ThemeName};

use crate::{Found, Why};

/// The themes on the card, in the order of the alphabet.
#[derive(Stays)]
pub struct Themes {
    names: [u8; Self::NAMES],
    used: usize,
    all: [Theme; Self::MOST],
    count: usize,
    is_cut: bool,
}

#[derive(Clone, Copy, Stays)]
struct Theme {
    start: u16,
    length: u8,
    /// How many letters, icons and animations it has, once that is known.
    parts: Option<[u8; 3]>,
}

impl Themes {
    /// How many themes there is room for, and how many bytes for all their names.
    const MOST: usize = 100;
    const NAMES: usize = 1800;

    pub const fn new() -> Self {
        let nothing = Theme { start: 0, length: 0, parts: None };
        Self { names: [0; Self::NAMES], used: 0, all: [nothing; Self::MOST], count: 0, is_cut: false }
    }

    pub const fn count(&self) -> usize {
        self.count
    }

    /// There are more on the card than there is room for.
    pub const fn is_cut(&self) -> bool {
        self.is_cut
    }

    pub fn get(&self, at: usize) -> Option<&str> {
        self.all[..self.count].get(at).map(|theme| self.name(theme))
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        (0..self.count).find(|at| self.get(*at) == Some(name))
    }

    fn name(&self, theme: &Theme) -> &str {
        let name = &self.names[theme.start.into()..][..theme.length.into()];
        str::from_utf8(name).unwrap_or_default()
    }

    pub fn push(&mut self, name: &str, prepared: Option<Summary>) {
        let is_after = |at: &usize| self.get(*at).is_some_and(|other| oxiflipper_packs::order(name, other).is_lt());
        let at = (0..self.count).find(is_after).unwrap_or(self.count);
        let end = self.used + name.len();
        let Some(room) = self.names.get_mut(self.used..end).filter(|_| self.count < Self::MOST) else {
            self.is_cut = true;
            return;
        };
        room.copy_from_slice(name.as_bytes());
        self.all[at..=self.count].rotate_right(1);
        let parts = prepared.map(|summary| [summary.letters, summary.icons, summary.animations]);
        self.all[at] = Theme { start: self.used as u16, length: name.len() as u8, parts };
        (self.used, self.count) = (end, self.count + 1);
    }
}

/// The part of the [`Themes`] that a program asked for, as it goes out.
#[derive(Stays)]
pub struct Page {
    /// Only what comes after this name.
    after: ThemeName,
    names: Text<{ Self::NAMES }>,
    all: [LookThemesResultTheme; Self::MOST],
    count: usize,
    has_more: bool,
}

impl Page {
    const MOST: usize = 8;
    /// The longest names, and the end of each line.
    const NAMES: usize = Self::MOST * (oxiflipper_packs::LONGEST_PACK_NAME + 1);

    pub fn new(after: ThemeName) -> Self {
        let all = [LookThemesResultTheme::default(); Self::MOST];
        Self { after, names: Text::default(), all, count: 0, has_more: false }
    }

    /// The same question, with no answer yet.
    pub fn again(self) -> Self {
        Self::new(self.after)
    }

    pub fn fill(&mut self, themes: &Themes, in_use: &str) {
        let after = self.after.clone();
        let is_after = |name: &str| after.as_str().is_empty() || oxiflipper_packs::order(name, after.as_str()).is_gt();
        for theme in &themes.all[..themes.count] {
            let name = themes.name(theme);
            if !is_after(name) {
                continue;
            }
            let Some(place) = self.all.get_mut(self.count) else {
                self.has_more = true;
                return;
            };
            let [letters, icons, animations] = theme.parts.unwrap_or_default().map(u32::from);
            let (is_in_use, is_prepared) = (name == in_use, theme.parts.is_some());
            *place = LookThemesResultTheme { is_in_use, is_prepared, letters, icons, animations };
            let _ = writeln!(self.names, "{name}");
            self.count += 1;
        }
    }

    pub fn as_message(&self) -> LookThemesResult<'_> {
        LookThemesResult { names: self.names.as_str(), themes: &self.all[..self.count], has_more: self.has_more }
    }
}

/// The files of a theme that were left out, and why: as many as there is room for.
#[derive(Stays)]
pub struct Parts {
    /// One on each line.
    files: Text<{ Self::FILES }>,
    why: [Why; Self::MOST],
    count: usize,
}

impl Parts {
    pub const MOST: usize = 24;
    const FILES: usize = 1200;
    /// How many a program gets.
    pub const TOLD: usize = 8;

    pub fn new() -> Self {
        Self { files: Text::default(), why: [Why::Damaged; Self::MOST], count: 0 }
    }

    pub const fn count(&self) -> usize {
        self.count
    }

    pub fn push(&mut self, file: &str, why: Why) {
        let has_room = Self::FILES - self.files.as_str().len() > file.len();
        let Some(place) = self.why.get_mut(self.count).filter(|_| has_room) else { return };
        *place = why;
        self.count += 1;
        let _ = writeln!(self.files, "{file}");
    }

    pub fn all(&self) -> impl Iterator<Item = (&str, Why)> {
        self.files.as_str().lines().zip(self.why)
    }

    /// The reasons of the first ones, for [`Parts::as_message`].
    pub fn told(&self) -> [LookCheckResultLeft; Self::TOLD] {
        core::array::from_fn(|at| LookCheckResultLeft { why: self.why[at].into() })
    }

    pub fn as_message<'a>(&'a self, summary: Summary, told: &'a [LookCheckResultLeft]) -> LookCheckResult<'a> {
        let count = self.count.min(Self::TOLD).min(told.len());
        let files = self.files.as_str();
        let end = files.match_indices('\n').nth(count.saturating_sub(1)).map_or(0, |(at, _)| at + 1);
        LookCheckResult {
            files: &files[..end],
            left: &told[..count],
            left_out: summary.left_out.into(),
            unused: summary.unused.into(),
            letters: summary.letters.into(),
            icons: summary.icons.into(),
            animations: summary.animations.into(),
        }
    }
}

/// So that what a program gets always fits: eight files, each with the end of its line.
const _: () = assert!(Parts::TOLD * (Found::PATH + 1) <= 640 && Page::NAMES <= 520);
