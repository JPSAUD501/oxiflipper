// SPDX-License-Identifier: GPL-3.0-only

//! What a person reads. A sentence is there in every language or it does not compile, and one that nothing shows is a
//! warning, because each is a constant of its own.

use oxiflipper_design::Turn;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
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

/// What more than one area says, so that all of them say it the same way.
pub mod common {
    use super::Both;

    pub const OPEN: Both = Both("Open", "Abrir");
    pub const CHANGE: Both = Both("Change", "Mudar");
    pub const USE: Both = Both("Use", "Usar");
    pub const SEND: Both = Both("Send", "Enviar");
    /// What Back does while something goes on.
    pub const STOP: Both = Both("Stop", "Parar");
    pub const NEVER: Both = Both("Never", "Nunca");
    pub const ALLOWED: Both = Both("Allowed", "Permitido");
    /// Whoever asked did not wait for the answer.
    pub const EXPIRED: Both = Both("Expired", "Expirou");
    pub const FAILED: Both = Both("Failed", "Falhou");
    pub const NO_CARD: Both = Both("No SD card", "Sem cartão SD");
    /// So many screens are open, each with something to lose, that there is no room for one more.
    pub const TOO_MANY: Both = Both("Go back first", "Volte antes");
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
pub(crate) const LOCKED: Both = Both("Locked", "Bloqueado");
pub(crate) const ERASING: Both = Both("Deleting all", "Apagando tudo");
pub(crate) const TEN_WRONG: Both = Both("Ten wrong passcodes", "Dez códigos errados");
pub(crate) const IS_OFF: Both = Both("It is off", "Está desligado");
pub(crate) const UNPLUG: Both = Both("Unplug the cable. Any key turns it on", "Tire o cabo. Uma tecla liga de novo");
pub(crate) const REMOVE_PASSCODE: Both = Both("Remove passcode?", "Tirar o código?");
pub(crate) const REST_STAYS: Both = Both("Everything else stays", "O resto fica como está");
pub(crate) const KEEP: Both = Both("Keep", "Manter");
pub(crate) const REMOVE: Both = Both("Remove", "Tirar");
