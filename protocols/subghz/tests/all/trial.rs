// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};
use oxiflipper_subghz::{TrialCounter, TrialSignal};

const KEY: u32 = 0xAA_BBCC;

fn count(pulses: impl IntoIterator<Item = Pulse>) -> u32 {
    let mut counter = TrialCounter::new(KEY);
    // The rest of something else.
    counter.feed(Pulse::high(200));
    counter.feed(Pulse::low(20_000));
    pulses.into_iter().for_each(|pulse| counter.feed(pulse));
    counter.silence();
    counter.count()
}

/// How long a wire that these drive is high and low, one after the other.
fn on_the_wire(pulses: impl IntoIterator<Item = Pulse>) -> Vec<Pulse> {
    let mut wire: Vec<Pulse> = Vec::new();
    for pulse in pulses {
        match wire.last_mut() {
            Some(last) if last.level() == pulse.level() => {
                *last = Pulse::new(pulse.level(), last.length() + pulse.length())
            }
            _ => wire.push(pulse),
        }
    }
    wire
}

#[test]
fn one_radio_counts_what_the_other_sent() {
    let signal = TrialSignal::packets(KEY, 12, 433_920_000).expect("a code of Princeton");
    let mut sent = signal;
    assert_eq!(count(on_the_wire(sent.by_ref())), 12);
    assert_eq!(sent.sent(), 12);
    // A receiver makes what is high longer, and what is low shorter.
    let received = on_the_wire(signal).into_iter().map(|pulse| match pulse.level() {
        Level::High => Pulse::high(pulse.length() + 80),
        Level::Low => Pulse::low(pulse.length() - 80),
    });
    assert_eq!(count(received), 12);
    let other = TrialSignal::packets(KEY + 1, 12, 433_920_000).expect("a code of Princeton");
    assert_eq!(count(on_the_wire(other)), 0);
}

#[test]
fn a_packet_that_lost_a_piece_does_not_count() {
    let signal = TrialSignal::packets(KEY, 3, 433_920_000).expect("a code of Princeton");
    let mut wire = on_the_wire(signal);
    // Two pulses of the one in the middle.
    wire.drain(60..62);
    assert_eq!(count(wire), 2);
}

/// Where the bands allow a tenth of the time, and where they allow a hundredth.
#[test]
fn packets_leave_room_for_the_others() {
    for (hertz, most) in [(433_920_000, 100), (868_350_000, 10)] {
        let signal = TrialSignal::packets(KEY, 100, hertz).expect("a code of Princeton");
        let (mut high, mut all) = (0_u64, 0_u64);
        for pulse in signal {
            all += u64::from(pulse.length());
            high += u64::from(if pulse.level() == Level::High { pulse.length() } else { 0 });
        }
        assert!(high * 1000 / all <= most, "{high} of {all} us at {hertz} Hz");
    }
}
