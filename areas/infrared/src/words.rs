// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::Display;

use oxiflipper_design::Line;
use oxiflipper_ports::Fault;
use oxiflipper_ui::{Both, Language};

use crate::Reason;

pub const REMOTES: Both = Both("Remotes", "Controles");
pub const REMOTE: Both = Both("Remote", "Controle");
pub const SAVED_ONES: Both = Both("Saved", "Salvos");
pub const LEARN_REMOTE: Both = Both("Learn a remote", "Aprender controle");
pub const KIND: Both = Both("Kind of remote", "Tipo de controle");
/// For whoever has none, because it was lost.
pub const UNIVERSAL: Both = Both("No remote", "Sem controle");
/// The same on the first page, where there is no room for the other one beside an icon.
pub const HAVE_NONE: Both = Both("No remote", "Não tenho");
pub const SETTINGS: Both = Both("Settings", "Ajustes");
/// Under a heading that says it all.
pub const NOTHING: Both = Both("", "");
/// What was learned and not saved, before how many buttons that is.
pub const WAITS: Both = Both("Unsaved", "Não salvos");
pub const WHICH: Both = Both("Which remote", "Qual controle");

/// What an air conditioner has to say before it is learned, with the degrees in the place of the star.
pub const SET_IT: Both = Both("Set it to cool, *°", "Deixe em frio, *°");
pub const ON_OTHER_REMOTE: Both = Both("On the other remote", "No outro controle");
pub const START: Both = Both("Start", "Começar");

pub const POINT: Both = Both("Point and press", "Aponte e aperte");
pub const SET_AND_TURN_ON: Both = Both("Set it and turn on", "Ajuste e ligue");
pub const TURN_IT_OFF: Both = Both("Turn it off", "Desligue");
pub const ALL_THERE: Both = Both("All there. More?", "Todos. Mais um?");
pub const QUICK_TAP: Both = Both("Just a quick tap", "Só um toque");
pub const MISSED: Both = Both("Missed it. Again", "Perdi esse. Repita");
pub const UNKNOWN_SIGNAL: Both = Both("Unknown. Try again", "Não reconheci");
pub const NEEDS_CARD: Both = Both("Needs the SD card", "Falta o cartão SD");
pub const ONE_MORE: Both = Both("One more", "Mais um");
pub const HEAR_AS: Both = Both("Learning", "Ao aprender");

pub const WHICH_BUTTON: Both = Both("Which button?", "Que botão?");
pub const TYPE_IT: Both = Both("Type it", "Digitar");
/// The button stays without one, and only has a number.
pub const NO_NAME: Both = Both("No name", "Sem nome");
/// Before its number, in the file too.
pub const BUTTON: Both = Both("Button", "Botão");
pub const SAVE: Both = Both("Save", "Salvar");
pub const SPACE: Both = Both("Space", "Espaço");
pub const DELETE: Both = Both("Delete", "Apagar");
pub const ALL_OF_IT: Both = Both("All", "Tudo");
pub const IN_USE: Both = Both("Name in use", "Nome em uso");

pub const LEARNED: Both = Both("Remote learned", "Controle aprendido");
pub const BUTTONS_ADDED: Both = Both("New buttons", "Botões novos");
pub const NEW_SIGNAL: Both = Both("New signal", "Sinal novo");
pub const TEST: Both = Both("Test", "Testar");
pub const GO_ON: Both = Both("Go on", "Continuar");

pub const SAVE_AS: Both = Both("Save as", "Salvar como");
/// The name of a remote, with what it is for in the place of the star.
pub const PLACES: [Both; 3] =
    [Both("Living room *", "* da sala"), Both("Bedroom *", "* do quarto"), Both("Office *", "* do escritório")];
pub const SAVING: Both = Both("Saving", "Salvando");
pub const SAVED: Both = Both("Saved", "Salvo");
pub const IN_REMOTES: Both = Both("It is in Remotes", "Está em Controles");
/// The name of a remote that was learned and not saved, when another one was learned after it.
pub const NEVER_SAVED: Both = Both("Not saved", "Não salvo");
pub const NOT_SAVED: Both = Both("Not saved", "Não salvou");

pub const VOLUME: Both = Both("Volume", "Volume");
pub const LIGHT: Both = Both("Light", "Luz");
pub const SPEED: Both = Both("Speed", "Veloc.");
pub const CHANNEL: Both = Both("CH", "Canal");
pub const MORE: Both = Both("More", "Mais");
pub const ARROWS: Both = Both("Arrows", "Setas");
pub const ALL: Both = Both("All", "Tudo");
pub const LEFT: Both = Both("Left", "Esq.");
pub const RIGHT: Both = Both("Right", "Dir.");

pub const LEARN_MORE: Both = Both("Learn more", "Aprender mais");
pub const NONE_YET: Both = Both("None yet", "Nenhum ainda");
pub const LEARN_FIRST: Both = Both("Learn the first one", "Aprenda o primeiro");
pub const LEARN: Both = Both("Learn", "Aprender");

pub const MODE: Both = Both("Mode", "Modo");
pub const PRESS_AN_ARROW: Both = Both("Press an arrow", "Aperte uma seta");
pub const SENT_OFF: Both = Both("Sent: off", "Enviado: desligar");
/// The keys of the pad that a remote opens on.
pub const OPENS_ON: Both = Both("Opens on", "Abre em");

pub const BUTTONS: Both = Both("Buttons", "Botões");
pub const FOLDER: Both = Both("Folder", "Pasta");
pub const NO_PROTOCOL: Both = Both("No protocol", "Sem protoc.");
/// Before how many of the buttons.
pub const CANNOT_BE_SENT: Both = Both("Do not send", "Não enviam");
pub const DAMAGED: Both = Both("Damaged", "Com defeito");
pub const EDIT: Both = Both("Edit", "Editar");

pub const EDIT_BUTTON: Both = Both("Edit a button", "Editar botão");
pub const ORDER: Both = Both("Order", "Ordem");
pub const RENAME: Both = Both("Rename", "Renomear");
pub const FAVORITE: Both = Both("Favorite", "Favorito");
pub const MOVE_TO: Both = Both("Move to", "Mover para");
pub const TOO_MANY_FAVORITES: Both = Both("Too many favorites", "Favoritos demais");
pub const RENAMED: Both = Both("Renamed", "Renomeado");
pub const NOTHING_CHANGED: Both = Both("Nothing changed", "Nada mudou");
pub const NAME_TOO_LONG: Both = Both("Name too long", "Nome longo demais");
pub const TYPE_A_SHORTER_ONE: Both = Both("Type a shorter one", "Digite um mais curto");
pub const MOVE: Both = Both("Move", "Mover");
pub const DROP: Both = Both("Drop", "Soltar");

pub const CARRIER: Both = Both("Carrier", "Portadora");
pub const PROTOCOL: Both = Both("Protocol", "Protocolo");
pub const ADDRESS: Both = Both("Address", "Endereço");
pub const COMMAND: Both = Both("Command", "Comando");
pub const UNKNOWN: Both = Both("Unknown", "Desconhecido");
pub const TIMINGS: Both = Both("Timings", "Tempos");
pub const LINE: Both = Both("Line", "Linha");

pub const FOR_GOOD: Both = Both("Delete for good?", "Apagar de vez?");
pub const DELETED: Both = Both("Deleted", "Apagado");
pub const NOT_DELETED: Both = Both("Not deleted", "Não apagou");

pub const OTHER_FILE: Both = Both("Other file", "Outro");
pub const WORKED: Both = Both("It worked", "Funcionou");
pub const NONE_WORKED: Both = Both("None worked?", "Nenhum serviu?");
pub const LEARN_INSTEAD: Both = Both("Learn its remote instead", "Aprenda o controle dele");
pub const LIBRARY_MISSING: Both = Both("Library missing", "Falta a lista");
pub const UPDATE_BRINGS_IT: Both = Both("Update puts it back on the SD card", "Atualize para repor no cartão SD");
pub const POINT_AT_TV: Both = Both("Point at the TV", "Aponte para a TV");
pub const POINT_AT_IT: Both = Both("Point at it", "Aponte para ele");
/// Whether the signal with the number in the place of the star is the one that worked.
pub const WAS_IT: Both = Both("Was it *?", "Foi o *?");
pub const NO_GO_ON: Both = Both("No, go on", "Não, seguir");
pub const SIGNAL: Both = Both("Signal", "Sinal");
/// A remote from a library has only the buttons that the library knows.
pub const THE_REST: Both = Both("The rest can be learned", "Falta aprender o resto");
pub const PREVIOUS: Both = Both("Prev.", "Ant.");
pub const NEXT: Both = Both("Next", "Próx.");

pub const SEND_FROM: Both = Both("Send from", "Enviar por");
pub const POWER_MODULE: Both = Both("5 V out", "Saída 5 V");
pub const IR_SIGNALS: Both = Both("See signals", "Ver sinais");
/// OK looks for a module on pin 2.
pub const LOOK: Both = Both("Look", "Procurar");
pub const MODULE_THERE: Both = Both("Module found", "Módulo encontrado");
pub const NO_MODULE: Both = Both("No module", "Sem módulo");
pub const NO_POWER: Both = Both("No 5 V on the pin", "Sem 5 V no pino");
pub const USE_HERE: Both = Both("Use here", "Usar aqui");

pub const READING: Both = Both("Reading", "Lendo");
pub const READ: Both = Both("Read", "Lido");

pub const SENDING: Both = Both("Sending", "Enviando");
pub const SENT: Both = Both("Sent", "Enviado");
pub const STOPPED: Both = Both("Stopped", "Parou");
pub const NOTHING_SENT: Both = Both("Nothing was sent", "Nada foi enviado");
pub const NOT_SENT: Both = Both("Not sent", "Não enviou");
pub const NOT_READ: Both = Both("Not read", "Não leu");
pub const NOT_FOUND: Both = Both("Not found", "Não achei");
pub const NOT_LISTENING: Both = Both("The receiver did not start", "O receptor não ligou");
/// After something was learned and could not be saved.
pub const STILL_HERE: Both = Both("It is all still here", "Está tudo aqui ainda");
pub const LEARN_AGAIN: Both = Both("Learn it again", "Aprenda de novo");
pub const CHOOSE_ANOTHER: Both = Both("Choose another", "Escolha outro");
pub const DOES_NOT_OPEN: Both = Both("It does not open", "Não abre");

/// A sentence with something in the place of its star.
pub fn with(words: Both, what: impl Display, language: Language) -> Line {
    let (before, after) = words.of(language).split_once('*').unwrap_or((words.of(language), ""));
    Line::from_format(format_args!("{before}{what}{after}"))
}

pub fn times_sent(count: u32, language: Language) -> Line {
    match (language, count) {
        (Language::English, 1) => Line::of("Sent once"),
        (Language::English, _) => Line::from_format(format_args!("Sent {count} times")),
        (Language::Portuguese, 1) => Line::of("Enviado 1 vez"),
        (Language::Portuguese, _) => Line::from_format(format_args!("Enviado {count} vezes")),
    }
}

impl Reason {
    pub const fn words(self) -> Both {
        match self {
            Self::NotInfrared => Both("Not an infrared file", "Não é infravermelho"),
            Self::Newer => Both("Made by a newer version", "De uma versão mais nova"),
            Self::Damaged => DAMAGED,
            Self::NotSendable => Both("No remote sends this", "Nenhum controle envia isso"),
            Self::TooLong => Both("More than 1024 timings", "Mais de 1024 tempos"),
            Self::Gone => Both("It was moved or deleted", "Foi movido ou apagado"),
            Self::Taken => IN_USE,
            Self::Unsaid => Both("", ""),
            Self::Changed => Both("The file changed on the card", "O arquivo mudou no cartão"),
            Self::PinInUse => Both("Pin 2 is in use", "O pino 2 está em uso"),
            Self::NoPower(Fault::TooMuchCurrent) => {
                Both("The module asks for too much. Unplug it", "O módulo puxa demais. Desligue-o")
            }
            Self::NoPower(Fault::BatteryLow) => Both("The battery is too low", "A bateria está fraca"),
            Self::NoPower(Fault::Charging) => {
                Both("USB is charging. Unplug the cable", "O USB está carregando. Tire o cabo")
            }
            Self::Late => Both("Try again", "Tente de novo"),
            Self::NoEar => Both("Turn the Flipper off and on", "Desligue e ligue o Flipper"),
        }
    }
}
