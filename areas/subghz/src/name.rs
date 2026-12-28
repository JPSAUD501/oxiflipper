// SPDX-License-Identifier: GPL-3.0-only

//! The name of something that is saved, and whatever else is typed with letters.

use oxiflipper_design::{
    Action, Alphabet, Commands, Content, Icon, Keyboard, Line, List, Message, Name, Picture, Row, Text, Touch,
    Typing as Typed, View,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Around, Both, Change, Shown, Sight, Stays, Step, words::common};

use crate::{
    About, Counter, Kind, Opened, Options, Problem, Report, Screen, Sheet, Subghz, Work,
    make::NOT_VALID,
    part::{Cut, Group, has},
    say, words,
};

const NUMBERS: Both = Both("Numbers", "Números");
const TYPE_IT: Both = Both("Type it", "Digitar");
const IN_USE: Both = Both("Name in use", "Nome em uso");
const IN_REMOTES: Both = Both("It is in Remotes", "Está em Controles");
const GATE: Both = Both("Gate", "Portão");
const SPACE: Both = Both("Space", "Espaço");
const ERASE: Both = Both("Delete", "Apagar");
const ALL: Both = Both("All", "Tudo");
/// A number that is further ahead than this may be one that the receiver does not follow.
const FAR: u32 = 1_000;
/// In letters.
const LONGEST: usize = 64;

/// The names of places that the device proposes, after the one that it makes. The work says which of them are taken, in
/// this order.
pub(crate) const PROPOSED: [(Both, Icon); 3] = [
    (Both("Garage", "Garagem"), Icon::Door),
    (Both("Front gate", "Portão"), Icon::Gate),
    (Both("Lamp", "Lâmpada"), Icon::Light),
];

/// What a name that begins like one of these opens, in either language.
pub(crate) fn icon_of(name: &str) -> Option<Icon> {
    let begins = |with: &str| name.strip_prefix(with).is_some_and(|rest| rest.is_empty() || rest.starts_with(' '));
    PROPOSED
        .iter()
        .chain(&[(GATE, Icon::Gate)])
        .find(|(Both(one, other), _)| begins(one) || begins(other))
        .map(|of| of.1)
}

/// Has room for all that the keyboard takes, with an accent on each letter.
type Chosen = Text<{ LONGEST * 2 }>;

/// What the device proposes.
#[derive(Default, Stays)]
pub(crate) struct Offered {
    /// One bit for each of [`PROPOSED`].
    pub taken: u8,
    /// What it is and when it came, as the person wants new things to be called. It is empty when nobody could look. A
    /// protocol, a date and a number are never longer than this.
    pub made: Text<64>,
}

#[derive(Default, Stays)]
pub(crate) struct Naming {
    /// None until somebody looked.
    pub offered: Option<Offered>,
    pub name: Chosen,
    /// For a name that is typed.
    pub keyboard: Option<Keyboard>,
    /// The device made the name. When something else has it by now, a number goes after it, and nobody is asked.
    pub is_made: bool,
}

/// A row of the names.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wanted {
    Made,
    Proposed(usize),
    Typed,
    /// The numbers of a new remote, before it has a name.
    Numbers,
}

impl Subghz {
    pub(crate) fn go_names(&mut self, about: About) -> Step {
        self.sheet = Sheet::Naming(Naming::default());
        self.go(Screen::Names(about))
    }

    /// None until somebody looked.
    pub(crate) fn offered(&self) -> Option<&Offered> {
        self.sheet.naming().and_then(|naming| naming.offered.as_ref())
    }

    /// Without any there is still the keyboard, and the names of places.
    pub(crate) fn set_offered(&mut self, offered: Offered) {
        if let Some(naming) = self.sheet.naming_mut() {
            naming.offered = Some(offered);
        }
    }

    pub(crate) fn look_for_names_again(&mut self) {
        if let Some(naming) = self.sheet.naming_mut() {
            naming.offered = None;
        }
    }

    /// Makes the name, once it is known what the thing is.
    pub(crate) fn look_for_names<C: Cut>(&self, about: About) -> Option<Work> {
        if self.offered().is_some() {
            return None;
        }
        if const { has::<C>(Group::New) } && about == About::New {
            let kind = self.making().map(|(model, _)| model.recipe().protocol.name()).filter(|_| self.radio.names_kind);
            return Some(Work::LookForNames { word: kind.map_or(GATE, |kind| Both(kind, kind)).into(), when: None });
        }
        let is_there = self.opened_of == Some((about, self.of_heard(about)));
        let opened = self.opened.as_ref().filter(|_| is_there)?;
        let word = match &opened.kind {
            kind if self.radio.names_kind => Both(kind.name(), kind.name()),
            Kind::Recording { .. } => words::RECORDING,
            Kind::Report(Report::Tire(_)) => say::TIRE,
            Kind::Report(Report::Page(_)) => say::PAGE,
            Kind::Report(report) => Both(report.kind(), report.kind()),
            Kind::Code { .. } | Kind::Bits { .. } => GATE,
        };
        Some(Work::LookForNames { word: word.into(), when: Some(opened.when) })
    }

    /// The name that was chosen.
    pub(crate) fn chosen_name(&self) -> &str {
        self.sheet.naming().map_or("", |naming| naming.name.as_str())
    }

    fn choose_name(&mut self, about: About, name: &str, is_made: bool) -> Step {
        if let Some(naming) = self.sheet.naming_mut() {
            (naming.name, naming.is_made) = (Text::of(name), is_made);
        }
        self.go(Screen::Saving(about))
    }

    /// With the name that the device made, to be taken or to be typed over.
    fn give_keyboard(&mut self) {
        if let Some(naming) = self.sheet.naming_mut() {
            let made = naming.offered.as_ref().map_or("", |offered| offered.made.as_str());
            naming.keyboard = Some(Keyboard::new(Alphabet::File, LONGEST).with_suggestion(made));
        }
    }

    pub(crate) fn names(&self, about: About) -> impl Iterator<Item = Wanted> + use<> {
        let (taken, has_made) =
            self.offered().map_or((0, false), |offered| (offered.taken, !offered.made.as_str().is_empty()));
        let made = has_made.then_some(Wanted::Made);
        // They are names of what a remote opens.
        let is_report = matches!(self.opened, Some(Opened { kind: Kind::Report(_), .. })) && about == About::Heard;
        let proposed = (0..PROPOSED.len()).filter(move |at| !is_report && taken & 1 << at == 0).map(Wanted::Proposed);
        let numbers = (about == About::New).then_some(Wanted::Numbers);
        made.into_iter().chain(proposed).chain([Wanted::Typed]).chain(numbers)
    }

    /// None for what opens another screen.
    fn wanted(&self, wanted: Wanted, language: oxiflipper_ui::Language) -> Option<Line> {
        match wanted {
            Wanted::Proposed(at) => Some(Line::of(PROPOSED.get(at)?.0.of(language))),
            Wanted::Made => Some(Line::of(self.offered()?.made.as_str())),
            Wanted::Typed | Wanted::Numbers => None,
        }
    }

    pub(crate) fn name_rows(&self) -> usize {
        if let Screen::Names(about) = self.screen() { self.names(about).count() } else { 0 }
    }

    pub(crate) fn press_name(&mut self, around: &mut Around<'_, '_, Options>) -> Step {
        let Screen::Names(about) = self.screen() else { return Change::Stay.into() };
        if about == About::New && !self.has_numbers() {
            return Change::Stay.into();
        }
        let Some(wanted) = self.names(about).nth(self.row()) else { return Change::Stay.into() };
        match self.wanted(wanted, around.settings().language) {
            Some(name) => self.choose_name(about, name.as_str(), wanted == Wanted::Made),
            None if wanted == Wanted::Numbers => self.go(Screen::Numbers),
            None => {
                self.give_keyboard();
                self.go(Screen::TypeName(about))
            }
        }
    }

    pub(crate) fn type_on<C: Cut>(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        let screen = self.screen();
        let Some(keyboard) = self.sheet.keyboard_mut() else { return self.leave() };
        match keyboard.touch(touch, is_ok, around.settings().turn, around.now) {
            Typed::Going => Change::Moved.into(),
            Typed::Left => self.leave(),
            Typed::Saved => match screen {
                Screen::TypeName(about) => {
                    let name = Line::of(keyboard.text());
                    self.choose_name(about, name.as_str(), false)
                }
                Screen::TypeNumber(part) if const { has::<C>(Group::New) } => self.set_number(part),
                _ => match self.typed_counter() {
                    Some(number) if self.is_far(number) => self.go(Screen::FarAhead),
                    Some(number) => self.go(Screen::Changing(Counter::Is(number))),
                    None => Change::Stay.into(),
                },
            },
        }
    }

    pub(crate) fn typed_counter(&self) -> Option<u32> {
        u32::from_str_radix(self.sheet.keyboard()?.text(), 16).ok()
    }

    fn is_far(&self, number: u32) -> bool {
        self.counter().is_some_and(|now| number > now && number - now > FAR)
    }

    /// Another thing has the name, and this one is free.
    pub(crate) fn offer(&mut self, name: &Line) -> Step {
        let Screen::Saving(about) = self.screen() else { return Change::Stay.into() };
        if let Some(naming) = self.sheet.naming_mut().filter(|naming| naming.is_made) {
            naming.name = Text::of(name.as_str());
            return Change::Moved.into();
        }
        self.way.pop();
        if self.screen() != Screen::TypeName(about) {
            self.way.push(crate::Place::new(Screen::TypeName(about)));
            self.give_keyboard();
        }
        if let Some(keyboard) = self.sheet.keyboard_mut() {
            keyboard.offer(name.as_str());
        }
        Change::Corrected.into()
    }

    pub(crate) fn was_saved<C: Cut>(&mut self, failure: Option<ProblemCode>) -> Step {
        let Screen::Saving(about) = self.screen() else { return Change::Stay.into() };
        if let Some(step) = failure.and_then(|code| self.card_trouble(code)) {
            return step;
        }
        if const { has::<C>(Group::New) } && about == About::New {
            return self.was_made(failure);
        }
        if let Some(code) = failure {
            return self.fail_instead(Problem::file(words::NOT_SAVED, code).again(Screen::Saving(about)));
        }
        if about == About::Heard {
            let name = Line::of(self.chosen_name());
            self.rows.save(self.heard, name.as_str());
        }
        self.way.replace(Screen::Saved);
        Change::Opened.into()
    }

    pub(crate) fn show_name<C: Cut>(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let name = Name(self.chosen_name());
        match self.screen() {
            Screen::Names(About::New) if const { has::<C>(Group::New) } && !self.has_numbers() => {
                let title = self.title_of_new();
                let loading = Content::Loading(sight.say(common::OPENING));
                to.view("new.opening", &View::new(Name(title.as_str()), loading));
            }
            Screen::Names(about) if const { has::<C>(Group::LooksForNames) } => {
                let save = Action::press(sight.say(words::SAVE)).commits();
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let Some(wanted) = self.names(about).nth(at) else { return };
                    let icon = match wanted {
                        Wanted::Proposed(at) => PROPOSED[at].1,
                        Wanted::Made => Icon::Radio,
                        Wanted::Typed => Icon::Pencil,
                        Wanted::Numbers => Icon::Settings,
                    };
                    match self.wanted(wanted, sight.language()) {
                        // The time in it makes it as long as a name of the person can be.
                        Some(name) if wanted == Wanted::Made => show(Row::new(Name(name.as_str()), save).icon(icon)),
                        Some(name) => show(Row::new(name.as_str(), save).icon(icon)),
                        None => {
                            let words = if wanted == Wanted::Numbers { NUMBERS } else { TYPE_IT };
                            show(Row::of(Action::press(sight.say(words))).icon(icon));
                        }
                    }
                };
                let list = List { count: self.names(about).count(), selected: self.row(), row: &row, empty: None };
                to.view("name", &View::new(sight.say(words::SAVE_AS), Content::List(list)));
            }
            Screen::TypeName(_) if const { has::<C>(Group::LooksForNames) } => {
                self.show_typing("name.type", words::SAVE_AS, to, sight)
            }
            Screen::Saving(_) => {
                to.view("name.saving", &View::new(name, Content::Loading(sight.say(words::SAVING))));
            }
            Screen::Saved => {
                let message = Message {
                    picture: Picture::Icon(Icon::Check),
                    heading: sight.say(words::SAVED),
                    body: sight.say(IN_REMOTES),
                    progress: None,
                };
                to.view("name.saved", &View::new(name, Content::Message(message)));
            }
            _ => {}
        }
    }

    pub(crate) fn show_typing(
        &self,
        screen: &'static str,
        title: Both,
        to: &mut Shown<'_>,
        sight: &Sight<'_, Options>,
    ) {
        let Some(keyboard) = self.sheet.keyboard() else { return };
        let words = Commands {
            save: sight.say(words::SAVE),
            space: sight.say(SPACE),
            erase: sight.say(ERASE),
            all: sight.say(ALL),
            taken: sight.say(if let Screen::TypeNumber(_) = self.screen() { NOT_VALID } else { IN_USE }),
        };
        to.view(screen, &View::new(sight.say(title), Content::Keyboard { keyboard, words }));
    }
}
