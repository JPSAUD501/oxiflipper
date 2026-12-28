// SPDX-License-Identifier: GPL-3.0-only

//! Saves what was read, under the name that the device made for it or under one that the person types.

use oxiflipper_design::{
    Action, Alphabet, Content, Icon, Keyboard, LONGEST, Line, List, Name, Picture, Row, Signal, Touch, Typing, View,
    step,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{
    Both, CardTrouble, Change, End, Ending, Nature, Says, Shown, Sight, Stays, Title, Told, words::common,
};

use crate::{
    modules::commands,
    options::Options,
    tool::{Near, is_back, is_move, message},
    words,
    work::{Does, Found, Keep},
};

const SAVE_AS: Both = Both("Save as", "Salvar como");
const TYPE_IT: Both = Both("Type it", "Digitar");
const IN_USE: Both = Both("Name in use", "Nome em uso");
const SAVING: Both = Both("Saving", "Salvando");
const SAVED: Both = Both("Saved in Files", "Salvo em Arquivos");
const IN_FOLDER: Both = Both("In the folder pins", "Na pasta pins");
const NOT_SAVED: Both = Both("Not saved", "Não salvou");
const NOT_TAKEN: Both = Both("The card did not take it. Try again", "O cartão não aceitou. Tente de novo");

#[derive(Stays)]
pub(crate) struct Naming {
    keep: Keep,
    name: Line,
    state: State,
}

#[derive(Stays)]
enum State {
    /// The name may have another file. The person typed it when there is a keyboard.
    Finding(Option<Keyboard>),
    Choosing {
        selected: usize,
    },
    Typing(Keyboard),
    Saving(Option<Keyboard>),
    Saved,
    Failed {
        /// It knew the name already, and wrote.
        was_saving: bool,
    },
}

/// What the person sees next.
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the file in")]
pub(crate) enum Next {
    Here(Change),
    /// Back to what was to be saved, which is still there.
    Close,
    /// The card is in the way, and this goes on after it.
    Card(CardTrouble),
}

impl From<Change> for Next {
    fn from(change: Change) -> Self {
        Self::Here(change)
    }
}

impl Naming {
    /// What a module says about itself may be no name for a file.
    pub fn new(keep: Keep, wanted: &str) -> Self {
        let mut name = Line::default();
        for letter in wanted.chars().take(LONGEST) {
            let is_bad = letter.is_control() || matches!(letter, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*');
            name.push(if is_bad { '-' } else { letter });
        }
        Self { keep, name, state: State::Finding(None) }
    }

    fn keyboard(&self) -> Keyboard {
        let new = || Keyboard::new(Alphabet::File, LONGEST);
        new().with_text(self.name.as_str()).unwrap_or_else(new)
    }

    pub fn nature(&self) -> Nature {
        let (says, end) = match self.state {
            State::Saving(_) => (Says::Signal(Signal::Working), None),
            State::Saved => (Says::Signal(Signal::Done), Some(End::Screen(1500))),
            State::Failed { .. } => (Says::Signal(Signal::Failed), None),
            State::Finding(_) | State::Choosing { .. } | State::Typing(_) => (Says::Nothing, None),
        };
        Nature { says, end, ..Nature::STILL }
    }

    pub fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let name = Name(self.name.as_str());
        match &self.state {
            State::Typing(keyboard) | State::Finding(Some(keyboard)) => {
                let words = commands(words::SAVE, sight.say(IN_USE), sight);
                to.view("name.keyboard", &View::new(sight.say(SAVE_AS), Content::Keyboard { keyboard, words }));
            }
            State::Finding(None) | State::Choosing { .. } => {
                let selected = if let State::Choosing { selected } = self.state { selected } else { 0 };
                let is_free = matches!(self.state, State::Choosing { .. });
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    show(match at {
                        // It could still get a number.
                        0 if !is_free => Row::fact(name, ""),
                        0 => Row::new(name, Action::press(sight.say(words::SAVE)).commits()),
                        _ => Row::of(Action::press(sight.say(TYPE_IT))),
                    });
                };
                let list = List { count: 1 + usize::from(is_free), selected, row: &row, empty: None };
                to.view("name", &View::new(sight.say(SAVE_AS), Content::List(list)));
            }
            State::Saving(_) => to.view("name.saving", &View::new(name, Content::Loading(sight.say(SAVING)))),
            State::Saved => {
                let content = message(Picture::Icon(Icon::Check), sight.say(SAVED), sight.say(IN_FOLDER));
                to.view("name.saved", &View::new(name, content));
            }
            State::Failed { was_saving } => {
                let content = message(Picture::Icon(Icon::Warning), sight.say(NOT_SAVED), sight.say(NOT_TAKEN));
                let again = Action::press(sight.say(common::TRY_AGAIN));
                let action = Some(if *was_saving { again.commits() } else { again });
                to.view("name.failed", &View { action, ..View::new(name, content) });
            }
        }
    }

    pub fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Near<'_, '_>) -> Next {
        if let State::Typing(keyboard) = &mut self.state {
            match keyboard.touch(touch, is_ok, around.settings().turn, around.now) {
                Typing::Going => return Change::Moved.into(),
                Typing::Left => {
                    self.state = State::Choosing { selected: 1 };
                    return Change::Returned.into();
                }
                Typing::Saved => {
                    self.name = Line::of(keyboard.text());
                    self.state = State::Saving(Some(keyboard.clone()));
                    return Change::Opened.into();
                }
            }
        }
        if is_back(touch) {
            return self.stop();
        }
        self.state = match &self.state {
            State::Choosing { selected: 0 } if is_ok => State::Saving(None),
            State::Choosing { .. } if is_ok => State::Typing(self.keyboard()),
            State::Choosing { selected } if is_move(touch) => {
                self.state = State::Choosing { selected: step(*selected, 2, touch) };
                return Change::Moved.into();
            }
            State::Failed { was_saving: true } if is_ok => State::Saving(None),
            State::Failed { .. } if is_ok => State::Finding(None),
            _ => return Change::Stay.into(),
        };
        Change::Opened.into()
    }

    /// The message about what was saved goes by itself.
    pub fn end(&self) -> Next {
        if matches!(self.state, State::Saved) { Next::Close } else { Change::Stay.into() }
    }

    pub fn stop(&mut self) -> Next {
        self.state = match &mut self.state {
            State::Saving(keyboard) => match keyboard.take() {
                Some(keyboard) => State::Typing(keyboard),
                None => State::Choosing { selected: 0 },
            },
            State::Failed { was_saving: true } => State::Choosing { selected: 0 },
            _ => return Next::Close,
        };
        Change::Returned.into()
    }

    pub fn does(&self) -> Option<Does> {
        match &self.state {
            State::Finding(_) => Some(Does::FreeName { wanted: self.name.clone() }),
            State::Saving(_) => Some(Does::Save { name: self.name.clone(), keep: self.keep }),
            _ => None,
        }
    }

    pub fn heard(&mut self, told: Told<Found>) -> Next {
        match (told, &mut self.state) {
            (Told::Found(Found::FreeName(name)), State::Finding(keyboard)) => {
                self.state = match keyboard.take() {
                    Some(mut keyboard) => {
                        keyboard.offer(name.as_str());
                        State::Typing(keyboard)
                    }
                    None => State::Choosing { selected: 0 },
                };
                self.name = name;
                Change::Corrected.into()
            }
            (Told::Over(Ending::Done), State::Saving(_)) => {
                self.state = State::Saved;
                Change::Opened.into()
            }
            (Told::Over(Ending::Failed(ProblemCode::Exists)), State::Saving(keyboard)) => {
                self.state = State::Finding(keyboard.take());
                Change::Returned.into()
            }
            (Told::Over(Ending::Failed(code)), state @ (State::Saving(_) | State::Finding(_))) => {
                if let Some(trouble) = CardTrouble::of(code) {
                    return Next::Card(trouble.titled(Title::Theirs(self.name.clone())));
                }
                let was_saving = matches!(state, State::Saving(_));
                *state = State::Failed { was_saving };
                Change::Opened.into()
            }
            _ => Change::Stay.into(),
        }
    }

    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        let keep = Keep::Chip { address: 0x3C };
        let new = |state| Self { state, ..Self::new(keep, "Chip 3C") };
        give("", new(State::Choosing { selected: 0 }));
        let mut taken = new(State::Saved);
        let mut keyboard = taken.keyboard();
        keyboard.offer("Chip 3C 2");
        taken.name = Line::of("Chip 3C 2");
        give("", new(State::Typing(taken.keyboard())));
        give("taken", new(State::Typing(keyboard)));
        give("", new(State::Saving(None)));
        give("", new(State::Saved));
        give("", new(State::Failed { was_saving: true }));
    }
}
