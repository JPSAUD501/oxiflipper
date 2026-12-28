// SPDX-License-Identifier: GPL-3.0-only

//! What does not work, why, and what the person can do about it.

use oxiflipper_design::{Action, Content, Icon, Line, Message, Name, Page, Picture, View};
use oxiflipper_ports::Barred;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Both, CardTrouble, Change, Shown, Sight, Stays, Step, Title, Words, words::common};

use crate::{
    About, Fault, FromCard, Lists, Module, Options, Place, Screen, Sheet, Subghz, What, Wrong, listen::short, words,
};

const ONLY_LISTENING: Both = Both("Only listening here", "Aqui só dá para ouvir");
const NOT_IN_REGION: Both = Both("Not allowed in your region", "Proibido na sua região");
const TOO_FAR: Both = Both("Too far for the usual limits", "Fora dos limites normais");
const CANNOT_TUNE: Both = Both("The radio cannot tune to it", "O rádio não chega nessa frequência");
const TIME_IS_UP: Both = Both("Time is up", "Tempo esgotado");
const NOT_A_RADIO_FILE: Both = Both("Not a radio file", "Não é arquivo de rádio");
const NOT_A_REMOTE: Both = Both("It is not a remote", "Não é um controle");
const NEWER: Both = Both("Update the Flipper to open it", "Atualize o Flipper para abrir");
const A_PART_IS_MISSING: Both = Both("A part of the file is missing", "Falta uma parte do arquivo");
const IN_THE_FILE: Both = Both("In the file", "No arquivo");
const MISSING: Both = Both("missing", "faltando");
const WRONG: Both = Both("not right", "errado");
const LINE: Both = Both("Line", "Linha");
const NO_MODULATION: Both = Both("No such modulation", "Falta a modulação");
const BAD_MODULATION: Both = Both("Its modulation is not right", "A modulação está errada");
const CHOOSE_ANOTHER: Both = Both("Choose another in Options", "Escolha outra nas Opções");
const USE_INSIDE: Both = Both("Use inside", "Usar interno");
const IS_BUSY: Both = Both("The radio is busy", "O rádio está ocupado");
const IN_USE: Both = Both("Something else uses it", "Outra coisa está usando");
const NOTHING_HEARD: Both = Both("Nothing heard yet", "Nada ouvido ainda");
const LISTEN_TO_ONE: Both = Both("Listen to a remote", "Ouça um controle");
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
    /// What OK does about it.
    way_out: Option<WayOut>,
}

#[derive(Clone, Copy, Debug, Stays)]
enum WayOut {
    /// The work of this screen is done again.
    Again(Screen),
    Listen,
    Options,
    /// The radio inside is used from now on.
    UseInside,
}

impl Problem {
    pub fn nothing() -> Self {
        Self::new(words::NOTHING, words::NOTHING)
    }

    pub fn new(heading: Both, why: Both) -> Self {
        Self { heading: heading.into(), why: why.into(), way_out: None }
    }

    pub fn again(self, screen: Screen) -> Self {
        self.with(WayOut::Again(screen))
    }

    fn with(self, way_out: WayOut) -> Self {
        Self { way_out: Some(way_out), ..self }
    }

    /// A program asked for it, and the person has nothing to do about it here.
    pub fn told(self) -> Self {
        Self { way_out: None, ..self }
    }

    /// Nobody heard anything the last time, which is no failure.
    pub fn nothing_heard() -> Self {
        Self::new(NOTHING_HEARD, LISTEN_TO_ONE).with(WayOut::Listen)
    }

    /// The radio did not begin, or somebody else has it now.
    pub fn radio(why: Option<&Why>, code: ProblemCode) -> Self {
        match why {
            Some(Why::NoModule) => Self::new(words::DID_NOT_START, words::PLUG_IT_IN).with(WayOut::UseInside),
            Some(Why::NoModulation) => Self::new(NO_MODULATION, CHOOSE_ANOTHER).with(WayOut::Options),
            Some(Why::BadModulation) => Self::new(BAD_MODULATION, CHOOSE_ANOTHER).with(WayOut::Options),
            Some(Why::Barred(Barred::OutOfReach)) => Self::new(words::DID_NOT_START, CANNOT_TUNE),
            None if code == ProblemCode::Busy => Self::new(IS_BUSY, IN_USE),
            _ => Self::new(words::DID_NOT_START, words::OFF_AND_ON),
        }
    }

    /// It did not send.
    pub fn sending(why: Option<&Why>, code: ProblemCode) -> Self {
        match why {
            Some(Why::NoModule) => Self::new(words::NOT_SENT, words::PLUG_IT_IN).with(WayOut::UseInside),
            Some(Why::NoRadio) => Self::new(words::NOT_SENT, words::DID_NOT_START),
            // Such as a weather sensor.
            Some(Why::Fault(Fault { wrong: Wrong::OtherFile, .. })) => Self::new(words::NOT_SENT, NOT_A_REMOTE),
            Some(Why::BadModulation) => Self::new(words::NOT_SENT, BAD_MODULATION),
            _ if code == ProblemCode::Unsupported => Self::no_key(),
            None if code == ProblemCode::Busy => Self::new(words::NOT_SENT, IN_USE),
            None if code == ProblemCode::Invalid => Self::new(words::NOT_SENT, words::NUMBERS_WRONG),
            _ => Self::file(words::NOT_SENT, code),
        }
    }

    /// No remote can be as a program wants it.
    pub fn making(heading: Both, why: Option<&Why>, code: ProblemCode) -> Self {
        match (why, code) {
            (None, ProblemCode::Invalid) => Self::new(heading, words::NUMBERS_WRONG),
            (None, ProblemCode::Unsupported) => Self::no_key(),
            _ => Self::file(heading, code),
        }
    }

    pub fn no_key() -> Self {
        Self::new(words::NO_KEY, words::NOT_ON_CARD)
    }

    /// Something about a file. What is about the card itself, [`Subghz::card_trouble`] says.
    pub fn file(heading: Both, code: ProblemCode) -> Self {
        let why = match code {
            ProblemCode::NotFound => return Self::new(words::NOT_FOUND, words::GONE),
            ProblemCode::Exists => words::NAME_TAKEN,
            ProblemCode::Damaged => words::DAMAGED,
            ProblemCode::Unsupported => words::UNKNOWN_TYPE,
            _ => words::TRY_AGAIN,
        };
        Self::new(heading, why)
    }

    /// Another area was to do it.
    pub fn other(code: ProblemCode) -> Self {
        let why = match code {
            ProblemCode::TooManyOpen => common::TOO_MANY,
            ProblemCode::NotFound => NOT_YET,
            _ => words::TRY_AGAIN,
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
                Wrong::Missing => A_PART_IS_MISSING,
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

    pub(crate) fn press_trouble(&mut self, options: &mut Options) -> Step {
        match self.screen() {
            Screen::Refused if self.can_change_region() => {
                *self.way.top_mut() = Place::new(Screen::Region);
                Change::Opened.into()
            }
            Screen::Broken if matches!(self.why, Some(Why::Fault(_))) => self.go(Screen::Fault),
            Screen::Problem => {
                let screen = match self.problem.way_out {
                    Some(WayOut::Again(screen)) => screen,
                    Some(WayOut::Listen) => Screen::Listen { is_on: true },
                    Some(WayOut::Options) => Screen::Options,
                    Some(WayOut::UseInside) => {
                        options.module = Module::Inside;
                        return self.leave();
                    }
                    None => return Change::Stay.into(),
                };
                self.way.replace(screen);
                Change::Opened.into()
            }
            _ => Change::Stay.into(),
        }
    }

    /// Whether there is anything to do about it in the page of the region. Which one it is comes from the phone.
    fn can_change_region(&self) -> bool {
        !matches!(self.why, Some(Why::Barred(Barred::OutOfReach | Barred::NoRegion)))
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
            let page = Page::new(text.as_str(), &self.scroll);
            return to.view("fault", &View::new(sight.say(IN_THE_FILE), Content::Page(page)));
        }
        let language = sight.language();
        let (minutes, frequency);
        let (name, icon, heading, why, action) = match screen {
            Screen::Refused => {
                let (heading, why) = match self.why {
                    Some(Why::Barred(Barred::Usual)) => (sight.say(ONLY_LISTENING), sight.say(TOO_FAR)),
                    Some(Why::Barred(Barred::NoRegion)) => {
                        (sight.say(words::NO_REGION), sight.say(words::PHONE_SETS_IT))
                    }
                    Some(Why::Barred(Barred::OutOfReach)) => {
                        let ours = self.radio.listening.setting.frequency;
                        let hertz = self.facts().map_or(ours, |opened| opened.frequency);
                        frequency = Line::from_format(format_args!("{} MHz", short(hertz).as_str()));
                        (frequency.as_str(), sight.say(CANNOT_TUNE))
                    }
                    Some(Why::Barred(Barred::TimeUp { minutes: left })) => {
                        let limit = sight.say(Both("Limit of your region: wait", "Limite da região: espere"));
                        minutes = Line::from_format(format_args!("{limit} {left}\u{a0}min"));
                        (sight.say(TIME_IS_UP), minutes.as_str())
                    }
                    _ => (sight.say(ONLY_LISTENING), sight.say(NOT_IN_REGION)),
                };
                let region = self.can_change_region().then(|| Action::press(sight.say(words::REGION)));
                ("refused", Icon::Info, heading, why, region)
            }
            Screen::Broken => {
                let has_place = matches!(self.why, Some(Why::Fault(_)));
                let details = has_place.then(|| Action::press(sight.say(common::DETAILS)));
                ("broken", Icon::Warning, self.problem.heading.of(language), self.problem.why.of(language), details)
            }
            _ => {
                let Problem { heading, why, way_out } = &self.problem;
                // Nothing is wrong when there is only nothing to show.
                let icon = if matches!(way_out, Some(WayOut::Listen)) { Icon::Radio } else { Icon::Warning };
                let way_out = way_out.as_ref().map(|way_out| match way_out {
                    WayOut::Again(_) => Action::press(sight.say(common::TRY_AGAIN)).commits(),
                    WayOut::Listen => Action::press(sight.say(words::LISTEN)),
                    WayOut::Options => Action::press(sight.say(words::OPTIONS)),
                    WayOut::UseInside => Action::press(sight.say(USE_INSIDE)),
                });
                ("problem", icon, heading.of(language), why.of(language), way_out)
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
