// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{
    Action, Alphabet, Commands, Content, Icon, Keyboard, LONGEST, Line, List, Message, Name, Picture, Row, Text, Touch,
    Turn, Typing, View, step,
};
use oxiflipper_ports::Clock;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Both, Change, Language, NewNames, Shown, Stays, first_free, words::common};

use crate::{SAVE, Sort, why};

const SAVE_AS: Both = Both("Save as", "Salvar como");
const TYPE_IT: Both = Both("Type it", "Digitar");
const SAVED: Both = Both("Saved", "Salvo");
const IN_CARDS: Both = Both("It is in Cards", "Está em Cartões");
const NOT_SAVED: Both = Both("Not saved", "Não salvou");
const ANOTHER_NAME: Both = Both("New name", "Outro nome");
const LONG_NAME: Both = Both("The name is too long", "O nome é longo");
const NOT_TAKEN: Both = Both("The SD card did not take it", "O cartão SD não aceitou");

/// The words of a keyboard. `taken` is why a text cannot be used as it is.
pub const fn commands(language: Language, save: Both, taken: Both) -> Commands<'static> {
    Commands {
        save: save.of(language),
        space: Both("Space", "Espaço").of(language),
        erase: Both("Delete", "Apagar").of(language),
        all: Both("All", "Tudo").of(language),
        taken: taken.of(language),
    }
}

/// What the names that are offered are made of, before anybody knows whether another thing has them.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Wanted {
    pub sort: Sort,
    /// See [`Tag::kind`](crate::Tag::kind).
    pub kind: Text<24>,
    pub names: NewNames,
}

/// How many places are offered, after the name that says what the thing is.
const PLACES: usize = 4;

/// The names that are offered, which no other thing has.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Free {
    /// What it is, as the person wants new things to be called.
    made: Line,
    /// The number that each of the places gets. The first one is 1.
    numbers: [u8; PLACES],
}

impl Wanted {
    /// As they are when nothing has them. `Free` comes twice: at once, so that nobody waits for the card, and again when
    /// it said that another one is free.
    pub fn first(&self, clock: &dyn Clock) -> Free {
        Free { made: self.names.name(self.kind.as_str(), clock.date(), clock.now()), numbers: [1; PLACES] }
    }

    /// Those that the card has free.
    pub async fn free<E>(
        &self,
        first: Free,
        mut is_taken: impl AsyncFnMut(&str) -> Result<bool, E>,
    ) -> Result<Free, E> {
        let mut free = first;
        if let Some(name) = first_free(free.made.as_str(), &mut is_taken).await? {
            free.made = name;
        }
        for (at, number) in free.numbers.iter_mut().enumerate() {
            while *number < u8::MAX && is_taken(self.place(at, *number).as_str()).await? {
                *number += 1;
            }
        }
        Ok(free)
    }

    fn place(&self, at: usize, number: u8) -> Line {
        let place = match at {
            0 => Both("Gate", "Portão"),
            1 => Both("Building", "Prédio"),
            2 => Both("Office", "Escritório"),
            _ => Both("School", "Escola"),
        };
        let place = place.of(self.names.language());
        if number > 1 { Line::from_format(format_args!("{place} {number}")) } else { Line::of(place) }
    }

    /// In the order of the rows. There is none for the row that opens the keyboard.
    fn name(&self, row: usize, free: &Free) -> Option<Line> {
        match row.checked_sub(1) {
            None => Some(free.made.clone()),
            Some(at) => free.numbers.get(at).map(|number| self.place(at, *number)),
        }
    }
}

/// Gives a tag its name: one that is free, or one that the person types.
#[derive(Clone, Default, Stays)]
pub struct Naming {
    selected: usize,
    /// None for the moment that it takes to make them.
    free: Option<Free>,
    keyboard: Option<Keyboard>,
}

#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the name in")]
pub enum Pressed {
    Here(Change),
    /// It is to be saved with this name.
    Save(Line),
    Left,
}

impl Naming {
    /// The name that says what it is, the places, and the keyboard.
    const ROWS: usize = 1 + PLACES + 1;

    /// With another row selected, or with the keyboard, for the scenes.
    pub fn on_row(selected: usize, made: &str) -> Self {
        let free = Some(Free { made: Line::of(made), numbers: [1; PLACES] });
        let mut naming = Self { selected: selected.min(Self::ROWS - 1), free, keyboard: None };
        if selected == Self::ROWS {
            naming.type_it();
        }
        naming
    }

    /// The name that is made is there to be taken or to be typed over.
    fn type_it(&mut self) {
        let empty = Keyboard::new(Alphabet::File, LONGEST);
        self.keyboard = Some(match &self.free {
            Some(free) => empty.with_suggestion(free.made.as_str()),
            None => empty,
        });
    }

    /// With this name on the keyboard, for one that [cannot be used](needs_another).
    pub fn typing(name: &str) -> Self {
        let keyboard = Keyboard::new(Alphabet::File, LONGEST);
        let keyboard = keyboard.clone().with_text(name).unwrap_or(keyboard);
        Self { selected: Self::ROWS - 1, keyboard: Some(keyboard), ..Self::default() }
    }

    pub fn is_typing(&self) -> bool {
        self.keyboard.is_some()
    }

    /// Which names are free. It does not change what is typed.
    pub fn know(&mut self, free: Free) {
        self.free = Some(free);
    }

    /// Another thing has the name that was to be saved, and this one is free.
    pub fn is_taken(&mut self, free: &Line) -> Change {
        match (&mut self.keyboard, &mut self.free) {
            (Some(keyboard), _) => keyboard.offer(free.as_str()),
            (None, Some(names)) => match self.selected.checked_sub(1) {
                None => names.made = free.clone(),
                Some(at) => {
                    if let Some(number) = names.numbers.get_mut(at) {
                        *number = number.saturating_add(1);
                    }
                }
            },
            _ => {}
        }
        Change::Corrected
    }

    pub fn show(&self, wanted: &Wanted, to: &mut Shown<'_>) {
        let language = wanted.names.language();
        let title = SAVE_AS.of(language);
        if let Some(keyboard) = &self.keyboard {
            let words = commands(language, SAVE, Both("Name in use", "Nome em uso"));
            return to.view("name.type", &View::new(title, Content::Keyboard { keyboard, words }));
        }
        let Some(free) = &self.free else {
            return to.view("name", &View::new(title, Content::Loading(common::OPENING.of(language))));
        };
        let save = Action::press(SAVE.of(language)).commits();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(name) = wanted.name(at, free) else {
                let open = Action::press(common::OPEN.of(language));
                return show(Row::new(TYPE_IT.of(language), open).icon(Icon::Pencil));
            };
            let icon = match at {
                0 if wanted.sort == Sort::Key => Icon::Contact,
                0 => Icon::Card,
                1 => Icon::Gate,
                2 => Icon::House,
                3 => Icon::Badge,
                _ => Icon::Door,
            };
            show(Row::new(Name(name.as_str()), save).icon(icon));
        };
        let list = List { count: Self::ROWS, selected: self.selected, row: &row, empty: None };
        to.view("name", &View::new(title, Content::List(list)));
    }

    pub fn touch(&mut self, wanted: &Wanted, touch: Touch, is_ok: bool, turn: Turn, now: u32) -> Pressed {
        if let Some(keyboard) = &mut self.keyboard {
            return match keyboard.touch(touch, is_ok, turn, now) {
                Typing::Going => Pressed::Here(Change::Moved),
                Typing::Saved => Pressed::Save(Line::of(keyboard.text().trim())),
                Typing::Left => {
                    self.keyboard = None;
                    Pressed::Here(Change::Returned)
                }
            };
        }
        match touch {
            _ if is_ok => match self.free.as_ref().map(|free| wanted.name(self.selected, free)) {
                Some(Some(name)) => Pressed::Save(name),
                Some(None) => {
                    self.type_it();
                    Pressed::Here(Change::Opened)
                }
                None => Pressed::Here(Change::Stay),
            },
            Touch::Press(oxiflipper_design::Key::Back) => Pressed::Left,
            Touch::Press(_) | Touch::Repeat(_) => {
                self.selected = step(self.selected, Self::ROWS, touch);
                Pressed::Here(Change::Moved)
            }
            _ => Pressed::Here(Change::Stay),
        }
    }
}

/// Whether the name is why it was not saved. Then the same one again would only fail again.
pub const fn needs_another(problem: ProblemCode) -> bool {
    matches!(problem, ProblemCode::Exists | ProblemCode::TooLong)
}

/// It is on the card, or why it is not. OK tries again with the same name, or leads to [another](needs_another).
pub fn show_saved(name: &str, problem: Option<ProblemCode>, to: &mut Shown<'_>, language: Language) {
    let (icon, heading, body, action) = match problem {
        None => (Icon::Check, SAVED, IN_CARDS, None),
        Some(code) => {
            let body = match code {
                ProblemCode::Exists => why(code),
                ProblemCode::TooLong => LONG_NAME,
                _ => NOT_TAKEN,
            };
            let action = match needs_another(code) {
                true => Action::press(ANOTHER_NAME.of(language)),
                false => Action::press(common::TRY_AGAIN.of(language)).commits(),
            };
            (Icon::Warning, NOT_SAVED, body, Some(action))
        }
    };
    let message = Message {
        picture: Picture::Icon(icon),
        heading: heading.of(language),
        body: body.of(language),
        progress: None,
    };
    let view = View { action, ..View::new(Name(name), Content::Message(message)) };
    to.view(if problem.is_none() { "saved" } else { "not.saved" }, &view);
}
