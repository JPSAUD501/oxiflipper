// SPDX-License-Identifier: GPL-3.0-only

//! A mod that opens, and why it did not. Whoever loads mods says how it goes, and hears what the person chose. It is of
//! the shell because a mod is no area, and can be opened from any of them.

use oxiflipper_design::{Action, Content, Details, Fact, Icon, Key, Line, Name, Picture, Scroll, Text, Touch, View};

use crate::{
    app::Change,
    own::*,
    shown::{Eye, Notice, Seen},
    words::Language,
};

/// Why a mod does not open, or is not open any more.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reason {
    NoCard,
    Gone,
    Broken,
    NoManifest,
    TooOld,
    OtherFirmware,
    TooNew,
    Missing,
    NeedsFiles,
    OtherDevice,
    NotAlone,
    TooBig,
    Stopped,
}

impl Reason {
    pub const ALL: [Self; 13] = [
        Self::NoCard,
        Self::Gone,
        Self::Broken,
        Self::NoManifest,
        Self::TooOld,
        Self::OtherFirmware,
        Self::TooNew,
        Self::Missing,
        Self::NeedsFiles,
        Self::OtherDevice,
        Self::NotAlone,
        Self::TooBig,
        Self::Stopped,
    ];

    /// The same in every version, for a program and for a report.
    pub const fn code(self) -> &'static str {
        match self {
            Self::NoCard => "no_card",
            Self::Gone => "gone",
            Self::Broken => "broken",
            Self::NoManifest => "no_manifest",
            Self::TooOld => "too_old",
            Self::OtherFirmware => "other_firmware",
            Self::TooNew => "too_new",
            Self::Missing => "missing",
            Self::NeedsFiles => "needs_files",
            Self::OtherDevice => "other_device",
            Self::NotAlone => "not_alone",
            Self::TooBig => "too_big",
            Self::Stopped => "stopped",
        }
    }

    const fn words(self) -> Own {
        match self {
            Self::NoCard => NO_CARD,
            Self::Gone => FILE_GONE,
            Self::Broken => DAMAGED,
            Self::NoManifest => NO_DESCRIPTION,
            Self::TooOld => TOO_OLD,
            Self::OtherFirmware => OTHER_FIRMWARE,
            Self::TooNew => TOO_NEW,
            Self::Missing => NEEDS_MORE,
            Self::NeedsFiles => NEEDS_FILES,
            Self::OtherDevice => OTHER_DEVICE,
            Self::NotAlone => NOT_ALONE,
            Self::TooBig => TOO_BIG,
            Self::Stopped => BROKE,
        }
    }

    /// What the person sees goes by what they can do about it, so there are fewer of these: the heading, the body, and
    /// what OK does.
    const fn seen(self) -> (Own, Own, Option<(Own, Said)>) {
        match self {
            Self::NoCard => (NO_CARD, ON_THE_CARD, None),
            Self::Gone => (MOD_GONE, INSTALL, Some((FIND, Said::Find))),
            Self::Broken | Self::NoManifest => (DOES_NOT_OPEN, INSTALL, Some((FIND, Said::Find))),
            Self::TooOld | Self::OtherFirmware => (DOES_NOT_OPEN, LOOK_FOR, Some((FIND, Said::Find))),
            Self::TooNew | Self::Missing | Self::NeedsFiles => {
                (DOES_NOT_OPEN, UPDATE_FIRST, Some((UPDATE, Said::Update)))
            }
            Self::OtherDevice | Self::NotAlone | Self::TooBig => (DOES_NOT_OPEN, NOT_MADE, None),
            Self::Stopped => (STOPPED, HAD_PROBLEM, Some((TRY_AGAIN, Said::Again))),
        }
    }
}

/// What the person chose, for whoever loads mods.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Said {
    /// Back, while it opened. Nothing of it stays.
    Stop,
    /// They saw the problem, and want nothing more.
    Closed,
    /// The mods with this name, to install another one.
    Find,
    /// The update of the firmware, which also brings back files that are missing.
    Update,
    Again,
}

/// All that is known about a mod that did not open. What is not known is empty.
#[derive(Clone, Debug)]
pub struct Problem {
    pub reason: Reason,
    pub path: Line,
    /// The version that it wants, and the one that there is, where they differ.
    pub made_for: Text<32>,
    pub this_has: Text<32>,
}

impl Problem {
    pub fn new(reason: Reason, path: Line) -> Self {
        Self { reason, path, made_for: Text::default(), this_has: Text::default() }
    }
}

#[allow(clippy::large_enum_variant, reason = "there is no heap to put the path in")]
enum Stage {
    Loading,
    Problem { problem: Problem, details: Option<Scroll> },
}

/// It is over every screen, and nothing goes on behind it.
pub(crate) struct Opening {
    name: Line,
    stage: Stage,
}

/// What a touch did.
pub(crate) enum Next {
    Stay,
    Moved,
    /// More about it opened, or went away.
    Went(Change),
    Over(Said),
}

impl Opening {
    pub const fn new(name: Line) -> Self {
        Self { name, stage: Stage::Loading }
    }

    pub fn fails(&mut self, problem: Problem) {
        self.stage = Stage::Problem { problem, details: None };
    }

    pub fn touch(&mut self, touch: Touch, is_ok: bool) -> Next {
        let is_back = matches!(touch, Touch::Press(Key::Back) | Touch::Hold(Key::Back));
        match &mut self.stage {
            Stage::Loading if is_back => Next::Over(Said::Stop),
            Stage::Loading => Next::Stay,
            Stage::Problem { details, .. } if details.is_some() && is_back => {
                *details = None;
                Next::Went(Change::Returned)
            }
            Stage::Problem { details: Some(scroll), .. } => {
                scroll.touch(touch);
                Next::Moved
            }
            Stage::Problem { .. } if is_back => Next::Over(Said::Closed),
            Stage::Problem { problem, .. } if is_ok => {
                problem.reason.seen().2.map_or(Next::Stay, |(_, said)| Next::Over(said))
            }
            Stage::Problem { details, .. } if touch == Touch::Press(Key::Down) => {
                *details = Some(Scroll::default());
                Next::Went(Change::Opened)
            }
            Stage::Problem { .. } => Next::Stay,
        }
    }

    #[inline(never)]
    pub fn show(&self, to: &mut dyn Eye, language: Language) {
        let title = Name(self.name.as_str());
        match &self.stage {
            Stage::Loading => {
                let view = View::new(title, Content::Loading(OPENING.of(language)));
                to.see("", "app.loading", Seen::View(&view));
            }
            Stage::Problem { problem, details: None } => {
                let (heading, body, does) = problem.reason.seen();
                let (picture, heading, body) = (Picture::Icon(Icon::Warning), heading.of(language), body.of(language));
                let action = does.map(|(words, _)| Action::press(words.of(language)));
                let more = Some(DETAILS.of(language));
                Notice { action, more, ..Notice::new(title, picture, heading, body) }.show("", "app.problem", to);
            }
            Stage::Problem { problem, details: Some(scroll) } => {
                let say = |words: Own| words.of(language);
                let all = [
                    Fact::new(say(REASON), say(problem.reason.words())),
                    Fact::new(say(ERROR), problem.reason.code()),
                    Fact::new(say(FILE), problem.path.as_str()),
                    Fact::new(say(MADE_FOR), problem.made_for.as_str()),
                    Fact::new(say(THIS_HAS), problem.this_has.as_str()),
                ];
                // The path is the last one that is always known.
                let known = if problem.made_for.as_str().is_empty() { 3 } else { all.len() };
                let known = if problem.path.as_str().is_empty() { 2 } else { known };
                let view = View::new(title, Content::Details(Details { facts: &all[..known], scroll }));
                to.see("", "app.problem.details", Seen::View(&view));
            }
        }
    }
}
