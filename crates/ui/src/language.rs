// SPDX-License-Identifier: GPL-3.0-only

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

    /// How the device is held, in the words of every settings screen.
    pub const fn turn(self, turn: Turn) -> &'static str {
        self.text().turn(turn)
    }

    /// What that setting is called.
    pub const fn grip(self) -> &'static str {
        self.text().grip
    }

    pub(crate) const fn text(self) -> &'static Text {
        match self {
            Self::English => &ENGLISH,
            Self::Portuguese => &PORTUGUESE,
        }
    }
}

/// Every sentence a person reads. A missing translation does not compile.
pub(crate) struct Text {
    pub tagline: &'static str,
    pub menu: &'static str,
    pub language: &'static str,
    pub open: &'static str,
    pub change: &'static str,
    pub use_it: &'static str,
    pub grip: &'static str,
    pub landscape: &'static str,
    pub left_handed: &'static str,
    pub portrait: &'static str,
    pub about: &'static str,
    pub version: &'static str,
    pub about_body: &'static str,
    pub quick: &'static str,
    pub lock: &'static str,
    pub turn_it: &'static str,
    pub sound: &'static str,
    pub go_home: &'static str,
    pub turn_off: &'static str,
    pub waiting: &'static str,
    pub press_back: &'static str,
    pub hold_back: &'static str,
    pub passcode: &'static str,
    pub arrows_and_ok: &'static str,
    pub wrong: &'static str,
    /// Followed by how many seconds are left.
    pub wrong_wait: &'static str,
}

impl Text {
    pub const fn turn(&self, turn: Turn) -> &'static str {
        match turn {
            Turn::Landscape => self.landscape,
            Turn::LeftHanded => self.left_handed,
            Turn::Portrait => self.portrait,
        }
    }
}

const ENGLISH: Text = Text {
    tagline: "Just starting",
    menu: "Menu",
    language: "Language",
    open: "Open",
    change: "Change",
    use_it: "Use",
    grip: "Grip",
    landscape: "Sideways",
    left_handed: "Left hand",
    portrait: "Upright",
    about: "About",
    version: concat!("Version ", env!("CARGO_PKG_VERSION")),
    about_body: "Unofficial and free, under GPL 3.0",
    quick: "Shortcuts",
    lock: "Lock",
    turn_it: "Turn",
    sound: "Sound",
    go_home: "Go home",
    turn_off: "Turn off",
    waiting: "Something is waiting",
    press_back: "Press Back",
    hold_back: "Hold Back",
    passcode: "Passcode",
    arrows_and_ok: "Arrows and OK",
    wrong: "Wrong. Try again",
    wrong_wait: "Wrong. Wait",
};

const PORTUGUESE: Text = Text {
    tagline: "Só começando",
    menu: "Menu",
    language: "Idioma",
    open: "Abrir",
    change: "Mudar",
    use_it: "Usar",
    grip: "Posição",
    landscape: "Deitado",
    left_handed: "Canhoto",
    portrait: "Em pé",
    about: "Sobre",
    version: concat!("Versão ", env!("CARGO_PKG_VERSION")),
    about_body: "Não oficial e livre, sob GPL 3.0",
    quick: "Atalhos",
    lock: "Bloquear",
    turn_it: "Girar tela",
    sound: "Som",
    go_home: "Ir ao início",
    turn_off: "Desligar",
    waiting: "Algo espera você",
    press_back: "Aperte Voltar",
    hold_back: "Segure Voltar",
    passcode: "Código",
    arrows_and_ok: "Setas e OK",
    wrong: "Errado. Tente de novo",
    wrong_wait: "Errado. Espere",
};
