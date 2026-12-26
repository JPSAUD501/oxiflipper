// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Line;
use oxiflipper_ui::{Both, Language, words::card};
use oxiflipper_update::{Part, Problem, Reason, Step};

pub const LEAVE: Both = Both("Leave the battery and the cable as they are", "Deixe a bateria e o cabo como estão");
pub const INSTALLED: Both = Both("Installed", "Instalado");
pub const STARTING: Both = Both("Starting again", "Reiniciando");
pub const NO_FILES: Both = Both("Its files for the SD card are missing", "Faltam os arquivos dele no cartão SD");
pub const NOT_INSTALLED: Both = Both("Not installed", "Não instalou");
pub const STILL_HERE: Both = Both("The version of before is still here", "A versão de antes continua aqui");
pub const NO_FIRMWARE: Both = Both("No firmware now", "Sem firmware agora");
pub const CARD_AGAIN: Both = Both("Take it out and put it in again", "Tire e coloque de novo");
pub const PRESS_OK: Both = Both("Press OK to try again", "Aperte OK para tentar de novo");
pub const MAKE_ROOM: Both = Both("Make room on the SD card", "Libere espaço no cartão SD");
pub const COPY_AGAIN: Both = Both("Copy it again with a computer", "Copie de novo com um computador");

/// What the updater does right now.
pub const fn doing(step: Step) -> Both {
    match step {
        Step::Package => Both("Reading the package", "Lendo o pacote"),
        // The radio stack and the option bytes are only compared, as a part of the package.
        Step::Check | Step::Bluetooth | Step::Options => Both("Checking the package", "Conferindo o pacote"),
        Step::Save => Both("Saving the settings", "Salvando os ajustes"),
        Step::Write => Both("Writing the firmware", "Escrevendo o firmware"),
        Step::Compare => Both("Checking the firmware", "Conferindo o firmware"),
        Step::Clean => Both("Tidying the SD card", "Arrumando o cartão SD"),
        Step::Files => Both("Putting in the files", "Pondo os arquivos"),
    }
}

/// The same as something that was to be done.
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
    }
}

/// Why it did not work, in a sentence. A number of 0 is one that nobody knows any more.
pub fn reason(problem: &Problem, target: u32, language: Language) -> Line {
    let file = problem.part.map_or("", |part| part.name());
    let words = |words: Both| Line::of(words.of(language));
    let pick = |english: core::fmt::Arguments<'_>, portuguese: core::fmt::Arguments<'_>| match language {
        Language::English => Line::from_format(english),
        Language::Portuguese => Line::from_format(portuguese),
    };
    match problem.reason {
        Reason::NotWhole if file.is_empty() => {
            words(Both("A file of the package is missing", "Falta um arquivo do pacote"))
        }
        Reason::NotWhole if problem.part == Some(Part::Pointer) => {
            words(Both("The file .fupdate names no package", "O arquivo .fupdate não diz qual é o pacote"))
        }
        Reason::NotWhole => pick(
            format_args!("A file of the package is missing: {file}"),
            format_args!("Falta um arquivo do pacote: {file}"),
        ),
        Reason::Damaged if file.is_empty() => {
            words(Both("A file is not as it was made", "Um arquivo não está como foi feito"))
        }
        Reason::Damaged => {
            pick(format_args!("{file} is not as it was made"), format_args!("{file} não está como foi feito"))
        }
        Reason::OtherModel(0) => words(Both("It was made for another model", "Foi feito para outro modelo")),
        Reason::OtherModel(model) => pick(
            format_args!("The package is for target {model}, and this is {target}"),
            format_args!("O pacote é para o modelo {model}, e este é o {target}"),
        ),
        Reason::TooOld(0) => words(Both("The package is too old", "O pacote é antigo demais")),
        Reason::TooOld(version) => pick(
            format_args!("The package has version {version}, and 2 is needed"),
            format_args!("O pacote tem a versão {version}, e precisa da 2"),
        ),
        Reason::Outside => {
            words(Both("A part of the package is outside the memory", "Uma parte do pacote fica fora da memória"))
        }
        Reason::CardRead => words(Both("The SD card was not read", "O cartão SD não foi lido")),
        Reason::CardWrite => words(Both("The SD card was not written", "O cartão SD não foi escrito")),
        Reason::NoRoom(_) if matches!(problem.step, Step::Save) => {
            words(Both("There is no room for the settings", "Não há espaço para os ajustes"))
        }
        Reason::NoRoom(_) => words(card::FULL),
        Reason::NotWritten => words(Both("The chip did not take a page", "O chip não aceitou uma página")),
        Reason::NotEqual => words(Both("What was written reads back different", "O que foi escrito voltou diferente")),
        Reason::ChipOptions => {
            words(Both("The protection of the chip is not the usual one", "A proteção do chip não é a de costume"))
        }
        Reason::Unknown => {
            words(Both("It stopped without a reason. The code says where", "Parou sem motivo. O código diz onde"))
        }
    }
}
