// SPDX-License-Identifier: GPL-3.0-only

use core::hint::black_box;

use oxiflipper_emv::{Loading, Reading, Saved};
use oxiflipper_nfc::blocks::{Asking, Ats, CardA};
use oxiflipper_nfc::file::load;
use oxiflipper_nfc::{Protocol, a};

use super::{put, read, session};

pub fn run(text: &[u8], number: a::Identity) {
    let talk = black_box(CardA { identity: number, ats: Ats::default() });
    if cfg!(feature = "readers") {
        let mut reader = session(Asking::new(Reading::new()));
        read(&mut reader);
        let card = reader.into_dialog().into_talk().into_card();
        put(&Saved(&talk, &card));
        if cfg!(feature = "facts") {
            card.applications().for_each(|application| {
                black_box(application);
            });
            black_box((card.application(), card.name().as_str(), card.holder().as_str(), card.country()));
            black_box((card.currency(), card.expires(), card.effective(), card.is_mobile(), card.pin_tries()));
            black_box((card.counter(), card.last_online(), card.is_whole(), card.has_more_payments()));
            card.number().into_iter().flat_map(|number| number.digits()).for_each(|digit| {
                black_box(digit);
            });
            for payment in card.payments() {
                black_box((payment.counter(), payment.amount(), payment.currency(), payment.country()));
                black_box((payment.date(), payment.time()));
            }
        }
    }
    if cfg!(feature = "family-files") {
        let mut loading = Loading::default();
        if black_box(load(text, Protocol::Emv, &mut loading)).is_ok()
            && let Some(talk) = loading.talk()
        {
            put(&Saved(&talk, loading.card()));
        }
    }
}
