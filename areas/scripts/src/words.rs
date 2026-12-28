// SPDX-License-Identifier: GPL-3.0-only

//! What the screens say, and why a script stopped, in a sentence.

use core::fmt::Write as _;

use oxiflipper_design::Line;
use oxiflipper_script::{Fault, Kind, Missing};
use oxiflipper_ui::{Both, Language};

use crate::work::{Refusal, Use};

pub const SCRIPTS: Both = Both("Scripts", "Scripts");
pub const PAUSED: Both = Both("Paused", "Pausado");
pub const FIND: Both = Both("Find", "Procurar");
pub const TRY: Both = Both("Try code", "Testar código");
pub const MANAGE: Both = Both("Manage", "Gerenciar");
pub const OPTIONS: Both = Both("Options", "Opções");
pub const NONE_YET: Both = Both("None yet", "Nenhum ainda");
pub const COPY_THEM: Both = Both("Copy them to the SD card", "Copie para o cartão SD");
pub const PUT_BACK: Both = Both("Put back", "Repor");
pub const KEPT_ON_IT: Both = Both("Scripts are kept on it", "Os scripts ficam nele");
pub const NOT_READ: Both = Both("Not read", "Não leu");
pub const DOES_NOT_OPEN: Both = Both("It does not open", "Não abre");
pub const GONE: Both = Both("It is not there any more", "Não está mais lá");
pub const LAST: Both = Both("Last one", "Último");

pub const KEYBOARD: Both = Both("Keyboard", "Teclado");
pub const COPY: Both = Both("Copy", "Copiar");
pub const COPYING: Both = Both("Copying", "Copiando");
pub const RENAME: Both = Both("Rename", "Renomear");
pub const FAVORITE: Both = Both("Favorite", "Favorito");
pub const MOVE: Both = Both("Move", "Mover");
pub const MOVE_TO: Both = Both("Move to", "Levar para");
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
/// The place of a paused script is a file on the card.
pub const PLACE_CHANGED: Both =
    Both("Its place on the card changed. Run it again", "O lugar dele no cartão mudou. Rode de novo");
pub const NO_PLACE: Both = Both("It is not paused any more. Run it again", "Não está mais pausado. Rode de novo");

pub const COULD_NOT_START: Both = Both("It could not start", "Não começou");
pub const SEE_LINE: Both = Both("See line", "Ver linha");
pub const PRINTED: Both = Both("Printed", "O que disse");
pub const REASON: Both = Both("Reason", "Motivo");
pub const ABOUT: Both = Both("About", "Sobre");
pub const GIVEN: Both = Both("Given", "Recebeu");
pub const LINE: Both = Both("Line", "Linha");
pub const CALLED_FROM: Both = Both("Called from", "Chamado de");
pub const MEMORY_LEFT: Both = Both("Memory left", "Memória livre");

pub const NEW_LINE: Both = Both("New line", "Linha nova");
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

/// What a script can do outside of its own screens. The first four are what its OK is the yes for.
pub const fn can(one: Use) -> Both {
    match one {
        Use::Typing => Both("This script types on the computer", "Este script digita no computador"),
        Use::Radio => Both("This script transmits", "Este script transmite"),
        Use::Beacon => Both("This script sends by Bluetooth", "Este script envia por Bluetooth"),
        Use::Power => Both("This script turns on 5 V", "Este script liga os 5 V"),
        Use::Files => Both("Can change files", "Pode mudar arquivos"),
        Use::Drive => Both("Shows a drive to the computer", "Mostra um disco ao computador"),
        Use::Pins => Both("Uses the pins", "Usa os pinos"),
        Use::Listening => Both("Listens with the radio", "Escuta pelo rádio"),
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
        Kind::Symbol => Both("a symbol", "símbolo"),
        Kind::Array => Both("a list", "lista"),
        Kind::Function => Both("a function", "função"),
        Kind::Buffer | Kind::View => Both("bytes", "bytes"),
    }
}

/// What the script gave in the place of what it had to, when that is known.
pub const fn given(why: Fault) -> Option<Kind> {
    match why {
        Fault::WrongThis { given, .. } | Fault::WrongArgument { given, .. } | Fault::WrongField { given, .. } => {
            Some(given)
        }
        _ => None,
    }
}

/// What stands in a sentence for the name that it is about, for a number and for a kind.
const NAME: char = '‹';
const NUMBER: char = '#';
const KIND: char = '›';

/// Why a script stopped. `about` is a name or a text of the script. A kind of error is one row here.
pub fn reason(why: Fault, about: &str, language: Language) -> Line {
    let has_name = !about.is_empty();
    let is_missing = Both("‹ is missing", "Falta ‹");
    let is_not_allowed = Both("‹ is not allowed", "‹ não é aceito");
    let has_to_be = Both("‹ has to be ›", "‹ precisa ser ›");
    let is_not_here = Both("This firmware does not have ‹", "Este firmware não tem ‹");
    let words = match why {
        Fault::Syntax => Both("It makes no sense from here on", "Daqui em diante não faz sentido"),
        Fault::Unsupported(missing) => return lacks(missing, about, language),
        Fault::TooLarge => Both("Its file is too big", "O arquivo é grande demais"),
        Fault::TooManyFiles => Both("It loads too many files", "Carrega arquivos demais"),
        Fault::Changed => Both("The file changed while it was read. Run it again", "O arquivo mudou. Rode de novo"),
        Fault::Twice => Both("‹ is declared twice here", "‹ é declarado duas vezes aqui"),
        Fault::Memory => Both("Its memory is full", "A memória dele acabou"),
        Fault::NotDefined => Both("Nothing is called ‹", "Nada se chama ‹"),
        Fault::TooEarly => Both("‹ is used before it has a value", "‹ é usado antes de ter valor"),
        Fault::Constant => Both("‹ is const. Use let to change it", "‹ é const. Use let para mudar"),
        Fault::OfTheFirmware => is_not_here,
        Fault::NotCallable if has_name => Both("‹ is not a function", "‹ não é uma função"),
        Fault::NotCallable => Both("This is not a function", "Isto não é uma função"),
        Fault::NotConstructor if has_name => Both("new does not work with ‹", "new não funciona com ‹"),
        Fault::NotConstructor => Both("new does not work with this", "new não funciona com isto"),
        Fault::NeedsNew => Both("‹ needs new before it", "‹ precisa de new antes"),
        Fault::Running => Both("This generator runs already", "Este gerador já está rodando"),
        Fault::WrongObject => Both("‹ is not made for this object", "‹ não é para este objeto"),
        Fault::Thrown if has_name => Both("‹", "‹"),
        Fault::Thrown => Both("It threw something without a text", "Lançou algo sem texto"),
        Fault::NoMember => Both("It has no ‹", "Não tem ‹"),
        Fault::NotWritable if has_name => Both("‹ cannot be set here", "Não dá para mudar ‹ aqui"),
        Fault::NotWritable => Both("This cannot be set", "Não dá para mudar isto"),
        Fault::NotPlain => Both("This is no number and no text", "Isto não é número nem texto"),
        Fault::NoObject if has_name => Both("‹ is not an object", "‹ não é um objeto"),
        Fault::NoObject => Both("This has to be an object", "Isto precisa ser um objeto"),
        Fault::MisplacedBreak => Both("break has no loop here", "break está fora do laço"),
        Fault::MisplacedContinue => Both("continue has no loop here", "continue está fora do laço"),
        Fault::MisplacedReturn => Both("return has no function here", "return está fora da função"),
        Fault::WrongThis { .. } => Both("It was called on the wrong thing", "Foi chamado na coisa errada"),
        Fault::MissingArgument(_) => Both("Value # is missing", "Falta o valor #"),
        Fault::WrongArgument { .. } => Both("Value # has to be ›", "O valor # precisa ser ›"),
        Fault::BadArgument(_) => Both("Value # is not allowed", "O valor # não é aceito"),
        Fault::MissingField => is_missing,
        Fault::WrongField { .. } => has_to_be,
        Fault::BadField => is_not_allowed,
        Fault::Died => Both("‹", "‹"),
        Fault::Busy => Both("It was still at something else", "Ainda fazia outra coisa"),
        Fault::Module(_) => match Refusal::of(why) {
            Some(Refusal::NoModule) => Both("There is no module ‹", "Não existe o módulo ‹"),
            Some(Refusal::Later) | None => is_not_here,
            Some(Refusal::NotLoaded) => Both("‹ did not run", "‹ não rodou"),
            Some(Refusal::Unopened) => Both("The file cannot be opened", "Não dá para abrir o arquivo"),
            Some(Refusal::UnknownWord) => Both("Only start or end", "Só start ou end"),
            Some(Refusal::WrongFont) => Both("The font is text or hex", "A fonte é text ou hex"),
            Some(Refusal::ShorterThanText) => {
                Both("‹ is less than defaultText has", "‹ é menos do que defaultText tem")
            }
            Some(Refusal::TooLong) => Both("‹ is too long", "‹ é longo demais"),
            Some(Refusal::WrongLength(_)) => Both("It has to have # bytes", "Precisa ter # bytes"),
            Some(Refusal::InUse) => Both("It is in use already", "Já está em uso"),
            Some(Refusal::TakenBy) => Both("‹ has it now", "Agora está com ‹"),
            Some(Refusal::NotSetUp) => Both("It has to be set up first", "Falta configurar antes"),
            Some(Refusal::SetUp) => Both("It is set up already", "Já está configurado"),
            Some(Refusal::IsOn) => Both("It is on already", "Já está ligado"),
            Some(Refusal::IsOff) => Both("It is not on", "Não está ligado"),
            Some(Refusal::Exists) => Both("‹ is there already", "‹ já existe"),
            Some(Refusal::CardFull) => Both("The SD card is full", "O cartão SD está cheio"),
            Some(Refusal::WrongPin) => Both("This pin cannot do that", "Este pino não faz isso"),
            Some(Refusal::NoBluetooth) => Both("Bluetooth did not start", "O Bluetooth não ligou"),
            Some(Refusal::TooMany) => Both("It has too many of these", "Tem coisas demais destas"),
            Some(Refusal::NotAScreen) => Both("This is not a screen", "Isto não é uma tela"),
            Some(Refusal::NoRows) => Both("This screen has no rows", "Esta tela não tem linhas"),
            Some(Refusal::NoProperty) => Both("This screen has no ‹", "Esta tela não tem ‹"),
            Some(Refusal::WrongElement) => Both("‹ is not an element", "‹ não é um elemento"),
            Some(Refusal::NoPicture) => Both("There is no picture ‹", "Não existe a figura ‹"),
            Some(Refusal::BadPicture) => Both("The picture is damaged", "A figura está com defeito"),
            Some(Refusal::MissingProperty) => is_missing,
            Some(Refusal::WrongProperty(_)) => has_to_be,
            Some(Refusal::BadProperty) => is_not_allowed,
            Some(Refusal::Unsaid) => {
                Both("Its page did not say it uses ‹. Now it does", "A página não dizia que usa ‹. Agora diz")
            }
            Some(Refusal::NoEngineFile) => {
                Both("The SD card lacks ‹. Repair files in Update", "Falta ‹ no cartão SD. Use Reparar")
            }
            Some(Refusal::Stopped) => Both("It was stopped", "Foi parado"),
            Some(Refusal::HasImage) => Both("It has a disk image open already", "Já abriu uma imagem de disco"),
            Some(Refusal::NoImage) => Both("It has no disk image open", "Não abriu uma imagem de disco"),
            Some(Refusal::BadImage) => Both("The disk image cannot be opened", "Não dá para abrir a imagem de disco"),
            Some(Refusal::NotIdle) => {
                Both("The radio listens. setIdle comes first", "O rádio escuta. Use setIdle antes")
            }
            Some(Refusal::OutOfReach) => {
                Both("This radio cannot reach that frequency", "Este rádio não alcança essa frequência")
            }
            Some(Refusal::NotInRegion) => Both("Not allowed in your region", "Proibido na sua região"),
            Some(Refusal::NoRegion) => Both("Region not set", "Região não definida"),
            Some(Refusal::RegionLimit(_)) => Both("Limit of your region: wait # min", "Limite da região: espere # min"),
            Some(Refusal::NoOutsideRadio) => Both("Outside radio not found", "Rádio externo não encontrado"),
            Some(Refusal::NoRadio) => Both("The radio does not answer", "O rádio não responde"),
            Some(Refusal::NotASignal) => Both("This is not a saved signal", "Isto não é um sinal salvo"),
            Some(Refusal::UnknownSignal) => Both("This kind of signal is unknown", "Este tipo de sinal é desconhecido"),
            Some(Refusal::LacksField) => Both("The file has no ‹", "Falta ‹ no arquivo"),
            Some(Refusal::BadSignal) => Both("The signal is damaged", "O sinal está com defeito"),
            Some(Refusal::CannotBeSent) => Both("This signal cannot be sent", "Este sinal não pode ser enviado"),
            Some(Refusal::NoMakerKey) => {
                Both("The SD card lacks the key of its maker", "Falta no cartão SD a chave do fabricante")
            }
            Some(Refusal::SlowCard) => Both("The SD card is too slow", "O cartão SD é lento demais"),
            Some(Refusal::Check) => Both("‹", "‹"),
        },
    };
    let number = match (why, Refusal::of(why)) {
        (Fault::MissingArgument(index) | Fault::BadArgument(index) | Fault::WrongArgument { index, .. }, _) => {
            index + 1
        }
        (_, Some(Refusal::WrongLength(number) | Refusal::RegionLimit(number))) => number,
        _ => 0,
    };
    let wanted = match (why, Refusal::of(why)) {
        (Fault::WrongArgument { wanted, .. } | Fault::WrongField { wanted, .. }, _)
        | (_, Some(Refusal::WrongProperty(wanted))) => kind(wanted).of(language),
        _ => "",
    };
    fill(words.of(language), about, number, wanted)
}

/// A part of JavaScript that is not here.
fn lacks(missing: Missing, about: &str, language: Language) -> Line {
    let name = match missing {
        Missing::Eval => "eval",
        Missing::With => "with",
        Missing::BigInt => "BigInt",
        Missing::Proxy => "Proxy",
        Missing::Intl => "Intl",
        Missing::Decorator => "@",
        Missing::Jsx => "JSX",
        Missing::WeakRef => "WeakRef",
        Missing::SharedMemory => "SharedArrayBuffer",
        Missing::UnicodeClass => "/v",
        Missing::NotYet => {
            let words = Both("‹ does not work here yet", "‹ ainda não funciona aqui");
            return fill(words.of(language), about, 0, "");
        }
    };
    fill(Both("Scripts here do not have ‹", "Os scripts daqui não têm ‹").of(language), name, 0, "")
}

fn fill(words: &str, name: &str, number: u8, kind: &str) -> Line {
    let mut line = Line::default();
    for letter in words.chars() {
        // What does not fit any more is left out.
        _ = match letter {
            NAME => line.write_str(name),
            NUMBER => write!(line, "{number}"),
            KIND => line.write_str(kind),
            letter => line.write_char(letter),
        };
    }
    line
}
