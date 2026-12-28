// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Action, Content, Icon, Message, Name, Picture, Progress, Text, View};
use oxiflipper_ui::{Both, Language, Shown, Stays, words::common};

use crate::{HOLD_STILL, PASSWORD, Sort};

const PUT_CARD: Both = Both("Put the new card", "Coloque o cartão novo");
const PUT_KEY: Both = Both("Put the new key", "Coloque a chave nova");
const LOSES_NUMBER: Both = Both("It loses its number", "Vai perder o número");
const SAME: Both = Both("It is the same", "Já é igual");
const PUT_OTHER: (Both, Both) =
    (Both("Put the other one", "Coloque o outro"), Both("Put the other one", "Coloque a outra"));
const CAN_LOCK: Both = Both("It can be locked", "Dá para travar");
const TAKE_CARD_OFF: Both = Both("Take this card off", "Tire este cartão");
const TAKE_KEY_OFF: Both = Both("Take this key off", "Tire esta chave");
const PUT_FIRST: (Both, Both) =
    (Both("Put the first one back", "Volte o primeiro"), Both("Put the first one back", "Volte a primeira"));
const COPY: Both = Both("Copy", "Copiar");
const LOCK: Both = Both("Lock", "Travar");
const COPYING: Both = Both("Copying", "Copiando");
const NO_CHANGE: (Both, Both) =
    (Both("It does not change", "Ele não muda"), Both("It does not change", "Ela não muda"));
const LOCKED_OR_NOT: Both = Both("Locked, or not made for it", "Tem senha ou não aceita");
const WRITE_IT_DOWN: Both = Both("Write it down", "Anote a senha");
const HAS_PASSWORD: Both = Both("It has a password", "Tem senha");
const TYPE_IF_KNOWN: Both = Both("Type it if you know it", "Digite se souber");
const USE_BLANK: Both = Both("Use an RW1990 or TM2004", "Use RW1990 ou TM2004");
const NO_CARD_THERE: Both = Both("No card there", "Nenhum cartão");
const NO_KEY_THERE: Both = Both("No key there", "Nenhuma chave");
const TRY_ON_BACK: Both = Both("Hold it to the back and try again", "Encoste atrás e repita");
const PRESS_IT: Both = Both("Press it on the pins", "Aperte nos pinos");
const COPIED: (Both, Both) = (Both("Copied", "Copiado"), Both("Copied", "Copiada"));
const COPIED_LOCKED: Both = Both("Copied and locked", "Copiado e travado");
const NOTHING_CHANGED: Both = Both("Nothing was changed", "Nada mudou");
const NEVER: Both = Both("It cannot be copied", "Não dá para copiar");
const DOES_NOT_ADD_UP: Both = Both("Its numbers do not add up", "Os números não conferem");
const ANOTHER_COPY: Both = Both("Copy again", "Outra cópia");

const fn either(sort: Sort, words: (Both, Both)) -> Both {
    sort.say(words.0, words.1)
}

/// What is on the back or on the pins before a copy, which will lose what it has.
#[derive(Clone, PartialEq, Eq, Debug, Default, Stays)]
pub enum There {
    /// Nothing says anything. An empty card does not either.
    #[default]
    Silent,
    /// This one: the type of a card, or the number of a key.
    One(Text<24>),
    /// It has the same number already.
    Same,
    /// Not the one that was there when the person said yes, and it was left alone.
    Another,
}

/// The question before one card or key is written. The yes is for the one that it names.
#[derive(Clone, PartialEq, Eq, Debug, Default, Stays)]
pub struct Ready {
    pub there: There,
    /// The copy gets a password.
    pub locks: bool,
}

impl Ready {
    /// Whether OK may write now.
    pub fn may(&self, sort: Sort) -> bool {
        match self.there {
            There::Silent => sort == Sort::Card,
            There::One(_) => true,
            There::Same => self.locks,
            There::Another => false,
        }
    }

    /// `takes` says which card or key to put there, and what it loses: "T5577. It loses what it has".
    pub fn show(&self, sort: Sort, takes: Both, title: &str, to: &mut Shown<'_>, language: Language) {
        let named;
        let (heading, body) = match &self.there {
            There::Silent => (sort.say(PUT_CARD, PUT_KEY).of(language), takes),
            There::One(name) => {
                named = it_is(sort, name.as_str(), language);
                (named.as_str(), LOSES_NUMBER)
            }
            There::Same if self.locks => (SAME.of(language), CAN_LOCK),
            There::Same => (SAME.of(language), either(sort, PUT_OTHER)),
            There::Another => (sort.say(TAKE_CARD_OFF, TAKE_KEY_OFF).of(language), either(sort, PUT_FIRST)),
        };
        let picture = match self.there {
            // It listens until one comes.
            There::Silent | There::Another => Picture::Holding(sort.to_device()),
            There::One(_) | There::Same if sort == Sort::Card => Picture::Icon(Icon::Card),
            There::One(_) | There::Same => Picture::Icon(Icon::Contact),
        };
        let message = Message { picture, heading, body: body.of(language), progress: None };
        let words = if self.there == There::Same { LOCK } else { COPY };
        let action = self.may(sort).then(|| Action::press(words.of(language)).commits());
        to.view("copy.ready", &View { action, ..View::new(Name(title), Content::Invite(message)) });
    }
}

/// "It is an EM4100".
pub fn it_is(sort: Sort, name: &str, language: Language) -> Text<48> {
    match (language, sort) {
        (Language::English, Sort::Card) => Text::from_format(format_args!("It is {} {name}", article(name))),
        (Language::English, Sort::Key) => Text::from_format(format_args!("It is {name}")),
        (Language::Portuguese, Sort::Card) => Text::from_format(format_args!("É um {name}")),
        (Language::Portuguese, Sort::Key) => Text::from_format(format_args!("É a {name}")),
    }
}

/// These names are read letter by letter, or begin with a vowel.
fn article(name: &str) -> &'static str {
    if name.starts_with(['A', 'E', 'F', 'H', 'I', 'M', 'N', 'R']) && name.len() > 1 && !is_word(name) {
        "an"
    } else {
        "a"
    }
}

/// "Radio Key" is read as a word, and "RW1990" as letters. A word that begins with a vowel is like the letters.
fn is_word(name: &str) -> bool {
    let mut letters = name.chars();
    let first = letters.next();
    letters.next().is_some_and(|letter| letter.is_ascii_lowercase()) && !matches!(first, Some('A' | 'E' | 'I'))
}

/// What a card, tag or key that was written turned out to be.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Chip {
    T5577,
    Em4305,
}

impl Chip {
    /// The same in every language.
    pub const fn name(self) -> &'static str {
        match self {
            Self::T5577 => "T5577",
            Self::Em4305 => "EM4305",
        }
    }
}

/// A copy that goes on, or how it went.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Copying {
    Going,
    Over(Copied),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Copied {
    Done {
        /// What took it.
        chip: Chip,
        password: Option<u32>,
    },
    /// It was written and locked, but the password could not be kept in the card's file. The person is shown it, to
    /// write down.
    WriteDown {
        chip: Chip,
        password: u32,
    },
    /// There is one, and it stays as it was. It may be locked, or may be no blank: nothing proved which.
    NoChange,
    /// There is one, and it would not take the card because it has a password, which was proven by asking it.
    Locked,
    NoneThere,
    /// It had the same number before.
    Same,
    /// No reader hears such a card, so nobody could tell whether it was written.
    Never,
}

impl Copying {
    pub fn show(self, sort: Sort, title: &str, to: &mut Shown<'_>, language: Language) {
        let icon = if sort == Sort::Card { Icon::Card } else { Icon::Contact };
        let Self::Over(copied) = self else {
            let message = Message {
                picture: Picture::Emitting(icon),
                heading: COPYING.of(language),
                body: HOLD_STILL.of(language),
                progress: Some(Progress::Unknown),
            };
            let back = Some(common::STOP.of(language));
            return to.view("copy", &View { back, ..View::new(Name(title), Content::Message(message)) });
        };
        let done;
        let (picture, heading, body) = match copied {
            Copied::Done { chip, password } => {
                let chip = chip.name();
                done = match (password, language, sort) {
                    (Some(password), ..) => password_of(password, language),
                    (None, Language::English, Sort::Card) => {
                        Text::from_format(format_args!("The card is {} {chip}", article(chip)))
                    }
                    (None, Language::English, Sort::Key) => {
                        Text::from_format(format_args!("The key is {} {chip}", article(chip)))
                    }
                    (None, Language::Portuguese, Sort::Card) => Text::from_format(format_args!("O cartão é {chip}")),
                    (None, Language::Portuguese, Sort::Key) => Text::from_format(format_args!("A chave é {chip}")),
                };
                let heading = if password.is_some() { COPIED_LOCKED } else { either(sort, COPIED) };
                (Icon::Check, heading, done.as_str())
            }
            Copied::WriteDown { password, .. } => {
                done = password_of(password, language);
                (Icon::Warning, WRITE_IT_DOWN, done.as_str())
            }
            Copied::Locked => (Icon::Lock, HAS_PASSWORD, TYPE_IF_KNOWN.of(language)),
            Copied::NoChange => (Icon::Lock, either(sort, NO_CHANGE), sort.say(LOCKED_OR_NOT, USE_BLANK).of(language)),
            Copied::NoneThere => {
                (Icon::Eye, sort.say(NO_CARD_THERE, NO_KEY_THERE), sort.say(TRY_ON_BACK, PRESS_IT).of(language))
            }
            Copied::Same => (Icon::Check, SAME, NOTHING_CHANGED.of(language)),
            Copied::Never => (Icon::Warning, NEVER, DOES_NOT_ADD_UP.of(language)),
        };
        let message = Message { picture: Picture::Icon(picture), heading: heading.of(language), body, progress: None };
        let action = match copied {
            Copied::Done { .. } | Copied::WriteDown { .. } => Some(ANOTHER_COPY),
            Copied::NoChange | Copied::Locked | Copied::NoneThere => Some(common::TRY_AGAIN),
            Copied::Same | Copied::Never => None,
        };
        let action = action.map(|words| Action::press(words.of(language)));
        // The person can type a password where the blank may have one.
        let has_password = matches!(copied, Copied::NoChange | Copied::Locked) && sort == Sort::Card;
        let more = has_password.then(|| PASSWORD.of(language));
        to.view("copy.over", &View { action, more, ..View::new(Name(title), Content::Message(message)) });
    }
}

fn password_of(password: u32, language: Language) -> Text<48> {
    Text::from_format(format_args!("{} {password:08X}", PASSWORD.of(language)))
}
