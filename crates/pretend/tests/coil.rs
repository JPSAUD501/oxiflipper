// SPDX-License-Identifier: GPL-3.0-only

//! The pretend coil, over the port that a driver will follow: a card is read, a blank is written and read back, and the
//! device is a card for a reader. The cards are real ones of `oxiflipper-rfid`, so a write that carries the wrong gaps
//! fails here.

use std::cell::Cell;
use std::rc::Rc;

use oxiflipper_ports::{self as ports, Blanking, Heard, Late, Loading, Reading};
use oxiflipper_pretend::{Device, Em4305, T5577, Tasks, Write, run};
use oxiflipper_rfid::{Card, Demodulation, Facts, InstaFob, Noralsy, Protocol, Reader, em4305, t5577};
use oxiflipper_signal::Pulse;

/// As the one of the shell: nobody outside here can make one.
struct Yes;
impl ports::Permit for Yes {}

fn a_card() -> Card {
    Card::new(Protocol::Em4100, &[0x12, 0x34, 0x56, 0x78, 0x9A]).expect("a valid EM4100")
}

/// Hears pulses until a reader believes a card, or the field goes quiet.
fn decode(heard: Heard, into: &[Pulse], reader: &mut Reader, found: &mut Option<Card>) {
    if let Heard::Pulses(count) = heard {
        for pulse in &into[..count] {
            if let Some(card) = reader.feed(*pulse) {
                *found = Some(card);
            }
        }
    }
}

#[test]
fn a_card_in_the_field_is_read() {
    let device = Device::new();
    let card = a_card();
    let found = std::rc::Rc::new(std::cell::Cell::new(None));

    let mut tasks = Tasks::new();
    let coil = device.coil.clone();
    let ours = found.clone();
    tasks.add(async move {
        let mut coil = coil;
        let mut reading = Reading::new(&mut coil, Demodulation::Ask.field());
        let mut reader = Reader::new(Demodulation::Ask);
        let mut into = [Pulse::low(0); 64];
        while ours.get().is_none() {
            let heard = reading.hear(&mut into).await;
            let mut card = None;
            decode(heard, &into, &mut reader, &mut card);
            ours.set(card);
        }
    });

    // The card loads the field again and again. It comes in chunks, as a driver gives it.
    let pulses: Vec<Pulse> = card.encoder().take(4000).collect();
    for chunk in pulses.chunks(32) {
        device.coil.present(chunk.iter().copied());
        tasks.settle();
        if found.get().is_some() {
            break;
        }
    }
    let read = found.get().expect("a card was read");
    assert_eq!((read.protocol(), read.data()), (Protocol::Em4100, card.data()));
    assert!(!device.coil.is_energized(), "the field is off after the read");
}

#[test]
fn a_blank_is_written_as_gaps_and_read_back() {
    let device = Device::new();
    let card = a_card();
    let image = card.t5577().expect("it can be a T5577");
    let gaps: Vec<Pulse> = image.write(None, None).expect("it fits").collect();
    let found = std::rc::Rc::new(std::cell::Cell::new(None));

    let mut tasks = Tasks::new();
    let coil = device.coil.clone();
    let ours = found.clone();
    tasks.add(async move {
        let mut coil = coil;
        let permit = Yes;
        let mut blanking = Blanking::new(&mut coil, &permit, Demodulation::Ask.field());
        let mut write = image.write(None, None).expect("it fits");
        blanking.write(&mut write).await.expect("it is not late");
        // The field never dropped, so the read-back follows at once.
        let mut reader = Reader::new(Demodulation::Ask);
        let mut into = [Pulse::low(0); 64];
        while ours.get().is_none() {
            let heard = blanking.hear(&mut into).await;
            let mut card = None;
            decode(heard, &into, &mut reader, &mut card);
            ours.set(card);
        }
    });

    let length: u32 = gaps.iter().map(|gap| gap.length()).sum();
    tasks.run_for(&device.clock, u64::from(length / 1000));
    assert!(device.coil.is_writing(), "the gaps take their time");
    tasks.run_for(&device.clock, 1);
    let write = Write { field: Demodulation::Ask.field(), gaps };
    assert_eq!(device.coil.writes(), [write], "the gaps that went out are the write");
    let pulses: Vec<Pulse> = card.encoder().take(4000).collect();
    for chunk in pulses.chunks(32) {
        device.coil.present(chunk.iter().copied());
        tasks.settle();
        if found.get().is_some() {
            break;
        }
    }
    let read = found.get().expect("the blank was read back");
    assert_eq!((read.protocol(), read.data()), (Protocol::Em4100, card.data()));
}

#[test]
fn the_device_is_a_card_at_the_pace_of_the_reader() {
    let device = Device::new();
    let card = a_card();
    let mut tasks = Tasks::new();
    let mut coil = device.coil.clone();
    let task = tasks.add(async move {
        let permit = Yes;
        let mut loading = Loading::new(&mut coil, &permit);
        loading.load(&mut card.encoder()).await;
    });

    tasks.run_for(&device.clock, 500);
    assert!(device.coil.is_loading() && device.coil.loaded().is_empty(), "a card says nothing without a reader");

    device.coil.set_reader(true);
    tasks.run_for(&device.clock, 1000);
    let loaded = device.coil.loaded();
    let length: u32 = loaded.iter().map(|pulse| pulse.length()).sum();
    assert_eq!(length, 1_000_000, "a second of the reader is a second of the card");
    let whole = loaded.len() - 1;
    assert_eq!(loaded[..whole], a_card().encoder().take(whole).collect::<Vec<_>>());

    device.coil.set_reader(false);
    tasks.run_for(&device.clock, 1000);
    assert_eq!(device.coil.loaded(), loaded, "nothing goes out once the reader is gone");
    tasks.drop(task);
    assert!(!device.coil.is_energized(), "the field is let go after it");
}

#[test]
fn a_reader_that_comes_and_goes_costs_no_pulse() {
    let device = Device::new();
    let card = a_card();
    let mut tasks = Tasks::new();
    let mut coil = device.coil.clone();
    tasks.add(async move {
        let permit = Yes;
        let mut loading = Loading::new(&mut coil, &permit);
        let mut pulses = card.encoder();
        let mut known = false;
        while let Some(now) = loading.load_until_reader(&mut pulses, known).await {
            known = now;
        }
    });
    for is_near in [false, true, false, true, false, true] {
        device.coil.set_reader(is_near);
        tasks.run_for(&device.clock, 137);
    }
    let loaded = device.coil.loaded();
    let whole = loaded.len() - 1;
    assert_eq!(loaded[..whole], a_card().encoder().take(whole).collect::<Vec<_>>());
}

/// A blank of one of the two pretend chips, written as the card and then read back from the chip itself (not from pulses
/// a test feeds). It proves the chip follows the gaps and sends what it was made into.
fn written_and_read(
    blank: impl Into<oxiflipper_pretend::Chip>,
    demod: Demodulation,
    write_gaps: Vec<Pulse>,
) -> Option<Card> {
    let device = Device::new();
    device.coil.hold(blank);
    let found = Rc::new(Cell::new(None));
    let mut tasks = Tasks::new();
    let coil = device.coil.clone();
    let ours = found.clone();
    tasks.add(async move {
        let mut coil = coil;
        let permit = Yes;
        let mut blanking = Blanking::new(&mut coil, &permit, Demodulation::Ask.field());
        blanking.write(&mut write_gaps.into_iter()).await.expect("not late");
        let mut reader = Reader::new(demod);
        let mut into = [Pulse::low(0); 64];
        while ours.get().is_none() {
            let heard = blanking.hear(&mut into).await;
            let mut found = None;
            decode(heard, &into, &mut reader, &mut found);
            if found.is_some() {
                ours.set(found);
            }
        }
    });
    tasks.run_for(&device.clock, 6000);
    found.get()
}

#[test]
fn a_held_t5577_blank_takes_the_card_and_is_read_back() {
    let card = a_card();
    let image = card.t5577().expect("it is a T5577");
    let gaps: Vec<Pulse> = image.write(None, None).expect("it fits").collect();
    let read = written_and_read(T5577::blank(), Demodulation::Ask, gaps).expect("the blank was read back");
    assert_eq!((read.protocol(), read.data()), (Protocol::Em4100, card.data()));
}

/// These two chips say where their code starts, with a mark that is no bits.
#[test]
fn a_card_with_a_mark_is_written_and_read_back_and_says_that_it_is_open() {
    let cards = [
        Facts::Noralsy(Noralsy { digits: 0x123_4567, year: 0x23 }),
        Facts::InstaFob(InstaFob { mark: InstaFob::MARK, number: 0x1234_5678 }),
    ];
    for card in cards.iter().map(|facts| Card::of(facts).expect("a valid card")) {
        let protocol = card.protocol();
        let image = card.t5577().expect("it is a T5577");
        let gaps: Vec<Pulse> = image.write(None, None).expect("it fits").collect();
        let read = written_and_read(T5577::blank(), Demodulation::Ask, gaps).expect("the blank was read back");
        assert_eq!((read.protocol(), read.data()), (protocol, card.data()));

        let mut blocks = [0; 8];
        blocks[..image.blocks().len()].copy_from_slice(image.blocks());
        let open = || t5577::Open::new(&card).expect("a T5577");
        assert!(answers_direct_read(T5577::new(blocks), open(), t5577::ask().collect()), "{protocol:?}");
        let locked = T5577::new(blocks).with_password(0x5124_3648);
        assert!(!answers_direct_read(locked, open(), t5577::ask().collect()), "{protocol:?}");
    }
}

#[test]
fn a_held_em4305_blank_takes_the_card_and_is_read_back() {
    let card = a_card();
    let image = card.em4305().expect("the chip sends it");
    let gaps: Vec<Pulse> = image.write(None).collect();
    let read = written_and_read(Em4305::blank(), Demodulation::Ask, gaps).expect("the blank was read back");
    assert_eq!((read.protocol(), read.data()), (Protocol::Em4100, card.data()));
}

/// Drives a T5577 question against a held chip, and says whether it answered the direct read: the proof that it has no
/// password.
fn answers_direct_read(chip: T5577, open: t5577::Open, gaps: Vec<Pulse>) -> bool {
    let device = Device::new();
    device.coil.hold(chip);
    let answered = Rc::new(Cell::new(false));
    let mut tasks = Tasks::new();
    let coil = device.coil.clone();
    let ours = answered.clone();
    tasks.add(async move {
        let mut coil = coil;
        let permit = Yes;
        let mut open = open;
        let mut blanking = Blanking::new(&mut coil, &permit, Demodulation::Ask.field());
        blanking.write(&mut gaps.into_iter()).await.expect("not late");
        let mut into = [Pulse::low(0); 64];
        for _ in 0..200 {
            let Heard::Pulses(count) = blanking.hear(&mut into).await else { continue };
            if into[..count].iter().any(|pulse| open.feed(*pulse)) {
                ours.set(true);
                break;
            }
        }
    });
    tasks.run_for(&device.clock, 3000);
    answered.get()
}

#[test]
fn only_a_t5577_without_a_password_answers_the_direct_read() {
    let card = a_card();
    let open = || t5577::Open::new(&card).expect("a T5577");
    let ask: Vec<Pulse> = t5577::ask().collect();
    let image = card.t5577().expect("a T5577");
    let mut blocks = [0; 8];
    blocks[..image.blocks().len()].copy_from_slice(image.blocks());
    assert!(answers_direct_read(T5577::new(blocks), open(), ask.clone()), "an open chip answers");
    let locked = T5577::new(blocks).with_password(0x5124_3648);
    assert!(!answers_direct_read(locked, open(), ask), "a chip with a password does not");
}

#[test]
fn an_unlock_opens_a_locked_t5577_and_the_proof_sees_it() {
    let card = a_card();
    let image = card.t5577().expect("a T5577");
    let mut blocks = [0; 8];
    blocks[..image.blocks().len()].copy_from_slice(image.blocks());
    let password = 0x5124_3648;
    let locked = T5577::new(blocks).with_password(password);
    // The wrong password leaves it shut; the right one opens it, and the direct read that follows is answered.
    let gaps = |p: u32| t5577::unlock(p).chain(t5577::ask()).collect::<Vec<_>>();
    assert!(!answers_direct_read(locked.clone(), t5577::Open::unlocked(), gaps(0x1111_1111)), "the wrong one fails");
    assert!(answers_direct_read(locked, t5577::Open::unlocked(), gaps(password)), "the right one opens it");
}

#[test]
fn an_em4305_says_whether_it_wants_a_password_to_be_written() {
    // A blank that sends the way an EM4100 does, so its answer is read as that card would be.
    let card = a_card();
    let config = card.em4305().expect("the chip sends it");
    let plain: [u32; 16] = base_words(&config);
    let open = || em4305::Answer::new(&card).expect("the chip sends it");
    let ask = || em4305::ask().collect::<Vec<_>>();
    assert_eq!(em4305_locked(Em4305::new(plain), open(), ask()), Some(false), "an open chip says no");
    let locked = Em4305::new(plain).lock_with(0x0102_0304);
    assert_eq!(em4305_locked(locked, open(), ask()), Some(true), "a write-login chip says yes");
}

/// The sixteen words of an EM4305 that sends the way `image` describes, with the card in words 5 on.
fn base_words(image: &em4305::Image) -> [u32; 16] {
    let mut words = [0; 16];
    for (at, word) in image.words() {
        words[usize::from(at)] = word;
    }
    words
}

/// Asks an EM4305 and says what its configuration word tells about writing, or None if it did not answer.
fn em4305_locked(chip: Em4305, answer: em4305::Answer, gaps: Vec<Pulse>) -> Option<bool> {
    let device = Device::new();
    device.coil.hold(chip);
    let said = Rc::new(Cell::new(None));
    let mut tasks = Tasks::new();
    let coil = device.coil.clone();
    let ours = said.clone();
    tasks.add(async move {
        let mut coil = coil;
        let permit = Yes;
        let mut answer = answer;
        let mut blanking = Blanking::new(&mut coil, &permit, Demodulation::Ask.field());
        blanking.write(&mut gaps.into_iter()).await.expect("not late");
        let mut into = [Pulse::low(0); 64];
        for _ in 0..200 {
            let Heard::Pulses(count) = blanking.hear(&mut into).await else { continue };
            if let Some(locked) = into[..count].iter().find_map(|pulse| answer.feed(*pulse)) {
                ours.set(Some(locked));
                break;
            }
        }
    });
    tasks.run_for(&device.clock, 3000);
    said.get()
}

#[test]
fn a_write_that_cannot_keep_up_is_late() {
    let device = Device::new();
    let card = a_card();
    let image = card.t5577().expect("it can be a T5577");
    device.coil.be_late_after(5);
    let coil = device.coil.clone();

    run(async {
        let permit = Yes;
        let mut coil = coil;
        let mut blanking = Blanking::new(&mut coil, &permit, Demodulation::Ask.field());
        let mut write = image.write(None, None).expect("it fits");
        assert_eq!(blanking.write(&mut write).await, Err(Late));
    });
}
