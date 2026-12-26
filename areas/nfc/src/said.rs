// SPDX-License-Identifier: GPL-3.0-only

//! What the memory of a card says: how much of it there is, the lines of each part, and its bytes. The words are in the
//! language of the person, and the facts are those of the protocols.

use core::fmt;

use oxiflipper_desfire::{
    Application, Changes, Cipher, Contents, File, FileKind, KeySettings, Memory, Sharing, Storage, Who,
};
use oxiflipper_design::Text;
use oxiflipper_emv::Payment;
use oxiflipper_felica::{Kind as FelicaKind, LiteBlock, Node, Purse, Service, Sort, System};
use oxiflipper_nfc::blocks::{Ats, CardA, CardB};
use oxiflipper_nfc::{a, b};
use oxiflipper_slix::Password;
use oxiflipper_st25tb::Place;
use oxiflipper_type4::{Rest, Tag};
use oxiflipper_ui::{Both, Language, words::common};
use oxiflipper_ultralight::{Counters, Limit, Model};

use crate::{
    card::{Felica, Has, Hex, InHand, Kind, NO, Plus, Secrets, Uid, YES},
    held::{Dump, Held, Stayed},
    known::Known,
    work::{Data, Entry, Level, Lines, Note, Opens, Part, Window},
};

const STANDARD: Both = Both("Standard", "Padrão");
const ATQA: Both = Both("ATQA", "ATQA");
const SAK: Both = Both("SAK", "SAK");
const MEMORY: Both = Both("Memory", "Memória");
const FREE: Both = Both("Free", "Livre");
const PROTECTED: Both = Both("Protected", "Protegido");
const CHIP: Both = Both("Chip", "Chip");
const PROGRAM: Both = Both("Program", "Programa");
const VERSION: Both = Both("Version", "Versão");
const CHIP_NUMBER: Both = Both("Chip number", "N. do chip");
const BATCH: Both = Both("Batch", "Lote");
const MADE: Both = Both("Made", "Fabricado");
const SIGNATURE: Both = Both("Signature", "Assinatura");
const OTP: Both = Both("OTP", "OTP");
const COUNTERS: [Both; 3] =
    [Both("Counter 0", "Contador 0"), Both("Counter 1", "Contador 1"), Both("Counter 2", "Contador 2")];
const DOES_NOT_SAY: Both = Both("Does not say", "Não informa");
const NEEDS_KEY: Both = Both("Needs a key", "Pede chave");

const FRAME: Both = Both("Frame", "Quadro");
const LONGEST_WAIT: Both = Both("Longest wait", "Espera máx.");
const READER_SENDS: Both = Both("Reader sends", "Leitor envia");
const CARD_SENDS: Both = Both("Card sends", "Cartão envia");
const NAD: Both = Both("NAD", "NAD");
const CID: Both = Both("CID", "CID");
const EXTRA_BYTES: Both = Both("Extra bytes", "Bytes extras");
const APP_DATA: Both = Both("App data", "Dados do app");
const PROTOCOL: Both = Both("Protocol", "Protocolo");

const TEXT_UP_TO: Both = Both("Text up to", "Texto até");
const TEXT_SIZE: Both = Both("Text size", "Texto");
const SEAL: Both = Both("Seal", "Lacre");
const HAS_ONE: Both = Both("Has one", "Tem");
const FILE: Both = Both("File", "Arquivo");
const PER_READ: Both = Both("Per read", "Por leitura");
const PER_WRITE: Both = Both("Per write", "Por escrita");
const READING: Both = Both("Reading", "Leitura");
const WRITING: Both = Both("Writing", "Escrita");
const OPEN: Both = Both("Open", "Aberta");
const LOCKED: Both = Both("Locked", "Travada");

const BLOCKS: Both = Both("Blocks", "Blocos");
const IC: Both = Both("IC", "IC");
const AFI: Both = Both("AFI", "AFI");
const AFI_LOCKED: Both = Both("AFI locked", "AFI travado");
const DSFID: Both = Both("DSFID", "DSFID");
const DSFID_LOCKED: Both = Both("DSFID locked", "DSFID travado");
const EAS_LOCKED: Both = Both("EAS locked", "EAS travado");
const HIDDEN: Both = Both("Hidden", "Oculto");
const SPLIT_AT: Both = Both("Split at", "Dividido em");
const SPLIT_LOCKED: Both = Both("Split locked", "Divisão fixa");
const IDM: Both = Both("IDm", "IDm");
const PMM: Both = Both("PMm", "PMm");
const SYSTEMS: Both = Both("Systems", "Sistemas");
const APPS: Both = Both("Apps", "Apps");
const APP_ID: Both = Both("App ID", "ID do app");
const PAYMENTS: Both = Both("Payments", "Pagamentos");
const LAST_ONLINE: Both = Both("Last online", "Último online");

const KEY: Both = Both("Key", "Chave");
const PASSWORD: Both = Both("Password", "Senha");
const ANSWER: Both = Both("Answer", "Resposta");

const ABOUT_IT: Both = Both("About it", "Sobre ele");
const TYPE: Both = Both("Type", "Tipo");
const PROTECTION: Both = Both("Protection", "Proteção");
const SIZE: Both = Both("Size", "Tamanho");
const READS: Both = Both("Reads", "Lê");
const WRITES: Both = Both("Writes", "Escreve");
const BOTH: Both = Both("Both", "Lê e escreve");
const CHANGES_RULES: Both = Both("Changes rules", "Muda regras");
const RECORDS: Both = Both("Records", "Registros");
const EACH: Both = Both("Each", "Cada um");
const VALUE: Both = Both("Value", "Valor");
const LOWEST: Both = Both("Lowest", "Mínimo");
const HIGHEST: Both = Both("Highest", "Máximo");
const TOP_UP: Both = Both("Top-up", "Recarga");
const USES_UP_TO: Both = Both("Uses up to", "Usos até");
const KEY_TYPE: Both = Both("Key type", "Tipo de chave");
const KEYS_UP_TO: Both = Both("Keys up to", "Chaves até");
const CHANGES_KEYS: Both = Both("Changes keys", "Troca chaves");
const MAIN_KEY: Both = Both("Main key", "Chave mestra");
const RULES_CHANGE: Both = Both("Rules change", "Regras mudam");
const ANYONE_ADDS: Both = Both("Anyone adds", "Todos criam");
const ANYONE_LISTS: Both = Both("Anyone lists", "Todos listam");
const DATA: Both = Both("Data", "Dados");
const BACKUP: Both = Both("Backup", "Com cópia");
const LIST: Both = Both("List", "Lista");
const RING: Both = Both("Ring", "Circular");
const SIGNED: Both = Both("Signed", "Assinada");
const CIPHERED: Both = Both("Ciphered", "Cifrada");
const ANYONE: Both = Both("Anyone", "Qualquer um");
const NOBODY: Both = Both("Nobody", "Ninguém");
const READ_ONLY: Both = Both("Read only", "Só leitura");
const PAGE: Both = Both("Page", "Página");
const DATE: Both = Both("Date", "Data");
const TIME: Both = Both("Time", "Hora");
const AMOUNT: Both = Both("Amount", "Quantia");
const CURRENCY: Both = Both("Currency", "Moeda");
const COUNTRY: Both = Both("Country", "País");
const PAYMENT: Both = Both("Payment", "Pagamento");

/// How many KB a DESFire has.
fn kilobytes(storage: Storage) -> u8 {
    (storage.bytes / 1024) as u8
}

fn plus_of(ats: &Ats) -> Option<Plus> {
    // Momentum tells them by these bytes, which NXP gives in its application note AN10833.
    Some(match ats.historical() {
        [0xC1, 0x05, 0x2F, 0x2F, 0x00, 0x35, 0xC7] => Plus::S,
        [0xC1, 0x05, 0x2F, 0x2F, 0x01, 0xBC, 0xD6] => Plus::X,
        [0xC1, 0x05, 0x21, 0x30, 0x00 | 0x10, 0xF6, 0xD1] => Plus::Se,
        _ => return None,
    })
}

fn kind_of(dump: &mut Dump) -> Kind {
    match dump {
        Dump::Nothing | Dump::A(_) => Kind::A { has_blocks: false },
        Dump::Blocks(card) => plus_of(&card.ats).map_or(Kind::A { has_blocks: true }, Kind::Plus),
        Dump::B(_) => Kind::B { has_blocks: false },
        Dump::BlocksB(_) => Kind::B { has_blocks: true },
        Dump::Ultralight(card) => {
            // The byte for the antenna is 1 for the common one, and 2 for the one with an H in its name.
            let is_ev1 = matches!(card.model(), Model::Ultralight11 | Model::Ultralight21);
            Kind::Ultralight { model: card.model(), is_large: is_ev1 && card.version[3] == 2 }
        }
        Dump::Type4 { rest, .. } => match rest.version {
            Some(version) if version.is_ntag4xx() && rest.container.is_none() => Kind::Ntag4xx(version.chip()),
            _ => Kind::Type4,
        },
        Dump::Desfire { used, memory, .. } => {
            let memory = Memory::kept(memory, *used);
            let version = memory.version();
            let size = version.and_then(|version| version.storage()).map_or(0, kilobytes);
            Kind::Desfire { generation: version.and_then(|version| version.generation()), size }
        }
        Dump::Bank { .. } => Kind::Bank,
        Dump::St25tb(card) => Kind::St25tb(card.model),
        Dump::Felica(card) => Kind::Felica(Felica::of(card.identity.ic().map(|ic| ic.family))),
        Dump::V { card, slix } => {
            oxiflipper_slix::Model::of(card.uid).filter(|_| slix.is_some()).map_or(Kind::V, Kind::Slix)
        }
    }
}

/// What the screens say of the card in hand. None is when there is none.
pub(crate) fn sum(dump: &mut Dump) -> Option<InHand> {
    if matches!(dump, Dump::Nothing) {
        return None;
    }
    let mut hand = InHand::new(kind_of(dump), Uid::new(dump.uid()));
    hand.answers = dump.identity().map(|identity| (identity.atqa, identity.sak));
    hand.known = Known::of(dump);
    let (read, total, has) = match dump {
        Dump::Nothing | Dump::A(_) | Dump::Blocks(_) | Dump::B(_) | Dump::BlocksB(_) => (0, 0, Has::default()),
        Dump::Ultralight(card) => {
            let secrets = match (card.key(), card.password()) {
                (Some(_), _) => Secrets::Keys,
                (None, Some(_)) => Secrets::Passwords,
                (None, None) => Secrets::None,
            };
            let is_whole = card.is_whole();
            let is_locked = !is_whole && (card.model().settings().is_some() || card.model() == Model::UltralightC);
            (card.known(), card.total(), Has { contents: true, secrets, is_locked, ..Has::default() })
        }
        Dump::Type4 { rest, memory } => {
            let has_message = !Tag::with(memory, rest.clone()).message().is_empty();
            (0, 0, Has { contents: has_message, ..Has::default() })
        }
        Dump::Desfire { used, memory, .. } => {
            let memory = Memory::kept(memory, *used);
            let has_applications = memory.applications().next().is_some();
            (0, 0, Has { contents: has_applications, ..Has::default() })
        }
        Dump::Bank { data, .. } => (0, 0, Has { history: !data.payments().is_empty(), ..Has::default() }),
        Dump::St25tb(card) => {
            let total = card.model.places().count() as u16;
            let read = total - card.missing().count() as u16;
            (read, total, Has { contents: true, ..Has::default() })
        }
        Dump::Felica(card) => match card.kind() {
            FelicaKind::Lite => {
                let total = LiteBlock::COUNT as u16;
                let missing = card.missing().count() as u16;
                let has_key = card.block(LiteBlock::Ck).is_some_and(|block| *block.data != [0; 16]);
                let secrets = if has_key { Secrets::Keys } else { Secrets::None };
                (total - missing, total, Has { contents: true, secrets, is_locked: missing > 0, ..Has::default() })
            }
            FelicaKind::Standard | FelicaKind::Other => {
                (0, 0, Has { contents: card.systems().next().is_some(), ..Has::default() })
            }
        },
        Dump::V { card, slix } => {
            let total = card.blocks();
            let has = Has {
                contents: total > 0,
                secrets: if slix.is_some() { Secrets::Passwords } else { Secrets::None },
                takes_any: slix.as_ref().map(|slix| slix.takes_any_password),
                is_locked: slix.is_some() && !card.is_whole(),
                ..Has::default()
            };
            (total - card.missing().count() as u16, total, has)
        }
    };
    (hand.read, hand.total, hand.has) = (read, total, has);
    hand.memory = match dump {
        Dump::Ultralight(_) | Dump::St25tb(_) => u32::from(total) * 4,
        Dump::Type4 { rest, memory } => Tag::with(memory, rest.clone()).message().len() as u32,
        Dump::Felica(_) => u32::from(total) * 16,
        Dump::V { card, .. } => u32::from(total) * u32::from(card.size()),
        _ => 0,
    };
    Some(hand)
}

/// What a line has when it is one of a few words.
fn yes(is_so: bool, language: Language) -> &'static str {
    if is_so { YES } else { NO }.of(language)
}

fn ways(lines: &mut Lines, ats: &Ats, language: Language) {
    if let Some(t0) = ats.t0() {
        // The standard numbers the lengths of a frame like this, ISO 14443-3, table 5.
        const LENGTHS: [u16; 9] = [16, 24, 32, 40, 48, 64, 96, 128, 256];
        let length = LENGTHS[usize::from(t0 & 0x0F).min(LENGTHS.len() - 1)];
        lines.push(FRAME, format_args!("{length} bytes"));
    }
    if let Some(ta) = ats.ta() {
        lines.push(READER_SENDS, format_args!("{}", Rates(ta & 7)));
        lines.push(CARD_SENDS, format_args!("{}", Rates(ta >> 4 & 7)));
    }
    if let Some(tb) = ats.tb() {
        // 256 times 16 periods of 13.56 MHz, doubled as often as the code says.
        lines.push(LONGEST_WAIT, format_args!("{}", Milliseconds((4096 * 1000) << (tb >> 4).min(14), language)));
    }
    if let Some(tc) = ats.tc() {
        lines.push(NAD, format_args!("{}", yes(tc & 1 != 0, language)));
        lines.push(CID, format_args!("{}", yes(tc & 2 != 0, language)));
    }
    if !ats.historical().is_empty() {
        lines.push(EXTRA_BYTES, format_args!("{}", Hex(ats.historical())));
    }
}

/// The speeds that a card can have, in kbit/s: 106 always, and one more for each bit.
struct Rates(u8);

impl fmt::Display for Rates {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("106")?;
        for (bit, rate) in [212, 424, 848].into_iter().enumerate() {
            if self.0 >> bit & 1 != 0 {
                write!(out, ", {rate}")?;
            }
        }
        Ok(())
    }
}

/// A thousand times as many periods of 13.56 MHz as this, to one digit after the point.
struct Milliseconds(u64, Language);

impl fmt::Display for Milliseconds {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let tenths = self.0 / 1_356_000;
        let point = if self.1 == Language::Portuguese { ',' } else { '.' };
        write!(out, "{}{point}{} ms", tenths / 10, tenths % 10)
    }
}

fn identity(lines: &mut Lines, standard: &str, card: &a::Identity) {
    lines.push(STANDARD, format_args!("{standard}"));
    lines.push(ATQA, format_args!("{}", Hex(&card.atqa)));
    lines.push(SAK, format_args!("{:02X}", card.sak));
}

fn technical(dump: &mut Dump, lines: &mut Lines, language: Language) {
    match dump {
        Dump::Nothing => {}
        Dump::A(card) => identity(lines, "ISO 14443-3A", card),
        Dump::Blocks(CardA { identity: card, ats }) => {
            identity(lines, "ISO 14443-4A", card);
            ways(lines, ats, language);
        }
        Dump::B(card) => technical_b(lines, "ISO 14443-3B", card, language),
        Dump::BlocksB(CardB(card)) => technical_b(lines, "ISO 14443-4B", card, language),
        Dump::Ultralight(card) => {
            identity(lines, "ISO 14443-3A", &card.identity);
            lines.push(MEMORY, format_args!("{} bytes", u32::from(card.total()) * 4));
            match card.settings() {
                Some(settings) => {
                    let count = card.total().saturating_sub(settings.first_guarded.into());
                    lines.push(PROTECTED, format_args!("{count}"));
                }
                None if card.model().settings().is_some() => {
                    lines.push(PROTECTED, format_args!("{}", NEEDS_KEY.of(language)));
                }
                None => {}
            }
            if card.model().has_version() {
                lines.push(VERSION, format_args!("{}", Hex(&card.version)));
            }
            if card.model().has_signature() {
                lines.push(SIGNATURE, format_args!("{}", yes(card.signature != [0; 32], language)));
            }
            if let Some(otp) = card.page(3) {
                lines.push(OTP, format_args!("{}", Hex(&otp)));
            }
            if card.model().counters() != Counters::None {
                for (name, count) in COUNTERS.into_iter().zip(card.counters) {
                    if let Some(count) = count {
                        lines.push(name, format_args!("{count}"));
                    }
                }
            }
        }
        Dump::Type4 { rest, memory } => {
            let tag = Tag::with(memory, rest.clone());
            identity(lines, "ISO 14443-4A", &tag.identity);
            if let Some(version) = &tag.version {
                let (hardware, software) = (version.hardware(), version.software());
                lines.push(CHIP, format_args!("{}.{}", hardware.major, hardware.minor));
                lines.push(PROGRAM, format_args!("{}.{}", software.major, software.minor));
                lines.push(CHIP_NUMBER, format_args!("{}", Hex(version.uid())));
                lines.push(BATCH, format_args!("{:X}", version.batch()));
                let (week, year) = version.made();
                lines.push(MADE, format_args!("{week:02X}/20{year:02X}"));
                if version.chip() == oxiflipper_type4::Chip::Ntag424Tamper {
                    lines.push(SEAL, format_args!("{}", HAS_ONE.of(language)));
                }
            }
            if let Some(container) = &tag.container {
                let access = |rule: u8| if rule == 0 { OPEN } else { LOCKED }.of(language);
                lines.push(TEXT_SIZE, format_args!("{} bytes", tag.length()));
                lines.push(TEXT_UP_TO, format_args!("{} bytes", container.room()));
                lines.push(FILE, format_args!("{:04X}", container.file));
                lines.push(PER_READ, format_args!("{} bytes", container.most_read));
                lines.push(PER_WRITE, format_args!("{} bytes", container.most_written));
                lines.push(READING, format_args!("{}", access(container.reading)));
                lines.push(WRITING, format_args!("{}", access(container.writing)));
            }
            ways(lines, &tag.ats, language);
        }
        Dump::Desfire { card, used, memory } => {
            let memory = Memory::kept(memory, *used);
            identity(lines, "ISO 14443-4A", &card.identity);
            if let Some(version) = memory.version() {
                if let Some(Storage { bytes, is_more }) = version.storage() {
                    lines.push(MEMORY, format_args!("{}{bytes} bytes", if is_more { "> " } else { "" }));
                }
                lines.push(CHIP_NUMBER, format_args!("{}", Hex(version.uid())));
                lines.push(BATCH, format_args!("{}", Hex(version.batch())));
                if let Some(made) = version.made() {
                    lines.push(MADE, format_args!("{:02}/{}", made.week, made.year));
                }
            }
            if let Some(free) = memory.free() {
                lines.push(FREE, format_args!("{free} bytes"));
            }
            if memory.is_list_locked() {
                lines.push(APPS, format_args!("{}", NEEDS_KEY.of(language)));
            } else {
                lines.push(APPS, format_args!("{}", memory.applications().count()));
            }
            ways(lines, &card.ats, language);
        }
        Dump::Bank { card, data } => {
            if let Some(application) = data.application() {
                lines.push(APP_ID, format_args!("{}", Hex(&application.id)));
            }
            if let Some(count) = data.counter() {
                lines.push(PAYMENTS, format_args!("{count}"));
            }
            if let Some(count) = data.last_online() {
                lines.push(LAST_ONLINE, format_args!("{count}"));
            }
            if let Some(currency) = data.currency() {
                lines.push(CURRENCY, format_args!("{currency:03X}"));
            }
            if let Some(country) = data.country() {
                lines.push(COUNTRY, format_args!("{country:03X}"));
            }
            identity(lines, "ISO 14443-4A", &card.identity);
            ways(lines, &card.ats, language);
        }
        Dump::St25tb(card) => {
            lines.push(STANDARD, format_args!("ISO 14443-2B"));
            lines.push(MEMORY, format_args!("{} bytes", (card.model.places().count() - 1) * 4));
            if let Some(system) = card.get(Place::System) {
                lines.push(OTP, format_args!("{}", Hex(&system)));
            }
            for (name, count) in COUNTERS.into_iter().zip(card.counters()) {
                if let Some(count) = count {
                    lines.push(name, format_args!("{count}"));
                }
            }
        }
        Dump::Felica(card) => {
            lines.push(STANDARD, format_args!("JIS X 6319-4"));
            lines.push(IDM, format_args!("{}", Hex(&card.identity.idm)));
            lines.push(PMM, format_args!("{}", Hex(&card.identity.pmm)));
            if let Some(model) = card.identity.ic().and_then(|ic| ic.model) {
                lines.push(CHIP, format_args!("{model}"));
            }
            if card.kind() == FelicaKind::Standard {
                lines.push(SYSTEMS, format_args!("{}", card.systems().count()));
            }
        }
        Dump::V { card, slix } => {
            lines.push(STANDARD, format_args!("ISO 15693-3"));
            lines.push(MEMORY, format_args!("{} bytes", u32::from(card.blocks()) * u32::from(card.size())));
            lines.push(BLOCKS, format_args!("{} x {} bytes", card.blocks(), card.size()));
            for (name, value, locked, is_locked) in [
                (AFI, card.afi, Some(AFI_LOCKED), card.is_afi_locked),
                (DSFID, card.dsfid, Some(DSFID_LOCKED), card.is_dsfid_locked),
                (IC, card.ic, None, false),
            ] {
                match value {
                    Some(value) => lines.push(name, format_args!("{value:02X}")),
                    None => lines.push(name, format_args!("{}", DOES_NOT_SAY.of(language))),
                }
                if let Some(name) = locked {
                    lines.push(name, format_args!("{}", yes(is_locked, language)));
                }
            }
            if let Some(slix) = slix {
                lines.push(EAS_LOCKED, format_args!("{}", yes(slix.is_eas_locked, language)));
                lines.push(HIDDEN, format_args!("{}", yes(slix.is_private, language)));
                lines.push(SIGNATURE, format_args!("{}", yes(slix.signature.is_some(), language)));
                if oxiflipper_slix::Model::of(card.uid) == Some(oxiflipper_slix::Model::Slix2) {
                    let [lower, upper] = [false, true].map(|is_upper| slix.condition.of(is_upper));
                    let word = |needs: bool| if needs { LOCKED } else { OPEN }.of(language);
                    lines.push(READING, format_args!("{}, {}", word(lower.0), word(upper.0)));
                    lines.push(WRITING, format_args!("{}, {}", word(lower.1), word(upper.1)));
                    lines.push(SPLIT_AT, format_args!("{}", slix.pointer));
                    lines.push(SPLIT_LOCKED, format_args!("{}", yes(slix.is_condition_locked, language)));
                }
            }
        }
    }
}

fn technical_b(lines: &mut Lines, standard: &str, card: &b::Identity, _: Language) {
    lines.push(STANDARD, format_args!("{standard}"));
    lines.push(APP_DATA, format_args!("{}", Hex(&card.application)));
    lines.push(PROTOCOL, format_args!("{}", Hex(&card.protocol)));
}

fn secrets(dump: &mut Dump, lines: &mut Lines) {
    match dump {
        Dump::Ultralight(card) => {
            if let Some(key) = card.key() {
                lines.push(KEY, format_args!("{}", Hex(&key)));
            }
            if let Some((password, answer)) = card.password() {
                lines.push(PASSWORD, format_args!("{}", Hex(&password)));
                lines.push(ANSWER, format_args!("{}", Hex(&answer)));
            }
        }
        Dump::Felica(card) => {
            if let Some(key) = card.block(LiteBlock::Ck) {
                lines.push(KEY, format_args!("{}", Hex(key.data)));
            }
        }
        Dump::V { card, slix: Some(slix) } => {
            let Some(model) = oxiflipper_slix::Model::of(card.uid) else { return };
            for password in Password::ALL.into_iter().filter(|password| model.has(*password)) {
                let name = match password {
                    Password::Read => Both("To read", "Para ler"),
                    Password::Write => Both("To write", "Para escrever"),
                    Password::Privacy => Both("To hide the tag", "Para esconder a tag"),
                    Password::Destroy => Both("To destroy the tag", "Para destruir a tag"),
                    Password::Eas => Both("For EAS and AFI", "Para EAS e AFI"),
                };
                lines.push(name, format_args!("{}", Hex(&slix.password(password))));
            }
        }
        _ => {}
    }
}

/// Who may do something, in words.
fn who(who: Who, language: Language) -> Text<24> {
    match who {
        Who::Key(number) => Text::from_format(format_args!("{} {number}", KEY.of(language))),
        Who::Anyone => Text::of(ANYONE.of(language)),
        Who::Nobody => Text::of(NOBODY.of(language)),
    }
}

/// The rules of an application, or of the card itself.
fn rules(lines: &mut Lines, settings: Option<KeySettings>, versions: &[u8], language: Language) {
    let Some(settings) = settings else {
        lines.push(PROTECTION, format_args!("{}", NEEDS_KEY.of(language)));
        return;
    };
    let cipher = match settings.cipher() {
        Some(Cipher::Des) => "DES",
        Some(Cipher::TripleDes) => "3DES",
        Some(Cipher::Aes) => "AES",
        None => DOES_NOT_SAY.of(language),
    };
    lines.push(KEY_TYPE, format_args!("{cipher}"));
    lines.push(KEYS_UP_TO, format_args!("{}", settings.count()));
    let changes = match settings.changes() {
        Changes::Key(number) => who(Who::Key(number), language),
        Changes::Itself => Text::of(Both("Each its own", "Cada uma a sua").of(language)),
        Changes::Nothing => who(Who::Nobody, language),
    };
    lines.push(CHANGES_KEYS, format_args!("{}", changes.as_str()));
    let can_change = |can: bool| if can { Both("Can change", "Pode mudar") } else { Both("Is final", "É fixa") };
    lines.push(MAIN_KEY, format_args!("{}", can_change(settings.can_change_main_key()).of(language)));
    lines.push(RULES_CHANGE, format_args!("{}", yes(settings.can_change_settings(), language)));
    lines.push(ANYONE_LISTS, format_args!("{}", yes(settings.is_list_open(), language)));
    lines.push(ANYONE_ADDS, format_args!("{}", yes(settings.is_making_open(), language)));
    const KEYS: [Both; 6] = [
        Both("Key 0", "Chave 0"),
        Both("Key 1", "Chave 1"),
        Both("Key 2", "Chave 2"),
        Both("Key 3", "Chave 3"),
        Both("Key 4", "Chave 4"),
        Both("Key 5", "Chave 5"),
    ];
    for (name, version) in KEYS.into_iter().zip(versions) {
        lines.push(name, format_args!("{} {version:02X}", VERSION.of(language)));
    }
}

fn file(lines: &mut Lines, file: &File<'_>, language: Language) {
    let kind = match file.kind() {
        FileKind::Standard { .. } => DATA,
        FileKind::Backup { .. } => BACKUP,
        FileKind::Value(_) => VALUE,
        FileKind::Linear(_) => LIST,
        FileKind::Cyclic(_) => RING,
        FileKind::TransactionMac { .. } => SIGNATURE,
        FileKind::Unknown(_) => Both("Unknown", "Desconhecido"),
    };
    lines.push(TYPE, format_args!("{}", kind.of(language)));
    match file.kind() {
        FileKind::Standard { size } | FileKind::Backup { size } => lines.push(SIZE, format_args!("{size} bytes")),
        FileKind::Value(limits) => {
            match file.value() {
                Some(value) => lines.push(VALUE, format_args!("{value}")),
                None => lines.push(VALUE, format_args!("{}", NEEDS_KEY.of(language))),
            }
            lines.push(LOWEST, format_args!("{}", limits.low));
            lines.push(HIGHEST, format_args!("{}", limits.high));
            if limits.has_credit {
                lines.push(TOP_UP, format_args!("{}", limits.credit));
            }
        }
        FileKind::Linear(records) | FileKind::Cyclic(records) => {
            match language {
                Language::English => lines.push(RECORDS, format_args!("{} of {}", records.count, records.most)),
                Language::Portuguese => lines.push(RECORDS, format_args!("{} de {}", records.count, records.most)),
            }
            lines.push(EACH, format_args!("{} bytes", records.size));
        }
        FileKind::TransactionMac { limit, .. } => lines.push(USES_UP_TO, format_args!("{limit}")),
        FileKind::Unknown(_) => {}
    }
    let sharing = match file.sharing() {
        Some(Sharing::Plain) => OPEN,
        Some(Sharing::Signed) => SIGNED,
        Some(Sharing::Enciphered) => CIPHERED,
        None => DOES_NOT_SAY,
    };
    lines.push(PROTECTION, format_args!("{}", sharing.of(language)));
    for rights in file.rights() {
        for (name, may) in [
            (READS, rights.read),
            (WRITES, rights.write),
            (BOTH, rights.read_and_write),
            (CHANGES_RULES, rights.change),
        ] {
            lines.push(name, format_args!("{}", who(may, language).as_str()));
        }
    }
}

fn payment(lines: &mut Lines, payment: &Payment) {
    if let Some(amount) = payment.amount() {
        lines.push(AMOUNT, format_args!("{}.{:02}", amount / 100, amount % 100));
    }
    if let Some(currency) = payment.currency() {
        lines.push(CURRENCY, format_args!("{currency:03X}"));
    }
    if let Some(country) = payment.country() {
        lines.push(COUNTRY, format_args!("{country:03X}"));
    }
    if let Some(date) = payment.date() {
        lines.push(DATE, format_args!("{}", Day(date)));
    }
    if let Some(time) = payment.time() {
        lines.push(TIME, format_args!("{:02}:{:02}", time.hour, time.minute));
    }
}

struct Day(oxiflipper_emv::Date);

impl fmt::Display for Day {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{}-{:02}", self.0.year, self.0.month)?;
        self.0.day.map_or(Ok(()), |day| write!(out, "-{day:02}"))
    }
}

fn service_kind(service: &Service, language: Language) -> &'static str {
    match service.sort() {
        Sort::Random { is_read_only: false } => DATA,
        Sort::Random { is_read_only: true } | Sort::Cyclic { is_read_only: true } => READ_ONLY,
        Sort::Cyclic { is_read_only: false } => RING,
        Sort::Purse(Purse::Direct | Purse::Cashback | Purse::Decrement | Purse::ReadOnly) => VALUE,
    }
    .of(language)
}

fn stayed(lines: &mut Lines, stayed: &Stayed, language: Language) {
    // The names are of the screen, so each line says which pages it is about in its value.
    for (first, last) in stayed.spans() {
        if first == last {
            lines.push(PAGE, format_args!("{first}: {}", READ_ONLY.of(language)));
        } else {
            lines.push(PAGE, format_args!("{first}-{last}: {}", READ_ONLY.of(language)));
        }
    }
    if !stayed.is_whole() {
        lines.push(PAGE, format_args!("{}", common::NOT_ALL.of(language)));
    }
}

/// All that is told of one part.
pub(crate) fn tell(held: &mut Held, part: Part, language: Language) -> Lines {
    let mut lines = Lines::default();
    match (part, &mut held.dump) {
        (Part::Technical, dump) => technical(dump, &mut lines, language),
        (Part::Secrets, dump) => secrets(dump, &mut lines),
        (Part::Stayed, _) => stayed(&mut lines, &held.stayed, language),
        (Part::About, Dump::Desfire { used, memory, .. }) => {
            let memory = Memory::kept(memory, *used);
            rules(&mut lines, memory.keys().settings(), memory.keys().versions(), language);
        }
        (Part::Application(at), Dump::Desfire { used, memory, .. }) => {
            let memory = Memory::kept(memory, *used);
            if let Some(application) = memory.applications().nth(at.into()) {
                rules(&mut lines, application.keys().settings(), application.keys().versions(), language);
            }
        }
        (Part::File(application, at), Dump::Desfire { used, memory, .. }) => {
            let memory = Memory::kept(memory, *used);
            if let Some(found) = find_file(&memory, application, at) {
                file(&mut lines, &found, language);
                lines.data = file_bytes(&found).map(|_| Data::File(application, at));
            }
        }
        (Part::Service(system, at), Dump::Felica(card)) => {
            if let Some(system_) = card.systems().nth(system.into())
                && let Some(Node::Service(service)) = system_.nodes().nth(at.into())
            {
                lines.push(TYPE, format_args!("{}", service_kind(&service, language)));
                let sort = if service.is_public() { ANYONE } else { NEEDS_KEY };
                lines.push(READS, format_args!("{}", sort.of(language)));
                let count = system_.blocks().filter(|block| block.service == service.code).count();
                lines.push(BLOCKS, format_args!("{count}"));
                lines.data = (count > 0).then_some(Data::Service(system, at));
            }
        }
        (Part::Payment(at), Dump::Bank { data, .. }) => {
            if let Some(found) = data.payments().get(usize::from(at)) {
                payment(&mut lines, found);
            }
        }
        _ => {}
    }
    lines
}

fn find_file<'m>(memory: &'m Memory<'_>, application: u8, at: u8) -> Option<File<'m>> {
    memory.applications().nth(application.into())?.files().nth(at.into())
}

fn file_bytes<'a>(file: &File<'a>) -> Option<&'a [u8]> {
    match file.contents() {
        Contents::All(bytes) | Contents::Beginning(bytes) => Some(bytes).filter(|bytes| !bytes.is_empty()),
        Contents::NeedsKey | Contents::Missing(_) => None,
    }
}

/// The rows of an application: what it says of itself, and its files.
fn files(application: &Application<'_>, at: u8, language: Language, give: &mut dyn FnMut(Entry)) {
    give(about(Part::Application(at), language));
    for (place, file) in application.files().enumerate() {
        let note = match (file_bytes(&file), file.value()) {
            (_, Some(value)) => Note::Text(Text::from_format(format_args!("{value}"))),
            (Some(bytes), None) => Note::Text(Text::from_format(format_args!("{} bytes", bytes.len()))),
            (None, None) => Note::Key,
        };
        let name = Text::from_format(format_args!("{} {}", FILE.of(language), file.id()));
        give(Entry { name, note, opens: Opens::Part(Part::File(at, place as u8)) });
    }
}

fn about(part: Part, language: Language) -> Entry {
    Entry { name: Text::of(ABOUT_IT.of(language)), note: Note::None, opens: Opens::Part(part) }
}

/// The areas and services that stand right in a system, or in one of its areas.
fn nodes(system: &System<'_>, index: u8, inside: Option<u8>, language: Language, give: &mut dyn FnMut(Entry)) {
    let last_of = |at: usize| match system.nodes().nth(at) {
        Some(Node::Area(area)) => usize::from(area.last),
        _ => 0,
    };
    let (skip, last) = match inside {
        Some(at) => (usize::from(at) + 1, last_of(at.into())),
        None => (0, usize::MAX),
    };
    let mut services = system.nodes().take(skip).filter(|node| matches!(node, Node::Service(_))).count();
    // Services of an area further in are on a level of their own.
    let mut hidden = 0;
    for (at, node) in system.nodes().enumerate().skip(skip) {
        if services > last {
            break;
        }
        match node {
            Node::Area(area) => {
                let count = usize::from(area.last.saturating_sub(area.first)) + usize::from(area.last > 0);
                if hidden == 0 {
                    let name = Text::from_format(format_args!("{:04X}", area.code));
                    let note = Note::Text(Text::from_format(format_args!("{count}")));
                    give(Entry { name, note, opens: Opens::Level(Level::Area(index, at as u8)) });
                    hidden = count;
                }
            }
            Node::Service(service) => {
                services += 1;
                if hidden > 0 {
                    hidden -= 1;
                    continue;
                }
                let name = Text::from_format(format_args!("{:04X}", service.code));
                let note = match service.is_public() {
                    true => Note::Text(Text::of(service_kind(&service, language))),
                    false => Note::Key,
                };
                give(Entry { name, note, opens: Opens::Part(Part::Service(index, at as u8)) });
            }
        }
    }
}

/// Every row of a level.
pub(crate) fn list(dump: &mut Dump, level: Level, language: Language, give: &mut dyn FnMut(Entry)) {
    match (level, dump) {
        (Level::Top, Dump::Desfire { used, memory, .. }) => {
            let memory = Memory::kept(memory, *used);
            give(about(Part::About, language));
            for (at, application) in memory.applications().enumerate() {
                let [a, b, c] = application.id;
                let name = Text::from_format(format_args!("{a:02X}{b:02X}{c:02X}"));
                let note = match application.is_locked() {
                    true => Note::Key,
                    false => Note::Text(Text::from_format(format_args!("{}", application.files().count()))),
                };
                give(Entry { name, note, opens: Opens::Level(Level::Application(at as u8)) });
            }
        }
        (Level::Application(at), Dump::Desfire { used, memory, .. }) => {
            let memory = Memory::kept(memory, *used);
            if let Some(application) = memory.applications().nth(at.into()) {
                files(&application, at, language, give);
            }
        }
        (Level::Top, Dump::Felica(card)) => {
            for (at, system) in card.systems().enumerate() {
                let name = Text::from_format(format_args!("{:04X}", system.code));
                let note = Note::Text(Text::from_format(format_args!("{}", system.services().count())));
                give(Entry { name, note, opens: Opens::Level(Level::System(at as u8)) });
            }
        }
        (Level::System(index) | Level::Area(index, _), Dump::Felica(card)) => {
            let inside = if let Level::Area(_, at) = level { Some(at) } else { None };
            if let Some(system) = card.systems().nth(index.into()) {
                nodes(&system, index, inside, language, give);
            }
        }
        (Level::History, Dump::Bank { data, .. }) => {
            for (at, payment) in data.payments().iter().enumerate() {
                let name = match payment.amount() {
                    Some(amount) => Text::from_format(format_args!("{}.{:02}", amount / 100, amount % 100)),
                    None => Text::from_format(format_args!("{} {}", PAYMENT.of(language), at + 1)),
                };
                let date = payment.date();
                let note = date.map_or(Note::None, |date| Note::Text(Text::from_format(format_args!("{}", Day(date)))));
                give(Entry { name, note, opens: Opens::Part(Part::Payment(at as u8)) });
            }
        }
        _ => {}
    }
}

/// The bytes from one of the places where a [`Window`] can begin.
pub(crate) fn bytes(dump: &mut Dump, data: Data, from: u32) -> Window {
    let mut window =
        Window { from, total: 0, bytes: [0; Window::ROOM], known: [0; Window::ROOM / 8], unit: 1, locked: 0 };
    match (data, dump) {
        (Data::Whole, Dump::Ultralight(card)) => {
            let get = |at: usize| card.page((at / 4) as u16).map(|page| page[at % 4]);
            fill(&mut window, usize::from(card.total()) * 4, 4, get, |_| false);
        }
        (Data::Whole, Dump::Type4 { rest, memory }) => message(&mut window, rest, memory),
        (Data::Whole, Dump::St25tb(card)) => {
            // The system block is the last one, as the card has it.
            let blocks = card.model.places().count() - 1;
            let place = |at: usize| if at / 4 < blocks { Place::Block((at / 4) as u8) } else { Place::System };
            let get = |at: usize| card.get(place(at)).map(|block| block[at % 4]);
            fill(&mut window, (blocks + 1) * 4, 4, get, |unit| {
                unit < blocks && card.is_locked(unit as u8) == Some(true)
            });
        }
        (Data::Whole, Dump::Felica(card)) => {
            let get = |at: usize| Some(card.block(LiteBlock::at(at / 16)?)?.data[at % 16]);
            fill(&mut window, LiteBlock::COUNT * 16, 16, get, |_| false);
        }
        (Data::Whole, Dump::V { card, .. }) => {
            let size = usize::from(card.size()).max(1);
            let get = |at: usize| {
                let block = card.block((at / size) as u16).filter(|block| block.is_read)?;
                block.data.get(at % size).copied()
            };
            let is_locked = |unit: usize| card.block(unit as u16).is_some_and(|block| block.is_locked());
            fill(&mut window, usize::from(card.blocks()) * size, size, get, is_locked);
        }
        (Data::File(application, at), Dump::Desfire { used, memory, .. }) => {
            let memory = Memory::kept(memory, *used);
            let bytes = find_file(&memory, application, at).and_then(|file| file_bytes(&file)).unwrap_or_default();
            fill(&mut window, bytes.len(), 1, |at| bytes.get(at).copied(), |_| false);
        }
        (Data::Service(system, at), Dump::Felica(card)) => {
            if let Some(system) = card.systems().nth(system.into())
                && let Some(Node::Service(service)) = system.nodes().nth(at.into())
            {
                let blocks = || system.blocks().filter(|block| block.service == service.code);
                let get = |at: usize| blocks().nth(at / 16).map(|block| block.data[at % 16]);
                fill(&mut window, blocks().count() * 16, 16, get, |_| false);
            }
        }
        _ => {}
    }
    window
}

fn message(window: &mut Window, rest: &Rest, memory: &mut [u8]) {
    let tag = Tag::with(memory, rest.clone());
    let message = tag.message();
    fill(window, message.len(), 1, |at| message.get(at).copied(), |_| false);
}

fn fill(
    window: &mut Window,
    total: usize,
    unit: usize,
    get: impl Fn(usize) -> Option<u8>,
    is_locked: impl Fn(usize) -> bool,
) {
    (window.total, window.unit) = (total as u32, unit as u8);
    let from = window.from as usize;
    for (at, place) in window.bytes.iter_mut().enumerate().take(total.saturating_sub(from)) {
        if let Some(byte) = get(from + at) {
            *place = byte;
            window.known[at / 8] |= 1 << (at % 8);
        }
    }
    for at in 0..(Window::ROOM / unit).min(64) {
        window.locked |= u64::from(is_locked(from / unit + at)) << at;
    }
}

/// What happens to this tag after a wrong password.
pub(crate) fn risk(dump: &Dump) -> crate::work::Risk {
    use crate::work::Risk;
    match dump {
        Dump::Ultralight(card) if card.model().settings().is_some() => match card.settings() {
            None => Risk::Unknown,
            Some(settings) => match settings.limit {
                Limit::None => Risk::NoLimit,
                Limit::After(times) => Risk::LocksAfter(times),
            },
        },
        _ => Risk::NoLimit,
    }
}
