// SPDX-License-Identifier: GPL-3.0-only

//! What the screens say. Nobody outside of here knows what a part is, so none of them says it: it is about NFC, or about
//! the SD card.

use oxiflipper_design::{Line, Text};
use oxiflipper_packages::words as package;
use oxiflipper_ui::{Both, Language, words::common};

oxiflipper_ui::always! {
    pub(crate) enum Word {
        TITLE = Both("SD card", "Cartão SD"),
        ENDED = Both("How it ended", "Como terminou"),
        ON_IT = Both("Part of the Flipper is on it", "Parte do Flipper está nele"),
        LOOKING = Both("Looking at the SD card", "Olhando o cartão SD"),
        MISSING = Both("Not on the SD card", "Falta no cartão SD"),
        DAMAGED = Both("Damaged", "Com defeito"),
        OLDER = Both("Older version", "Versão antiga"),
        NEWER = Both("Newer version", "Versão nova"),
        OTHER = Both("Another version", "Outra versão"),
        RESTARTS = Both("The Flipper puts it back and restarts", "O Flipper repõe e reinicia"),
        CHANGES = Both("The Flipper changes to it, and restarts", "O Flipper muda para ela e reinicia"),
        HOW = Both("How", "Como"),
        LOOK_AGAIN = Both("Look again", "Olhar"),
        IN_USE = Both("In use", "Em uso"),
        LET_GO = Both("Something else is using the SD card", "Algo mais está usando o cartão SD"),
        ALL_HERE = Both("All there", "Tudo no lugar"),
        CAN_OPEN = Both("It opens again", "Já abre de novo"),
        NOT_BACK = Both("Not put back", "Não repôs"),
        DAMAGED_AGAIN = Both("Damaged again", "Estragou de novo"),
        TRY_ANOTHER = Both("Try another SD card", "Tente outro cartão SD"),
        INSTALL = package::INSTALL,
        PUT_BACK = package::PUT_BACK,
        TRUST = package::TRUST,
        UNSIGNED = package::UNSIGNED,
        BATTERY = package::BATTERY,
        PLUG_IT = package::PLUG_IT,
        NOT_WHOLE = package::NOT_WHOLE,
        COPY_ALL = package::COPY_ALL,
        BAD_PACKAGE = package::DAMAGED,
        COPY_AGAIN = package::COPY_AGAIN,
        NOT_OFF = package::NOT_OFF,
        DID_NOT_START = package::DID_NOT_START,
        NOTHING_CHANGED = package::NOTHING_CHANGED,
        INSTALLING = oxiflipper_updating::INSTALLING,
        TRY_AGAIN = common::TRY_AGAIN,
        STOP = common::STOP,
        NO = common::NO,
        CLOSE = common::CLOSE,
        OPEN = common::OPEN,
    }
}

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
