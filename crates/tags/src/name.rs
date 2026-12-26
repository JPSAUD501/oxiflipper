// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{
    Action, Alphabet, Commands, Content, Icon, Keyboard, LONGEST, Line, List, Message, Name, Picture, Row, Text, Touch,
    Turn, Typing, View, step,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Both, Change, Language, Shown, Stays, words::common};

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

/// The names that are offered, before anybody knows whether another thing has them.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Wanted {
    pub sort: Sort,
    /// See [`Tag::kind`](crate::Tag::kind).
    pub kind: Text<24>,
    pub language: Language,
}

/// Which number a name gets, so that no other thing has it: the first one is 1.
pub type Free = [u8; Wanted::COUNT];

impl Wanted {
    pub const COUNT: usize = 5;
    /// The type with a number, which is what most cards are saved as in a hurry.
    const KIND: usize = 4;

    /// Without a number.
    pub fn base(&self, row: usize) -> &str {
        match row {
            0 => Both("Gate", "Portão").of(self.language),
            1 => Both("Building", "Prédio").of(self.language),
            2 => Both("Office", "Escritório").of(self.language),
            3 => Both("School", "Escola").of(self.language),
            _ => self.kind.as_str(),
        }
    }

    pub fn name(&self, row: usize, number: u8) -> Line {
        let base = self.base(row);
        match number {
            0 | 1 if row != Self::KIND => Line::of(base),
            number => numbered(base, number.max(1)),
        }
    }
}

fn numbered(base: &str, number: u8) -> Line {
    Line::from_format(format_args!("{base} {number}"))
}

/// Gives a tag its name: one that is free, or one that the person types.
#[derive(Clone, Stays)]
pub struct Naming {
    selected: usize,
    free: Free,
    keyboard: Option<Keyboard>,
}

#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the name in")]
pub enum Pressed {
    Here(Change),
    /// It is to be saved with this name.
    Save(Line),
    Left,
}

impl Default for Naming {
    fn default() -> Self {
        Self { selected: 0, free: [1; Wanted::COUNT], keyboard: None }
    }
}

impl Naming {
    const ROWS: usize = Wanted::COUNT + 1;

    /// With another row selected, or with the keyboard, for the scenes.
    pub fn on_row(selected: usize) -> Self {
        let keyboard = (selected == Self::ROWS).then(|| Keyboard::new(Alphabet::File, LONGEST));
        Self { selected: selected.min(Self::ROWS - 1), keyboard, ..Self::default() }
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
        self.free = free;
    }

    /// Another thing has the name that was to be saved, and this number makes it free.
    pub fn is_taken(&mut self, number: u8) -> Change {
        match &mut self.keyboard {
            Some(keyboard) => {
                let name = numbered(keyboard.text(), number);
                keyboard.offer(name.as_str());
            }
            None => {
                if let Some(free) = self.free.get_mut(self.selected) {
                    *free = number;
                }
            }
        }
        Change::Corrected
    }

    pub fn show(&self, wanted: &Wanted, to: &mut Shown<'_>) {
        let language = wanted.language;
        let title = SAVE_AS.of(language);
        if let Some(keyboard) = &self.keyboard {
            let words = commands(language, SAVE, Both("Name in use", "Nome em uso"));
            return to.view("name.type", &View::new(title, Content::Keyboard { keyboard, words }));
        }
        let save = Action::press(SAVE.of(language)).commits();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(number) = self.free.get(at) else {
                let open = Action::press(common::OPEN.of(language));
                return show(Row::new(TYPE_IT.of(language), open).icon(Icon::Pencil));
            };
            let icon = match at {
                0 => Icon::Gate,
                1 => Icon::House,
                2 => Icon::Badge,
                3 => Icon::Door,
                _ if wanted.sort == Sort::Key => Icon::Contact,
                _ => Icon::Card,
            };
            show(Row::new(Name(wanted.name(at, *number).as_str()), save).icon(icon));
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
            _ if is_ok => match self.free.get(self.selected) {
                Some(number) => Pressed::Save(wanted.name(self.selected, *number)),
                None => {
                    self.keyboard = Some(Keyboard::new(Alphabet::File, LONGEST));
                    Pressed::Here(Change::Opened)
                }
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
