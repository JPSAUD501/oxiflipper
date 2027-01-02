// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Text;
use oxiflipper_ports::mods::{Bus, Refusal, Right, Wiring};
use oxiflipper_ui::{
    Both, Language,
    words::{card, common},
};

use crate::Reason;

pub use common::{ALLOW, DETAILS, NO, OPENING, TRY_AGAIN};

pub const MODS: Both = Both("Mods", "Mods");
pub const ALL: Both = Both("All", "Todos");
pub const FIND: Both = Both("Find", "Procurar");
pub const FIND_A_MOD: Both = Both("Find a mod", "Procurar mod");
pub const GAMES: Both = Both("Games", "Jogos");
pub const ALL_MODS: Both = Both("All mods", "Todos os mods");
pub const OPEN_WITH: Both = Both("Open with", "Abrir com");
pub const SPACE: Both = Both("Space", "Espaço");
pub const ERASE: Both = Both("Erase", "Apagar");
pub const EVERYTHING: Both = Both("All", "Tudo");

pub const NONE_YET: Both = Both("None yet", "Nenhum ainda");
pub const COPY_THEM: Both = Both("Copy them to apps on the SD card", "Copie para apps no cartão SD");
/// Those that come with the device, when they are missing. It is all that fits under a screen that is upright.
pub const PUT_BACK: Both = Both("Install ours", "Os nossos");
/// Right over the row that finds.
pub const MORE_OF_THEM: Both = Both("And more", "Há mais");
pub const USE_FIND: Both = Both("Use Find", "Use Procurar");
pub const KEPT_ON_IT: Both = Both("Mods are kept on it", "Os mods ficam nele");
pub const NOTHING_FOUND: Both = Both("Nothing found", "Nada encontrado");
pub const SHORTER: Both = Both("Try a shorter word", "Tente uma palavra menor");

/// All that can be done with a mod, and is known about it.
pub const MORE: Both = Both("More", "Mais");
pub const MAY_DO: Both = Both("Allowed to", "Permissões");
pub const ITS_FILES: Both = Both("Its files", "Arquivos");
pub const FAVORITE: Both = Both("Favorite", "Favorito");
pub const MOVE: Both = Both("Move", "Mover");
pub const DELETE: Both = Both("Delete", "Apagar");
pub const DELETE_IT: Both = Both("Delete it?", "Apagar?");
pub const FOR_GOOD: Both = Both("Delete for good?", "Apagar de vez?");
pub const TO_TRASH: Both = Both("To trash", "À lixeira");

pub const WHAT_FOR: Both = Both("What for", "Para quê");
pub const VERSION: Both = Both("Version", "Versão");
pub const MADE_BY: Both = Both("Made by", "Feito por");
pub const UNKNOWN: Both = Both("Unknown", "Não se sabe");
pub const SIZE: Both = Both("Size", "Tamanho");
pub const ONLY_ITS_OWN: Both = Both("Only its own files", "Só os arquivos dele");
pub const PINS: Both = Both("Pins", "Pinos");
pub const SENDS: Both = Both("Transmits", "Transmite");
pub const MADE_FOR: Both = Both("Made for", "Feito para");
pub const LICENSE: Both = Both("License", "Licença");
pub const FILE: Both = Both("File", "Arquivo");
pub const REASON: Both = Both("Reason", "Motivo");
pub const ERROR: Both = Both("Error", "Erro");
pub const THIS_ONE_HAS: Both = Both("This one has", "Este tem");

pub const TRUST: Both = Both("Trust this one?", "Confiar nele?");
pub const NOBODY_KNOWS: Both = Both("We do not know who made it", "Não sabemos quem fez");
pub const NOBODY_KNOWS_AND_SENDS: Both = Both("Maker unknown, and it transmits", "Autor desconhecido, e transmite");
pub const NEWER: Both = Both("Newer version?", "Versão nova?");
pub const GETS_ITS_FILES: Both = Both("It gets the files and the key", "Fica com os arquivos e a chave");
pub const ANOTHER_ONE: Both = Both("Another", "Outro mod");
pub const NEWER_ONE: Both = Both("Newer one", "Mais novo");
pub const TRANSMITS: Both = Both("This mod transmits", "Este mod transmite");
pub const ON_A_KEY: Both = Both("Only on a key that you press", "Só na tecla que você apertar");
pub const UPDATE: Both = Both("Update", "Atualizar");

pub const FAVORITES: Both = Both("Favorites", "Favoritos");
pub const INSTALLING: Both = Both("Installing", "Instalando");
pub const INSTALLED: Both = Both("Installed", "Instalado");
pub const DELETING: Both = Both("Deleting", "Apagando");
pub const DELETED: Both = Both("Deleted", "Apagado");
pub const IN_THE_TRASH: Both = Both("In the trash", "Na lixeira");

pub const WRITE_TO_IT: Both = Both("Write to it", "Gravar nela");

/// What a problem that is not of the mod says, and what to do about it.
pub const fn not_done(why: Reason) -> (Both, Both) {
    const NOT_DONE: Both = Both("It did not work", "Não deu certo");
    match why {
        Reason::Failed => (NOT_DONE, Both("Nothing was changed", "Nada mudou")),
        Reason::NotDeleted => (NOT_DONE, Both("Part of it may still be there", "Uma parte pode ter ficado")),
        Reason::Damaged => (NOT_DONE, Both("The file is damaged", "O arquivo está com defeito")),
        Reason::FavoritesFull => {
            (Both("Favorites are full", "Favoritos cheios"), Both("Take one out first", "Tire um antes"))
        }
        Reason::Busy => (
            Both("Another mod is open", "Outro mod está aberto"),
            Both("Close it, and this one opens", "Feche-o para abrir este"),
        ),
        Reason::IsOpen => (Both("This mod is open", "Este mod está aberto"), Both("Close it first", "Feche-o antes")),
        Reason::NotHere => {
            (Both("Not in this version", "Não nesta versão"), Both("It comes in a later one", "Vem em uma próxima"))
        }
        Reason::TooManyOpen => (common::TOO_MANY, common::GO_BACK_A_FEW),
        Reason::PartMissing => {
            (Both("Part missing", "Falta uma parte"), Both("It is not on the SD card", "Não está no cartão SD"))
        }
        Reason::NotRead => (card::NOT_READ, card::TRY_ANOTHER),
    }
}

/// What it may do, under [`MAY_DO`].
pub const fn right(right: Right) -> Both {
    match right {
        Right::Keyboard => Both("Type on a PC", "Digitar no PC"),
        Right::AllFiles => Both("See your files", "Ver arquivos"),
        Right::Write => Both("Change files", "Mudar arquivos"),
        Right::Pins => Both("Use the pins", "Usar pinos"),
        Right::Radio => Both("Hear the radio", "Ouvir o rádio"),
        Right::Card => Both("Read cards", "Ler cartões"),
        Right::Internet => Both("Use internet", "Usar internet"),
        Right::Accessory => Both("Be an accessory", "Ser um acessório"),
        Right::Terminal => Both("Use the terminal", "Usar o terminal"),
        Right::Identity => Both("Know which Flipper", "Saber qual Flipper é"),
    }
}

/// The same in a word, for a row that has its switch beside it and is not selected.
pub const fn right_in_short(right: Right) -> Both {
    match right {
        Right::Keyboard => Both("Type", "Digitar"),
        Right::AllFiles => Both("Files", "Arquivos"),
        Right::Write => Both("Change", "Mudar"),
        Right::Pins => Both("Pins", "Pinos"),
        Right::Radio => Both("Radio", "Rádio"),
        Right::Card => Both("Cards", "Cartões"),
        Right::Internet => Both("Internet", "Internet"),
        Right::Accessory => Both("Accessory", "Acessório"),
        Right::Terminal => Both("Terminal", "Terminal"),
        Right::Identity => Both("Which one", "Qual é"),
    }
}

/// Why it does not open, as the details and the list say it.
pub const fn reason(refusal: Refusal) -> Both {
    match refusal {
        Refusal::Gone => Both("Its file is gone", "O arquivo sumiu"),
        Refusal::Damaged => Both("Damaged", "Com defeito"),
        Refusal::Untold => Both("No description", "Sem descrição"),
        Refusal::TooOld => Both("Too old", "Antigo demais"),
        Refusal::TooNew => Both("Too new", "Novo demais"),
        Refusal::OtherFirmware => Both("Another firmware", "Outro firmware"),
        Refusal::Missing => Both("Needs what is not here", "Pede o que não há"),
        Refusal::NoFiles => Both("Its files are missing", "Faltam arquivos dele"),
        Refusal::OtherDevice => Both("For another device", "Para outro aparelho"),
        Refusal::Part => Both("A part of another mod", "Parte de outro mod"),
        Refusal::TooBig => Both("Not enough memory", "Falta memória"),
        Refusal::Broke => Both("It broke", "Deu erro"),
    }
}

/// The same in every language, for whoever asks somebody else about it.
pub const fn code(refusal: Refusal) -> &'static str {
    match refusal {
        Refusal::Gone => "gone",
        Refusal::Damaged => "broken",
        Refusal::Untold => "no_manifest",
        Refusal::TooOld => "too_old",
        Refusal::TooNew => "too_new",
        Refusal::OtherFirmware => "other_firmware",
        Refusal::Missing => "missing",
        Refusal::NoFiles => "needs_files",
        Refusal::OtherDevice => "other_device",
        Refusal::Part => "not_alone",
        Refusal::TooBig => "too_big",
        Refusal::Broke => "stopped",
    }
}

/// What a person can do about it. There are fewer of these than reasons.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Remedy {
    Find,
    Update,
    TryAgain,
    None,
}

/// What a problem says, and what helps.
pub const fn problem(refusal: Refusal) -> (Both, Both, Remedy) {
    const DOES_NOT_OPEN: Both = Both("It does not open", "Não abre");
    const INSTALL_AGAIN: Both = Both("Install it again", "Instale de novo");
    match refusal {
        Refusal::Gone => (Both("It is not there any more", "Não está mais lá"), INSTALL_AGAIN, Remedy::Find),
        Refusal::Damaged | Refusal::Untold => (DOES_NOT_OPEN, INSTALL_AGAIN, Remedy::Find),
        Refusal::TooOld | Refusal::OtherFirmware => {
            (DOES_NOT_OPEN, Both("Look for a new one in Mods", "Procure um novo em Mods"), Remedy::Find)
        }
        Refusal::TooNew | Refusal::Missing | Refusal::NoFiles => {
            (DOES_NOT_OPEN, Both("Update Oxiflipper first", "Atualize o Oxiflipper antes"), Remedy::Update)
        }
        Refusal::OtherDevice | Refusal::Part | Refusal::TooBig => {
            (DOES_NOT_OPEN, Both("It was not made to open here", "Não foi feito para abrir aqui"), Remedy::None)
        }
        Refusal::Broke => (Both("Stopped", "Parado"), Both("It had a problem", "Teve um problema"), Remedy::TryAgain),
    }
}

/// "42 KB", "1.2 MB".
pub fn size(bytes: u32, language: Language) -> Text<16> {
    const KILOBYTE: u32 = 1024;
    const MEGABYTE: u32 = 1024 * KILOBYTE;
    if bytes < KILOBYTE {
        return Text::from_format(format_args!("{bytes} B"));
    }
    if bytes < MEGABYTE {
        return Text::from_format(format_args!("{} KB", bytes / KILOBYTE));
    }
    let point = if language == Language::English { '.' } else { ',' };
    Text::from_format(format_args!("{}{point}{} MB", bytes / MEGABYTE, bytes % MEGABYTE * 10 / MEGABYTE))
}

/// "13 and 14, serial".
pub fn wiring(wiring: &Wiring, language: Language) -> Text<64> {
    use core::fmt::Write as _;
    let mut text = Text::default();
    let count = wiring.pins.iter().filter(|pin| **pin != 0).count();
    let and = Both(" and ", " e ").of(language);
    for (at, pin) in wiring.pins.iter().filter(|pin| **pin != 0).enumerate() {
        let before = match at {
            0 => "",
            _ if at + 1 == count => and,
            _ => ", ",
        };
        // There is room for six numbers and one word.
        let _ = write!(text, "{before}{pin}");
    }
    if let Some(bus) = wiring.bus {
        let name = match bus {
            Bus::Serial => "serial",
            Bus::Spi => "SPI",
            Bus::I2c => "I2C",
        };
        let _ = write!(text, "{}{name}", if count > 0 { ", " } else { "" });
    }
    text
}
