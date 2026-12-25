// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Action, Content, Icon, Line, Message, Name, Page, Picture, Scroll, View};
use oxiflipper_files::{Error, Fault};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Both, Language, Shown, words::common};

use crate::DETAILS;

const DOES_NOT_OPEN: Both = Both("It does not open", "Não abre");
const DAMAGED: Both = Both("Damaged", "Com defeito");
const TYPE: Both = Both("Unknown type", "Tipo desconhecido");
const VERSION: Both = Both("Made by a newer version", "De uma versão mais nova");
const NOT_A_CARD: Both = Both("Not a card file", "Não é de cartão");
const GONE: Both = Both("It is not there any more", "Não está mais lá");
const NOT_READ: Both = Both("SD card not read", "Cartão SD não lido");
const NO_SD_CARD: Both = Both("No SD card", "Sem cartão SD");
const FULL: Both = Both("SD card is full", "Cartão SD cheio");
const NOT_YET: Both = Both("Not in this version yet", "Ainda não nesta versão");
const IN_USE: Both = Both("Name in use", "Nome em uso");

/// Why something with a file did not work, in a few words.
pub const fn why(code: ProblemCode) -> Both {
    match code {
        ProblemCode::NoCard => NO_SD_CARD,
        ProblemCode::NotFound => GONE,
        ProblemCode::Invalid => DAMAGED,
        ProblemCode::Unsupported => TYPE,
        ProblemCode::Full => FULL,
        ProblemCode::Exists => IN_USE,
        _ => NOT_READ,
    }
}

/// A file that does not open, and why.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Broken {
    /// What is in it is wrong, on this line.
    Inside(Error),
    /// It was not even read.
    Outside(ProblemCode),
    /// It is for another area, which did not open.
    Elsewhere(ProblemCode),
}

impl Broken {
    /// What a program is told.
    pub const fn code(self) -> ProblemCode {
        match self {
            Self::Inside(Error { fault: Fault::Unknown | Fault::OtherVersion(_), .. }) => ProblemCode::Unsupported,
            Self::Inside(_) => ProblemCode::Invalid,
            Self::Outside(code) | Self::Elsewhere(code) => code,
        }
    }

    const fn words(self) -> Both {
        match self {
            Self::Inside(Error { fault: Fault::OtherKind, .. }) => NOT_A_CARD,
            Self::Inside(Error { fault: Fault::OtherVersion(_), .. }) => VERSION,
            Self::Inside(Error { fault: Fault::Unknown, .. }) => TYPE,
            Self::Inside(_) => DAMAGED,
            Self::Outside(code) => why(code),
            Self::Elsewhere(ProblemCode::Busy) => common::TOO_MANY,
            Self::Elsewhere(_) => NOT_YET,
        }
    }

    /// The line and the reason. There are none for a file that was not read.
    fn details(self, language: Language) -> Option<Line> {
        let Self::Inside(Error { line, fault }) = self else { return None };
        let missing;
        let reason = match fault {
            Fault::Missing(key) => {
                missing = match language {
                    Language::English => Line::from_format(format_args!("\"{key}\" is missing")),
                    Language::Portuguese => Line::from_format(format_args!("Falta \"{key}\"")),
                };
                missing.as_str()
            }
            Fault::OtherKind => Both("It says that it is something else", "Diz que é outra coisa").of(language),
            Fault::OtherVersion(_) => VERSION.of(language),
            Fault::Unknown => Both("This type is not known", "Este tipo não é conhecido").of(language),
            Fault::NotText => Both("It is not text", "Não é texto").of(language),
            Fault::NotNumber => Both("It is not a number", "Não é um número").of(language),
            Fault::NotHex => Both("A byte is two digits from 0 to F", "Um byte tem dois dígitos de 0 a F").of(language),
            Fault::NotSwitch => Both("It is neither true nor false", "Não é nem true nem false").of(language),
            Fault::OutOfRange => Both("No card has these numbers", "Nenhum cartão tem estes números").of(language),
            Fault::TooLong => Both("It is too long", "É longo demais").of(language),
            Fault::TooFew => Both("Some bytes are missing", "Faltam bytes").of(language),
            Fault::TooMany => Both("There are too many bytes", "Há bytes demais").of(language),
        };
        Some(match language {
            Language::English => Line::from_format(format_args!("Line {line}\n{reason}")),
            Language::Portuguese => Line::from_format(format_args!("Linha {line}\n{reason}")),
        })
    }

    pub const fn has_details(self) -> bool {
        matches!(self, Self::Inside(_))
    }

    pub fn show(self, name: &str, to: &mut Shown<'_>, language: Language) {
        let message = Message {
            picture: Picture::Icon(Icon::Warning),
            heading: DOES_NOT_OPEN.of(language),
            body: self.words().of(language),
            progress: None,
        };
        let action = self.has_details().then(|| Action::press(DETAILS.of(language)));
        to.view("broken", &View { action, ..View::new(Name(name), Content::Message(message)) });
    }

    pub fn show_details(self, name: &str, scroll: &Scroll, to: &mut Shown<'_>, language: Language) {
        let text = self.details(language).unwrap_or_default();
        to.view("broken.details", &View::new(Name(name), Content::Page(Page::new(text.as_str(), scroll))));
    }
}
