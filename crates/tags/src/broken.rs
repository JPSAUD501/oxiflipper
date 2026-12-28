// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Action, Content, Icon, Label, Line, Message, Page, Picture, Scroll, Text, View};
use oxiflipper_files::{Error, Fault};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Both, Language, Shown, Stays, words::common};

const DOES_NOT_OPEN: Both = Both("It does not open", "Não abre");
const DAMAGED: Both = Both("Damaged", "Com defeito");
const TYPE: Both = Both("Unknown type", "Tipo desconhecido");
const VERSION: Both = Both("Made by a newer version", "De uma versão mais nova");
const NOT_A_CARD: Both = Both("Not a card file", "Não é de cartão");
const GONE: Both = Both("It was deleted or moved", "Foi apagado ou movido");
const NOT_YET: Both = Both("Not in this version yet", "Ainda não nesta versão");
const IN_USE: Both = Both("Name in use", "Nome em uso");
const LONG_NAME: Both = Both("The name is too long", "Nome longo demais");

/// Why something with a file did not work, in a few words. What is wrong with the SD card is for the shell to say.
pub const fn why(code: ProblemCode) -> Both {
    match code {
        ProblemCode::NotFound => GONE,
        ProblemCode::Damaged | ProblemCode::Invalid => DAMAGED,
        ProblemCode::Unsupported => TYPE,
        ProblemCode::Exists => IN_USE,
        ProblemCode::TooLong => LONG_NAME,
        _ => common::FAILED,
    }
}

/// What is wrong with a file, and where. It is an [`Error`] that a screen can keep.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Wrong {
    pub line: u32,
    pub flaw: Flaw,
}

/// A [`Fault`].
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub enum Flaw {
    OtherKind,
    OtherVersion(u32),
    /// The field with this key.
    Missing(Text<32>),
    Unknown,
    NotText,
    NotNumber,
    NotHex,
    NotSwitch,
    OutOfRange,
    TooLong,
    TooFew,
    TooMany,
}

impl From<Error> for Wrong {
    fn from(Error { line, fault }: Error) -> Self {
        let flaw = match fault {
            Fault::OtherKind => Flaw::OtherKind,
            Fault::OtherVersion(version) => Flaw::OtherVersion(version),
            Fault::Missing(key) => Flaw::Missing(Text::of(key)),
            Fault::Unknown => Flaw::Unknown,
            Fault::NotText => Flaw::NotText,
            Fault::NotNumber => Flaw::NotNumber,
            Fault::NotHex => Flaw::NotHex,
            Fault::NotSwitch => Flaw::NotSwitch,
            Fault::OutOfRange => Flaw::OutOfRange,
            Fault::TooLong => Flaw::TooLong,
            Fault::TooFew => Flaw::TooFew,
            Fault::TooMany => Flaw::TooMany,
        };
        Self { line, flaw }
    }
}

/// A file that does not open, and why.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub enum Broken {
    /// What is in it is wrong, on this line.
    Inside(Wrong),
    /// It was not even read.
    Outside(ProblemCode),
    /// It is for another area, which did not open.
    Elsewhere(ProblemCode),
}

impl Broken {
    /// What a program is told.
    pub const fn code(&self) -> ProblemCode {
        match self {
            Self::Inside(Wrong { flaw: Flaw::Unknown | Flaw::OtherVersion(_), .. }) => ProblemCode::Unsupported,
            Self::Inside(_) => ProblemCode::Damaged,
            Self::Outside(code) | Self::Elsewhere(code) => *code,
        }
    }

    const fn words(&self) -> Both {
        match self {
            Self::Inside(Wrong { flaw: Flaw::OtherKind, .. }) => NOT_A_CARD,
            Self::Inside(Wrong { flaw: Flaw::OtherVersion(_), .. }) => VERSION,
            Self::Inside(Wrong { flaw: Flaw::Unknown, .. }) => TYPE,
            Self::Inside(_) => DAMAGED,
            Self::Outside(code) => why(*code),
            Self::Elsewhere(ProblemCode::TooManyOpen) => common::TOO_MANY,
            Self::Elsewhere(_) => NOT_YET,
        }
    }

    /// The line and the reason. There are none for a file that was not read.
    fn details(&self, language: Language) -> Option<Line> {
        let Self::Inside(Wrong { line, flaw }) = self else { return None };
        let missing;
        let reason = match flaw {
            Flaw::Missing(key) => {
                let key = key.as_str();
                missing = match language {
                    Language::English => Line::from_format(format_args!("\"{key}\" is missing")),
                    Language::Portuguese => Line::from_format(format_args!("Falta \"{key}\"")),
                };
                missing.as_str()
            }
            Flaw::OtherKind => Both("It says that it is something else", "Diz que é outra coisa").of(language),
            Flaw::OtherVersion(_) => VERSION.of(language),
            Flaw::Unknown => Both("This type is not known", "Este tipo não é conhecido").of(language),
            Flaw::NotText => Both("It is not text", "Não é texto").of(language),
            Flaw::NotNumber => Both("It is not a number", "Não é um número").of(language),
            Flaw::NotHex => Both("A byte is two digits from 0 to F", "Um byte tem dois dígitos de 0 a F").of(language),
            Flaw::NotSwitch => Both("It is neither true nor false", "Não é nem true nem false").of(language),
            Flaw::OutOfRange => Both("No card has these numbers", "Nenhum cartão tem estes números").of(language),
            Flaw::TooLong => Both("It is too long", "É longo demais").of(language),
            Flaw::TooFew => Both("Some bytes are missing", "Faltam bytes").of(language),
            Flaw::TooMany => Both("There are too many bytes", "Há bytes demais").of(language),
        };
        // What is wrong with all of the file is on no line.
        if *line == 0 {
            return Some(Line::of(reason));
        }
        Some(match language {
            Language::English => Line::from_format(format_args!("Line {line}\n{reason}")),
            Language::Portuguese => Line::from_format(format_args!("Linha {line}\n{reason}")),
        })
    }

    pub const fn has_details(&self) -> bool {
        matches!(self, Self::Inside(_))
    }

    pub fn show(&self, title: Label<'_>, to: &mut Shown<'_>, language: Language) {
        let message = Message {
            picture: Picture::Icon(Icon::Warning),
            heading: DOES_NOT_OPEN.of(language),
            body: self.words().of(language),
            progress: None,
        };
        let action = self.has_details().then(|| Action::press(common::DETAILS.of(language)));
        to.view("broken", &View { action, ..View::new(title, Content::Message(message)) });
    }

    pub fn show_details(&self, title: Label<'_>, scroll: &Scroll, to: &mut Shown<'_>, language: Language) {
        let text = self.details(language).unwrap_or_default();
        to.view("broken.details", &View::new(title, Content::Page(Page::new(text.as_str(), scroll))));
    }
}
