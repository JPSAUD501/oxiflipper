// SPDX-License-Identifier: GPL-3.0-only

//! What a person reads. A sentence is there in every language or it does not compile, and one that nothing shows is a
//! warning, because each is a constant of its own.

use oxiflipper_design::{Text, Turn};
use oxiflipper_stays::Stays;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Language {
    English,
    Portuguese,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::English, Self::Portuguese];

    /// Its name in the language itself, so a person finds it whatever the current one is.
    pub const fn name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Portuguese => "Português",
        }
    }
}

/// The same words in both languages, English first. A sentence is always one of these, whole: never put one together
/// from pieces.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Both(pub &'static str, pub &'static str);

impl Both {
    /// There once, or each place that says something would choose for itself.
    #[inline(never)]
    pub const fn of(&self, language: Language) -> &'static str {
        match language {
            Language::English => self.0,
            Language::Portuguese => self.1,
        }
    }
}

/// Words that are ours, in the language of the person: [`Both`], or a name from a [`words!`](crate::words!) list.
pub trait Spoken {
    fn within(self, language: Language) -> &'static str;
}

impl Spoken for Both {
    fn within(self, language: Language) -> &'static str {
        self.of(language)
    }
}

/// [`Both`], with the letters themselves, for what is kept: the words of an area are gone with its code. Where an area
/// knows of only a few causes, it keeps which one it is, which is smaller.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Words([Text<80>; 2]);

impl From<Both> for Words {
    fn from(Both(english, portuguese): Both) -> Self {
        let words = Self([Text::of(english), Text::of(portuguese)]);
        debug_assert!(words.0[0].as_str() == english && words.0[1].as_str() == portuguese, "it is too long to keep");
        words
    }
}

impl Words {
    pub fn of(&self, language: Language) -> &str {
        match language {
            Language::English => self.0[0].as_str(),
            Language::Portuguese => self.0[1].as_str(),
        }
    }
}

/// The words of a [`words!`](crate::words!) list, one after the other in one text.
#[doc(hidden)]
pub struct Packed {
    pub text: &'static str,
    /// Where each of them begins, and at the end where the last one ends.
    pub starts: &'static [u16],
}

/// What is the same in both languages is there once.
const fn is_same(both: Both) -> bool {
    let (one, other) = (both.0.as_bytes(), both.1.as_bytes());
    let mut at = 0;
    while at < one.len() && at < other.len() && one[at] == other[at] {
        at += 1;
    }
    at == one.len() && at == other.len()
}

/// As it is in the list, from `at`, which counts the languages too.
const fn part(all: &[Both], at: usize) -> &'static str {
    let both = all[at / 2];
    if at.is_multiple_of(2) {
        both.0
    } else if is_same(both) {
        ""
    } else {
        both.1
    }
}

impl Packed {
    pub fn get(&self, at: usize, language: Language) -> &'static str {
        let Some(&[english, portuguese, end]) = self.starts.get(at * 2..at * 2 + 3) else { return "" };
        let is_second = language == Language::Portuguese && portuguese < end;
        let (start, end) = if is_second { (portuguese, end) } else { (english, portuguese) };
        self.text.get(start.into()..end.into()).unwrap_or_default()
    }

    pub const fn length(all: &[Both]) -> usize {
        let (mut length, mut at) = (0, 0);
        while at < all.len() * 2 {
            length += part(all, at).len();
            at += 1;
        }
        assert!(length <= u16::MAX as usize, "the list is too long, so make two of it");
        length
    }

    pub const fn letters<const LENGTH: usize>(all: &[Both]) -> [u8; LENGTH] {
        let (mut letters, mut end, mut at) = ([0; LENGTH], 0, 0);
        while at < all.len() * 2 {
            let words = part(all, at).as_bytes();
            letters.split_at_mut(end).1.split_at_mut(words.len()).0.copy_from_slice(words);
            end += words.len();
            at += 1;
        }
        letters
    }

    pub const fn starts<const COUNT: usize>(all: &[Both]) -> [u16; COUNT] {
        let (mut starts, mut at) = ([0; COUNT], 1);
        while at < COUNT {
            starts[at] = starts[at - 1] + part(all, at - 1).len() as u16;
            at += 1;
        }
        starts
    }
}

/// Makes a list of what an area says, each with a name of its own. A [`Both`] takes 16 bytes wherever it is used, before
/// its letters. A name from a list takes one or two, and 4 in the list, so an area with many words is KBs smaller.
///
/// ```
/// use oxiflipper_ui::{Both, Language, words, words::common};
///
/// words! {
///     enum Word {
///         OPEN = common::OPEN,
///         STATE = Both("State", "Estado"),
///     }
/// }
///
/// assert_eq!([OPEN.of(Language::English), STATE.of(Language::Portuguese)], ["Open", "Estado"]);
/// ```
#[macro_export]
macro_rules! words {
    ($(#[$about:meta])* $vis:vis enum $Word:ident { $($(#[$note:meta])* $NAME:ident = $words:expr,)+ }) => {
        $(#[$about])*
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        $vis enum $Word {
            $($(#[$note])* $NAME,)+
        }
        #[allow(unused_imports)]
        $vis use $Word::*;

        impl $Word {
            const ALL: &'static [$crate::Both] = &[$($words),+];

            #[inline(never)]
            $vis fn of(self, language: $crate::Language) -> &'static str {
                use $crate::words::Packed;
                const TEXT: &str = {
                    const LETTERS: [u8; Packed::length($Word::ALL)] = Packed::letters($Word::ALL);
                    match core::str::from_utf8(&LETTERS) {
                        Ok(text) => text,
                        Err(_) => panic!(),
                    }
                };
                static STARTS: [u16; $Word::ALL.len() * 2 + 1] = Packed::starts($Word::ALL);
                Packed { text: TEXT, starts: &STARTS }.get(self as usize, language)
            }

            /// For what wants a [`Both`], and only in a constant: elsewhere it brings a second list with it.
            #[allow(dead_code)]
            $vis const fn both(self) -> $crate::Both {
                Self::ALL[self as usize]
            }
        }

        impl $crate::words::Spoken for $Word {
            fn within(self, language: $crate::Language) -> &'static str {
                self.of(language)
            }
        }
    };
}

/// What more than one area says, so that all of them say it the same way.
pub mod common {
    use super::Both;

    pub const OPEN: Both = Both("Open", "Abrir");
    pub const CHANGE: Both = Both("Change", "Mudar");
    pub const USE: Both = Both("Use", "Usar");
    pub const SEND: Both = Both("Send", "Enviar");
    /// What leaves a screen that has nothing more to be done on it.
    pub const DONE: Both = Both("Done", "Pronto");
    /// What Back does while something goes on.
    pub const STOP: Both = Both("Stop", "Parar");
    pub const TRY_AGAIN: Both = Both("Try again", "Repetir");
    pub const CLOSE: Both = Both("Close", "Fechar");
    pub const GOT_IT: Both = Both("Got it", "Entendi");
    pub const NEVER: Both = Both("Never", "Nunca");
    pub const NO: Both = Both("No", "Não");
    pub const KEEP: Both = Both("Keep", "Manter");
    pub const ALLOW: Both = Both("Allow", "Permitir");
    pub const DETAILS: Both = Both("Details", "Detalhes");
    /// What stands in the place of what is on its way.
    pub const OPENING: Both = Both("Opening", "Abrindo");
    pub const ALLOWED: Both = Both("Allowed", "Permitido");
    /// Whoever asked did not wait for the answer.
    pub const EXPIRED: Both = Both("Expired", "Expirou");
    pub const FAILED: Both = Both("Failed", "Falhou");
    /// The switch at the end of a page that can be one of the favorites, and what it is called where that has no room.
    pub const IN_FAVORITES: Both = Both("In favorites", "Nos favoritos");
    pub const FAVORITE: Both = Both("Favorite", "Favorito");
    /// The last row of a list that has more than there is room for, and what is said when nothing more fits.
    pub const NOT_ALL: Both = Both("List is full", "Lista cheia");
    /// The device puts away by itself what it can. This is for when all that is open has something to lose, which is only
    /// for the person to decide.
    pub const TOO_MANY: Both = Both("Too much is open", "Muita coisa aberta");
    pub const GO_BACK_A_FEW: Both = Both("Go back a few screens and try again", "Volte algumas telas e tente de novo");
    /// The same, where there is only room for the way out.
    pub const GO_BACK_FIRST: Both = Both("Go back first", "Volte antes");
    /// Parts of the firmware that the card does not have any more.
    pub const PUT_BACK: Both = Both("Put back", "Repor");
    /// Nobody knows more than that.
    pub const DOES_NOT_OPEN: Both = Both("It does not open", "Não abre");
    pub const GO_BACK: Both = Both("Go back and try again", "Volte e tente de novo");
    /// Under the name of this device, for who has to find it on the other one.
    pub const CHOOSE_IN_BLUETOOTH: Both =
        Both("Choose it in Bluetooth on the PC or phone", "Escolha no Bluetooth do PC ou celular");
}

/// What a person reads when the card is in the way, whatever they were doing.
pub mod card {
    use super::Both;

    pub const TITLE: Both = Both("SD card", "Cartão SD");
    pub const MISSING: Both = Both("No SD card", "Sem cartão SD");
    pub const PUT_ONE_IN: Both = Both("Put one in to save things", "Coloque um para salvar");
    pub const GONE: Both = Both("SD card taken out", "Cartão SD retirado");
    pub const PUT_BACK: Both = Both("Put it back to go on", "Coloque de volta para continuar");
    pub const LEAVE: Both = Both("Leave", "Sair");
    pub const NOT_READ: Both = Both("SD card not read", "Cartão SD não lido");
    pub const TRY_ANOTHER: Both =
        Both("Take it out and put it in again, or try another", "Tire e coloque de novo, ou tente outro");
    pub const FULL: Both = Both("The SD card is full", "O cartão SD está cheio");
    pub const DELETE_FIRST: Both = Both("Delete something first", "Apague algo antes");
    /// The switch on its side is set, so nothing can be saved on it.
    pub const LOCKED: Both = Both("The card is locked", "O cartão está travado");
    pub const ONLY_OPENS: Both = Both("It opens things, and saves nothing", "Ele abre as coisas, mas não salva");
}

/// How the device is held.
pub const fn turn(turn: Turn) -> Both {
    match turn {
        Turn::Landscape => Both("Sideways", "Deitado"),
        Turn::LeftHanded => Both("Left hand", "Canhoto"),
        Turn::Portrait => Both("Upright", "Em pé"),
    }
}

/// What the settings of the device are called.
pub const GRIP: Both = Both("Grip", "Posição");
pub const LANGUAGE: Both = Both("Language", "Idioma");

pub(crate) const QUICK: Both = Both("Shortcuts", "Atalhos");
pub(crate) const LOCK: Both = Both("Lock", "Bloquear");
pub(crate) const TURN: Both = Both("Turn", "Girar tela");
pub const SOUND: Both = Both("Sound", "Som");
pub const VIBRATION: Both = Both("Vibration", "Vibração");
pub const VOLUME: Both = Both("Volume", "Volume");
pub const DISPLAY_LIGHT: Both = Both("Display light", "Luz da tela");
pub(crate) const SETTINGS: Both = Both("Settings", "Ajustes");
/// The same beside its bar.
pub(crate) const LIGHT: Both = Both("Light", "Luz");
pub const BLUETOOTH: Both = Both("Bluetooth", "Bluetooth");
/// The mod or the script that is open.
pub(crate) const CLOSE: Both = Both("Close", "Fechar");
pub const TURN_OFF: Both = Both("Turn off", "Desligar");
pub(crate) const WAITING: Both = Both("Something is waiting", "Algo espera você");
pub(crate) const PASSCODE: Both = Both("Passcode", "Código");
pub(crate) const ARROWS_AND_OK: Both = Both("Arrows and\u{a0}OK", "Setas e\u{a0}OK");
pub(crate) const ONE_WRONG: Both = Both("1 wrong. Try again", "1 erro. Tente de novo");
pub(crate) const LAST_TRY: Both = Both("Last try, then it deletes everything", "Última chance antes de apagar tudo");
/// Followed by how many seconds are left.
pub(crate) const WRONG_WAIT: Both = Both("Wrong. Wait", "Errado. Espere");
/// That it was wrong could not be written down, which helps nobody to know. Followed by how many seconds are left.
pub(crate) const NOT_COUNTED: Both = Both("Wait", "Espere");
pub(crate) const LOCKED: Both = Both("Locked", "Bloqueado");
pub(crate) const ERASING: Both = Both("Deleting all", "Apagando tudo");
pub(crate) const TEN_WRONG: Both = Both("Ten wrong passcodes", "Dez códigos errados");
pub(crate) const NOT_ERASED: Both = Both("It did not finish", "Não terminou");
pub(crate) const STAYS_LOCKED: Both = Both("It stays locked until all is deleted", "Fica bloqueado até apagar tudo");
pub(crate) const ERASED: Both = Both("All deleted", "Tudo apagado");
/// Nothing that could say which of the two it was is left.
pub(crate) const IS_AS_NEW: Both =
    Both("You chose this, or ten passcodes were wrong", "Você pediu, ou erraram dez códigos");
pub(crate) const CARD_STAYED: Both = Both("Not all of it", "Não foi tudo");
pub(crate) const CARD_IS_READABLE: Both = Both(
    "The settings are gone. Some of the card may be readable",
    "Os ajustes sumiram. Ainda dá para ler algo do cartão",
);
pub(crate) const RESET: Both = Both("Reset", "Restaurado");
pub(crate) const CARD_IS_AS_IT_WAS: Both =
    Both("Settings and passcode are gone. The card is as it was", "Sem ajustes nem código. O cartão está como estava");
/// It was kept, and nothing here can read it.
pub(crate) const CODE_LOST: Both = Both("Passcode lost", "Código perdido");
pub(crate) const ONLY_ERASING: Both = Both("It only opens if you delete everything", "Só abre se você apagar tudo");
pub(crate) const DELETE: Both = Both("Delete", "Apagar");
pub(crate) const IS_OFF: Both = Both("It is off", "Está desligado");
pub(crate) const UNPLUG: Both = Both("Unplug the cable. Any key turns it on", "Tire o cabo. Uma tecla liga de novo");
pub(crate) const REMOVE_PASSCODE: Both = Both("Remove passcode?", "Tirar o código?");
pub(crate) const REST_STAYS: Both = Both("Everything else stays", "O resto fica como está");
pub(crate) const KEEP: Both = Both("Keep", "Manter");
pub(crate) const REMOVE: Both = Both("Remove", "Tirar");
