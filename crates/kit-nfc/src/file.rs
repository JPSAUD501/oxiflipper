// SPDX-License-Identifier: GPL-3.0-only

//! The `.nfc` files. What was changed of one is in the `.shd` beside it, as in the NFC area.

use core::{fmt::Display, ops::ControlFlow};

use oxiflipper_desfire::Memory;
use oxiflipper_design::Line;
use oxiflipper_files::{Error, Part, Place, Reader, Writer};
use oxiflipper_kit::{
    Family, Files, Missing, Over, Refusal, Trouble,
    nfc::{
        Protocol, a, b, blocks,
        file::{self, Head, HeadReader, Load},
    },
};
use oxiflipper_slix::Slix;
use oxiflipper_type4::Tag;

use crate::{
    dump::{Dump, MESSAGE, ROOM},
    read::has,
};

const ENDING: &str = ".nfc";
const CHANGES: &str = ".shd";

const NOTHING_IN_IT: Refusal = Refusal::Missing(Missing::File);

/// Where the changes of a card are. None for a file that is no card.
fn changes_of(name: &str) -> Option<Line> {
    let (stem, end) = name.split_at_checked(name.len().checked_sub(ENDING.len())?)?;
    end.eq_ignore_ascii_case(ENDING).then(|| Line::from_format(format_args!("{stem}{CHANGES}")))
}

/// Goes through the lines from this place on, until one of them is enough.
fn each<T>(
    files: &mut dyn Files,
    name: &str,
    from: Place,
    mut each: impl FnMut(Part<'_>) -> ControlFlow<T>,
) -> Result<Option<T>, Refusal> {
    let mut reader = Reader::<256>::at(from);
    let mut at = from.offset;
    let mut piece = [0; 512];
    loop {
        let count = files.read(name, at, &mut piece).map_err(Refusal::File)?;
        at += count as u32;
        let mut text = &piece[..count];
        while let Some(part) = reader.next(&mut text) {
            if let ControlFlow::Break(found) = each(part) {
                return Ok(Some(found));
            }
        }
        if count < piece.len() {
            return Ok(reader.finish().and_then(|part| each(part).break_value()));
        }
    }
}

/// A file whose head was read.
struct Rest<'a> {
    files: &'a mut dyn Files,
    name: &'a str,
    head: Head,
    from: Place,
}

impl Rest<'_> {
    fn load(&mut self, card: &mut dyn Load) -> Result<(), Refusal> {
        card.open(&self.head).map_err(|_| NOTHING_IN_IT)?;
        let wrong = each(self.files, self.name, self.from, |part| match card.read(&part) {
            Ok(_) => ControlFlow::Continue(()),
            Err(Error { .. }) => ControlFlow::Break(()),
        });
        if wrong?.is_some() {
            return Err(NOTHING_IN_IT);
        }
        card.finish().map_err(|_| NOTHING_IN_IT)
    }
}

pub(crate) fn load<const FAMILIES: u16>(files: &mut dyn Files, name: &str, dump: &mut Dump) -> Result<(), Refusal> {
    let changed = match changes_of(name) {
        Some(changes) => try_to_load::<FAMILIES>(files, changes.as_str(), dump),
        None => Err(NOTHING_IN_IT),
    };
    let loaded = match changed {
        // Without good ones there is still the card as it was read.
        Err(Refusal::File(Trouble::Gone) | NOTHING_IN_IT) => try_to_load::<FAMILIES>(files, name, dump),
        changed => changed,
    };
    if loaded.is_err() {
        *dump = Dump::Nothing;
    }
    loaded
}

fn try_to_load<const FAMILIES: u16>(files: &mut dyn Files, name: &str, dump: &mut Dump) -> Result<(), Refusal> {
    let mut reader = HeadReader::new();
    let found = each(files, name, Place::START, |part| match reader.read(&part) {
        Ok(None) => ControlFlow::Continue(()),
        Ok(Some(head)) => ControlFlow::Break(Some((head, Place { offset: part.end(), line: part.place.line + 1 }))),
        Err(_) => ControlFlow::Break(None),
    });
    let (head, from) = found?.flatten().ok_or(NOTHING_IN_IT)?;
    let mut rest = Rest { files, name, head, from };
    let rest = &mut rest;
    match rest.head.protocol {
        Protocol::Iso14443_3a if has(FAMILIES, Family::TypeA) => {
            let mut loading = a::Loading::default();
            rest.load(&mut loading)?;
            *dump = loading.identity().map_or(Dump::Nothing, Dump::A);
        }
        Protocol::Iso14443_4a if has(FAMILIES, Family::TypeA) => {
            let mut loading = blocks::Loading::default();
            rest.load(&mut loading)?;
            *dump = loading.card().map_or(Dump::Nothing, Dump::Blocks);
        }
        Protocol::Iso14443_3b | Protocol::Iso14443_4b if has(FAMILIES, Family::TypeB) => {
            let mut loading = b::Loading::default();
            rest.load(&mut loading)?;
            *dump = match loading.identity() {
                Some(card) if rest.head.protocol == Protocol::Iso14443_4b => Dump::BlocksB(blocks::CardB(card)),
                card => card.map_or(Dump::Nothing, Dump::B),
            };
        }
        Protocol::Ultralight if has(FAMILIES, Family::Ultralight) => {
            if let Dump::Ultralight(card) = dump.renew(|| Dump::Ultralight(oxiflipper_ultralight::Card::new())) {
                rest.load(&mut oxiflipper_ultralight::Loading::new(card))?;
            }
        }
        Protocol::Type4 | Protocol::Ntag4xx if has(FAMILIES, Family::Type4) || has(FAMILIES, Family::Ntag4xx) => {
            let make = || Dump::Type4 { rest: Tag::new(&mut []).rest(), memory: [0; MESSAGE] };
            if let Dump::Type4 { rest: known, memory } = dump.renew(make) {
                load_type_4(rest, known, memory)?;
            }
        }
        Protocol::Desfire if has(FAMILIES, Family::Desfire) => {
            let nobody = || blocks::CardA { identity: Tag::new(&mut []).identity, ats: blocks::Ats::default() };
            let make = || Dump::Desfire { card: nobody(), used: 0, memory: [0; ROOM] };
            if let Dump::Desfire { card, used, memory } = dump.renew(make) {
                let mut loading = oxiflipper_desfire::Loading::new(Memory::new(memory));
                rest.load(&mut loading)?;
                *card = loading.talk().ok_or(NOTHING_IN_IT)?;
                *used = loading.into_memory().used();
            }
        }
        Protocol::Emv if has(FAMILIES, Family::Emv) => load_bank(rest, dump)?,
        Protocol::St25tb if has(FAMILIES, Family::St25tb) => load_st25tb(rest, dump)?,
        Protocol::Felica if has(FAMILIES, Family::Felica) => {
            if let Dump::Felica(card) = dump.renew(|| Dump::Felica(oxiflipper_felica::Card::new())) {
                rest.load(&mut oxiflipper_felica::Loading::new(card))?;
            }
        }
        Protocol::Iso15693_3 if has(FAMILIES, Family::Iso15693) => {
            let make = || Dump::V { card: oxiflipper_iso15693::Card::new(), slix: None };
            if let Dump::V { card, .. } = dump.renew(make) {
                rest.load(&mut oxiflipper_iso15693::Loading::new(card))?;
            }
        }
        Protocol::Slix if has(FAMILIES, Family::Slix) => {
            let make = || Dump::V { card: oxiflipper_iso15693::Card::new(), slix: Some(Slix::new()) };
            if let Dump::V { card, slix: Some(slix) } = dump.renew(make) {
                rest.load(&mut oxiflipper_slix::Loading::new(card, slix))?;
            }
        }
        _ => return Err(Refusal::NotPossible),
    }
    match dump {
        Dump::Nothing => Err(NOTHING_IN_IT),
        // What had no room would be zeros for a reader, and on another tag.
        Dump::V { card, .. } if card.kept() < card.blocks() => Err(Refusal::NotPossible),
        _ => Ok(()),
    }
}

#[inline(never)]
fn load_type_4(rest: &mut Rest<'_>, known: &mut oxiflipper_type4::Rest, memory: &mut [u8]) -> Result<(), Refusal> {
    let mut tag = Tag::new(memory);
    rest.load(&mut oxiflipper_type4::Loading::new(&mut tag))?;
    *known = tag.rest();
    Ok(())
}

#[inline(never)]
fn load_bank(rest: &mut Rest<'_>, dump: &mut Dump) -> Result<(), Refusal> {
    let mut loading = oxiflipper_emv::Loading::default();
    rest.load(&mut loading)?;
    let card = loading.talk().ok_or(NOTHING_IN_IT)?;
    dump.renew(|| Dump::Bank { card, data: loading.into_card() });
    Ok(())
}

#[inline(never)]
fn load_st25tb(rest: &mut Rest<'_>, dump: &mut Dump) -> Result<(), Refusal> {
    let mut loading = oxiflipper_st25tb::Loading::default();
    rest.load(&mut loading)?;
    dump.renew(|| Dump::St25tb(loading.into_memory()));
    Ok(())
}

/// Does the same with the text of whatever card is in the memory.
macro_rules! with_text {
    ($dump:expr, $text:ident => $then:expr) => {
        match $dump {
            Dump::Nothing => return Err(Refusal::Missing(Missing::Card)),
            Dump::A(card) if has(FAMILIES, Family::TypeA) => with_text!(@ card, $text => $then),
            Dump::Blocks(card) if has(FAMILIES, Family::TypeA) => with_text!(@ card, $text => $then),
            Dump::B(card) if has(FAMILIES, Family::TypeB) => with_text!(@ card, $text => $then),
            Dump::BlocksB(card) if has(FAMILIES, Family::TypeB) => with_text!(@ card, $text => $then),
            Dump::Ultralight(card) if has(FAMILIES, Family::Ultralight) => with_text!(@ card, $text => $then),
            Dump::Type4 { rest, memory } if has(FAMILIES, Family::Type4) || has(FAMILIES, Family::Ntag4xx) => {
                let tag = Tag::with(memory, rest.clone());
                with_text!(@ &tag, $text => $then);
            }
            Dump::Desfire { card, used, memory } if has(FAMILIES, Family::Desfire) => {
                let memory = Memory::kept(memory, *used);
                with_text!(@ &oxiflipper_desfire::Saved(card, &memory), $text => $then);
            }
            Dump::Bank { card, data } if has(FAMILIES, Family::Emv) => with_text!(@ &oxiflipper_emv::Saved(card, data), $text => $then),
            Dump::St25tb(card) if has(FAMILIES, Family::St25tb) => with_text!(@ card, $text => $then),
            Dump::Felica(card) if has(FAMILIES, Family::Felica) => with_text!(@ &oxiflipper_felica::Saving::new(card), $text => $then),
            Dump::V { card, slix: Some(slix) } if has(FAMILIES, Family::Slix) => {
                let saving = oxiflipper_slix::Saving::new(card, slix).ok_or(Refusal::NotPossible)?;
                with_text!(@ &saving, $text => $then);
            }
            Dump::V { card, .. } if has(FAMILIES, Family::Iso15693) => {
                with_text!(@ &oxiflipper_iso15693::Saving::new(card), $text => $then)
            }
            _ => return Err(Refusal::NotPossible),
        }
    };
    (@ $card:expr, $text:ident => $then:expr) => {{
        let card = $card;
        let mut $text = Text(file::save(card));
        $then
    }};
}

struct Text<W>(W);

impl<'a, K: Display + 'a, I: Iterator<Item = oxiflipper_files::Line<'a, K>>> Text<Writer<I>> {
    fn save(&mut self, files: &mut dyn Files, name: &str) -> Result<(), Trouble> {
        files.save(name, Over::Itself, &mut |piece| self.0.fill(piece))
    }
}

pub(crate) fn save<const FAMILIES: u16>(files: &mut dyn Files, name: &str, dump: &mut Dump) -> Result<(), Refusal> {
    with_text!(dump, text => text.save(files, name).map_err(Refusal::File)?);
    let Some(changes) = changes_of(name) else { return Ok(()) };
    match files.delete(changes.as_str()) {
        Ok(()) | Err(Trouble::Gone) => Ok(()),
        Err(trouble) => Err(Refusal::File(trouble)),
    }
}
