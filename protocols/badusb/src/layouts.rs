// SPDX-License-Identifier: GPL-3.0-only

use crate::Layout;

/// One of the layouts that need no card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BuiltIn {
    /// Of its file, without the end: "pt-BR".
    pub name: &'static str,
    file: &'static [u8; Layout::FILE_SIZE],
}

macro_rules! built_in {
    ($($name:literal)*) => {
        &[$(BuiltIn { name: $name, file: include_bytes!(concat!("../layouts/", $name, ".kl")) }),*]
    };
}

impl BuiltIn {
    /// Those that Momentum has on its card, as it has them (GPL-3.0). The first is [`Layout::US`].
    pub const ALL: &'static [Self] = built_in! {
        "en-US" "en-UK" "pt-BR" "pt-PT" "es-ES" "es-LA" "fr-FR" "fr-FR-mac" "fr-BE" "fr-CA" "fr-CH" "de-CH" "de-DE"
        "de-DE-mac" "it-IT" "it-IT-mac" "nl-NL" "da-DA" "nb-NO" "sv-SE" "fi-FI" "cz_CS" "sk-SK" "si-SI" "hr-HR" "ba-BA"
        "hu-HU" "tr-TR" "dvorak" "colemak"
    };

    pub fn find(name: &str) -> Option<&'static Self> {
        Self::ALL.iter().find(|layout| layout.name.eq_ignore_ascii_case(name))
    }

    pub fn layout(&self) -> Layout {
        Layout::of(self.file)
    }
}
