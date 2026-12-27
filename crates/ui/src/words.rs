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
    pub const fn of(self, language: Language) -> &'static str {
        match language {
            Language::English => self.0,
            Language::Portuguese => self.1,
        }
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

/// What more than one area says, so that all of them say it the same way.
pub mod common {
    use super::Both;

    pub const OPEN: Both = Both("Open", "Abrir");
    pub const CHANGE: Both = Both("Change", "Mudar");
    pub const USE: Both = Both("Use", "Usar");
    pub const SEND: Both = Both("Send", "Enviar");
    /// What Back does while something goes on.
    pub const STOP: Both = Both("Stop", "Parar");
    pub const TRY_AGAIN: Both = Both("Try again", "Repetir");
    pub const CLOSE: Both = Both("Close", "Fechar");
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
    /// The last row of a list that has more than there is room for, and what is said when nothing more fits.
    pub const NOT_ALL: Both = Both("Not all fit", "Só cabe isto");
    /// So many screens are open, each with something to lose, that there is no room for one more.
    pub const TOO_MANY: Both = Both("Go back first", "Volte antes");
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
pub(crate) const SOUND: Both = Both("Sound", "Som");
pub(crate) const VOLUME: Both = Both("Volume", "Volume");
pub(crate) const DISPLAY_LIGHT: Both = Both("Display light", "Luz da tela");
pub(crate) const SETTINGS: Both = Both("Settings", "Ajustes");
pub(crate) const BLUETOOTH: Both = Both("Bluetooth", "Bluetooth");
/// The mod or the script that is open.
pub(crate) const CLOSE: Both = Both("Close", "Fechar");
pub(crate) const TURN_OFF: Both = Both("Turn off", "Desligar");
pub(crate) const WAITING: Both = Both("Something is waiting", "Algo espera você");
pub(crate) const PRESS_BACK: Both = Both("Press Back", "Aperte Voltar");
pub(crate) const HOLD_BACK: Both = Both("Hold Back", "Segure Voltar");
pub(crate) const PASSCODE: Both = Both("Passcode", "Código");
pub(crate) const ARROWS_AND_OK: Both = Both("Arrows and OK", "Setas e OK");
pub(crate) const ONE_WRONG: Both = Both("1 wrong. Try again", "1 erro. Tente de novo");
pub(crate) const LAST_TRY: Both = Both("Last try, then it deletes everything", "Última chance antes de apagar tudo");
/// Followed by how many seconds are left.
pub(crate) const WRONG_WAIT: Both = Both("Wrong. Wait", "Errado. Espere");
/// That it was wrong could not be written down. Followed by how many seconds are left.
pub(crate) const NOT_COUNTED: Both = Both("Memory failed. Wait", "Memória falhou. Espere");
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
pub(crate) const GOT_IT: Both = Both("Got it", "Entendi");
pub(crate) const IS_OFF: Both = Both("It is off", "Está desligado");
pub(crate) const UNPLUG: Both = Both("Unplug the cable. Any key turns it on", "Tire o cabo. Uma tecla liga de novo");
pub(crate) const REMOVE_PASSCODE: Both = Both("Remove passcode?", "Tirar o código?");
pub(crate) const REST_STAYS: Both = Both("Everything else stays", "O resto fica como está");
pub(crate) const KEEP: Both = Both("Keep", "Manter");
pub(crate) const REMOVE: Both = Both("Remove", "Tirar");
