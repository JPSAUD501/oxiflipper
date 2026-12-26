// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_edges::{Entry, Is, PER_MICRO, Row};
use oxiflipper_signal::Pulse;

const HIGH: u32 = 1;
const LOW: u32 = 1 << 16;

fn bytes(pulses: &[Pulse]) -> Vec<u8> {
    pulses.iter().flat_map(|pulse| Row::bytes_of(*pulse)).collect()
}

fn micros(entry: Entry) -> (u32, u64) {
    (entry.pin, (u64::from(entry.time) + 1) / u64::from(PER_MICRO))
}

#[test]
fn a_row_goes_out_as_often_as_it_should() {
    let data = bytes(&[Pulse::high(3), Pulse::low(0), Pulse::low(7)]);
    let twice: Vec<_> = Row::new(&data, Is::Pulses, HIGH, LOW, Some(1)).map(micros).collect();
    assert_eq!(twice, [(HIGH, 3), (LOW, 7), (HIGH, 3), (LOW, 7)]);
    assert_eq!(Row::new(&data, Is::Pulses, HIGH, LOW, None).take(1_000).count(), 1_000);
    // It runs in an interrupt, and has to come back from one that takes no time.
    assert_eq!(Row::new(bytes(&[Pulse::high(0)]), Is::Pulses, HIGH, LOW, None).count(), 0);
}

#[test]
fn a_pulse_can_be_longer_than_the_timer_counts() {
    let long = Pulse::high(Pulse::LONGEST);
    let row: Vec<_> = Row::new(bytes(&[long]), Is::Pulses, HIGH, LOW, Some(0)).collect();
    let beats: u64 = row.iter().map(|entry| u64::from(entry.time) + 1).sum();
    assert_eq!(beats, u64::from(Pulse::LONGEST) * u64::from(PER_MICRO));
    assert!(row.iter().all(|entry| entry.pin == HIGH && entry.time > 1_000));
}

#[test]
fn the_highest_bit_goes_first() {
    let lamps = Is::bits([350, 900], [900, 350]).expect("long enough");
    let row: Vec<_> = Row::new([0b1000_0000_u8], lamps, HIGH, LOW, Some(0)).collect();
    assert_eq!(row.len(), 16);
    let (one, zero) = ((row[0].time + 1, row[1].time + 1), (row[2].time + 1, row[3].time + 1));
    assert_eq!((one, zero), ((58, 22), (22, 58)));
    assert_eq!(Is::bits([100, 900], [900, 350]), None);
}
