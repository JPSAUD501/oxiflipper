// SPDX-License-Identifier: GPL-3.0-only

//! The pretend coil, over the port that a driver will follow: a card is read, a blank is written and read back, and the
//! device is a card for a reader. The cards are real ones of `oxiflipper-rfid`, so a write that carries the wrong gaps
//! fails here.

use oxiflipper_ports::{self as ports, Blanking, Heard, Late, Loading, Reading};
use oxiflipper_pretend::{Device, Tasks, Write, run};
use oxiflipper_rfid::{Card, Demodulation, Protocol, Reader};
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
        loading.load(&mut card.encoder()).await.expect("it keeps up");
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
