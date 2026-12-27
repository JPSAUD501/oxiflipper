// SPDX-License-Identifier: GPL-3.0-only

//! Whether the signature that a tag has from its maker is right.

use core::{future::poll_fn, task::Poll};

use oxiflipper_nxp::{Check, Tags};
use oxiflipper_ultralight::Model;

use crate::{
    facts::{Fact, What, Word},
    held::Dump,
    known::{About, Said},
    part::{Cards, Family, only, takes},
};

/// Whose it says to be, the number that it is of, and the signature. None is for a tag without one.
pub(super) fn of<C: Cards>(dump: &Dump) -> Option<(Tags, &[u8], &[u8; 32])> {
    let signed = match dump {
        Dump::Ultralight(card) if const { takes::<C>(Family::Ultralight) } && card.model().has_signature() => {
            let tags = match card.model() {
                Model::Ultralight11 | Model::Ultralight21 => Tags::UltralightEv1,
                _ => Tags::Ntag21x,
            };
            (tags, card.identity.uid.bytes(), &card.signature)
        }
        Dump::V { card, slix: Some(slix) } if const { takes::<C>(Family::V) } => {
            (Tags::Icode, &card.uid[..], slix.signature.as_ref()?)
        }
        _ => return None,
    };
    (*signed.2 != [0; 32]).then_some(signed)
}

/// None is for a tag without one.
pub(super) async fn check<C: Cards>(dump: &Dump) -> Option<bool> {
    only!(takes::<C>(Family::Ultralight) || takes::<C>(Family::V), check_it::<C>(dump)).flatten()
}

async fn check_it<C: Cards>(dump: &Dump) -> Option<bool> {
    let (tags, uid, signature) = of::<C>(dump)?;
    let mut check = Check::new(tags, uid, signature);
    loop {
        others().await;
        if let Some(is_right) = check.go_on() {
            return Some(is_right);
        }
    }
}

/// The same for a program.
pub(super) fn said(is_right: bool) -> Said {
    let word = if is_right { Word::OfNxp } else { Word::DoesNotMatch };
    Said { about: About::Card, is_first: false, fact: Fact { what: What::Signature, value: word.into() }, find: None }
}

/// Lets the other tasks have their turn.
async fn others() {
    let mut had_theirs = false;
    poll_fn(|cx| {
        if had_theirs {
            return Poll::Ready(());
        }
        had_theirs = true;
        cx.waker().wake_by_ref();
        Poll::Pending
    })
    .await;
}
