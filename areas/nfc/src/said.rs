// SPDX-License-Identifier: GPL-3.0-only

//! What the memory of a card says: how much of it there is, the lines of each part, and its bytes. The words are in the
//! language of the person, and the facts are those of the protocols.

use core::fmt;

use oxiflipper_desfire::{
    Application, Changes, Cipher, Contents, File, FileKind, KeySettings, Memory, Reason, Sharing, Storage, Who,
};
use oxiflipper_design::Text;
use oxiflipper_felica::{
    Access, Family as FelicaFamily, Kind as FelicaKind, LiteBlock, Node, Purse, Service, Sort, System,
};
use oxiflipper_known_cards::Moment;
use oxiflipper_nfc::blocks::{Ats, CardA, CardB};
use oxiflipper_nfc::{a, b};
use oxiflipper_slix::Password;
use oxiflipper_st25tb::Place;
use oxiflipper_type4::{Container, Rest, Tag};
use oxiflipper_ui::{Both, Language, words::common};
use oxiflipper_ultralight::{Counters, Limit, Model};

use crate::{
    card::{Felica, Has, Hex, InHand, Kind, Lacks, NO, Plus, Secrets, Uid, Unnamed, Unread, YES},
    facts::{Style, Value, Word},
    held::{Dump, Held, Stayed},
    known::{About, each},
    part::{Cards, Family, takes},
    terms::Term,
    work::{Chip, Data, Entry, Level, Lines, Note, Opens, Part, Window},
};

const COUNTERS: [Term; 3] = [Term::Counter0, Term::Counter1, Term::Counter2];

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

pub(crate) fn kind_of<C: Cards>(dump: &mut Dump) -> Kind {
    match dump {
        Dump::Nothing | Dump::A(_) => Kind::A { has_blocks: false },
        Dump::Blocks(card) => plus_of(&card.ats).map_or(Kind::A { has_blocks: true }, Kind::Plus),
        Dump::TMoney { .. } => Kind::A { has_blocks: true },
        Dump::B(_) => Kind::B { has_blocks: false },
        Dump::BlocksB(_) | Dump::Calypso { .. } => Kind::B { has_blocks: true },
        Dump::Ultralight(card) if const { takes::<C>(Family::Ultralight) } => {
            // The byte for the antenna is 1 for the common one, and 2 for the one with an H in its name.
            let is_ev1 = matches!(card.model(), Model::Ultralight11 | Model::Ultralight21);
            Kind::Ultralight { model: card.model(), is_large: is_ev1 && card.version[3] == 2 }
        }
        Dump::Type4 { rest, .. } if const { takes::<C>(Family::Type4) } => match rest.version {
            Some(version) if version.is_ntag4xx() && rest.container.is_none() => Kind::Ntag4xx(version.chip()),
            _ => Kind::Type4,
        },
        Dump::Desfire { used, memory, .. } if const { takes::<C>(Family::Desfire) } => {
            let memory = Memory::kept(memory, *used);
            let version = memory.version();
            let size = version.and_then(|version| version.storage()).map_or(0, kilobytes);
            Kind::Desfire { generation: version.and_then(|version| version.generation()), size }
        }
        Dump::Bank { .. } => Kind::Bank,
        Dump::St25tb(card) if const { takes::<C>(Family::St25tb) } => Kind::St25tb(card.model),
        Dump::Felica(card) if const { takes::<C>(Family::Felica) } => {
            Kind::Felica(Felica::of(card.identity.ic().map(|ic| ic.family)))
        }
        Dump::V { card, slix } if const { takes::<C>(Family::V) } => {
            oxiflipper_slix::Model::of(card.uid).filter(|_| slix.is_some()).map_or(Kind::V, Kind::Slix)
        }
        // No part has in hand what it does not know.
        _ => Kind::A { has_blocks: false },
    }
}

/// What a card has that is not here, but for what only a password or a key opens.
pub(crate) fn lacks<C: Cards>(dump: &mut Dump) -> Lacks {
    let (is_cut, is_whole) = match dump {
        Dump::Type4 { rest, memory } if const { takes::<C>(Family::Type4) } && rest.container.is_some() => {
            let tag = Tag::with(memory, rest.clone());
            (tag.is_cut(), tag.is_whole())
        }
        Dump::Desfire { used, memory, .. } if const { takes::<C>(Family::Desfire) } => {
            let memory = Memory::kept(memory, *used);
            let has = |reason| memory.gaps().any(|gap| gap.reason == reason);
            (has(Reason::NoRoom), !has(Reason::Lost))
        }
        Dump::Felica(card) if const { takes::<C>(Family::Felica) } && card.kind() == FelicaKind::Standard => {
            (card.is_cut(), card.is_whole())
        }
        // The blocks that are missing for another reason are counted.
        Dump::V { card, .. } if const { takes::<C>(Family::V) } => (card.kept() < card.blocks(), true),
        _ => (false, true),
    };
    match (is_cut, is_whole) {
        (true, _) => Lacks::Room,
        (false, false) => Lacks::Rest,
        (false, true) => Lacks::Nothing,
    }
}

/// What the screens say of the card in hand, but for the facts that somebody knows of it. None is when there is none.
pub(crate) fn sum<C: Cards>(dump: &mut Dump) -> Option<Unnamed> {
    if matches!(dump, Dump::Nothing) || !dump.is_of::<C>() {
        return None;
    }
    let mut hand = InHand::unnamed(kind_of::<C>(dump), Uid::new(dump.uid()));
    hand.answers = dump.identity().map(|identity| (identity.atqa, identity.sak));
    let (read, total, has) = match dump {
        Dump::Ultralight(card) if const { takes::<C>(Family::Ultralight) } => {
            let secrets = match (card.key(), card.password()) {
                (Some(_), _) => Secrets::Keys,
                (None, Some(_)) => Secrets::Passwords,
                (None, None) => Secrets::None,
            };
            let is_whole = card.is_whole();
            let is_locked = !is_whole && (card.model().settings().is_some() || card.model() == Model::UltralightC);
            (card.known(), card.total(), Has { contents: true, secrets, is_locked, ..Has::default() })
        }
        Dump::Type4 { rest, memory } if const { takes::<C>(Family::Type4) } => {
            let has_message = !Tag::with(memory, rest.clone()).message().is_empty();
            (0, 0, Has { contents: has_message, ..Has::default() })
        }
        Dump::Desfire { used, memory, .. } if const { takes::<C>(Family::Desfire) } => {
            let memory = Memory::kept(memory, *used);
            let has_applications = memory.applications().next().is_some();
            (0, 0, Has { contents: has_applications, ..Has::default() })
        }
        Dump::St25tb(card) if const { takes::<C>(Family::St25tb) } => {
            let total = card.model.places().count() as u16;
            let read = total - card.missing().count() as u16;
            (read, total, Has { contents: true, ..Has::default() })
        }
        Dump::Felica(card) if const { takes::<C>(Family::Felica) } => match card.kind() {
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
        Dump::V { card, slix } if const { takes::<C>(Family::V) } => {
            let total = card.blocks();
            let has = Has {
                contents: total > 0,
                secrets: if slix.is_some() { Secrets::Passwords } else { Secrets::None },
                takes_any: slix.as_ref().map(|slix| slix.takes_any_password),
                is_locked: slix.is_some() && card.missing().next().is_some(),
            };
            (total - card.missing().count() as u16, total, has)
        }
        // Each of the others is all read, or nothing more is known of it.
        _ => (0, 0, Has::default()),
    };
    (hand.read, hand.total, hand.has, hand.lacks) = (read, total, has, lacks::<C>(dump));
    hand.unread = unread::<C>(dump);
    hand.memory = match dump {
        Dump::Ultralight(_) | Dump::St25tb(_) => u32::from(total) * 4,
        Dump::Type4 { rest, memory } if const { takes::<C>(Family::Type4) } => {
            Tag::with(memory, rest.clone()).message().len() as u32
        }
        Dump::Felica(_) if const { takes::<C>(Family::Felica) } => u32::from(total) * 16,
        Dump::V { card, .. } if const { takes::<C>(Family::V) } => u32::from(total) * u32::from(card.size()),
        _ => 0,
    };
    Some(hand)
}

/// By the number that people give them.
fn unread<C: Cards>(dump: &Dump) -> Unread {
    match dump {
        Dump::Ultralight(card) if const { takes::<C>(Family::Ultralight) } => {
            Unread::of((0..card.total()).filter(|at| card.page(*at).is_none()))
        }
        Dump::Felica(card) if const { takes::<C>(Family::Felica) } && card.kind() == FelicaKind::Lite => {
            let is_read = |at: &usize| LiteBlock::at(*at).and_then(|at| card.block(at)).is_some_and(|it| it.is_read());
            Unread::of((0..LiteBlock::COUNT).filter(|at| !is_read(at)).map(|at| at as u16))
        }
        Dump::V { card, .. } if const { takes::<C>(Family::V) } => {
            let is_read = |at: &u16| card.block(*at).is_some_and(|block| block.is_read);
            Unread::of((0..card.blocks()).filter(|at| !is_read(at)))
        }
        Dump::St25tb(card) if const { takes::<C>(Family::St25tb) } => {
            let places = card.model.places().enumerate();
            Unread::of(places.filter(|(_, place)| card.get(*place).is_none()).map(|(at, _)| at as u16))
        }
        _ => Unread::default(),
    }
}

/// What a line has when it is one of a few words.
fn yes(is_so: bool, language: Language) -> &'static str {
    if is_so { YES } else { NO }.of(language)
}

fn ways(lines: &mut Lines, ats: &Ats, language: Language) {
    if let Some(t0) = ats.t0() {
        frame(lines, t0 & 0x0F, language);
    }
    if let Some(ta) = ats.ta() {
        rates(lines, ta);
    }
    if let Some(tb) = ats.tb() {
        longest_wait(lines, tb >> 4, language);
    }
    if let Some(tc) = ats.tc() {
        lines.push(Term::NadAndCid, format_args!("{}, {}", yes(tc & 1 != 0, language), yes(tc & 2 != 0, language)));
    }
    if !ats.historical().is_empty() {
        lines.push(Term::ExtraBytes, format_args!("{}", Hex(ats.historical())));
    }
}

/// The standard numbers the lengths of a frame like this, ISO 14443-3, table 5, and keeps the numbers after these.
fn frame(lines: &mut Lines, code: u8, language: Language) {
    const LENGTHS: [u16; 13] = [16, 24, 32, 40, 48, 64, 96, 128, 256, 512, 1024, 2048, 4096];
    match LENGTHS.get(usize::from(code)) {
        Some(length) => lines.push(Term::Frame, format_args!("{length} bytes")),
        None => lines.push(Term::Frame, format_args!("{}", Term::Unknown.of(language))),
    }
}

/// Both types of card say it in the same bits.
fn rates(lines: &mut Lines, code: u8) {
    lines.push(Term::ReaderSends, format_args!("{}", Rates(code & 7)));
    lines.push(Term::CardSends, format_args!("{}", Rates(code >> 4 & 7)));
}

fn longest_wait(lines: &mut Lines, code: u8, language: Language) {
    // 256 times 16 periods of 13.56 MHz, doubled as often as the code says.
    lines.push(Term::LongestWait, format_args!("{}", Milliseconds((4096 * 1000) << code.min(14), language)));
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
    lines.push(Term::Standard, format_args!("{standard}"));
    lines.push(Term::Atqa, format_args!("{}", Hex(&card.atqa)));
    lines.push(Term::Sak, format_args!("{:02X}", card.sak));
}

/// A signature with what it proves. It is of the number alone, and whoever copies the number can copy it too.
fn signature(lines: &mut Lines, signed: Option<bool>, language: Language) {
    let (word, says, is_silent) = match signed {
        None => return lines.push(Term::Signature, format_args!("{}", NO.of(language))),
        Some(true) => (
            Word::OfNxp,
            Both("NXP made a tag with this number", "A NXP fez uma tag com este número"),
            Some(Both("If this is that tag, or who wrote in it", "Se é esta tag, nem quem gravou nela")),
        ),
        Some(false) => (
            Word::DoesNotMatch,
            Both("The number was changed, or its key is new", "O número foi trocado, ou a chave é nova"),
            None,
        ),
    };
    lines.push(Term::Signature, format_args!("{}", word.words().of(language)));
    lines.push(Term::SignatureSays, format_args!("{}", says.of(language)));
    if let Some(is_silent) = is_silent {
        lines.push(Term::SignatureIsSilent, format_args!("{}", is_silent.of(language)));
    }
}

pub(crate) fn technical<C: Cards>(dump: &mut Dump, lines: &mut Lines, signed: Option<bool>, language: Language) {
    match dump {
        Dump::Nothing => {}
        Dump::A(card) => identity(lines, "ISO 14443-3A", card),
        Dump::Blocks(CardA { identity: card, ats }) | Dump::TMoney { card: CardA { identity: card, ats }, .. }
            if const { takes::<C>(Family::Blocks) } =>
        {
            identity(lines, "ISO 14443-4A", card);
            ways(lines, ats, language);
        }
        Dump::B(card) => technical_b(lines, "ISO 14443-3B", card, language),
        Dump::BlocksB(CardB(card)) | Dump::Calypso { card: CardB(card), .. } if const { takes::<C>(Family::Blocks) } => {
            technical_b(lines, "ISO 14443-4B", card, language)
        }
        Dump::Ultralight(card) if const { takes::<C>(Family::Ultralight) } => {
            identity(lines, "ISO 14443-3A", &card.identity);
            lines.push(Term::Memory, format_args!("{} bytes", u32::from(card.total()) * 4));
            match card.settings() {
                Some(settings) => {
                    let count = card.total().saturating_sub(settings.first_guarded.into());
                    lines.push(Term::Protected, format_args!("{count}"));
                }
                None if card.model().settings().is_some() => {
                    lines.push(Term::Protected, format_args!("{}", Term::NeedsKey.of(language)));
                }
                None => {}
            }
            if card.model().has_version() {
                lines.push(Term::Version, format_args!("{}", Hex(&card.version)));
            }
            if card.model().has_signature() {
                signature(lines, signed, language);
            }
            if let Some(otp) = card.page(3) {
                lines.push(Term::Otp, format_args!("{}", Hex(&otp)));
            }
            if card.model().counters() != Counters::None {
                for (name, count) in COUNTERS.into_iter().zip(card.counters) {
                    if let Some(count) = count {
                        lines.push(name, format_args!("{count}"));
                    }
                }
            }
        }
        Dump::Type4 { rest, memory } if const { takes::<C>(Family::Type4) } => {
            let tag = Tag::with(memory, rest.clone());
            identity(lines, "ISO 14443-4A", &tag.identity);
            if let Some(version) = &tag.version {
                let (hardware, software) = (version.hardware(), version.software());
                let [chip, program] = [hardware, software].map(|half| (half.major, half.minor));
                lines.push(Term::ChipAndProgram, format_args!("{}.{}, {}.{}", chip.0, chip.1, program.0, program.1));
                lines.push(Term::ChipNumber, format_args!("{}", Hex(version.uid())));
                lines.push(Term::Batch, format_args!("{:X}", version.batch()));
                let (week, year) = version.made();
                lines.push(Term::Made, format_args!("{week:02X}/20{year:02X}"));
                lines.push(
                    Term::FactoryKey,
                    format_args!("{:02X}, {:02X}", version.maker_key(), version.maker_key_id()),
                );
                if let Some(sizes) = version.chip().sizes() {
                    if tag.container.is_none() {
                        lines.push(Term::Text, format_args!("{} bytes", sizes.message - 2));
                    }
                    // The capability container, and the one that the maker keeps for itself.
                    match sizes.own {
                        0 => lines.push(Term::OtherFiles, format_args!("CC {} bytes", sizes.container)),
                        own => lines.push(Term::OtherFiles, format_args!("CC {}, {own} bytes", sizes.container)),
                    }
                }
                if version.chip() == oxiflipper_type4::Chip::Ntag424Tamper {
                    lines.push(Term::Seal, format_args!("{}", Term::HasOne.of(language)));
                }
            }
            if let Some(container) = &tag.container {
                let access = |rule: u8| if rule == 0 { Term::Open } else { Term::Locked }.of(language);
                let (length, room) = (tag.length(), container.room());
                match language {
                    Language::English => lines.push(Term::Text, format_args!("{length} of {room} bytes")),
                    Language::Portuguese => lines.push(Term::Text, format_args!("{length} de {room} bytes")),
                }
                lines.push(Term::File, format_args!("{:04X}", container.file));
                let Container { most_read, most_written, .. } = container;
                match language {
                    Language::English => {
                        lines.push(Term::AtOnce, format_args!("reads {most_read}, writes {most_written}"))
                    }
                    Language::Portuguese => {
                        lines.push(Term::AtOnce, format_args!("lê {most_read}, escreve {most_written}"))
                    }
                }
                lines.push(Term::Reading, format_args!("{}", access(container.reading)));
                lines.push(Term::Writing, format_args!("{}", access(container.writing)));
            }
            ways(lines, &tag.ats, language);
        }
        Dump::Desfire { card, used, memory } if const { takes::<C>(Family::Desfire) } => {
            let memory = Memory::kept(memory, *used);
            identity(lines, "ISO 14443-4A", &card.identity);
            if let Some(version) = memory.version() {
                if let Some(Storage { bytes, is_more }) = version.storage() {
                    lines.push(Term::Memory, format_args!("{}{bytes} bytes", if is_more { "> " } else { "" }));
                }
                let [chip, program] = version.editions();
                lines.push(
                    Term::ChipAndProgram,
                    format_args!("{:X}.{:X}, {:X}.{:X}", chip.0, chip.1, program.0, program.1),
                );
                lines.push(Term::ChipNumber, format_args!("{}", Hex(version.uid())));
                lines.push(Term::Batch, format_args!("{}", Hex(version.batch())));
                if let Some(made) = version.made() {
                    lines.push(Term::Made, format_args!("{:02}/{}", made.week, made.year));
                }
            }
            if let Some(free) = memory.free() {
                lines.push(Term::Free, format_args!("{free} bytes"));
            }
            if memory.is_list_locked() {
                lines.push(Term::Apps, format_args!("{}", Term::NeedsKey.of(language)));
            } else {
                lines.push(Term::Apps, format_args!("{}", memory.applications().count()));
            }
            ways(lines, &card.ats, language);
        }
        Dump::Bank { card, data } if const { takes::<C>(Family::Bank) } => {
            if let Some(application) = data.application() {
                lines.push(Term::AppId, format_args!("{}", Hex(&application.id)));
            }
            if let Some(profile) = data.profile() {
                lines.push(Term::Profile, format_args!("{}", Hex(&profile)));
            }
            identity(lines, "ISO 14443-4A", &card.identity);
            ways(lines, &card.ats, language);
        }
        Dump::St25tb(card) if const { takes::<C>(Family::St25tb) } => {
            lines.push(Term::Standard, format_args!("ISO 14443-2B"));
            if let Some(name) = card.model.older() {
                lines.push(Term::OlderName, format_args!("{name}"));
            }
            lines.push(Term::Memory, format_args!("{} bytes", (card.model.places().count() - 1) * 4));
            if let Some(system) = card.get(Place::System) {
                lines.push(Term::Otp, format_args!("{}", Hex(&system)));
            }
            for (name, count) in COUNTERS.into_iter().zip(card.counters()) {
                if let Some(count) = count {
                    lines.push(name, format_args!("{count}"));
                }
            }
        }
        Dump::Felica(card) if const { takes::<C>(Family::Felica) } => {
            lines.push(Term::Standard, format_args!("JIS X 6319-4"));
            lines.push(Term::Idm, format_args!("{}", Hex(&card.identity.idm)));
            lines.push(Term::Pmm, format_args!("{}", Hex(&card.identity.pmm)));
            if let Some(ic) = card.identity.ic() {
                let (family, mode) = match ic.family {
                    FelicaFamily::Standard => ("Standard", None),
                    FelicaFamily::Mobile => ("Mobile", None),
                    FelicaFamily::Plug => ("Plug", None),
                    FelicaFamily::LinkAsPlug => ("Link", Some("Plug")),
                    FelicaFamily::LinkAsLite => ("Link", Some("Lite-S")),
                    FelicaFamily::LinkAsPeer => ("Link", Some("NFC-DEP")),
                    FelicaFamily::Lite => ("Lite", None),
                    FelicaFamily::LiteS => ("Lite-S", None),
                };
                match ic.model {
                    Some(model) => lines.push(Term::Chip, format_args!("{family} {model}")),
                    None => lines.push(Term::Chip, format_args!("{family}")),
                }
                if let Some(mode) = mode {
                    lines.push(Term::Mode, format_args!("{mode}"));
                }
                if ic.is_for_transit {
                    let trains = Both("Trains in Japan", "Trens do Japão");
                    lines.push(Term::UsedOn, format_args!("{}", trains.of(language)));
                }
            }
            if card.kind() == FelicaKind::Standard {
                lines.push(Term::Systems, format_args!("{}", card.systems().count()));
            }
        }
        Dump::V { card, slix } if const { takes::<C>(Family::V) } => {
            lines.push(Term::Standard, format_args!("ISO 15693-3"));
            lines.push(Term::Memory, format_args!("{} bytes", u32::from(card.blocks()) * u32::from(card.size())));
            lines.push(Term::Blocks, format_args!("{} x {} bytes", card.blocks(), card.size()));
            for (name, value, locked, is_locked) in [
                (Term::Afi, card.afi, Some(Term::AfiLocked), card.is_afi_locked),
                (Term::Dsfid, card.dsfid, Some(Term::DsfidLocked), card.is_dsfid_locked),
                (Term::Ic, card.ic, None, false),
            ] {
                match value {
                    Some(value) => lines.push(name, format_args!("{value:02X}")),
                    None => lines.push(name, format_args!("{}", Term::DoesNotSay.of(language))),
                }
                if let Some(name) = locked {
                    lines.push(name, format_args!("{}", yes(is_locked, language)));
                }
            }
            if let Some(slix) = slix {
                lines.push(Term::EasLocked, format_args!("{}", yes(slix.is_eas_locked, language)));
                lines.push(Term::Hidden, format_args!("{}", yes(slix.is_private, language)));
                signature(lines, signed, language);
                if oxiflipper_slix::Model::of(card.uid) == Some(oxiflipper_slix::Model::Slix2) {
                    let [lower, upper] = [false, true].map(|is_upper| slix.condition.of(is_upper));
                    let word = |needs: bool| if needs { Term::Locked } else { Term::Open }.of(language);
                    lines.push(Term::Reading, format_args!("{}, {}", word(lower.0), word(upper.0)));
                    lines.push(Term::Writing, format_args!("{}, {}", word(lower.1), word(upper.1)));
                    lines.push(Term::SplitAt, format_args!("{}", slix.pointer));
                    lines.push(Term::SplitLocked, format_args!("{}", yes(slix.is_condition_locked, language)));
                }
            }
        }
        // Another part knows that one.
        _ => {}
    }
}

fn technical_b(lines: &mut Lines, standard: &str, card: &b::Identity, language: Language) {
    lines.push(Term::Standard, format_args!("{standard}"));
    lines.push(Term::AppData, format_args!("{}", Hex(&card.application)));
    let [speeds, lengths, options] = card.protocol;
    frame(lines, lengths >> 4, language);
    rates(lines, speeds);
    longest_wait(lines, options >> 4, language);
    lines.push(
        Term::NadAndCid,
        format_args!("{}, {}", yes(options & 2 != 0, language), yes(options & 1 != 0, language)),
    );
}

fn secrets<C: Cards>(dump: &mut Dump, lines: &mut Lines) {
    match dump {
        Dump::Ultralight(card) if const { takes::<C>(Family::Ultralight) } => {
            if let Some(key) = card.key() {
                lines.push(Term::Key, format_args!("{}", Hex(&key)));
            }
            if let Some((password, answer)) = card.password() {
                lines.push(Term::Password, format_args!("{}", Hex(&password)));
                lines.push(Term::Answer, format_args!("{}", Hex(&answer)));
            }
        }
        Dump::Felica(card) if const { takes::<C>(Family::Felica) } => {
            if let Some(key) = card.block(LiteBlock::Ck) {
                lines.push(Term::Key, format_args!("{}", Hex(key.data)));
            }
        }
        Dump::V { card, slix: Some(slix) } if const { takes::<C>(Family::V) } => {
            let Some(model) = oxiflipper_slix::Model::of(card.uid) else { return };
            for password in Password::ALL.into_iter().filter(|password| model.has(*password)) {
                let name = match password {
                    Password::Read => Term::ToRead,
                    Password::Write => Term::ToWrite,
                    Password::Privacy => Term::ToHide,
                    Password::Destroy => Term::ToDestroy,
                    Password::Eas => Term::ForEas,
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
        Who::Key(number) => Text::from_format(format_args!("{} {number}", Term::Key.of(language))),
        Who::Anyone => Text::of(Term::Anyone.of(language)),
        Who::Nobody => Text::of(Term::Nobody.of(language)),
    }
}

/// The rules of a DESFire itself. No other card has such.
pub(crate) fn rules_of_card<C: Cards>(dump: &mut Dump, lines: &mut Lines, language: Language) {
    if let Dump::Desfire { used, memory, .. } = dump {
        let memory = Memory::kept(memory, *used);
        rules(lines, memory.keys().settings(), memory.keys().versions(), language);
    }
}

/// The rules of an application, or of the card itself.
fn rules(lines: &mut Lines, settings: Option<KeySettings>, versions: &[u8], language: Language) {
    let Some(settings) = settings else {
        lines.push(Term::Protection, format_args!("{}", Term::NeedsKey.of(language)));
        return;
    };
    let cipher = match settings.cipher() {
        Some(Cipher::Des) => "DES",
        Some(Cipher::TripleDes) => "3DES",
        Some(Cipher::Aes) => "AES",
        None => Term::DoesNotSay.of(language),
    };
    lines.push(Term::KeyType, format_args!("{cipher}"));
    lines.push(Term::KeysUpTo, format_args!("{}", settings.count()));
    let changes = match settings.changes() {
        Changes::Key(number) => who(Who::Key(number), language),
        Changes::Itself => Text::of(Both("Each its own", "Cada uma a sua").of(language)),
        Changes::Nothing => who(Who::Nobody, language),
    };
    lines.push(Term::ChangesKeys, format_args!("{}", changes.as_str()));
    let can_change = |can: bool| if can { Both("Can change", "Pode mudar") } else { Both("Is final", "É fixa") };
    lines.push(Term::MainKey, format_args!("{}", can_change(settings.can_change_main_key()).of(language)));
    lines.push(Term::RulesChange, format_args!("{}", yes(settings.can_change_settings(), language)));
    lines.push(Term::AnyoneLists, format_args!("{}", yes(settings.is_list_open(), language)));
    lines.push(Term::AnyoneAdds, format_args!("{}", yes(settings.is_making_open(), language)));
    const KEYS: [Term; 6] = [Term::Key0, Term::Key1, Term::Key2, Term::Key3, Term::Key4, Term::Key5];
    for (name, version) in KEYS.into_iter().zip(versions) {
        lines.push(name, format_args!("{} {version:02X}", Term::Version.of(language)));
    }
}

fn file(lines: &mut Lines, file: &File<'_>, language: Language) {
    let kind = match file.kind() {
        FileKind::Standard { .. } => Term::Data,
        FileKind::Backup { .. } => Term::Backup,
        FileKind::Value(_) => Term::Value,
        FileKind::Linear(_) => Term::List,
        FileKind::Cyclic(_) => Term::Ring,
        FileKind::TransactionMac { .. } => Term::Signature,
        FileKind::Unknown(_) => Term::Unknown,
    };
    lines.push(Term::Type, format_args!("{}", kind.of(language)));
    match file.kind() {
        FileKind::Standard { size } | FileKind::Backup { size } => lines.push(Term::Size, format_args!("{size} bytes")),
        FileKind::Value(limits) => {
            match file.value() {
                Some(value) => lines.push(Term::Value, format_args!("{value}")),
                None => lines.push(Term::Value, format_args!("{}", Term::NeedsKey.of(language))),
            }
            lines.push(Term::Lowest, format_args!("{}", limits.low));
            lines.push(Term::Highest, format_args!("{}", limits.high));
            if limits.has_credit {
                lines.push(Term::TopUp, format_args!("{}", limits.credit));
            }
        }
        FileKind::Linear(records) | FileKind::Cyclic(records) => {
            match language {
                Language::English => lines.push(Term::Records, format_args!("{} of {}", records.count, records.most)),
                Language::Portuguese => {
                    lines.push(Term::Records, format_args!("{} de {}", records.count, records.most))
                }
            }
            lines.push(Term::Each, format_args!("{} bytes", records.size));
        }
        FileKind::TransactionMac { limit, .. } => lines.push(Term::UsesUpTo, format_args!("{limit}")),
        FileKind::Unknown(_) => {}
    }
    let sharing = match file.sharing() {
        Some(Sharing::Plain) => Term::Open,
        Some(Sharing::Signed) => Term::Signed,
        Some(Sharing::Enciphered) => Term::Ciphered,
        None => Term::DoesNotSay,
    };
    lines.push(Term::Protection, format_args!("{}", sharing.of(language)));
    for rights in file.rights() {
        for (name, may) in [
            (Term::Reads, rights.read),
            (Term::Writes, rights.write),
            (Term::ReadsAndWrites, rights.read_and_write),
            (Term::ChangesRules, rights.change),
        ] {
            lines.push(name, format_args!("{}", who(may, language).as_str()));
        }
    }
}

fn service_kind(service: &Service, language: Language) -> &'static str {
    match service.sort() {
        Sort::Random { is_read_only: false } => Term::Data,
        Sort::Random { is_read_only: true } | Sort::Cyclic { is_read_only: true } => Term::ReadOnly,
        Sort::Cyclic { is_read_only: false } => Term::Ring,
        Sort::Purse(Purse::Direct | Purse::Cashback | Purse::Decrement | Purse::ReadOnly) => Term::Value,
    }
    .of(language)
}

fn stayed(lines: &mut Lines, stayed: &Stayed, language: Language) {
    // The names are of the screen, so each line says which pages it is about in its value.
    for (first, last) in stayed.spans() {
        if first == last {
            lines.push(Term::Page, format_args!("{first}: {}", Term::ReadOnly.of(language)));
        } else {
            lines.push(Term::Page, format_args!("{first}-{last}: {}", Term::ReadOnly.of(language)));
        }
    }
    if !stayed.is_whole() {
        lines.push(Term::Page, format_args!("{}", common::NOT_ALL.of(language)));
    }
}

/// All that is told of one part.
/// `signed` is whether the signature of the tag is right, for the page that says so.
pub(crate) fn tell<C: Cards>(held: &mut Held, part: Part, signed: Option<bool>, language: Language) -> Lines {
    let mut lines = Lines::default();
    match (part, &mut held.dump) {
        (Part::Technical, dump) => technical::<C>(dump, &mut lines, signed, language),
        (Part::Secrets, dump) => secrets::<C>(dump, &mut lines),
        (Part::Stayed, _) => stayed(&mut lines, &held.stayed, language),
        (Part::About, dump) => rules_of_card::<C>(dump, &mut lines, language),
        (Part::Application(at), Dump::Desfire { used, memory, .. }) if const { takes::<C>(Family::Desfire) } => {
            let memory = Memory::kept(memory, *used);
            if let Some(application) = memory.applications().nth(at.into()) {
                rules(&mut lines, application.keys().settings(), application.keys().versions(), language);
            }
        }
        (Part::File(application, at), Dump::Desfire { used, memory, .. }) if const { takes::<C>(Family::Desfire) } => {
            let memory = Memory::kept(memory, *used);
            if let Some(found) = find_file(&memory, application, at) {
                file(&mut lines, &found, language);
                lines.opens = file_bytes(&found).map(|_| match found.records().nth(1) {
                    Some(_) => Opens::Level(Level::Records(application, at)),
                    None => Opens::Data(Data::File(application, at)),
                });
            }
        }
        (Part::System(at), Dump::Felica(card)) if const { takes::<C>(Family::Felica) } => {
            if let Some(system) = card.systems().nth(at.into()) {
                lines.push(Term::Areas, format_args!("{}", system.areas().count()));
                lines.push(Term::Services, format_args!("{}", system.services().count()));
                let open = system.services().filter(Service::is_public).count();
                lines.push(Term::NoKeyNeeded, format_args!("{open}"));
                lines.push(Term::Blocks, format_args!("{}", system.blocks().count()));
            }
        }
        (Part::Block(at), Dump::Felica(card)) if const { takes::<C>(Family::Felica) } => {
            if let Some(block) = LiteBlock::at(at.into())
                && let Some(told) = card.block(block)
            {
                if told.is_read() {
                    lines.push(Term::Data, format_args!("{}", Hex(told.data)));
                }
                lines.push(Term::Flags, format_args!("{}", Hex(&told.status)));
                // Who may do what is in a block of its own, which has to be there.
                if card.block(LiteBlock::Mc).is_some_and(|rules| rules.is_read()) {
                    let rules = card.permissions();
                    let may = |access| if rules.needs_login(block, access) { Term::NeedsKey } else { Term::Anyone };
                    let writes = match rules.is_writable(block) {
                        true if rules.needs_proof(block) => Term::NeedsKey,
                        true => may(Access::Write),
                        false => Term::Nobody,
                    };
                    lines.push(Term::Reads, format_args!("{}", may(Access::Read).of(language)));
                    lines.push(Term::Writes, format_args!("{}", writes.of(language)));
                }
            }
        }
        (Part::Service(system, at), Dump::Felica(card)) if const { takes::<C>(Family::Felica) } => {
            if let Some(system_) = card.systems().nth(system.into())
                && let Some(Node::Service(service)) = system_.nodes().nth(at.into())
            {
                lines.push(Term::Type, format_args!("{}", service_kind(&service, language)));
                let sort = if service.is_public() { Term::Anyone } else { Term::NeedsKey };
                lines.push(Term::Reads, format_args!("{}", sort.of(language)));
                let count = system_.blocks().filter(|block| block.service == service.code).count();
                lines.push(Term::Blocks, format_args!("{count}"));
                lines.opens = (count > 0).then_some(Opens::Data(Data::Service(system, at)));
            }
        }
        _ => {}
    }
    lines
}

pub(crate) fn find_file<'m>(memory: &'m Memory<'_>, application: u8, at: u8) -> Option<File<'m>> {
    memory.applications().nth(application.into())?.files().nth(at.into())
}

pub(crate) fn file_bytes<'a>(file: &File<'a>) -> Option<&'a [u8]> {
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
        let name = Text::from_format(format_args!("{} {}", Term::File.of(language), file.id()));
        give(Entry { name, note, opens: Opens::Part(Part::File(at, place as u8)) });
    }
}

fn about(part: Part, language: Language) -> Entry {
    Entry { name: Text::of(Term::AboutIt.of(language)), note: Note::None, opens: Opens::Part(part) }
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

/// The tickets of a card, or the times that it was used: what each is called, and the first day in it.
pub(crate) fn uses<C: Cards>(dump: &mut Dump, now: Moment, level: Level, style: Style, give: &mut dyn FnMut(Entry)) {
    let mut last: Option<Entry> = None;
    each::<C>(dump, now, &mut |said| {
        let part = match (level, said.about) {
            (Level::Tickets, About::Ticket(at)) => Part::Ticket(at),
            (Level::History, About::Use(at)) => Part::Use(at),
            _ => return,
        };
        let value = &said.fact.value;
        match &mut last {
            Some(entry) if entry.opens == Opens::Part(part) => {
                if let (Note::None, Some(day)) = (&entry.note, value.day()) {
                    entry.note = Note::Text(Text::from_format(format_args!("{}", Value::Day(day).say(style))));
                }
            }
            _ => {
                let name = Text::from_format(format_args!("{}", value.say(style)));
                if let Some(entry) = last.replace(Entry { name, note: Note::None, opens: Opens::Part(part) }) {
                    give(entry);
                }
            }
        }
    });
    if let Some(entry) = last {
        give(entry);
    }
}

/// Every row of a level.
pub(crate) fn list<C: Cards>(dump: &mut Dump, level: Level, style: Style, give: &mut dyn FnMut(Entry)) {
    let language = style.language;
    match (level, dump) {
        (Level::Top, Dump::Desfire { used, memory, .. }) if const { takes::<C>(Family::Desfire) } => {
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
        (Level::Application(at), Dump::Desfire { used, memory, .. }) if const { takes::<C>(Family::Desfire) } => {
            let memory = Memory::kept(memory, *used);
            if let Some(application) = memory.applications().nth(at.into()) {
                files(&application, at, language, give);
            }
        }
        (Level::Records(application, at), Dump::Desfire { used, memory, .. }) if const { takes::<C>(Family::Desfire) } =>
        {
            let memory = Memory::kept(memory, *used);
            let Some(file) = find_file(&memory, application, at) else { return };
            for (place, record) in (0..).zip(file.records()) {
                /// What the end of a row has room for.
                const START: usize = 4;
                let start = Hex(record.get(..START).unwrap_or(record));
                let more = if record.len() > START { "…" } else { "" };
                let name = Text::from_format(format_args!("{} {}", Term::Record.of(language), place + 1));
                let note = Note::Text(Text::from_format(format_args!("{start}{more}")));
                give(Entry { name, note, opens: Opens::Data(Data::Record(application, at, place)) });
            }
        }
        (Level::Top, Dump::Felica(card)) if const { takes::<C>(Family::Felica) } && card.kind() == FelicaKind::Lite => {
            give(Entry {
                name: Text::of(Term::AllOfIt.of(language)),
                note: Note::None,
                opens: Opens::Data(Data::Whole),
            });
            for (at, block) in (0..).zip(LiteBlock::all()) {
                let Some(told) = card.block(block) else { continue };
                let name = Text::from_format(format_args!("{block}"));
                let note = if told.is_read() { Note::None } else { Note::Key };
                give(Entry { name, note, opens: Opens::Part(Part::Block(at)) });
            }
        }
        (Level::Top, Dump::Felica(card)) if const { takes::<C>(Family::Felica) } => {
            for (at, system) in card.systems().enumerate() {
                let name = Text::from_format(format_args!("{:04X}", system.code));
                let note = Note::Text(Text::from_format(format_args!("{}", system.services().count())));
                give(Entry { name, note, opens: Opens::Level(Level::System(at as u8)) });
            }
        }
        (Level::System(index) | Level::Area(index, _), Dump::Felica(card)) if const { takes::<C>(Family::Felica) } => {
            let inside = if let Level::Area(_, at) = level { Some(at) } else { None };
            if let Some(system) = card.systems().nth(index.into()) {
                if inside.is_none() {
                    give(about(Part::System(index), language));
                }
                nodes(&system, index, inside, language, give);
            }
        }
        _ => {}
    }
}

/// The bytes from one of the places where a [`Window`] can begin.
pub(crate) fn bytes<C: Cards>(dump: &mut Dump, data: Data, from: u32) -> Window {
    let mut window =
        Window { from, total: 0, bytes: [0; Window::ROOM], known: [0; Window::ROOM / 8], unit: 1, locked: 0 };
    match (data, dump) {
        (Data::Whole, Dump::Ultralight(card)) if const { takes::<C>(Family::Ultralight) } => {
            let get = |at: usize| card.page((at / 4) as u16).map(|page| page[at % 4]);
            fill(&mut window, usize::from(card.total()) * 4, 4, get, |_| false);
        }
        (Data::Whole, Dump::Type4 { rest, memory }) if const { takes::<C>(Family::Type4) } => {
            message(&mut window, rest, memory)
        }
        (Data::Whole, Dump::St25tb(card)) if const { takes::<C>(Family::St25tb) } => {
            // The system block is the last one, as the card has it.
            let blocks = card.model.places().count() - 1;
            let place = |at: usize| if at / 4 < blocks { Place::Block((at / 4) as u8) } else { Place::System };
            let get = |at: usize| card.get(place(at)).map(|block| block[at % 4]);
            fill(&mut window, (blocks + 1) * 4, 4, get, |unit| {
                unit < blocks && card.is_locked(unit as u8) == Some(true)
            });
        }
        (Data::Whole, Dump::Felica(card)) if const { takes::<C>(Family::Felica) } => {
            let get = |at: usize| Some(card.block(LiteBlock::at(at / 16)?)?.data[at % 16]);
            fill(&mut window, LiteBlock::COUNT * 16, 16, get, |_| false);
        }
        (Data::Whole, Dump::V { card, .. }) if const { takes::<C>(Family::V) } => {
            let size = usize::from(card.size()).max(1);
            let get = |at: usize| {
                let block = card.block((at / size) as u16).filter(|block| block.is_read)?;
                block.data.get(at % size).copied()
            };
            let is_locked = |unit: usize| card.block(unit as u16).is_some_and(|block| block.is_locked());
            fill(&mut window, usize::from(card.blocks()) * size, size, get, is_locked);
        }
        (Data::File(application, at), Dump::Desfire { used, memory, .. }) if const { takes::<C>(Family::Desfire) } => {
            let memory = Memory::kept(memory, *used);
            let bytes = find_file(&memory, application, at).and_then(|file| file_bytes(&file)).unwrap_or_default();
            fill(&mut window, bytes.len(), 1, |at| bytes.get(at).copied(), |_| false);
        }
        (Data::Record(application, at, record), Dump::Desfire { used, memory, .. })
            if const { takes::<C>(Family::Desfire) } =>
        {
            let memory = Memory::kept(memory, *used);
            let file = find_file(&memory, application, at);
            let bytes = file.and_then(|file| file.records().nth(record.into())).unwrap_or_default();
            fill(&mut window, bytes.len(), 1, |at| bytes.get(at).copied(), |_| false);
        }
        (Data::Service(system, at), Dump::Felica(card)) if const { takes::<C>(Family::Felica) } => {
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

/// What the chip of an Ultralight or an NTAG says of itself.
pub(crate) fn chip(dump: &Dump) -> Option<Chip> {
    let Dump::Ultralight(card) = dump else { return None };
    let model = card.model();
    Some(Chip {
        model,
        uid: Uid::new(card.identity.uid.bytes()),
        atqa: card.identity.atqa,
        sak: card.identity.sak,
        pages: core::array::from_fn(|at| card.page(at as u16).unwrap_or_default()),
        read: card.known(),
        total: card.total(),
        counters: card.counters,
        tearing: card.tearing,
        version: model.has_version().then_some(card.version),
        signature: (model.has_signature() && card.signature != [0; 32]).then_some(card.signature),
    })
}
