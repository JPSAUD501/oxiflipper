// SPDX-License-Identifier: GPL-3.0-only

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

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
    let late: Vec<_> = Row::new(&data, Is::Pulses, HIGH, LOW, Some(1)).from(2).map(micros).collect();
    assert_eq!(late, twice[1..]);
    assert_eq!(Row::new(&data, Is::Pulses, HIGH, LOW, None).take(1_000).count(), 1_000);
    // It runs in an interrupt, and has to come back from one that takes no time.
    assert_eq!(Row::new(bytes(&[Pulse::high(0)]), Is::Pulses, HIGH, LOW, None).count(), 0);
}

#[test]
fn many_at_once_are_the_same_as_one_by_one() {
    let odd = bytes(&[Pulse::high(3), Pulse::low(0), Pulse::high(Pulse::LONGEST), Pulse::low(7), Pulse::low(2)]);
    let halves = Is::bits([0, 1_000], [900, 350]).expect("long enough");
    let lamps = Is::bits([350, 900], [900, 350]).expect("long enough");
    for (data, is, more) in [(&odd, Is::Pulses, Some(20)), (&odd, lamps, Some(0)), (&odd, halves, Some(2))] {
        let row = || Row::new(data, is, HIGH, LOW, more);
        let mut quick = row();
        let mut all = Vec::new();
        for most in (0..9).cycle() {
            let (times, pins) = ([const { AtomicU32::new(0) }; 9], [const { AtomicU32::new(0) }; 9]);
            let count = quick.many(&times[..most], &pins[..most]);
            let both = times.iter().zip(&pins).take(count);
            all.extend(both.map(|(time, pin)| Entry { time: time.load(Relaxed), pin: pin.load(Relaxed) }));
            match quick.next() {
                Some(entry) => all.push(entry),
                None => break,
            }
        }
        assert!(all.into_iter().eq(row()));
    }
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
