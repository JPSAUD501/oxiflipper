// SPDX-License-Identifier: GPL-3.0-only

//! What the screens say.

use oxiflipper_design::{Line, Text};
pub use oxiflipper_packages::words::*;
use oxiflipper_ui::{Both, Language};
pub use oxiflipper_updating::{reason, step};

pub const UPDATE: Both = Both("Update", "Atualização");
pub const LOOKING: Both = Both("Looking for a new version", "Procurando uma versão nova");
pub const INSTALL_THIS: Both = Both("Install this?", "Instalar esta?");
/// A program asks before the device looked at the package, so it knows no better.
pub const A_MINUTE: Both = Both("It takes a minute", "Leva um minuto");
pub const MORE: Both = Both("More", "Mais");
pub const CLOSE: Both = Both("Close", "Fechar");

/// What whoever is a little afraid wants to know first.
pub const NOTHING_LOST: Both = Both("Nothing of yours is lost", "Nada seu se perde");
pub const SAME: Both = Both("You have this one already", "Você já tem esta");
pub const OLDER: Both = Both("It is older than yours", "É mais antiga que a sua");

pub const OTHER: Both =
    Both("It takes the place of Oxiflipper\nYour files stay", "Fica no lugar do Oxiflipper\nSeus arquivos ficam");
/// It brings another radio stack, or expects other option bytes, and neither is ever written.
pub const BLUETOOTH: Both = Both("Bluetooth stays as it is", "O Bluetooth fica como está");
pub const CHIP_STAYS: Both = Both("Chip settings stay as they are", "Os ajustes do chip ficam como estão");
/// Nobody signs a package yet.
pub const UNSIGNED: Both =
    Both("Not signed: install it only if you trust who made it", "Sem assinatura: instale só se confia em quem fez");

pub const UP_TO_DATE: Both = Both("Up to date", "Tudo em dia");
pub const NOTHING_NEW: Both = Both("No new version here", "Nenhuma versão nova");
pub const COME_ON_IT: Both = Both("Updates come on it", "As atualizações vêm nele");

pub const CHIP_OPTIONS: Both = Both("Chip", "Chip");
pub const SETTINGS_STAY: Both = Both("Its settings stay", "Os ajustes ficam");
pub const BATTERY_PART: Both = Both("Battery", "Bateria");

pub const NO_UPDATER: Both = Both("Our updater is missing", "Falta o instalador");
pub const PUT_OURS_BESIDE: Both =
    Both("Put a package of Oxiflipper in \"update\" too", "Ponha também um pacote do Oxiflipper em \"update\"");

pub const OTHER_FLIPPER: Both = Both("Not for this Flipper", "Não serve neste Flipper");
pub const OTHER_MODEL: Both = Both("It was made for another model", "Foi feito para outro modelo");
pub const TOO_OLD: Both = Both("Too old to install", "Antigo demais");
pub const GET_NEWER: Both = Both("Get a newer package", "Pegue um pacote mais novo");
pub const MAKE_ROOM: Both = Both("Delete something from it", "Apague algo dele");

/// While a program has a package checked, and nothing more.
pub const CHANGES_NOTHING: Both = Both("only looking", "só olhando");
pub const YOU_STOPPED: Both = Both("You stopped it", "Você parou");
pub const AS_IT_WAS: Both = Both("Nothing was lost", "Nada se perdeu");
pub const NOT_INSTALLED: Both = Both("Not installed", "Não instalou");

pub const UPDATED: Both = Both("Updated", "Atualizado");
pub const AS_BEFORE: Both = Both("It is here! Everything is as you left it", "Chegou! Tudo seu está como antes");
pub const NEXT: Both = Both("Next", "Próxima");
pub const NO_FILES: Both = Both("Files for the SD card are missing", "Faltam arquivos no cartão SD");
pub const SETTINGS_LOST: Both = Both("Some settings did not come back", "Alguns ajustes não voltaram");
pub const NEWS: Both = Both("What is new", "Novidades");

pub const VERSIONS: Both = Both("Versions", "Versões");
pub const BACKUP: Both = Both("Backup", "Backup");
pub const REPAIR_FILES: Both = Both("Repair files", "Reparar");
pub const LAST: Both = Both("Last time", "Última vez");
pub const ENDED: Both = Both("How it ended", "Como terminou");
pub const HELP: Both = Both("If it stops", "Se travar");
pub const NONE_YET: Both = Both("None yet", "Nenhuma ainda");
pub const COPY_ONE: Both = Both("Copy a package to the folder \"update\"", "Copie um pacote para a pasta \"update\"");

pub const SAVE_NOW: Both = Both("Save now", "Salvar");
pub const SAVING: Both = Both("Saving", "Salvando");
pub const SAVED: Both = Both("Saved", "Salvo");
pub const IN_BACKUP: Both =
    Both("In \"backup\", without the passcode and pairings", "Em \"backup\", sem o código e os pareamentos");
pub const NOT_SAVED: Both = Both("Not saved", "Não salvou");
pub const CHECK_CARD: Both = Both("Check the SD card", "Veja o cartão SD");
pub const CHANGE_ALL: Both = Both("Change all settings?", "Trocar os ajustes?");
pub const SAVED_FIRST: Both = Both("Those of now are saved first", "Os de agora são salvos antes");
pub const RESTORE: Both = Both("Restore", "Devolver");
pub const RESTORING: Both = Both("Restoring", "Devolvendo");
pub const RESTORED: Both = Both("Restored", "Devolvido");
pub const AS_IN_COPY: Both = Both("The passcode and pairings stay", "O código e os pareamentos ficam");
pub const ONLY_MOMENTUM: Both =
    Both("This copy only had settings of Momentum", "Esta cópia só tinha ajustes do Momentum");
pub const NOT_RESTORED: Both = Both("Not restored", "Não devolveu");
pub const COPY_DAMAGED: Both = Both("The copy is damaged. Nothing has changed", "A cópia tem defeito. Nada mudou");
pub const COPY_NEWER: Both =
    Both("A newer version made the copy. Nothing has changed", "Uma versão mais nova fez a cópia. Nada mudou");

pub const READY: Both = Both("Ready", "Pronto");
pub const PUTS_BACK: Both = Both("It puts back what is missing", "Repõe o que falta");
pub const REPAIR: Both = Both("Repair", "Reparar");
pub const PUTTING_BACK: Both = Both("Putting files back", "Repondo os arquivos");
pub const YOURS_STAY: Both = Both("Yours stay as they are", "Os seus ficam como estão");
pub const YOURS_TO_TRASH: Both = Both("Yours go to the trash", "Os seus vão para a lixeira");
pub const ALL_THERE: Both = Both("All there", "Tudo no lugar");
pub const STOPPED: Both = Both("Stopped", "Parou");
pub const BACK_STAYS: Both = Both("What was put back stays", "O que voltou fica");
pub const COPY_IT: Both =
    Both("Copy it to the SD card, or use a computer", "Copie-o para o cartão SD, ou use um computador");
pub const NOT_REPAIRED: Both = Both("Not repaired", "Não reparou");
pub const PUT_OURS: Both = Both("Put ours back?", "Repor os nossos?");
pub const SEE_WHICH: Both = Both("See which", "Ver quais");
pub const CHANGED: Both = Both("Changed", "Mudados");

pub const PARTS_MISSING: Both = Both("Parts are missing", "Faltam partes");
pub const OTHER_BUILD: Both = Both(
    "It is not the package that you installed. Copy that one",
    "Este não é o pacote que você instalou. Copie aquele",
);
pub const TRASH: Both = Both("Trash", "Lixeira");
pub const WHICH_ONES: Both = Both("Which ones", "Quais");
pub const NOT_OPENED: Both = Both("It does not open", "Não abre");
pub const NOT_THERE: Both = Both("It is not there any more", "Não está mais lá");

pub const NO_UPDATE: Both = Both("No update yet", "Nenhuma ainda");

pub const FROM_COMPUTER: Both = Both("From a PC", "Por um PC");
pub const CONNECT: Both = Both("Connect the cable", "Ligue o cabo");
pub const TO_LEAVE: Both = Both("To leave, hold Left and Back", "Para sair, segure Esquerda e Voltar");
pub const RECOVERY: Both = Both("Recovery", "Recuperar");
pub const BLUE_LIGHT: Both = Both("The light goes blue", "A luz fica azul");
pub const RECOVERY_KEYS: Both =
    Both("OK: from the card. Left: from a PC. Back: off", "OK: do cartão. Esquerda: por um PC. Voltar: desliga");

pub const STEP: Both = Both("Step", "Etapa");
pub const REASON: Both = Both("Reason", "Motivo");
pub const CODE: Both = Both("Code", "Código");
pub const FOLDER: Both = Both("Folder", "Pasta");
pub const MADE_BY: Both = Both("Made by", "Feito por");
pub const UNKNOWN: Both = Both("Unknown", "Desconhecido");
pub const BLUETOOTH_PART: Both = Both("Bluetooth", "Bluetooth");
pub const WHEN: Both = Both("When", "Quando");
pub const FROM: Both = Both("From", "De");
pub const TO: Both = Both("To", "Para");
pub const RESULT: Both = Both("Result", "Resultado");
pub const ASKED_BY: Both = Both("Asked by", "Quem pediu");
pub const YOU: Both = Both("You", "Você");
pub const A_PROGRAM: Both = Both("A program", "Um programa");
pub const IN_TRASH: Both = Both("In the trash", "Na lixeira");
pub const LEFT: Both = Both("Another firmware", "Outro firmware");

pub const HELP_TEXT: Both = Both(
    "Does not answer: hold Left and Back for 5 seconds.\n\
     Still nothing: take the cable out and hold Back for 30 seconds.\n\
     Starts and stops again: hold Left and Back, let go of Back, and keep Left. The recovery opens. Its light is blue: OK \
     installs from the SD card, Left waits for a computer, and Back turns it off.\n\
     Nothing on the display: hold Left, Back and OK, let go of Left and Back, and keep OK for 5 seconds. The display stays \
     dark. Now a computer can install a firmware.\n\
     With the cable out, Back and Left, or Back and OK, held for 30 seconds do the same after cutting the power.\n\
     Nothing at all: take the battery out and put it back.",
    "Não responde: segure Esquerda e Voltar por 5 segundos.\n\
     Nada ainda: tire o cabo e segure Voltar por 30 segundos.\n\
     Liga e trava de novo: segure Esquerda e Voltar, solte Voltar e continue com Esquerda. A recuperação abre. A luz dela é \
     azul: OK instala do cartão SD, Esquerda espera um computador e Voltar desliga.\n\
     Nada na tela: segure Esquerda, Voltar e OK, solte Esquerda e Voltar e continue com OK por 5 segundos. A tela fica \
     apagada. Agora um computador pode instalar um firmware.\n\
     Sem o cabo, Voltar e Esquerda, ou Voltar e OK, segurados por 30 segundos fazem o mesmo depois de cortar a energia.\n\
     Nada mesmo: tire a bateria e coloque de novo.",
);

/// Letters of a folder that still fit in the question.
const LONGEST: usize = 20;

/// Nobody signs a package yet, so where it comes from is all that there is to know about it.
pub fn unsigned(folder: &str, language: Language) -> Line {
    let name = folder.rsplit('/').next().unwrap_or_default();
    let cut = name.char_indices().nth(LONGEST).map(|(at, _)| Line::from_format(format_args!("{}...", &name[..at])));
    match (language, cut.as_ref().map_or(name, Line::as_str)) {
        (Language::English, "") => Line::of("Not signed. From the SD card"),
        (Language::Portuguese, "") => Line::of("Sem assinatura. Do cartão SD"),
        (Language::English, folder) => Line::from_format(format_args!("Not signed. In \"{folder}\"")),
        (Language::Portuguese, folder) => Line::from_format(format_args!("Sem assinatura. Em \"{folder}\"")),
    }
}

/// The battery is said in the same breath, so that nobody comes back for it.
pub fn and_battery(words: &str, language: Language) -> Line {
    let battery = match language {
        Language::English => ". The battery is low too",
        Language::Portuguese => ". E a bateria está fraca",
    };
    Line::from_format(format_args!("{words}{battery}"))
}

/// "40 MB more are needed". Nobody counted them when it is 0.
pub fn missing(kilobytes: u32, language: Language) -> Line {
    if kilobytes == 0 {
        return Line::of(MAKE_ROOM.of(language));
    }
    let (count, unit) = if kilobytes < 1024 { (kilobytes, "KB") } else { (kilobytes.div_ceil(1024), "MB") };
    match language {
        Language::English => Line::from_format(format_args!("{count} {unit} more are needed")),
        Language::Portuguese => Line::from_format(format_args!("Faltam {count} {unit}")),
    }
}

pub fn you_have(version: &str, language: Language) -> Line {
    match language {
        Language::English => Line::from_format(format_args!("You have {version}. Copy a new one to the SD card")),
        Language::Portuguese => {
            Line::from_format(format_args!("Você tem a {version}. Copie uma nova para o cartão SD"))
        }
    }
}

pub fn is_newest(version: &str, language: Language) -> Line {
    match language {
        Language::English => Line::from_format(format_args!("{version} is the newest")),
        Language::Portuguese => Line::from_format(format_args!("A {version} é a mais nova")),
    }
}

/// That nothing is lost, and what to do now, when there is something.
pub fn still_here(version: &str, then: &str, language: Language) -> Line {
    let between = if then.is_empty() { "" } else { ". " };
    match language {
        Language::English => Line::from_format(format_args!("{version} is still here{between}{then}")),
        Language::Portuguese => Line::from_format(format_args!("A {version} continua aqui{between}{then}")),
    }
}

/// "3 files that you changed are in the trash".
pub fn in_trash(count: u32, language: Language) -> Line {
    match (language, count) {
        (Language::English, 1) => Line::of("1 file that you changed is in the trash"),
        (Language::English, _) => Line::from_format(format_args!("{count} files that you changed are in the trash")),
        (Language::Portuguese, 1) => Line::of("1 arquivo que você mudou está na lixeira"),
        (Language::Portuguese, _) => {
            Line::from_format(format_args!("{count} arquivos que você mudou estão na lixeira"))
        }
    }
}

/// "12 files were put back", and how many of them are parts of the firmware, or how many were left as they are.
pub fn put_back(back: u32, parts: u32, left: u32, language: Language) -> Line {
    match (language, back, left) {
        (Language::English, _, 0) if parts > 0 => {
            Line::from_format(format_args!("{back} put back, {parts} of them parts of the firmware"))
        }
        (Language::Portuguese, _, 0) if parts > 0 => {
            Line::from_format(format_args!("{back} repostos, {parts} deles partes do firmware"))
        }
        (Language::English, 0, 0) => Line::of("Nothing was missing"),
        (Language::Portuguese, 0, 0) => Line::of("Não faltava nada"),
        (Language::English, 1, 0) => Line::of("1 file was put back"),
        (Language::Portuguese, 1, 0) => Line::of("1 arquivo reposto"),
        (Language::English, _, 0) => Line::from_format(format_args!("{back} files were put back")),
        (Language::Portuguese, _, 0) => Line::from_format(format_args!("{back} arquivos repostos")),
        (Language::English, ..) => Line::from_format(format_args!("{back} put back, {left} as you left them")),
        (Language::Portuguese, ..) => Line::from_format(format_args!("{back} repostos, {left} como você deixou")),
    }
}

pub fn changed_files(count: u32, language: Language) -> Line {
    match (language, count) {
        (Language::English, 1) => Line::of("1 changed file"),
        (Language::English, _) => Line::from_format(format_args!("{count} changed files")),
        (Language::Portuguese, 1) => Line::of("1 arquivo mudado"),
        (Language::Portuguese, _) => Line::from_format(format_args!("{count} arquivos mudados")),
    }
}

pub fn no_package(version: &str, language: Language) -> Line {
    match language {
        Language::English => Line::from_format(format_args!("No package of {version}")),
        Language::Portuguese => Line::from_format(format_args!("Falta o pacote da {version}")),
    }
}

const MONTHS: [Both; 12] = [
    Both("Jan", "jan"),
    Both("Feb", "fev"),
    Both("Mar", "mar"),
    Both("Apr", "abr"),
    Both("May", "mai"),
    Both("Jun", "jun"),
    Both("Jul", "jul"),
    Both("Aug", "ago"),
    Both("Sep", "set"),
    Both("Oct", "out"),
    Both("Nov", "nov"),
    Both("Dec", "dez"),
];

/// A date as it is in the name of a copy, "2026-12-25", as the person says it: "25 dez 26". It fits on a line of
/// portrait. What comes after it stays.
pub fn date(date: &str, language: Language) -> Text<40> {
    let part = |range| date.get(range).unwrap_or_default();
    let month = part(5..7).parse::<usize>().ok().and_then(|month| MONTHS.get(month.checked_sub(1)?));
    match month.filter(|_| part(4..5) == "-" && part(7..8) == "-") {
        Some(month) => Text::from_format(format_args!(
            "{} {} {}{}",
            part(8..10).trim_start_matches('0'),
            month.of(language),
            part(2..4),
            date.get(10..).unwrap_or_default()
        )),
        None => Text::of(date),
    }
}

pub fn too_low(percent: u8, language: Language) -> Line {
    match language {
        Language::English => Line::from_format(format_args!("{percent} %, too low")),
        Language::Portuguese => Line::from_format(format_args!("{percent} %, muito fraca")),
    }
}

/// "1.19.0 here, 1.20.0 in the package": the radio stack that is there, when it said so, and the one of the package.
pub fn radios(there: Option<[u8; 6]>, brings: [u8; 6], language: Language) -> Line {
    let [new_major, new_minor, new_sub, ..] = brings;
    let new = format_args!("{new_major}.{new_minor}.{new_sub}");
    let Some([major, minor, sub, ..]) = there else {
        return match language {
            Language::English => Line::from_format(format_args!("{new} in the package")),
            Language::Portuguese => Line::from_format(format_args!("{new} no pacote")),
        };
    };
    let here = format_args!("{major}.{minor}.{sub}");
    match language {
        Language::English => Line::from_format(format_args!("{here} here, {new} in the package")),
        Language::Portuguese => Line::from_format(format_args!("{here} aqui, {new} no pacote")),
    }
}
