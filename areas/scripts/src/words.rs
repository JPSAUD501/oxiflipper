// SPDX-License-Identifier: GPL-3.0-only

//! What the screens say, and why a script stopped, in a sentence.

use oxiflipper_design::Line;
use oxiflipper_script::{Failure, Fault, Kind};
use oxiflipper_ui::{Both, Language};

use crate::work::{Refusal, Use};

pub const SCRIPTS: Both = Both("Scripts", "Scripts");
pub const PAUSED: Both = Both("Paused", "Pausado");
pub const TRY: Both = Both("Try code", "Testar código");
pub const MANAGE: Both = Both("Manage", "Gerenciar");
pub const OPTIONS: Both = Both("Options", "Opções");
pub const OPENING: Both = Both("Opening", "Abrindo");
pub const NONE_YET: Both = Both("None yet", "Nenhum ainda");
pub const COPY_THEM: Both = Both("Copy them to the SD card", "Copie para o cartão SD");
pub const NO_CARD: Both = Both("No SD card", "Sem cartão SD");
pub const KEPT_ON_IT: Both = Both("Scripts are kept on it", "Os scripts ficam nele");
pub const CARD_OUT: Both = Both("SD card taken out", "Cartão SD retirado");
pub const PUT_IT_BACK: Both = Both("Put it back to go on", "Coloque de volta para continuar");
pub const NOT_ALL: Both = Both("Not all fit", "Só cabe isto");
pub const NOT_READ: Both = Both("Not read", "Não leu");
pub const DOES_NOT_OPEN: Both = Both("It does not open", "Não abre");
pub const GONE: Both = Both("It is not there any more", "Não está mais lá");
pub const LAST: Both = Both("Last one", "Último");

pub const RENAME: Both = Both("Rename", "Renomear");
pub const FAVORITE: Both = Both("Favorite", "Favorito");
pub const MOVE_TO: Both = Both("Move to", "Levar para");
pub const DETAILS: Both = Both("Details", "Detalhes");
pub const DELETE: Both = Both("Delete", "Apagar");

pub const RUN: Both = Both("Run", "Rodar");
pub const NOTHING_IN_IT: Both = Both("Nothing in it", "Sem nada");
pub const WRITE_IT: Both = Both("Write the script on a computer", "Escreva o script no computador");
pub const ANOTHER_WAITS: Both = Both("Another one is paused", "Há outro pausado");
pub const IT_ENDS_FIRST: Both = Both("It has to end first", "Ele precisa terminar antes");
pub const END_IT: Both = Both("End it", "Encerrar");
pub const ENDING: Both = Both("Ending it", "Encerrando");

pub const FOR_A_NEWER: Both = Both("Made for a newer Flipper", "É para um Flipper mais novo");
pub const FOR_AN_OLDER: Both = Both("Made for an older Flipper", "É para um Flipper antigo");
pub const MAY_NOT_WORK: Both = Both("It may not work here", "Talvez não funcione aqui");
pub const RUN_ANYWAY: Both = Both("Run anyway", "Rodar assim");
pub const WANTS: Both = Both("It wants", "Ele quer");
pub const HERE: Both = Both("Here", "Aqui");
pub const LACKS: Both = Both("Missing", "Falta");

pub const RUNNING: Both = Both("Running", "Rodando");
pub const SAYS_NOTHING: Both = Both("It says nothing yet", "Ainda não disse nada");
pub const END: Both = Both("End", "Encerrar");
pub const PAUSE: Both = Both("Pause", "Pausar");
pub const NEW_BELOW: Both = Both("New below", "Mais abaixo");
pub const PLACE_KEPT: Both = Both("Its place is kept", "O lugar fica guardado");
pub const GO_ON: Both = Both("Go on", "Continuar");
pub const BEFORE: Both = Both("Screen before", "Tela anterior");
pub const FINISHED: Both = Both("Finished", "Terminou");
pub const TO_THE_END: Both = Both("It ran to the end", "Rodou até o fim");
pub const STOPPED: Both = Both("Stopped", "Parado");
pub const CLOSE: Both = Both("Close", "Fechar");

pub const COULD_NOT_START: Both = Both("It could not start", "Não começou");
pub const SEE_LINE: Both = Both("See line", "Ver linha");
pub const PRINTED: Both = Both("Printed", "O que disse");
pub const REASON: Both = Both("Reason", "Motivo");
pub const ABOUT: Both = Both("About", "Sobre");
pub const GIVEN: Both = Both("Given", "Recebeu");
pub const LINE: Both = Both("Line", "Linha");
pub const CALLED_FROM: Both = Both("Called from", "Chamado de");
pub const MEMORY_LEFT: Both = Both("Memory left", "Memória livre");

pub const SEND_THIS: Both = Both("Send this signal?", "Enviar este sinal?");
pub const SEND_UNTIL: Both = Both("Send until it closes?", "Enviar até fechar?");
pub const SEND_BLUETOOTH: Both = Both("Send by Bluetooth?", "Enviar por Bluetooth?");
pub const LEAVE_ON: Both = Both("Leave it on?", "Deixar ligado?");
pub const LET_TYPE: Both = Both("Let it type?", "Deixar digitar?");
pub const LET_USE: Both = Both("Let it use this?", "Deixar usar isto?");
pub const NO: Both = Both("No", "Não");
pub const ALLOW: Both = Both("Allow", "Permitir");
pub const IN_USE: Both = Both("In use", "Em uso");
pub const KEEP: Both = Both("Keep", "Manter");
pub const USE_HERE: Both = Both("Use here", "Usar aqui");

pub const NEXT: Both = Both("Next", "Próximo");
pub const CHOOSE: Both = Both("Choose", "Escolher");
pub const NONE_HERE: Both = Both("None here", "Nenhum aqui");
pub const NO_CHOICES: Both = Both("The script gave no choices", "O script não deu opções");
pub const SAVE: Both = Both("Save", "Salvar");
pub const SPACE: Both = Both("Space", "Espaço");
pub const ERASE: Both = Both("Erase", "Apagar");
pub const ALL: Both = Both("All", "Tudo");
pub const IT_WORKS: Both = Both("It works", "Trabalhando");
pub const CHOOSE_A_FILE: Both = Both("Choose a file", "Escolha o arquivo");

/// What a script can do outside of its own screens.
pub const fn can(one: Use) -> Both {
    match one {
        Use::Typing => Both("Types on the computer", "Digita no computador"),
        Use::Beacon => Both("Sends by Bluetooth. Asks first", "Envia por Bluetooth. Pergunta antes"),
        Use::Radio => Both("Uses the radio. Asks before it sends", "Usa o rádio. Pergunta antes de enviar"),
        Use::Files => Both("Can change files", "Pode mudar arquivos"),
        Use::Drive => Both("Shows a drive to the computer", "Mostra um disco ao computador"),
        Use::Pins => Both("Uses the pins", "Usa os pinos"),
        Use::Unsaid => Both("Uses something it does not say", "Usa algo que não diz"),
    }
}

/// Of a value that a script gives or has to give.
pub const fn kind(kind: Kind) -> Both {
    match kind {
        Kind::Undefined | Kind::Null => Both("nothing", "nada"),
        Kind::Boolean => Both("true or false", "true ou false"),
        Kind::Number => Both("a number", "número"),
        Kind::Text => Both("a text", "texto"),
        Kind::Object | Kind::Foreign => Both("an object", "objeto"),
        Kind::Array => Both("a list", "lista"),
        Kind::Function => Both("a function", "função"),
        Kind::Buffer | Kind::View => Both("bytes", "bytes"),
    }
}

/// What the script gave in the place of what it had to, when that is known.
pub const fn given(why: Failure<Refusal>) -> Option<Kind> {
    match why {
        Failure::Script(
            Fault::WrongThis { given, .. } | Fault::WrongArgument { given, .. } | Fault::WrongField { given, .. },
        ) => Some(given),
        _ => None,
    }
}

/// Why a script stopped. `about` is a name or a text of the script.
pub fn reason(why: Failure<Refusal>, about: &str, language: Language) -> Line {
    let say = |words: Both| words.of(language);
    // The same in both languages, but for what stands around the name.
    let named = |before: Both, after: Both| Line::from_format(format_args!("{}{about}{}", say(before), say(after)));
    let has_to_be =
        |name: &str, wanted| Line::from_format(format_args!("{name}{}{}", say(HAS_TO_BE), say(kind(wanted))));
    let value = |index: u8| (say(Both("Value", "O valor")), index + 1);
    const HAS_TO_BE: Both = Both(" has to be ", " precisa ser ");
    const NOT_ALLOWED: Both = Both(" is not allowed", " não é aceito");
    const NOTHING: Both = Both("", "");
    Line::of(say(match why {
        Failure::Script(fault) => match fault {
            Fault::Syntax => Both("It makes no sense from here on", "Daqui em diante não faz sentido"),
            Fault::Unsupported => {
                return named(Both("Scripts here do not have ", "Os scripts daqui não têm "), NOTHING);
            }
            Fault::TooLarge => Both("Its file is too big", "O arquivo é grande demais"),
            Fault::TooManyFiles => Both("It loads too many files", "Carrega arquivos demais"),
            Fault::Memory => Both("Its memory is full", "A memória dele acabou"),
            Fault::NotDefined => return named(Both("Nothing is called ", "Nada se chama "), NOTHING),
            Fault::OfTheFirmware => {
                return named(Both("This firmware does not have ", "Este firmware não tem "), NOTHING);
            }
            Fault::NotCallable if about.is_empty() => Both("This is not a function", "Isto não é uma função"),
            Fault::NotCallable => return named(NOTHING, Both(" is not a function", " não é uma função")),
            Fault::NoMember => return named(Both("It has no ", "Não tem "), NOTHING),
            Fault::NotWritable if about.is_empty() => Both("This cannot be set", "Não dá para mudar isto"),
            Fault::NotWritable => {
                return match language {
                    Language::English => Line::from_format(format_args!("{about} cannot be set here")),
                    Language::Portuguese => Line::from_format(format_args!("Não dá para mudar {about} aqui")),
                };
            }
            Fault::MixedKinds => {
                Both("A text and a number do not add up. Use toString", "Texto e número não se somam. Use toString")
            }
            Fault::NoKeys => Both("There is nothing to go through", "Não há o que percorrer"),
            Fault::LooseEqual => Both("Use === and not ==", "Use === e não =="),
            Fault::LooseNotEqual => Both("Use !== and not !=", "Use !== e não !="),
            Fault::MisplacedBreak => Both("break has no loop here", "break está fora do laço"),
            Fault::MisplacedContinue => Both("continue has no loop here", "continue está fora do laço"),
            Fault::MisplacedReturn => Both("return has no function here", "return está fora da função"),
            Fault::WrongThis { .. } => Both("It was called on the wrong thing", "Foi chamado na coisa errada"),
            Fault::MissingArgument(index) => {
                let number = index + 1;
                return match language {
                    Language::English => Line::from_format(format_args!("Value {number} is missing")),
                    Language::Portuguese => Line::from_format(format_args!("Falta o valor {number}")),
                };
            }
            Fault::WrongArgument { index, wanted, .. } => {
                let (value, number) = value(index);
                return Line::from_format(format_args!("{value} {number}{}{}", say(HAS_TO_BE), say(kind(wanted))));
            }
            Fault::BadArgument(index) => {
                let (value, number) = value(index);
                return Line::from_format(format_args!("{value} {number}{}", say(NOT_ALLOWED)));
            }
            Fault::MissingField => return named(Both("", "Falta "), Both(" is missing", "")),
            Fault::WrongField { wanted, .. } => return has_to_be(about, wanted),
            Fault::BadField => return named(NOTHING, NOT_ALLOWED),
            Fault::NoText => Both("This has no text", "Isto não tem texto"),
            Fault::Died => return Line::of(about),
        },
        Failure::Module(refusal) => match refusal {
            Refusal::NoModule => return named(Both("There is no module ", "Não existe o módulo "), NOTHING),
            Refusal::Later => return named(Both("This firmware does not have ", "Este firmware não tem "), NOTHING),
            Refusal::NotLoaded => return named(NOTHING, Both(" did not run", " não rodou")),
            Refusal::Unopened => Both("The file cannot be opened", "Não dá para abrir o arquivo"),
            Refusal::UnknownWord => Both("Only start or end", "Só start ou end"),
            Refusal::WrongLength(length) => {
                return match language {
                    Language::English => Line::from_format(format_args!("It has to have {length} bytes")),
                    Language::Portuguese => Line::from_format(format_args!("Precisa ter {length} bytes")),
                };
            }
            Refusal::InUse => Both("It is in use already", "Já está em uso"),
            Refusal::TooMany => Both("It has too many of these", "Tem coisas demais destas"),
            Refusal::NotAScreen => Both("This is not a screen", "Isto não é uma tela"),
            Refusal::NoRows => Both("This screen has no rows", "Esta tela não tem linhas"),
            Refusal::NoProperty => return named(Both("This screen has no ", "Esta tela não tem "), NOTHING),
            Refusal::WrongElement => return named(NOTHING, Both(" is not an element", " não é um elemento")),
            Refusal::NoPicture => return named(Both("There is no picture ", "Não existe a figura "), NOTHING),
            Refusal::BadPicture => Both("The picture is damaged", "A figura está com defeito"),
            Refusal::MissingProperty => return named(Both("", "Falta "), Both(" is missing", "")),
            Refusal::WrongProperty(wanted) => return has_to_be(about, wanted),
            Refusal::BadProperty => return named(NOTHING, NOT_ALLOWED),
        },
    }))
}
