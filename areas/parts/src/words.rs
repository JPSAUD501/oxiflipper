// SPDX-License-Identifier: GPL-3.0-only

//! What the screens say. Nobody outside of here knows what a part is, so none of them says it: it is about NFC, or about
//! the SD card.

use oxiflipper_design::{Line, Text};
use oxiflipper_ui::{Both, Language};

pub const TITLE: Both = Both("SD card", "Cartão SD");
pub const ENDED: Both = Both("How it ended", "Como terminou");
pub const ON_IT: Both = Both("Part of the Flipper is on it", "Parte do Flipper está nele");
pub const LOOKING: Both = Both("Looking at the SD card", "Olhando o cartão SD");

pub const MISSING: Both = Both("Not on the SD card", "Falta no cartão SD");
pub const DAMAGED: Both = Both("Damaged", "Com defeito");
pub const OLDER: Both = Both("Older version", "Versão antiga");
pub const NEWER: Both = Both("Newer version", "Versão nova");
pub const OTHER: Both = Both("Another version", "Outra versão");

pub const RESTARTS: Both = Both("The Flipper puts it back and restarts", "O Flipper repõe e reinicia");
pub const CHANGES: Both = Both("The Flipper changes to it, and restarts", "O Flipper muda para ela e reinicia");

pub const HOW: Both = Both("How", "Como");
pub const LOOK_AGAIN: Both = Both("Look again", "Olhar");

pub const IN_USE: Both = Both("In use", "Em uso");
pub const LET_GO: Both = Both("Something else is using the SD card", "Algo mais está usando o cartão SD");

pub const RESTARTING: Both = Both("Putting it back", "Repondo");
pub const ALL_HERE: Both = Both("All there", "Tudo no lugar");
pub const CAN_OPEN: Both = Both("It opens again", "Já abre de novo");
pub const NOT_BACK: Both = Both("Not put back", "Não repôs");
pub const DAMAGED_AGAIN: Both = Both("Damaged again", "Estragou de novo");
pub const TRY_ANOTHER: Both = Both("Try another SD card", "Tente outro cartão SD");

pub fn versions(card: &str, here: &str, language: Language) -> Line {
    match language {
        Language::English => {
            Line::from_format(format_args!("The SD card has {card}. The Flipper puts {here} back and restarts"))
        }
        Language::Portuguese => {
            Line::from_format(format_args!("O cartão SD tem a {card}. O Flipper repõe a {here} e reinicia"))
        }
    }
}

pub fn copy(here: &str, language: Language) -> Line {
    match language {
        Language::English => Line::from_format(format_args!("Copy the package of {here} to the SD card")),
        Language::Portuguese => Line::from_format(format_args!("Copie o pacote da {here} para o cartão SD")),
    }
}

pub fn only(other: &str, language: Language) -> Line {
    match language {
        Language::English => Line::from_format(format_args!("Only {other} is here")),
        Language::Portuguese => Line::from_format(format_args!("Só tem a {other}")),
    }
}

/// Where the packages are.
fn page() -> &'static str {
    let page = env!("CARGO_PKG_REPOSITORY");
    page.strip_prefix("https://").unwrap_or(page)
}

pub fn how(here: &str, language: Language) -> Text<400> {
    let page = page();
    match language {
        Language::English => Text::from_format(format_args!(
            "1. On a computer, open {page} and get the package of {here}.\n\
             2. Put the SD card in the computer.\n\
             3. Copy the whole folder of the package into the folder \"update\".\n\
             4. Put the SD card back here."
        )),
        Language::Portuguese => Text::from_format(format_args!(
            "1. Em um computador, abra {page} e baixe o pacote da {here}.\n\
             2. Coloque o cartão SD no computador.\n\
             3. Copie a pasta inteira do pacote para a pasta \"update\".\n\
             4. Coloque o cartão SD de volta aqui."
        )),
    }
}
