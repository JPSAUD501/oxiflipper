// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Action, Detail, Icon, Message, Row, Signal};

use crate::{Both, Change, Language, Trouble, files::message};

/// Why something of an app is not on the card, said in the same way in all of them: with [`NotSaved::row`] among other
/// things to do, or with [`NotSaved::sentence`] under what it is about. An app that is only there to keep something has
/// [`Trouble::message`] on all of its screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotSaved {
    Card(Trouble),
    /// The card that is in now has a game of another time, and that one is not lost for this one.
    Another,
}

struct Why {
    alone: &'static str,
    sentence: &'static str,
}

const NAME: Both<&str> = Both { english: "Not saved", portuguese: "Não salvo" };
const TRY_AGAIN: Both<&str> = Both { english: "Try again", portuguese: "De novo" };

/// What OK does where a card said no: the same thing once more.
pub const fn try_again(language: Language) -> Action<'static> {
    Action::press(TRY_AGAIN.of(language))
}

impl NotSaved {
    const fn why(self) -> Both<Why> {
        match self {
            Self::Card(Trouble::NoCard) => Both {
                english: Why { alone: "No SD card", sentence: "Not saved: no SD card" },
                portuguese: Why { alone: "Sem cartão SD", sentence: "Não salvo: sem cartão SD" },
            },
            Self::Card(Trouble::Full) => Both {
                english: Why { alone: "Card is full", sentence: "Not saved: card is full" },
                portuguese: Why { alone: "Cartão cheio", sentence: "Não salvo: cartão cheio" },
            },
            Self::Card(Trouble::Protected) => Both {
                english: Why { alone: "Read only", sentence: "Not saved: read only" },
                portuguese: Why { alone: "Só leitura", sentence: "Não salvo: só leitura" },
            },
            Self::Card(Trouble::InUse) => Both {
                english: Why { alone: "Card in use", sentence: "Not saved: card in use" },
                portuguese: Why { alone: "Cartão em uso", sentence: "Não salvo: cartão em uso" },
            },
            Self::Card(Trouble::Taken | Trouble::Gone | Trouble::BadName | Trouble::NotAllowed | Trouble::Damaged) => {
                Both {
                    english: Why { alone: "Card error", sentence: "Not saved: card error" },
                    portuguese: Why { alone: "Erro no cartão", sentence: "Não salvo: erro no cartão" },
                }
            }
            Self::Another => Both {
                english: Why { alone: "Other game there", sentence: "Not saved: other game there" },
                portuguese: Why { alone: "Há outro jogo", sentence: "Não salvo: há outro jogo" },
            },
        }
    }

    /// Says it, among the rows of a list. OK on it saves again, and [`NotSaved::tried_again`] is what came of that. It is
    /// there for as long as it is so, and a list never opens on it.
    pub fn row(self, language: Language) -> Row<'static> {
        let why = self.why().of(language).alone;
        Row::new(*NAME.of(language), try_again(language)).detail(Detail::Text(why.into()))
    }

    /// The same in one line: "Not saved: no SD card".
    pub const fn sentence(self, language: Language) -> &'static str {
        self.why().of(language).sentence
    }

    /// The same on all of a screen.
    pub fn message(self, language: Language) -> Message<'static> {
        const ANOTHER: Both<Message<'_>> = Both {
            english: message(Icon::SdCard, "Other game there", "It stays on the SD card"),
            portuguese: message(Icon::SdCard, "Há outro jogo", "Ele fica no cartão SD"),
        };
        match self {
            Self::Card(trouble) => trouble.message(language),
            Self::Another => *ANOTHER.of(language),
        }
    }

    pub const fn tried_again(is_saved: bool) -> Change {
        Change::Says(if is_saved { Signal::Done } else { Signal::Failed })
    }
}

impl From<Trouble> for NotSaved {
    fn from(trouble: Trouble) -> Self {
        Self::Card(trouble)
    }
}
