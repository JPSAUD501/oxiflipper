// SPDX-License-Identifier: GPL-3.0-only

//! Puts what is in the memory on the card that comes: what is for whoever uses such a card, and nothing that changes one for
//! good.

use oxiflipper_kit::{
    Family, Nfc, Refusal,
    nfc::{Choosing, Dialog, Session, Trouble, a, blocks::Asking},
};
use oxiflipper_st25tb::{Place, Use};
use oxiflipper_type4::Tag;
use oxiflipper_ultralight::Secret;

use crate::{
    dump::Dump,
    read::{Tell, Telling, has, talk},
};

/// How a try to write ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Written {
    /// No card is there, so the app tries again in 50 ms.
    Waits,
    Whole,
    /// The card said no to a part of it.
    InPart,
    /// The same card can be tried again. What it has already stays as it is.
    Broke(Trouble),
}

/// Whether there is something here that a card of its kind takes.
pub fn can_write(dump: &Dump) -> bool {
    match dump {
        Dump::Ultralight(_) | Dump::V { .. } | Dump::St25tb(_) => true,
        Dump::Type4 { rest, .. } => rest.container.is_some(),
        Dump::Felica(card) => card.kind() == oxiflipper_felica::Kind::Lite,
        _ => false,
    }
}

/// None is that no card came.
fn on<C: Choosing, D: Dialog<C::Identity>>(
    nfc: &mut dyn Nfc,
    tell: Tell<'_>,
    dialog: &mut D,
    progress: impl Fn(&D) -> (u32, u32),
) -> Result<Option<Result<(), Trouble>>, Refusal> {
    let mut reader = Session::<C, _>::new(dialog);
    let mut telling = Telling::new(tell, &mut reader, |reader: &Session<C, &mut D>| {
        reader.identity().map(|_| progress(reader.dialog()))
    });
    talk(nfc, &mut telling)?;
    Ok(reader.identity().map(|_| reader.result().unwrap_or(Err(Trouble::Gone))))
}

pub(crate) fn write<const FAMILIES: u16>(
    nfc: &mut dyn Nfc,
    dump: &mut Dump,
    tell: Tell<'_>,
) -> Result<Written, Refusal> {
    let (result, is_whole) = match dump {
        Dump::Ultralight(card) if has(FAMILIES, Family::Ultralight) => {
            let secret = card.password().map(|(password, _)| Secret::Password(password));
            let pages = card.total().into();
            let mut writing = oxiflipper_ultralight::Writing::new(card, secret);
            let result = on::<a::Choosing, _>(nfc, tell, &mut writing, |writing| (writing.at().into(), pages))?;
            (result, writing.stayed().next().is_none())
        }
        Dump::Type4 { rest, memory } if has(FAMILIES, Family::Type4) || has(FAMILIES, Family::Ntag4xx) => {
            let tag = Tag::with(memory, rest.clone());
            let total = u32::from(tag.length()).max(1);
            // It makes no room on a card that has none, because nobody could take that away again.
            let mut writing = Asking::new(oxiflipper_type4::Writing::new(tag.message(), false));
            let written = |writing: &Asking<oxiflipper_type4::Writing<'_>>| (writing.talk().written().into(), total);
            let result = on::<a::Choosing, _>(nfc, tell, &mut writing, written)?;
            match writing.talk().stop() {
                Some(oxiflipper_type4::Stop::NoApplication) => (Some(Err(Trouble::OtherKind)), false),
                stop => (result, stop.is_none()),
            }
        }
        Dump::V { card, .. } if has(FAMILIES, Family::Iso15693) || has(FAMILIES, Family::Slix) => {
            let blocks = card.kept().into();
            let mut writing = oxiflipper_iso15693::Writing::new(card);
            let at = |writing: &oxiflipper_iso15693::Writing<'_>| (writing.at().into(), blocks);
            let result = on::<oxiflipper_iso15693::Choosing, _>(nfc, tell, &mut writing, at)?;
            (result, writing.outcome().failed == 0)
        }
        Dump::Felica(card) if has(FAMILIES, Family::Felica) => {
            let mut writing = oxiflipper_felica::Writing::new(card, None);
            let written = |writing: &oxiflipper_felica::Writing<'_>| {
                let outcome = writing.outcome();
                (u32::from(outcome.written) + u32::from(outcome.same) + u32::from(outcome.failed), 14)
            };
            let result = on::<oxiflipper_felica::Choosing, _>(nfc, tell, &mut writing, written)?;
            (result, writing.outcome().failed == 0)
        }
        Dump::St25tb(memory) if has(FAMILIES, Family::St25tb) => {
            let model = memory.model;
            // The others only go down, or can be written once.
            let is_free = |place: &Place| matches!(place, Place::Block(block) if model.use_of(*block) == Use::Free);
            let mut writing = oxiflipper_st25tb::Writing::new(memory.clone(), model.places().filter(is_free));
            let all = writing.left().count() as u32;
            let written = |writing: &oxiflipper_st25tb::Writing| (all - (writing.left().count() as u32).min(all), all);
            let result = on::<oxiflipper_st25tb::Choosing, _>(nfc, tell, &mut writing, written)?;
            (result, writing.refused().next().is_none())
        }
        _ => (Some(Err(Trouble::OtherKind)), false),
    };
    Ok(match result {
        None => Written::Waits,
        Some(Ok(())) if is_whole => Written::Whole,
        Some(Ok(())) => Written::InPart,
        Some(Err(trouble)) => Written::Broke(trouble),
    })
}
