// SPDX-License-Identifier: GPL-3.0-only

//! What does not work, why, and what the person can do about it.

use oxiflipper_design::{Action, Content, Icon, Line, Message, Name, Page, Picture, View};
use oxiflipper_ports::Barred;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Both, CardTrouble, Change, Shown, Sight, Stays, Step, Title, Words, words::common};

use crate::{About, Fault, FromCard, Lists, Options, Place, Screen, Sheet, Subghz, What, Wrong, words};

const ONLY_LISTENING: Both = Both("Only listening here", "Aqui só dá para ouvir");
const NOT_IN_REGION: Both = Both("Not allowed in your region", "Proibido na sua região");
const TOO_FAR: Both = Both("Too far for the usual limits", "Fora dos limites normais");
const NO_REGION: Both = Both("Region not set", "Região não definida");
const CHOOSE_IT: Both = Both("Choose it to send", "Escolha para enviar");
const CANNOT_REACH: Both = Both("This radio cannot reach it", "Este rádio não alcança");
const TIME_IS_UP: Both = Both("Time is up", "Tempo esgotado");
const NOT_A_RADIO_FILE: Both = Both("Not a radio file", "Não é arquivo de rádio");
const NOT_A_REMOTE: Both = Both("It is not a remote", "Não é um controle");
const NEWER: Both = Both("Made by a newer version", "De uma versão mais nova");
const MISSING: Both = Both("missing", "faltando");
const WRONG: Both = Both("not right", "errado");
const LINE: Both = Both("Line", "Linha");
const NO_MODULATION: Both = Both("Its modulation is gone", "A modulação não existe");
const BAD_MODULATION: Both = Both("Its modulation is not right", "A modulação está errada");
const IS_BUSY: Both = Both("The radio is busy", "O rádio está ocupado");
const IN_USE: Both = Both("Something else uses it", "Outra coisa está usando");
const NOT_YET: Both = Both("Not in this version yet", "Ainda não nesta versão");

/// Why a work failed, when the code alone does not say it.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub(crate) enum Why {
    Barred(Barred),
    NoModule,
    NoRadio,
    BadModulation,
    NoModulation,
    Fault(Fault),
}

/// Something that did not work, in words.
#[derive(Clone, Debug, Stays)]
pub(crate) struct Problem {
    heading: Words,
    why: Words,
    /// The screen whose work OK does again.
    again: Option<Screen>,
}

impl Problem {
    pub fn nothing() -> Self {
        Self::new(words::NOTHING, words::NOTHING)
    }

    pub fn new(heading: Both, why: Both) -> Self {
        Self { heading: heading.into(), why: why.into(), again: None }
    }

    pub fn again(self, screen: Screen) -> Self {
        Self { again: Some(screen), ..self }
    }

    /// The radio did not begin, or somebody else has it now.
    pub fn radio(why: Option<&Why>, code: ProblemCode) -> Self {
        match why {
            Some(Why::NoModule) => Self::new(words::DID_NOT_START, words::NO_MODULE),
            Some(Why::NoModulation) => Self::new(words::DID_NOT_START, NO_MODULATION),
            Some(Why::BadModulation) => Self::new(words::DID_NOT_START, BAD_MODULATION),
            Some(Why::Barred(Barred::OutOfReach)) => Self::new(words::OUT_OF_REACH, CANNOT_REACH),
            None if code == ProblemCode::Busy => Self::new(IS_BUSY, IN_USE),
            _ => Self::new(words::DID_NOT_START, words::OFF_AND_ON),
        }
    }

    /// It did not send.
    pub fn sending(why: Option<&Why>, code: ProblemCode) -> Self {
        match why {
            Some(Why::NoModule) => Self::new(words::NOT_SENT, words::NO_MODULE),
            Some(Why::NoRadio) => Self::new(words::NOT_SENT, words::DID_NOT_START),
            // Such as a weather sensor.
            Some(Why::Fault(Fault { wrong: Wrong::OtherFile, .. })) => Self::new(words::NOT_SENT, NOT_A_REMOTE),
            Some(Why::BadModulation) => Self::new(words::NOT_SENT, BAD_MODULATION),
            _ if code == ProblemCode::Unsupported => Self::new(words::NOT_SENT, words::NO_KEYS),
            None if code == ProblemCode::Busy => Self::new(words::NOT_SENT, IN_USE),
            None if code == ProblemCode::Invalid => Self::new(words::NOT_SENT, words::NUMBERS_WRONG),
            _ => Self::file(words::NOT_SENT, code),
        }
    }

    /// No remote can be as a program wants it.
    pub fn making(heading: Both, why: Option<&Why>, code: ProblemCode) -> Self {
        match (why, code) {
            (None, ProblemCode::Invalid) => Self::new(heading, words::NUMBERS_WRONG),
            (None, ProblemCode::Unsupported) => Self::new(heading, words::NO_KEYS),
            _ => Self::file(heading, code),
        }
    }

    /// Something about a file. What is about the card itself, [`Subghz::card_trouble`] says.
    pub fn file(heading: Both, code: ProblemCode) -> Self {
        let why = match code {
            ProblemCode::NotFound => words::GONE,
            ProblemCode::Exists => words::NAME_TAKEN,
            ProblemCode::Damaged => words::DAMAGED,
            ProblemCode::Unsupported => words::UNKNOWN_TYPE,
            _ => words::NOTHING,
        };
        Self::new(heading, why)
    }

    /// Another area was to do it.
    pub fn other(code: ProblemCode) -> Self {
        let why = match code {
            ProblemCode::TooManyOpen => common::TOO_MANY,
            ProblemCode::NotFound => NOT_YET,
            _ => words::NOTHING,
        };
        Self::new(words::NOTHING_CHANGED, why)
    }
}

impl Subghz {
    /// What says that the card is in the way, when that is why something failed. The screen stays under it.
    pub(crate) fn card_trouble(&self, code: ProblemCode) -> Option<Step> {
        let trouble = CardTrouble::of(code)?;
        let is_file = self.way.back().find_map(|place| place.screen.about()) == Some(About::File);
        Some(Step::Card(if is_file { trouble.titled(Title::Theirs(self.title())) } else { trouble }))
    }

    /// Says so over the screen where it happened, to which Back goes.
    pub(crate) fn fail(&mut self, problem: Problem) -> Step {
        self.problem = problem;
        self.go(Screen::Problem)
    }

    /// The same, when that screen has nothing to show without it.
    pub(crate) fn fail_instead(&mut self, problem: Problem) -> Step {
        self.problem = problem;
        self.way.replace(Screen::Problem);
        Change::Opened.into()
    }

    pub(crate) fn did_not_open(&mut self, what: &What, code: ProblemCode) -> Step {
        if let Some(step) = self.card_trouble(code) {
            return step;
        }
        let is_file = matches!(what, What::File(_));
        self.problem = Problem::file(words::DOES_NOT_OPEN, code);
        if let (Some(Why::Fault(fault)), true) = (&self.why, is_file) {
            self.problem.why = match fault.wrong {
                Wrong::OtherFile => NOT_A_RADIO_FILE,
                Wrong::Newer => NEWER,
                Wrong::Missing => words::DAMAGED,
                Wrong::Unknown => words::UNKNOWN_TYPE,
                Wrong::Value => words::NUMBERS_WRONG,
            }
            .into();
        }
        self.way.replace(Screen::Broken);
        Change::Opened.into()
    }

    /// Nobody does the work that this screen still wants. It has to want something else now.
    pub(crate) fn give_up(&mut self) -> Step {
        match self.screen() {
            Screen::Signals => self.waiting.is_read = true,
            Screen::Listen { .. } => {
                self.from_card = FromCard::No;
                return self.leave();
            }
            Screen::Folder if self.sheet.folder().is_none() => self.end_list(),
            Screen::Names(About::New) if !self.has_numbers() => return self.leave(),
            Screen::Names(_) if self.taken().is_none() => self.set_taken(0),
            Screen::Region | Screen::Bands if self.sheet.region().is_none() => self.sheet = Sheet::NO_REGION,
            Screen::Lists | Screen::Own(_) | Screen::Frequency(_) | Screen::AllFrequencies(_)
                if self.sheet.lists().is_none() =>
            {
                self.sheet.set_lists(Lists::NONE);
            }
            _ if self.is_old && self.facts().is_some() => self.is_old = false,
            // The screens under this one about the same thing would want to read it too.
            _ if self.about().is_some() => return self.leave_thing(),
            _ => return self.leave(),
        }
        Change::Returned.into()
    }

    pub(crate) fn press_trouble(&mut self) -> Step {
        match self.screen() {
            Screen::Refused if self.can_change_region() => {
                *self.way.top_mut() = Place::new(Screen::Region);
                Change::Opened.into()
            }
            Screen::Broken if matches!(self.why, Some(Why::Fault(_))) => self.go(Screen::Fault),
            Screen::Problem => match self.problem.again {
                Some(screen) => {
                    self.way.replace(screen);
                    Change::Opened.into()
                }
                None => Change::Stay.into(),
            },
            _ => Change::Stay.into(),
        }
    }

    /// Whether anything in the page of the region makes it send.
    fn can_change_region(&self) -> bool {
        !matches!(self.why, Some(Why::Barred(Barred::OutOfReach)))
    }

    /// What the screens under this one are about.
    fn title_under(&self, sight: &Sight<'_, Options>) -> Option<Line> {
        let about = self.way.back().find_map(|place| place.screen.about())?;
        Some(self.title_of(about, sight))
    }

    pub(crate) fn show_trouble(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let screen = self.screen();
        // Broken took the place of the file it is about.
        let title = if let Screen::Broken | Screen::Fault = screen {
            Some(if self.path.as_str().is_empty() { Line::of(sight.say(words::RECORDING)) } else { self.title() })
        } else {
            // A program asked for a file, and no screen is under this.
            let has_none = self.way.back().nth(1).is_none() && !self.path.as_str().is_empty();
            self.title_under(sight).or_else(|| has_none.then(|| self.title()))
        };
        if let (Screen::Fault, Some(Why::Fault(fault))) = (screen, &self.why) {
            let wrong = sight.say(if fault.wrong == Wrong::Missing { MISSING } else { WRONG });
            let (line, field) = (fault.line, fault.field.as_str());
            let text = match field {
                "" => Line::from_format(format_args!("{} {line}: {wrong}", sight.say(LINE))),
                _ => Line::from_format(format_args!("{} {line}, {field}: {wrong}", sight.say(LINE))),
            };
            let title = title.unwrap_or_default();
            let page = Page::new(text.as_str(), &self.scroll);
            return to.view("fault", &View::new(Name(title.as_str()), Content::Page(page)));
        }
        let language = sight.language();
        let minutes;
        let (name, icon, heading, why, action) = match screen {
            Screen::Refused => {
                let (heading, why) = match self.why {
                    Some(Why::Barred(Barred::Usual)) => (ONLY_LISTENING, sight.say(TOO_FAR)),
                    Some(Why::Barred(Barred::NoRegion)) => (NO_REGION, sight.say(CHOOSE_IT)),
                    Some(Why::Barred(Barred::OutOfReach)) => (words::OUT_OF_REACH, sight.say(CANNOT_REACH)),
                    Some(Why::Barred(Barred::TimeUp { minutes: left })) => {
                        let limit = sight.say(Both("Limit of your region: wait", "Limite da região: espere"));
                        minutes = Line::from_format(format_args!("{limit} {left}\u{a0}min"));
                        (TIME_IS_UP, minutes.as_str())
                    }
                    _ => (ONLY_LISTENING, sight.say(NOT_IN_REGION)),
                };
                let region = self.can_change_region().then(|| Action::press(sight.say(words::REGION)));
                ("refused", Icon::Info, sight.say(heading), why, region)
            }
            Screen::Broken => {
                let has_place = matches!(self.why, Some(Why::Fault(_)));
                let details = has_place.then(|| Action::press(sight.say(common::DETAILS)));
                ("broken", Icon::Warning, self.problem.heading.of(language), self.problem.why.of(language), details)
            }
            _ => {
                let again = self.problem.again.map(|_| Action::press(sight.say(common::TRY_AGAIN)).commits());
                ("problem", Icon::Warning, self.problem.heading.of(language), self.problem.why.of(language), again)
            }
        };
        let message = Message { picture: Picture::Icon(icon), heading, body: why, progress: None };
        let view = match &title {
            Some(title) => View::new(Name(title.as_str()), Content::Message(message)),
            None => View::new(sight.say(words::SIGNALS), Content::Message(message)),
        };
        to.view(name, &View { action, ..view });
    }
}
