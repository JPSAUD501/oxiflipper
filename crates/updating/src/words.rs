// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Line;
use oxiflipper_ui::{Both, Language, words::card};
use oxiflipper_update::{Part, Problem, Reason, Step};

/// What the device does until it restarts, and what the updater does after it.
pub const CHECKING: Both = Both("Checking", "Conferindo");
pub const INSTALLING: Both = Both("Installing", "Instalando");
/// What Back does as long as nothing has changed. It says that it does no harm, because whoever updates may be afraid of
/// that.
pub const SAFE_TO_STOP: Both = Both("Safe to stop", "Pode parar");
/// The same place, from when on it is not.
pub const KEEP_ON: Both = Both("Keep it on", "Deixe ligado");
// Beside "Installing" in landscape, and alone on a line of portrait.
pub const LEFT: Both = Both("", "faltam ");
pub const SECONDS_LEFT: Both = Both(" s left", " s");
pub const MINUTES_LEFT: Both = Both(" min left", " min");
pub const ONE_MINUTE_LEFT: Both = Both("1 min left", "falta 1 min");
pub const ALMOST: Both = Both("almost there", "quase lá");
pub const SOME_MINUTES: Both = Both("some minutes", "uns minutos");
pub const TAKES: Both = Both("Takes ", "Leva ");
pub const SECONDS: Both = Both(" s", " s");
pub const MINUTES: Both = Both(" min", " min");
pub const INSTALLED: Both = Both("Installed", "Instalado");
pub const STARTING: Both = Both("restarting", "reiniciando");
pub const NO_FILES: Both = Both("Its files for the SD card are missing", "Faltam os arquivos dele no cartão SD");
pub const NOT_INSTALLED: Both = Both("Not installed", "Não instalou");
pub const STILL_HERE: Both = Both("The version of before is still here", "A versão de antes continua aqui");
pub const NO_FIRMWARE: Both = Both("No firmware", "Sem firmware");
pub const CARD_AGAIN: Both = Both("Take it out and put it in again", "Tire e coloque de novo");
pub const MAKE_ROOM: Both = Both("Make room on the SD card", "Libere espaço no cartão SD");
pub const COPY_AGAIN: Both = Both("Copy it again with a computer", "Copie de novo com um computador");

/// A step, as something that was to be done.
pub const fn step(step: Step) -> Both {
    match step {
        Step::Package => Both("Read the package", "Ler o pacote"),
        Step::Check => Both("Check the firmware", "Conferir o firmware"),
        Step::Save => Both("Save the settings", "Salvar os ajustes"),
        Step::Bluetooth => Both("Look at Bluetooth", "Ver o Bluetooth"),
        Step::Options => Both("Look at the chip", "Ver o chip"),
        Step::Write => Both("Write the firmware", "Escrever o firmware"),
        Step::Compare => Both("Read it back", "Ler o que escreveu"),
        Step::Clean => Both("Tidy the SD card", "Arrumar o cartão SD"),
        Step::Files => Both("Put in the new files", "Pôr os arquivos novos"),
        Step::Restore => Both("Find the settings", "Achar os ajustes"),
    }
}

/// Why it did not work, in a sentence. A number of 0 is one that nobody knows any more.
pub fn reason(problem: &Problem, target: u32, language: Language) -> Line {
    let pick = |english: core::fmt::Arguments<'_>, portuguese: core::fmt::Arguments<'_>| match language {
        Language::English => Line::from_format(english),
        Language::Portuguese => Line::from_format(portuguese),
    };
    match (problem.reason, problem.part) {
        (Reason::NotWhole, Some(part)) if part != Part::Pointer => {
            let file = part.name();
            pick(
                format_args!("A file of the package is missing: {file}"),
                format_args!("Falta um arquivo do pacote: {file}"),
            )
        }
        (Reason::Damaged, Some(part)) => {
            let file = part.name();
            pick(format_args!("{file} is not as it was made"), format_args!("{file} não está como foi feito"))
        }
        (Reason::OtherModel(model @ 1..), _) => pick(
            format_args!("The package is for target {model}, and this is {target}"),
            format_args!("O pacote é para o modelo {model}, e este é o {target}"),
        ),
        (Reason::TooOld(version @ 1..), _) => pick(
            format_args!("The package has version {version}, and 2 is needed"),
            format_args!("O pacote tem a versão {version}, e precisa da 2"),
        ),
        _ => Line::of(cause(problem).of(language)),
    }
}

/// The same without names and numbers, which is what the updater shows: a name is wider than portrait, and the code that
/// puts one in a sentence would take some KB of the little that the updater has.
pub const fn cause(problem: &Problem) -> Both {
    match problem.reason {
        Reason::NotWhole if matches!(problem.part, Some(Part::Pointer)) => {
            Both("The file .fupdate names no package", "O arquivo .fupdate não diz qual é o pacote")
        }
        Reason::NotWhole => Both("A file of the package is missing", "Falta um arquivo do pacote"),
        Reason::Damaged => Both("A file is not as it was made", "Um arquivo não está como foi feito"),
        Reason::OtherModel(_) => Both("It was made for another model", "Foi feito para outro modelo"),
        Reason::TooOld(_) => Both("The package is too old", "O pacote é antigo demais"),
        Reason::Outside => Both("The package does not fit in the memory", "O pacote não cabe na memória"),
        Reason::CardRead => Both("The SD card was not read", "O cartão SD não foi lido"),
        Reason::CardWrite => Both("The SD card was not written", "O cartão SD não foi escrito"),
        Reason::NoRoom(_) if matches!(problem.step, Step::Save) => {
            Both("There is no room for the settings", "Não há espaço para os ajustes")
        }
        Reason::NoRoom(_) => card::FULL,
        Reason::NotWritten => Both("The chip did not take a page", "O chip não aceitou uma página"),
        Reason::NotEqual => Both("What was written reads back different", "O que foi escrito voltou diferente"),
        Reason::ChipOptions => {
            Both("The protection of the chip is not the usual one", "A proteção do chip não é a de costume")
        }
        Reason::Unknown => {
            Both("It stopped without a reason. The code says where", "Parou sem motivo. O código diz onde")
        }
    }
}
