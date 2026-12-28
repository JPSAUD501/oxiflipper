// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::Write as _;

use oxiflipper_design::{Line, Text};
use oxiflipper_ibutton::{Blank, Key, Model, Protocol, Rom};
use oxiflipper_ui::{Both, Language};

use crate::work::NAMES;
use crate::{Flaw, Wrong};

pub(crate) const KEYS: Both = Both("Keys", "Chaves");
pub(crate) const READ_A_KEY: Both = Both("Read a contact key", "Ler chave de contato");
pub(crate) const HOLD_TO_PINS: Both = Both("Hold it to the pins", "Encoste nos pinos");
pub(crate) const ON_THE_BACK: Both = Both("On the back", "Atrás do aparelho");
pub(crate) const UNFED: Both = Both("No 5 V on pin 1. Some keys need it", "Sem 5 V no pino 1. Algumas precisam");
pub(crate) const HOLD_STILL: Both = Both("Hold it still", "Não tire");
pub(crate) const READING: Both = Both("Reading", "Lendo");
pub(crate) const SOMETHING: Both = Both("Something is there", "Tem algo aí");
pub(crate) const TURN_IT: Both = Both("Turn it or move it a bit", "Vire ou mexa um pouco");
pub(crate) const TYPE: Both = Both("Type", "Tipo");
pub(crate) const READ_AS: Both = Both("Read as", "Ler como");
pub(crate) const CONTACT_KEY: Both = Both("Contact key", "Chave");
pub(crate) const SEVERAL: Both = Both("Several", "Várias");
pub(crate) const SEVERAL_KEYS: Both = Both("Several keys", "Várias chaves");
pub(crate) const CHOOSE: Both = Both("Choose", "Escolher");

pub(crate) const MAY_BE_WRONG: Both = Both("It may be wrong", "Pode ter saído errado");
pub(crate) const READ_AGAIN: Both = Both("Read it again", "Leia de novo");
pub(crate) const KEEP_IT: Both = Both("Keep it", "Aceitar");

pub(crate) const KEY_READ: Both = Both("Key read", "Chave lida");
pub(crate) const NEW_KEY: Both = Both("New key", "Chave nova");
pub(crate) const SAVE: Both = Both("Save", "Salvar");
pub(crate) const MORE: Both = Both("More", "Mais");

pub(crate) const COPY: Both = Both("Copy", "Copiar");
pub(crate) const COPY_NUMBER: Both = Both("Copy number", "Copiar número");
pub(crate) const COPY_MEMORY: Both = Both("Copy memory", "Copiar dados");
pub(crate) const MEMORY: Both = Both("Memory", "Dados");
pub(crate) const SEE_MEMORY: Both = Both("See memory", "Ver dados");
pub(crate) const NEXT_KEY: Both = Both("Next key", "Próxima chave");
pub(crate) const AGAIN: Both = Both("Read again", "Ler de novo");
pub(crate) const NUMBER: Both = Both("Number", "Número");
pub(crate) const CHANGE_NUMBER: Both = Both("Edit number", "Mudar número");
pub(crate) const RENAME: Both = Both("Rename", "Renomear");
pub(crate) const FAVORITE: Both = Both("Favorite", "Favorito");
pub(crate) const MOVE_TO: Both = Both("Move to", "Levar para");
pub(crate) const DELETE: Both = Both("Delete", "Apagar");

pub(crate) const SAVE_AS: Both = Both("Save as", "Salvar como");
/// The names that are proposed for a new key, before that of its kind.
const PLACES: [Both; NAMES - 1] =
    [Both("Gate", "Portão"), Both("Building", "Prédio"), Both("Office", "Escritório"), Both("School", "Escola")];
pub(crate) const TYPE_IT: Both = Both("Type it", "Digitar");
pub(crate) const NAME: Both = Both("Name", "Nome");
pub(crate) const SAVING: Both = Both("Saving", "Salvando");
pub(crate) const SAVED: Both = Both("Saved", "Salva");
pub(crate) const IN_CARDS: Both = Both("It is in Cards", "Está em Cartões");
pub(crate) const NOT_SAVED: Both = Both("Not saved", "Não salvou");
pub(crate) const CHANGED: Both = Both("It changed. Open it again", "Mudou. Abra de novo");
pub(crate) const IN_USE: Both = Both("Name in use", "Nome em uso");
pub(crate) const LONG_NAME: Both = Both("The name is too long", "O nome é longo");
pub(crate) const ANOTHER_NAME: Both = Both("New name", "Outro nome");
pub(crate) const NOT_TAKEN: Both = Both("The SD card did not take it", "O cartão SD não aceitou");
pub(crate) const SPACE: Both = Both("Space", "Espaço");
pub(crate) const ALL: Both = Both("All", "Tudo");
pub(crate) const NEXT: Both = Both("Next", "Próximo");

pub(crate) const CONNECTED: Both = Both("Connected", "Conectado");
pub(crate) const WAITING: Both = Both("Waiting for a key", "Esperando uma chave");
pub(crate) const PRESS_OK: Both = Both("Press OK", "Aperte OK");
pub(crate) const THEN_HOLD: Both = Both("Then its pins to the reader", "E encoste os pinos no leitor");
pub(crate) const ON: Both = Both("On", "Ativo");
pub(crate) const HOLD_TO_READER: Both = Both("Its pins to the reader", "Pinos no leitor");
pub(crate) const READER_READ: Both = Both("It was read", "O leitor leu");
pub(crate) const TAKE_IT_OFF: Both = Both("Take it off once it opens", "Tire quando abrir");
pub(crate) const CROWDED: Both = Both("Another key is there", "Há outra chave");
pub(crate) const ONE_AT_A_TIME: Both = Both("Only one at a time", "Uma de cada vez");
pub(crate) const CUT_OFF: Both = Both("It was cut off", "Foi cortada");
pub(crate) const NOT_WHOLE: Both = Both("The number did not go out whole", "O número não saiu inteiro");

pub(crate) const MAKER: Both = Both("Maker", "Fabricante");
pub(crate) const FAMILY: Both = Both("Family", "Família");
pub(crate) const BYTES: Both = Both("Bytes", "Bytes");
pub(crate) const LOOKS_WRONG: Both = Both("Looks wrong", "Não confere");
pub(crate) const FOLDER: Both = Both("Folder", "Pasta");
pub(crate) const EDIT: Both = Both("Edit", "Editar");

pub(crate) const PUT_NEW: Both = Both("Put the new key", "Coloque a chave nova");
pub(crate) const BLANKS: Both = Both("RW1990 or TM2004. It loses what it has", "RW1990 ou TM2004. Ela perde o que tem");
pub(crate) const IT_LOSES_NUMBER: Both = Both("It loses its number", "Vai perder o número");
pub(crate) const IT_LOSES_MEMORY: Both = Both("It loses its memory", "Vai perder os dados");
pub(crate) const PUT_SAME_TYPE: Both = Both("Put the same type", "Coloque uma igual");
pub(crate) const SAME: Both = Both("It is the same", "Já é igual");
pub(crate) const PUT_THE_OTHER: Both = Both("Put the other one", "Coloque a outra");
pub(crate) const TAKE_OFF: Both = Both("Take this key off", "Tire esta chave");
pub(crate) const PUT_FIRST_BACK: Both = Both("Put the first one back", "Volte a primeira");
pub(crate) const ANOTHER_KEY: Both = Both("Another key", "É outra chave");
pub(crate) const NOTHING_COPIED: Both = Both("Nothing was copied", "Nada foi copiado");

pub(crate) const COPYING: Both = Both("Copying", "Copiando");
pub(crate) const NO_CHANGE: Both = Both("It does not change", "Ela não muda");
pub(crate) const USE_BLANK: Both = Both("Use an RW1990 or TM2004", "Use RW1990 ou TM2004");
pub(crate) const NO_KEY: Both = Both("No key there", "Nenhuma chave");
pub(crate) const PRESS_IT: Both = Both("Press it on the pins", "Aperte nos pinos");
pub(crate) const COPIED: Both = Both("Copied", "Copiada");
pub(crate) const NOTHING_CHANGED: Both = Both("Nothing was changed", "Nada mudou");
pub(crate) const ANOTHER_COPY: Both = Both("Copy again", "Outra cópia");
pub(crate) const PUT_BACK: Both = Both("Put it back", "Coloque de volta");
pub(crate) const PUT_FIRST: Both = Both("Put the first one", "Coloque a primeira");
pub(crate) const LOCKED: Both = Both("Its memory is locked", "Os dados são travados");
pub(crate) const MEMORY_COPIED: Both = Both("Memory copied", "Dados copiados");
pub(crate) const NUMBER_STAYED: Both = Both("Its number stayed", "O número ficou");
pub(crate) const STOPPED: Both = Both("Stopped", "Parado");
pub(crate) const GO_ON: Both = Both("Go on", "Continuar");

pub(crate) const OTHER: Both = Both("Other", "Outra");
pub(crate) const WRONG_CHECK: Both = Both("Wrong check", "Soma errada");
pub(crate) const WRONG_PARITY: Both = Both("Wrong parity", "Paridade errada");

pub(crate) const NONE_YET: Both = Both("None yet", "Nenhuma ainda");
pub(crate) const HOLD_ONE: Both = Both("Hold one to the pins", "Encoste nos pinos");
pub(crate) const FIND: Both = Both("Find", "Procurar");

pub(crate) const DOES_NOT_OPEN: Both = Both("It does not open", "Não abre");
pub(crate) const DAMAGED: Both = Both("Damaged", "Com defeito");
pub(crate) const UNKNOWN_TYPE: Both = Both("Unknown type", "Tipo desconhecido");
const NEWER: Both = Both("Made by a newer version", "De uma versão mais nova");
const NO_KEY_FILE: Both = Both("Not a key file", "Não é de chave");
pub(crate) const GONE: Both = Both("It was deleted or moved", "Foi apagado ou movido");
pub(crate) const NOTHING: Both = Both("", "");

/// As it is written on a key, or what people call one that has no name of its own.
pub(crate) const fn kind_name(protocol: Protocol) -> &'static str {
    match protocol {
        // In a file it is "(non-specific)", which says nothing to a person.
        Protocol::Dallas(Model::Generic) => "Dallas",
        _ => protocol.name(),
    }
}

pub(crate) const fn blank_name(blank: Blank) -> &'static str {
    match blank {
        Blank::Rw1990_1 | Blank::Rw1990_2 => "RW1990",
        Blank::Tm2004 => "TM2004",
        Blank::Tm01x => "TM01x",
    }
}

/// How much there is in the memory of such a key.
pub(crate) const fn memory_of(protocol: Protocol) -> usize {
    match protocol.memory() {
        Some((_, size)) => size,
        None => 0,
    }
}

/// "01 2F 3A".
pub(crate) fn hex(bytes: &[u8]) -> Line {
    let mut line = Line::default();
    for (at, byte) in bytes.iter().enumerate() {
        let _ = write!(line, "{}{byte:02X}", if at > 0 { " " } else { "" });
    }
    line
}

/// The same with nothing in between, as it is typed.
pub(crate) fn digits(bytes: &[u8]) -> Line {
    let mut line = Line::default();
    for byte in bytes {
        let _ = write!(line, "{byte:02X}");
    }
    line
}

/// What tells this key from another one: "DS1990 2F..7A". What is left out is on the screen where it was read, and in its
/// details. It goes where the name of a thing does, and there "…" is what the screen left out.
pub(crate) fn name_of(key: &Key) -> Line {
    let name = kind_name(key.protocol());
    match key.bytes() {
        [_, second, _, _, .., last] => Line::from_format(format_args!("{name} {second:02X}..{last:02X}")),
        bytes => Line::from_format(format_args!("{name} {}", digits(bytes).as_str())),
    }
}

/// "DS1990 01 2F 3A 4B 5C 00 00 7A".
pub(crate) fn whole(key: &Key) -> Line {
    Line::from_format(format_args!("{} {}", kind_name(key.protocol()), hex(key.bytes()).as_str()))
}

/// One of the names that are proposed for a new key, with this number.
pub(crate) fn proposed(at: usize, kind: Protocol, number: u16, language: Language) -> Line {
    match PLACES.get(at) {
        Some(place) if number <= 1 => Line::of(place.of(language)),
        Some(place) => Line::from_format(format_args!("{} {number}", place.of(language))),
        None => Line::from_format(format_args!("{} {number}", kind_name(kind))),
    }
}

/// "01 2F…7A".
fn short(rom: Rom) -> Text<16> {
    let [first, second, .., last] = rom.0;
    Text::from_format(format_args!("{first:02X} {second:02X}…{last:02X}"))
}

pub(crate) fn it_is(rom: Rom, language: Language) -> Line {
    let rom = short(rom);
    match language {
        Language::English => Line::from_format(format_args!("It is {}", rom.as_str())),
        Language::Portuguese => Line::from_format(format_args!("É a {}", rom.as_str())),
    }
}

pub(crate) fn check_is(rom: Rom, language: Language) -> Line {
    let (is, right) = (rom.check(), rom.right_check());
    match language {
        Language::English => Line::from_format(format_args!("The check is {is:02X}, not {right:02X}")),
        Language::Portuguese => Line::from_format(format_args!("A soma é {is:02X}, não {right:02X}")),
    }
}

/// What the field of a number says about its check.
pub(crate) fn check(check: u8, language: Language) -> Line {
    match language {
        Language::English => Line::from_format(format_args!("Check {check:02X}")),
        Language::Portuguese => Line::from_format(format_args!("Soma {check:02X}")),
    }
}

pub(crate) fn key_of(at: u8, of: u8, language: Language) -> Line {
    match language {
        Language::English => Line::from_format(format_args!("Key {at} of {of}")),
        Language::Portuguese => Line::from_format(format_args!("Chave {at} de {of}")),
    }
}

pub(crate) fn blank_is(blank: Blank, language: Language) -> Line {
    let name = blank_name(blank);
    match (language, blank) {
        (Language::English, Blank::Rw1990_1 | Blank::Rw1990_2) => {
            Line::from_format(format_args!("The key is an {name}"))
        }
        (Language::English, _) => Line::from_format(format_args!("The key is a {name}")),
        (Language::Portuguese, _) => Line::from_format(format_args!("A chave é {name}")),
    }
}

/// Which key takes a memory like this.
pub(crate) fn same_type(name: &str, language: Language) -> Line {
    match language {
        Language::English => Line::from_format(format_args!("Another {name}. Its number stays")),
        Language::Portuguese => Line::from_format(format_args!("Outra {name}. O número dela fica")),
    }
}

pub(crate) fn not_a(name: &str, language: Language) -> Line {
    match language {
        Language::English => Line::from_format(format_args!("Not a {name}")),
        Language::Portuguese => Line::from_format(format_args!("Não é {name}")),
    }
}

/// So much of a memory, in the largest unit that has a whole number of it.
const fn in_units(bytes: usize) -> (usize, &'static str) {
    if bytes >= 1024 { (1024, "KB") } else { (1, "B") }
}

/// "8 KB".
pub(crate) fn size(bytes: usize) -> Line {
    let (by, unit) = in_units(bytes);
    Line::from_format(format_args!("{} {unit}", bytes / by))
}

/// "2 of 8 KB". Only what is whole counts.
pub(crate) fn part_of(done: usize, total: usize, language: Language) -> Line {
    let (by, unit) = in_units(total);
    let (done, total) = (done / by, total / by);
    match language {
        Language::English => Line::from_format(format_args!("{done} of {total} {unit}")),
        Language::Portuguese => Line::from_format(format_args!("{done} de {total} {unit}")),
    }
}

pub(crate) fn are_new(done: usize, total: usize, language: Language) -> Line {
    let (by, unit) = in_units(total);
    let (done, total) = (done / by, total / by);
    match language {
        Language::English => Line::from_format(format_args!("{done} of {total} {unit} are new")),
        Language::Portuguese => Line::from_format(format_args!("{done} de {total} {unit} são novos")),
    }
}

pub(crate) fn place_of(at: usize, size: usize, language: Language) -> Line {
    match language {
        Language::English => Line::from_format(format_args!("{at:04X} of {size:04X}")),
        Language::Portuguese => Line::from_format(format_args!("{at:04X} de {size:04X}")),
    }
}

pub(crate) fn line_at(at: usize, language: Language) -> Line {
    match language {
        Language::English => Line::from_format(format_args!("Line {at:04X}")),
        Language::Portuguese => Line::from_format(format_args!("Linha {at:04X}")),
    }
}

/// Why a file does not open, in a few words.
pub(crate) const fn why_broken(wrong: &Wrong) -> Both {
    match wrong.flaw {
        Flaw::OtherKind => NO_KEY_FILE,
        // There are two versions, and what the first one cannot have is a defect.
        Flaw::OtherVersion(3..) => NEWER,
        Flaw::Unknown => UNKNOWN_TYPE,
        _ => DAMAGED,
    }
}

/// The same with where it is, for whoever wants to mend the file.
pub(crate) fn fault(Wrong { line, flaw }: &Wrong, language: Language) -> Line {
    let words = match flaw {
        Flaw::OtherKind => Both("This is a file of another kind", "É um arquivo de outro tipo"),
        Flaw::OtherVersion(_) => Both("This version is not known here", "Esta versão não é conhecida aqui"),
        Flaw::Missing(key) => {
            let key = key.as_str();
            return match language {
                Language::English => Line::from_format(format_args!("\"{key}\" should come after line {line}")),
                Language::Portuguese => Line::from_format(format_args!("\"{key}\" devia vir depois da linha {line}")),
            };
        }
        Flaw::Unknown => Both("This type is not known here", "Este tipo não é conhecido aqui"),
        Flaw::NotText => Both("This is not text", "Isto não é texto"),
        Flaw::NotHex => Both("A byte is two digits from 0 to F", "Um byte são dois dígitos de 0 a F"),
        Flaw::NoSense => Both("This value makes no sense", "Este valor não faz sentido"),
        Flaw::TooMuch => Both("There is too much here", "Tem coisa demais aqui"),
        Flaw::TooFew => Both("Some bytes are missing", "Faltam bytes"),
    };
    match language {
        Language::English => Line::from_format(format_args!("Line {line}. {}", words.of(language))),
        Language::Portuguese => Line::from_format(format_args!("Linha {line}. {}", words.of(language))),
    }
}
