// SPDX-License-Identifier: GPL-3.0-only

//! The `.nfc` files, through the files that the app may have.

use core::{fmt::Display, ops::ControlFlow};

use oxiflipper_desfire::Memory;
use oxiflipper_files::{Error, Line, Part, Place, Reader, Writer};
use oxiflipper_kit::{
    Ban, Missing, Over, Refusal, Right, Trouble,
    nfc::{
        Protocol, a, b, blocks,
        file::{Head, HeadReader, Load, save},
    },
};
use oxiflipper_sandbox::{Files, Piece, Pieces};
use oxiflipper_slix::Slix;
use oxiflipper_type4::Tag;

use crate::{
    apart::apart,
    dump::{Dump, MESSAGE, ROOM},
};

const NOTHING_IN_IT: Refusal = Refusal::Missing(Missing::File);

/// All that an app hears of a file that does not work here, whatever is wrong with it. It can look at the file itself.
const fn refusal(trouble: Trouble, right: Right) -> Refusal {
    match trouble {
        Trouble::NotAllowed => Refusal::NotAllowed(Ban::Right(right)),
        _ => NOTHING_IN_IT,
    }
}

/// Goes through the lines from this place on, until one of them is enough.
async fn each<T>(
    files: &mut impl Files,
    name: &str,
    from: Place,
    mut each: impl FnMut(Part<'_>) -> ControlFlow<T>,
) -> Result<Option<T>, Refusal> {
    let mut reader = Reader::<256>::at(from);
    let mut at = from.offset;
    let mut piece = [0; 512];
    loop {
        let count = files.read(name, at, &mut piece).await.map_err(|trouble| refusal(trouble, Right::AllFiles))?;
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
struct Rest<'a, F> {
    files: &'a mut F,
    name: &'a str,
    head: Head,
    from: Place,
}

impl<F: Files> Rest<'_, F> {
    async fn load(&mut self, card: &mut dyn Load) -> Result<(), Refusal> {
        card.open(&self.head).map_err(|_| NOTHING_IN_IT)?;
        let wrong = each(self.files, self.name, self.from, |part| match card.read(&part) {
            Ok(_) => ControlFlow::Continue(()),
            Err(Error { .. }) => ControlFlow::Break(()),
        });
        if wrong.await?.is_some() {
            return Err(NOTHING_IN_IT);
        }
        card.finish().map_err(|_| NOTHING_IN_IT)
    }
}

/// Reads a card into the memory. There is nothing in it when the file does not work.
pub(crate) async fn load(files: &mut impl Files, name: &str, dump: &mut Dump) -> Result<(), Refusal> {
    let loaded = try_to_load(files, name, dump).await;
    if loaded.is_err() {
        *dump = Dump::Nothing;
    }
    loaded
}

async fn try_to_load(files: &mut impl Files, name: &str, dump: &mut Dump) -> Result<(), Refusal> {
    let mut reader = HeadReader::new();
    let found = each(files, name, Place::START, |part| match reader.read(&part) {
        Ok(None) => ControlFlow::Continue(()),
        Ok(Some(head)) => ControlFlow::Break(Some((head, Place { offset: part.end(), line: part.place.line + 1 }))),
        Err(_) => ControlFlow::Break(None),
    });
    let (head, from) = found.await?.flatten().ok_or(NOTHING_IN_IT)?;
    let mut rest = Rest { files, name, head, from };
    let rest = &mut rest;
    match rest.head.protocol {
        Protocol::Iso14443_3a => {
            let mut loading = a::Loading::default();
            rest.load(&mut loading).await?;
            *dump = loading.identity().map_or(Dump::Nothing, Dump::A);
        }
        Protocol::Iso14443_4a => {
            let mut loading = blocks::Loading::default();
            rest.load(&mut loading).await?;
            *dump = loading.card().map_or(Dump::Nothing, Dump::Blocks);
        }
        Protocol::Iso14443_3b | Protocol::Iso14443_4b => {
            let mut loading = b::Loading::default();
            rest.load(&mut loading).await?;
            *dump = match loading.identity() {
                Some(card) if rest.head.protocol == Protocol::Iso14443_4b => Dump::BlocksB(blocks::CardB(card)),
                card => card.map_or(Dump::Nothing, Dump::B),
            };
        }
        Protocol::Ultralight => {
            if let Dump::Ultralight(card) = dump.renew(|| Dump::Ultralight(oxiflipper_ultralight::Card::new())) {
                rest.load(&mut oxiflipper_ultralight::Loading::new(card)).await?;
            }
        }
        Protocol::Type4 | Protocol::Ntag4xx => {
            let make = || Dump::Type4 { rest: Tag::new(&mut []).rest(), memory: [0; MESSAGE] };
            if let Dump::Type4 { rest: known, memory } = dump.renew(make) {
                apart(|| load_type_4(rest, known, memory)).await?;
            }
        }
        Protocol::Desfire => {
            let nobody = || blocks::CardA { identity: Tag::new(&mut []).identity, ats: blocks::Ats::default() };
            let make = || Dump::Desfire { card: nobody(), used: 0, memory: [0; ROOM] };
            if let Dump::Desfire { card, used, memory } = dump.renew(make) {
                let mut loading = oxiflipper_desfire::Loading::new(Memory::new(memory));
                rest.load(&mut loading).await?;
                *card = loading.talk().ok_or(NOTHING_IN_IT)?;
                *used = loading.into_memory().used();
            }
        }
        Protocol::Emv => apart(|| load_bank(rest, dump)).await?,
        Protocol::St25tb => apart(|| load_st25tb(rest, dump)).await?,
        Protocol::Felica => {
            if let Dump::Felica(card) = dump.renew(|| Dump::Felica(oxiflipper_felica::Card::new())) {
                rest.load(&mut oxiflipper_felica::Loading::new(card)).await?;
            }
        }
        Protocol::Iso15693_3 => {
            let make = || Dump::V { card: oxiflipper_iso15693::Card::new(), slix: None };
            if let Dump::V { card, .. } = dump.renew(make) {
                rest.load(&mut oxiflipper_iso15693::Loading::new(card)).await?;
            }
        }
        Protocol::Slix => {
            let make = || Dump::V { card: oxiflipper_iso15693::Card::new(), slix: Some(Slix::new()) };
            if let Dump::V { card, slix: Some(slix) } = dump.renew(make) {
                rest.load(&mut oxiflipper_slix::Loading::new(card, slix)).await?;
            }
        }
        _ => return Err(Refusal::NotPossible),
    }
    if let Dump::Nothing = dump { Err(NOTHING_IN_IT) } else { Ok(()) }
}

async fn load_type_4(
    rest: &mut Rest<'_, impl Files>,
    known: &mut oxiflipper_type4::Rest,
    memory: &mut [u8],
) -> Result<(), Refusal> {
    let mut tag = Tag::new(memory);
    rest.load(&mut oxiflipper_type4::Loading::new(&mut tag)).await?;
    *known = tag.rest();
    Ok(())
}

async fn load_bank(rest: &mut Rest<'_, impl Files>, dump: &mut Dump) -> Result<(), Refusal> {
    let mut loading = oxiflipper_emv::Loading::default();
    rest.load(&mut loading).await?;
    let card = loading.talk().ok_or(NOTHING_IN_IT)?;
    dump.renew(|| Dump::Bank { card, data: loading.into_card() });
    Ok(())
}

async fn load_st25tb(rest: &mut Rest<'_, impl Files>, dump: &mut Dump) -> Result<(), Refusal> {
    let mut loading = oxiflipper_st25tb::Loading::default();
    rest.load(&mut loading).await?;
    dump.renew(|| Dump::St25tb(loading.into_memory()));
    Ok(())
}

/// Does the same with the text of whatever card is in the memory.
macro_rules! with_text {
    ($dump:expr, $text:ident => $then:expr) => {
        match $dump {
            Dump::Nothing => {}
            Dump::A(card) => with_text!(@ card, $text => $then),
            Dump::Blocks(card) => with_text!(@ card, $text => $then),
            Dump::B(card) => with_text!(@ card, $text => $then),
            Dump::BlocksB(card) => with_text!(@ card, $text => $then),
            Dump::Ultralight(card) => with_text!(@ card, $text => $then),
            Dump::Type4 { rest, memory } => {
                let tag = Tag::with(memory, rest.clone());
                with_text!(@ &tag, $text => $then);
            }
            Dump::Desfire { card, used, memory } => {
                let memory = Memory::kept(memory, *used);
                with_text!(@ &oxiflipper_desfire::Saved(card, &memory), $text => $then);
            }
            Dump::Bank { card, data } => with_text!(@ &oxiflipper_emv::Saved(card, data), $text => $then),
            Dump::St25tb(card) => with_text!(@ card, $text => $then),
            Dump::Felica(card) => with_text!(@ &oxiflipper_felica::Saving::new(card), $text => $then),
            Dump::V { card, slix } => match slix.as_ref().and_then(|slix| oxiflipper_slix::Saving::new(card, slix)) {
                Some(saving) => with_text!(@ &saving, $text => $then),
                None => with_text!(@ &oxiflipper_iso15693::Saving::new(card), $text => $then),
            },
        }
    };
    (@ $card:expr, $text:ident => $then:expr) => {{
        let card = $card;
        let mut $text = Text { writer: save(card), piece: [0; 256] };
        $then
    }};
}

struct Text<W> {
    writer: W,
    piece: [u8; 256],
}

impl<'a, K: Display + 'a, I: Iterator<Item = Line<'a, K>>> Pieces for Text<Writer<I>> {
    async fn next(&mut self) -> Piece<'_> {
        match self.writer.fill(&mut self.piece) {
            0 => Piece::End,
            count => Piece::Bytes(&self.piece[..count]),
        }
    }
}

impl<'a, K: Display + 'a, I: Iterator<Item = Line<'a, K>>> Text<Writer<I>> {
    fn sum(&mut self) -> u64 {
        let mut sum = 0xCBF2_9CE4_8422_2325;
        loop {
            let count = self.writer.fill(&mut self.piece);
            if count == 0 {
                return sum;
            }
            for byte in &self.piece[..count] {
                sum = (sum ^ u64::from(*byte)).wrapping_mul(0x100_0000_01B3);
            }
        }
    }
}

/// Puts the card in a file, in the place of the one with this name.
pub(crate) async fn write(files: &mut impl Files, name: &str, dump: &mut Dump) -> Result<(), Refusal> {
    let mut saved = Err(Trouble::Gone);
    with_text!(dump, text => saved = files.save(name, Over::Itself, &mut text).await);
    saved.map_err(|trouble| refusal(trouble, Right::Write))
}

/// A number that is another one when anything changed that a file keeps. FNV-1a, which needs no table.
pub(crate) fn sum(dump: &mut Dump) -> u64 {
    let mut sum = 0;
    with_text!(dump, text => sum = text.sum());
    sum
}
