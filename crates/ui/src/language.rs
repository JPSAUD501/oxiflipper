// SPDX-License-Identifier: GPL-3.0-only

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Language {
    English,
    Portuguese,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::English, Self::Portuguese];

    /// Its name in the language itself, so a person finds it whatever the current one is.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Portuguese => "Português",
        }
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
    pub menu: &'static str,
    pub language: &'static str,
    pub about: &'static str,
    pub about_lines: [&'static str; 3],
}

const ENGLISH: Text = Text {
    menu: "Menu",
    language: "Language",
    about: "About",
    about_lines: [concat!("Version ", env!("CARGO_PKG_VERSION")), "Unofficial firmware", "Free, under GPL 3.0"],
};

const PORTUGUESE: Text = Text {
    menu: "Menu",
    language: "Idioma",
    about: "Sobre",
    about_lines: [concat!("Versão ", env!("CARGO_PKG_VERSION")), "Firmware não oficial", "Livre, sob GPL 3.0"],
};
