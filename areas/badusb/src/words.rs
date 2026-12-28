// SPDX-License-Identifier: GPL-3.0-only

//! What the person reads here, and the sentences that are put together from numbers and letters.

use oxiflipper_design::{Line, Text};
use oxiflipper_protocol::oxi::BadusbTroubleKind as Kind;
use oxiflipper_ui::{Both, Language};

use crate::{options::Way, work::Letters};

/// The name of the folder and of the files, and what every guide says.
pub const BADUSB: Both = Both("BadUSB", "BadUSB");
pub const SCRIPTS: Both = Both("Scripts", "Scripts");
pub const WHICH: Both = Both("Which script", "Qual script");
pub const OPTIONS: Both = Both("Options", "Opções");
pub const RUN: Both = Both("Run", "Rodar");
pub const RUN_ANYWAY: Both = Both("Run anyway", "Rodar assim");
pub const CLOSE: Both = Both("Close", "Fechar");
pub const SCRIPT: Both = Both("Script", "Script");
pub const LAST: Both = Both("Last", "Último");
pub const LAST_SCRIPT: Both = Both("Last script", "Último script");

pub const NONE_YET: Both = Both("None yet", "Nenhum ainda");
pub const HAS_EXAMPLES: Both = Both("The examples can come back", "Os exemplos podem voltar");
pub const PUT_BACK: Both = Both("Put back", "Repor");

pub const OLD_FOLDER_ASKED: Both = Both("Old folder asked", "Pasta antiga vista");
pub const MOVE_THEM: Both = Both("Move the scripts?", "Mover os scripts?");
pub const OLD_ONES: Both = Both("The old ones are in it", "Os antigos estão lá");
pub const LEAVE_IT: Both = Both("Leave it", "Deixar lá");
pub const MOVE_IT: Both = Both("Move", "Mover");
pub const MOVING: Both = Both("Moving", "Movendo");
pub const MOVED: Both = Both("Moved", "Movido");
pub const ALL_IN_BADUSB: Both = Both("All is in badusb now", "Tudo está em badusb agora");
pub const GOT_NUMBER: Both = Both("Same names got a number", "Nomes repetidos têm número");
pub const NOT_MOVED: Both = Both("Not all moved", "Nem tudo foi movido");
pub const REST_IN_BADKB: Both = Both("The rest is still in badkb", "O resto ainda está em badkb");

pub const SAVING: Both = Both("Saving", "Salvando");
pub const NOT_SAVED: Both = Both("Not saved", "Não salvou");
pub const NAME_TOO_LONG: Both = Both("The path is too long", "O caminho é longo demais");
pub const WHAT_IS_WRONG: Both = Both("Problem", "Problema");

pub const NOTHING_IN_IT: Both = Both("Nothing in it", "Sem nada");
pub const WRITE_IT: Both = Both("Write the script on a computer", "Escreva o script no computador");
pub const LINES: Both = Both("Lines", "Linhas");
/// Another keyboard may have what this one lacks.
pub const OTHER: Both = Both("Change", "Trocar");
pub const LEFT_OUT: Both = Both("It leaves these out", "Vai pular estas");

pub const ANOTHER_WAITS: Both = Both("Another one is paused", "Há outro pausado");
pub const IT_ENDS_FIRST: Both = Both("It has to end first", "Ele precisa terminar antes");
pub const END_IT: Both = Both("End it", "Encerrar");

pub const STOP_IT_FIRST: Both = Both("Stop what uses it and try again", "Pare o que usa e tente de novo");

pub const PLUG_IN: Both = Both("Plug in the cable", "Ligue o cabo");
pub const AS_SOON_AS: Both = Both("It types as soon as it is in", "Vai digitar assim que ligar");
pub const STARTING: Both = Both("Starting", "Começando");
pub const DO_NOT_TOUCH: Both = Both("Do not touch the computer", "Não mexa no computador");
pub const CANCEL: Both = Both("Cancel", "Cancelar");
pub const CABLE: Both = Both("Cable", "Cabo");
pub const BLUETOOTH: Both = Both("Bluetooth", "Bluetooth");
pub const IT_TYPES: Both = Both("Typing", "Digitando");
pub const IT_WAITS: Both = Both("It waits", "Esperando");
pub const YOUR_TURN: Both = Both("Your turn", "Sua vez");
pub const PRESS_OK: Both = Both("Press OK to go on", "Aperte OK para seguir");
pub const END: Both = Both("End", "Encerrar");
pub const GO_ON: Both = Both("Go on", "Continuar");
pub const PAUSE: Both = Both("Pause", "Pausar");
pub const PAUSED: Both = Both("Paused", "Pausado");
pub const CHANGED: Both = Both("The script changed", "O script mudou");
pub const FINISHED: Both = Both("Finished", "Terminou");
pub const STOPPED: Both = Both("Stopped", "Parado");

pub const CONNECTION_LOST: Both = Both("Connection lost", "Conexão perdida");
pub const CHECK_CARD: Both = Both("Check the SD card", "Veja o cartão SD");
pub const NO_BLUETOOTH: Both = Both("Bluetooth did not start", "O Bluetooth não ligou");
pub const TRY_AGAIN: Both = Both("Try again, or use the cable", "Tente de novo ou use o cabo");

pub const KEYBOARD: Both = Both("Keyboard", "Teclado");
pub const CONNECT_BY: Both = Both("Connect by", "Conectar por");
pub const MAKER: Both = Both("Maker", "Fabricante");
pub const PRODUCT: Both = Both("Product", "Produto");
pub const NUMBERS: Both = Both("Numbers", "Números");
pub const USB_NUMBERS: Both = Both("USB numbers", "Números USB");
pub const NAME: Both = Both("Name", "Nome");
pub const BLUETOOTH_NAME: Both = Both("Bluetooth name", "Nome Bluetooth");
pub const ADDRESS: Both = Both("Address", "Endereço");
pub const REMEMBER: Both = Both("Remember the PC", "Lembrar o PC");
pub const REMEMBER_SHORT: Both = Both("Remember", "Lembrar");
pub const TO_PAIR: Both = Both("To pair", "Ao parear");
pub const COMPARE: Both = Both("Compare code", "Comparar código");
pub const TYPE_THERE: Both = Both("Type code", "Digitar código");
pub const JUST_YES: Both = Both("Accept", "Aceitar");
pub const PAIRINGS: Both = Both("Pairings", "Pareados");
pub const RANDOM_NUMBERS: Both = Both("Random numbers", "Sortear números");
/// The same, where there is no room to say of what.
pub const SHUFFLE: Both = Both("Shuffle", "Sortear");
pub const RANDOM_ADDRESS: Both = Both("Random address", "Sortear endereço");
pub const RESET: Both = Both("Reset", "Restaurar");
pub const RESET_IT: Both = Both("Back to default?", "Voltar ao padrão?");
pub const LOSES_USB: Both = Both("The names and the numbers", "Os nomes e os números");
pub const LOSES_BLUETOOTH: Both = Both("The name and the address", "O nome e o endereço");
pub const DEFAULT: Both = Both("Default", "Padrão");
pub const ASKS_FOR_IT: Both = Both("Bluetooth asks for it", "O Bluetooth exige isso");
pub const TOO_LONG: Both = Both("Too long", "Longo demais");

pub const DAMAGED: Both = Both("Damaged", "Com defeito");
pub const NOT_A_KEYBOARD: Both = Both("Not a keyboard", "Não é um teclado");
pub const HAS_256: Both = Both("It has to have 256 bytes", "Precisa ter 256 bytes");
pub const NOT_THERE: Both = Both("It is not there any more", "Não está mais lá");
pub const NO_KEYBOARD: Both = Both("The keyboard is missing", "Falta o teclado");
pub const CHOOSE_ANOTHER: Both = Both("Choose another one", "Escolha outro");
pub const CHOOSE: Both = Both("Choose", "Escolher");
pub const GOT_IT: Both = Both("Got it", "Entendi");

pub const SAVE: Both = Both("Save", "Salvar");
pub const SPACE: Both = Both("Space", "Espaço");
pub const ERASE: Both = Both("Erase", "Apagar");
pub const ALL: Both = Both("All", "Tudo");

pub fn line(number: u32, language: Language) -> Text<16> {
    match language {
        Language::English => Text::from_format(format_args!("Line {number}")),
        Language::Portuguese => Text::from_format(format_args!("Linha {number}")),
    }
}

pub fn line_of(number: u32, of: u32, language: Language) -> Line {
    match language {
        Language::English => Line::from_format(format_args!("Line {number} of {of}")),
        Language::Portuguese => Line::from_format(format_args!("Linha {number} de {of}")),
    }
}

/// The keyboard that takes the place of one that is gone.
pub fn used_now(keyboard: &str, language: Language) -> Line {
    match language {
        Language::English => Line::from_format(format_args!("Using {keyboard}")),
        Language::Portuguese => Line::from_format(format_args!("Usando {keyboard}")),
    }
}

/// Where the person ended it.
pub fn at_line_of(number: u32, of: u32, language: Language) -> Line {
    match language {
        Language::English => Line::from_format(format_args!("At line {number} of {of}")),
        Language::Portuguese => Line::from_format(format_args!("Na linha {number} de {of}")),
    }
}

pub fn stopped_at(number: u32, language: Language) -> Line {
    match language {
        Language::English => Line::from_format(format_args!("It stopped at line {number}")),
        Language::Portuguese => Line::from_format(format_args!("Parou na linha {number}")),
    }
}

/// The heading over what stopped a script, before or while it ran.
pub fn stops_at(number: u32, has_run: bool, language: Language) -> Line {
    match (language, has_run) {
        (Language::English, false) => Line::from_format(format_args!("Line {number} will stop it")),
        (Language::Portuguese, false) => Line::from_format(format_args!("Vai parar na linha {number}")),
        (Language::English, true) => Line::from_format(format_args!("Stopped at line {number}")),
        (Language::Portuguese, true) => Line::from_format(format_args!("Parou na linha {number}")),
    }
}

pub fn seconds_left(seconds: u32, language: Language) -> Line {
    match language {
        Language::English => Line::from_format(format_args!("{seconds}\u{a0}s left")),
        Language::Portuguese if seconds == 1 => Line::of("Falta 1\u{a0}s"),
        Language::Portuguese => Line::from_format(format_args!("Faltam {seconds}\u{a0}s")),
    }
}

pub fn more(count: u32, language: Language) -> Text<16> {
    match language {
        Language::English => Text::from_format(format_args!("and {count} more")),
        Language::Portuguese => Text::from_format(format_args!("e mais {count}")),
    }
}

/// "1:30".
fn clock(seconds: u32) -> Text<16> {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match hours {
        0 => Text::from_format(format_args!("{minutes}:{seconds:02}")),
        _ => Text::from_format(format_args!("{hours}:{minutes:02}:{seconds:02}")),
    }
}

/// Where it is, and how long the person still stands there when somebody knows that.
pub fn on_the_way(number: u32, of: u32, left: Option<u32>, language: Language) -> Line {
    let line = line_of(number, of, language);
    let Some(left) = left else { return line };
    let (line, left) = (line.as_str(), clock(left));
    match language {
        Language::English => Line::from_format(format_args!("{line}\n{} left", left.as_str())),
        Language::Portuguese => Line::from_format(format_args!("{line}\nFalta {}", left.as_str())),
    }
}

/// "30 lines in 1:30".
pub fn typed(lines: u32, seconds: u32, language: Language) -> Line {
    let word = match lines {
        1 => Both("1 line in", "1 linha em").of(language),
        _ => Both("lines in", "linhas em").of(language),
    };
    let time = clock(seconds);
    match lines {
        1 => Line::from_format(format_args!("{word} {}", time.as_str())),
        _ => Line::from_format(format_args!("{lines} {word} {}", time.as_str())),
    }
}

/// "~ and ^".
fn list_of(letters: &Letters, language: Language) -> Line {
    let mut line = Line::default();
    let count = letters.all.count();
    for (at, letter) in letters.all.as_str().chars().enumerate() {
        let between = match at {
            0 => "",
            _ if at + 1 == count => Both(" and ", " e ").of(language),
            _ => ", ",
        };
        between.chars().all(|letter| line.push(letter));
        line.push(letter);
    }
    line
}

/// "~ and ^ are missing".
pub fn are_missing(letters: &Letters, language: Language) -> Line {
    let list = list_of(letters, language);
    let (list, count) = (list.as_str(), letters.all.count());
    match language {
        Language::English if count == 1 => Line::from_format(format_args!("{list} is missing")),
        Language::English => Line::from_format(format_args!("{list} are missing")),
        Language::Portuguese if count == 1 => Line::from_format(format_args!("Falta {list}")),
        Language::Portuguese => Line::from_format(format_args!("Faltam {list}")),
    }
}

/// Which keyboard does not have them, and where they are.
pub fn not_on(keyboard: &str, letters: &Letters, language: Language) -> Line {
    let them = if letters.all.count() == 1 { "it" } else { "them" };
    match (language, letters.lines) {
        (Language::English, 1) => {
            Line::from_format(format_args!("The {keyboard} keyboard does not have {them}, on 1 line"))
        }
        (Language::English, lines) => {
            Line::from_format(format_args!("The {keyboard} keyboard does not have {them}, on {lines} lines"))
        }
        (Language::Portuguese, 1) => Line::from_format(format_args!("O teclado {keyboard} não tem, em 1 linha")),
        (Language::Portuguese, lines) => {
            Line::from_format(format_args!("O teclado {keyboard} não tem, em {lines} linhas"))
        }
    }
}

/// "ç and ã, on 4 lines".
pub fn letters_in(letters: &Letters, language: Language) -> Line {
    let list = list_of(letters, language);
    let (letters, lines) = (list.as_str(), letters.lines);
    match (language, lines) {
        (Language::English, 1) => Line::from_format(format_args!("{letters}, on 1 line")),
        (Language::Portuguese, 1) => Line::from_format(format_args!("{letters}, em 1 linha")),
        (Language::English, _) => Line::from_format(format_args!("{letters}, on {lines} lines")),
        (Language::Portuguese, _) => Line::from_format(format_args!("{letters}, em {lines} linhas")),
    }
}

pub fn types_with(keyboard: &str, way: Way, language: Language) -> Line {
    let by = match way {
        Way::Cable => Both("by cable", "por cabo"),
        Way::Bluetooth => Both("by Bluetooth", "por Bluetooth"),
    };
    let by = by.of(language);
    match language {
        Language::English => Line::from_format(format_args!("Types with {keyboard}, {by}")),
        Language::Portuguese => Line::from_format(format_args!("Digita com {keyboard}, {by}")),
    }
}

/// The name that the script gives the device.
pub fn shown_as(name: &str, language: Language) -> Line {
    match language {
        Language::English => Line::from_format(format_args!("Shown as {name}")),
        Language::Portuguese => Line::from_format(format_args!("Aparece como {name}")),
    }
}

pub fn first_digit(digit: char, language: Language) -> Line {
    match language {
        Language::English => Line::from_format(format_args!("First digit is now {digit}")),
        Language::Portuguese => Line::from_format(format_args!("Agora começa com {digit}")),
    }
}

/// The same as [`trouble`], beside the number of the line.
pub fn short(kind: Kind, letter: Option<char>, language: Language) -> Text<16> {
    let letter = letter.unwrap_or('?');
    let words = match kind {
        Kind::NoKey | Kind::NotTyped => match language {
            Language::English => return Text::from_format(format_args!("No {letter}")),
            Language::Portuguese => return Text::from_format(format_args!("Sem {letter}")),
        },
        Kind::Unknown => Both("Unknown", "Inválida"),
        Kind::LineTooLong => Both("Too long", "Longa"),
        Kind::MissingValue => Both("Unfinished", "Falta algo"),
        Kind::NotANumber => Both("No number", "Sem número"),
        Kind::NumberTooBig => Both("Too big", "Grande"),
        Kind::TooManyKeys => Both("Keys", "Teclas"),
        Kind::MoreText => Both("Cut", "Cortada"),
        Kind::NothingToType => Both("Empty", "Vazia"),
        Kind::SpacesAtEnd => Both("Spaces", "Espaços"),
        Kind::NotHeld => Both("Not held", "Não presa"),
        Kind::NothingToRepeat => Both("Repeat", "Repetir"),
        Kind::IdentityTooLate | Kind::IdentityNotUnderstood | Kind::NameCut => Both("Name", "Nome"),
    };
    Text::of(words.of(language))
}

/// What is wrong in a line.
pub fn trouble(kind: Kind, letter: Option<char>, language: Language) -> Text<48> {
    let letter = letter.unwrap_or('?');
    let words = match (kind, language) {
        (Kind::NoKey, Language::English) => return Text::from_format(format_args!("No key makes {letter} here")),
        (Kind::NoKey, Language::Portuguese) => {
            return Text::from_format(format_args!("Nenhuma tecla faz {letter} aqui"));
        }
        (Kind::NotTyped, Language::English) => return Text::from_format(format_args!("{letter} is left out")),
        (Kind::NotTyped, Language::Portuguese) => {
            return Text::from_format(format_args!("{letter} não será digitado"));
        }
        (Kind::Unknown, _) => Both("Unknown word", "Palavra inválida"),
        (Kind::LineTooLong, _) => Both("More than 128 letters", "Mais de 128 letras"),
        (Kind::MissingValue, _) => Both("Something is missing after it", "Falta algo depois"),
        (Kind::NotANumber, _) => Both("It needs a number", "Precisa de um número"),
        (Kind::NumberTooBig, _) => Both("The number is too big", "O número é grande demais"),
        (Kind::TooManyKeys, _) => Both("More than 6 keys at once", "Mais de 6 teclas juntas"),
        (Kind::MoreText, _) => Both("The rest of the line is not read", "O resto da linha não é lido"),
        (Kind::NothingToType, _) => Both("Nothing to type", "Nada para digitar"),
        (Kind::SpacesAtEnd, _) => Both("Spaces at the end are not typed", "Não digita os espaços do fim"),
        (Kind::NotHeld, _) => Both("This key was not held", "Esta tecla não estava presa"),
        (Kind::NothingToRepeat, _) => Both("Nothing before it to repeat", "Não há o que repetir antes"),
        (Kind::IdentityTooLate, _) => Both("The name counts only in line 1", "O nome só vale na linha 1"),
        (Kind::IdentityNotUnderstood, _) => {
            Both("The name or its numbers are wrong", "O nome ou os números estão errados")
        }
        (Kind::NameCut, _) => Both("The name is too long and is cut", "O nome é longo e será cortado"),
    };
    Text::of(words.of(language))
}
