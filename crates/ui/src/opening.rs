// SPDX-License-Identifier: GPL-3.0-only

//! A mod that opens, and why it did not. Whoever loads mods says how it goes, and hears what the person chose. It is of
//! the shell because a mod is no area, and can be opened from any of them.

use oxiflipper_design::{
    Action, Content, Details, Fact, Icon, Key, Line, Message, Name, Picture, Scroll, Text, Touch, View,
};

use crate::{
    app::Change,
    shown::{Eye, Seen},
    words::{Both, Language, card, common},
};

const FIND: Both = Both("Find", "Procurar");
const UPDATE: Both = Both("Update", "Atualizar");
const GONE: Both = Both("It is not there any more", "Não está mais lá");
const INSTALL: Both = Both("Install it again", "Instale de novo");
const DOES_NOT_OPEN: Both = Both("It does not open", "Não abre");
const LOOK_FOR: Both = Both("Look for a new one in Mods", "Procure um novo em Mods");
const UPDATE_FIRST: Both = Both("Update Oxiflipper first", "Atualize o Oxiflipper antes");
const NOT_MADE: Both = Both("It was not made to open here", "Não foi feito para abrir aqui");
const STOPPED: Both = Both("Stopped", "Parado");
const HAD_PROBLEM: Both = Both("It had a problem", "Teve um problema");
const ON_THE_CARD: Both = Both("It is on the card. Put it in", "Ele fica no cartão. Coloque-o");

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

    const fn words(self) -> Both {
        match self {
            Self::NoCard => card::MISSING,
            Self::Gone => Both("Its file is gone", "O arquivo sumiu"),
            Self::Broken => Both("Damaged", "Com defeito"),
            Self::NoManifest => Both("No description", "Sem descrição"),
            Self::TooOld => Both("Too old", "Antigo demais"),
            Self::OtherFirmware => Both("Another firmware", "Outro firmware"),
            Self::TooNew => Both("Too new", "Novo demais"),
            Self::Missing => Both("Needs what is not here", "Pede o que não há"),
            Self::NeedsFiles => Both("Its files are missing", "Faltam arquivos dele"),
            Self::OtherDevice => Both("For another device", "Para outro aparelho"),
            Self::NotAlone => Both("A part of another mod", "Parte de outro mod"),
            Self::TooBig => Both("Not enough memory", "Falta memória"),
            Self::Stopped => Both("It broke", "Deu erro"),
        }
    }

    /// What the person sees goes by what they can do about it, so there are fewer of these: the heading, the body, and
    /// what OK does.
    const fn seen(self) -> (Both, Both, Option<(Both, Said)>) {
        match self {
            Self::NoCard => (card::MISSING, ON_THE_CARD, None),
            Self::Gone => (GONE, INSTALL, Some((FIND, Said::Find))),
            Self::Broken | Self::NoManifest => (DOES_NOT_OPEN, INSTALL, Some((FIND, Said::Find))),
            Self::TooOld | Self::OtherFirmware => (DOES_NOT_OPEN, LOOK_FOR, Some((FIND, Said::Find))),
            Self::TooNew | Self::Missing | Self::NeedsFiles => {
                (DOES_NOT_OPEN, UPDATE_FIRST, Some((UPDATE, Said::Update)))
            }
            Self::OtherDevice | Self::NotAlone | Self::TooBig => (DOES_NOT_OPEN, NOT_MADE, None),
            Self::Stopped => (STOPPED, HAD_PROBLEM, Some((common::TRY_AGAIN, Said::Again))),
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
        let mut see = |name, view: View<'_>| to.see("", name, Seen::View(&view));
        match &self.stage {
            Stage::Loading => see("app.loading", View::new(title, Content::Loading(common::OPENING.of(language)))),
            Stage::Problem { problem, details: None } => {
                let (heading, body, does) = problem.reason.seen();
                let (heading, body) = (heading.of(language), body.of(language));
                let picture = Picture::Icon(Icon::Warning);
                let message = Content::Message(Message { picture, heading, body, progress: None });
                let action = does.map(|(words, _)| Action::press(words.of(language)));
                let more = Some(common::DETAILS.of(language));
                see("app.problem", View { action, more, ..View::new(title, message) });
            }
            Stage::Problem { problem, details: Some(scroll) } => {
                let say = |words: Both| words.of(language);
                let all = [
                    Fact::new(say(Both("Reason", "Motivo")), say(problem.reason.words())),
                    Fact::new(say(Both("Error", "Erro")), problem.reason.code()),
                    Fact::new(say(Both("File", "Arquivo")), problem.path.as_str()),
                    Fact::new(say(Both("Made for", "Feito para")), problem.made_for.as_str()),
                    Fact::new(say(Both("This one has", "Este tem")), problem.this_has.as_str()),
                ];
                // The path is the last one that is always known.
                let known = if problem.made_for.as_str().is_empty() { 3 } else { all.len() };
                let known = if problem.path.as_str().is_empty() { 2 } else { known };
                see(
                    "app.problem.details",
                    View::new(title, Content::Details(Details { facts: &all[..known], scroll })),
                );
            }
        }
    }
}
