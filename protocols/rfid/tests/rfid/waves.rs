// SPDX-License-Identifier: GPL-3.0-only

//! What an app gives to a coil that it does not have: a card as waves, and what the gaps for a blank do to it.

use oxiflipper_rfid::{
    CYCLE, Gaps, Waves, em4305,
    t5577::{self, Block, Page},
    waves,
};
use oxiflipper_signal::{Level, Pulse};

use crate::card;

/// The level in each cycle.
fn levels(pulses: impl Iterator<Item = Pulse>) -> impl Iterator<Item = Level> {
    pulses.flat_map(|pulse| (0..pulse.length() / CYCLE).map(move |_| pulse.level()))
}

fn unwound(waves: &[Waves]) -> impl Iterator<Item = Pulse> {
    let pair = |wave: &Waves| [Pulse::high(wave.on.into()), Pulse::low(wave.off.into())];
    waves.iter().flat_map(move |wave| std::iter::repeat_n(pair(wave), wave.times.into())).flatten()
}

/// The device holds so many at a time, and says them again and again.
#[test]
fn a_few_waves_are_a_card_without_an_end() {
    const MOST: usize = 1365;

    let golden = oxiflipper_golden::open("lfrfid/cards");
    for case in golden.cases() {
        let card = card(case.name());
        let round: Vec<Waves> = card.waves().collect();
        assert!(!round.is_empty() && round.len() <= MOST, "{}: {}", case.name(), round.len());
        let said: Vec<Level> = levels(unwound(&round.repeat(3))).collect();
        let heard: Vec<Level> = levels(card.encoder()).take(12 * said.len()).collect();
        assert!(heard.windows(said.len()).any(|heard| heard == said), "{}", case.name());
    }
}

fn are_final(gaps: impl Iterator<Item = Pulse>) -> bool {
    let mut watch = Gaps::NEW;
    waves(gaps).for_each(|wave| watch.feed(wave));
    watch.are_final()
}

const BLOCK: Block = Block { page: Page::First, at: 3, data: 0xFFFF_FFFF };

#[test]
fn what_is_written_and_asked_every_day_is_not_final() {
    for name in ["EM4100 5800856402", "H10301 2A1F40", "Indala26 7FFFFFFF"] {
        let card = card(name);
        let (image, words) = (card.t5577().expect("it has one"), card.em4305());
        for (old, new) in [(None, None), (None, Some(7)), (Some(!0), None), (Some(7), Some(!0))] {
            assert!(!are_final(image.write(old, new).expect("it has room")), "{name}");
        }
        for password in [None, Some(0), Some(0xA5A5_0FF0)] {
            assert!(words.is_none_or(|words| !are_final(words.write(password))), "{name} with {password:?}");
        }
    }
    for data in [0, !0, 0x1234_5678] {
        for page in [Page::First, Page::Second] {
            let write = t5577::write_block(page, 3, data, false, Some(data)).expect("there is such a block");
            assert!(!are_final(write));
        }
    }
    assert!(!are_final(t5577::ask()) && !are_final(em4305::ask()));
    let (block, word) = (t5577::ask_for(Page::First, 7), em4305::ask_for(15));
    assert!(!are_final(block.expect("there is one")) && !are_final(word.expect("there is one")));
}

/// Gaps with so many cycles between them, after one of 55.
fn gaps(between: impl IntoIterator<Item = u16>) -> impl Iterator<Item = Pulse> {
    let gap = |on: u16, off| [Pulse::high(u32::from(on) * CYCLE), Pulse::low(off * CYCLE)];
    std::iter::once(gap(1000, 55)).chain(between.into_iter().map(move |on| gap(on, 18))).flatten()
}

/// The command of an EM4305 and its 45 bits after it.
fn em4305_command(command: u64, data: u64) -> impl Iterator<Item = Pulse> {
    let bits = command << 45 | data;
    let mut on = 18;
    let mut between = Vec::new();
    for at in (0..50).rev() {
        if bits >> at & 1 == 1 {
            on += 32;
        } else {
            between.push(std::mem::replace(&mut on, 18));
        }
    }
    gaps(between)
}

#[test]
fn what_nobody_can_take_back_is_final_however_it_is_said() {
    for password in [None, Some(0), Some(!0)] {
        for data in [0, !0, 0x1234_5678] {
            let lock = || t5577::write_block(Page::First, 3, data, true, password).expect("there is such a block");
            assert!(are_final(lock()), "{data:08X} with {password:?}");
            // Between others that are not, and with nothing after it.
            let some = || t5577::write_blocks(&[BLOCK], None).expect("there is such a block");
            assert!(are_final(some().chain(lock()).chain(some())));
            assert!(are_final(some().chain(lock().take(2 * (38 + 1)))) || password.is_some());
        }
    }
    assert!(are_final(em4305_command(0b0_1100, 0)), "it protects words");
    assert!(!are_final(em4305_command(0b0_0011, 0)), "it only logs in");
    // Nobody knows what this does, and then what nobody knows is as short as a question.
    assert!(are_final(gaps([40; 20])));
    assert!(!are_final(gaps([40; 12])));
}
