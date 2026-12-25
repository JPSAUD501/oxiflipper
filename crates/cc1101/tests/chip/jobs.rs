// SPDX-License-Identifier: GPL-3.0-only

//! What a job leaves behind, however it ends.

use std::pin::pin;

use oxiflipper_cc1101::{
    Band, Direct, Frequency, Identity, LONGEST_PACKET, Payload, Place, Preset, Problem, Range, Refusal, Register,
    Registers, Rules, Trouble,
};

use crate::pretend::{Bench, Fault, RESET, poll, run};

const PLACES: [&str; 3] = ["inside", "module", "amplifier"];
const EUROPE: Rules<'static> = Rules { range: Range::Usual, place: Place::sold(1) };

fn at(hertz: u32) -> Frequency {
    Frequency::new(hertz).expect("the chip has it")
}

/// Runs a job for longer and longer, and drops it there.
fn drop_everywhere(job: impl AsyncFn(&Bench, &str)) {
    for place in PLACES {
        for times in 0.. {
            let bench = Bench::new(None);
            bench.radio(place).rest().expect("it is there");
            let done = poll(job(&bench, place), times);
            bench.chip().assert_rest();
            if done.is_some() {
                assert!(times > 10, "it gives way often enough to be dropped");
                break;
            }
        }
    }
}

#[test]
fn a_signal_that_is_dropped_anywhere_leaves_the_chip_at_rest() {
    drop_everywhere(async |bench, place| {
        let mut radio = bench.radio(place);
        radio.check(&mut bench.clone()).await.expect("it is there");
        let mut tuned = radio.tune(&Preset::AM650, at(433_920_000)).await.expect("it tunes");
        drop(tuned.receive().await.expect("it listens"));
        let mut tuned = tuned.retune(at(868_350_000)).await.expect("it tunes");
        drop(tuned.send(&EUROPE).await.expect("it sends"));
        drop(tuned.receive().await.expect("it listens"));
    });
}

#[test]
fn a_packet_that_is_dropped_anywhere_leaves_the_chip_at_rest() {
    drop_everywhere(async |bench, place| {
        let mut radio = bench.radio(place);
        let mut tuned = radio.tune(&Preset::GFSK, at(433_920_000)).await.expect("it tunes");
        tuned.send(&EUROPE, Payload::new(b"Open").expect("it fits")).await.expect("it goes out");
        let mut receiving = tuned.receive().await.expect("it listens");
        bench.chip().hear(b"Opened", 0, 0x80);
        receiving.next(&mut [0; LONGEST_PACKET]).await.expect("it came");
    });
}

#[test]
fn nothing_goes_on_the_air_where_it_may_not() {
    let nowhere = Rules { place: Place::Unknown, ..EUROPE };
    for (rules, hertz, refusal) in [
        (nowhere, 433_920_000, Refusal::UnknownPlace),
        (EUROPE, 315_000_000, Refusal::OutsideBands),
        (EUROPE, 380_000_000, Refusal::OutsideUsualRange),
    ] {
        let bench = Bench::new(None);
        let mut radio = bench.radio("inside");
        let refused = Err(Trouble::Refused(refusal));
        run(async {
            let mut tuned = radio.tune(&Preset::AM650, at(hertz)).await.expect("it tunes");
            assert_eq!(tuned.send(&rules).await.map(drop), refused);
        });
        run(async {
            let mut tuned = radio.tune(&Preset::GFSK, at(hertz)).await.expect("it tunes");
            assert_eq!(tuned.send(&rules, Payload::new(&[1]).expect("it fits")).await, refused);
        });
        assert!(bench.chip().air.is_empty());
    }
}

/// The offset of MSK is 55.5 kHz, and a channel is 199.951 kHz wide after a reset.
#[test]
fn a_preset_does_not_move_the_signal_out_of_a_band() {
    let bands = [Band { from: 433_000_000, to: 434_000_000, power: 12, duty: 50 }];
    let rules = Rules { range: Range::Usual, place: Place::Bands(&bands) };
    let outside = Err(Trouble::Refused(Refusal::OutsideBands));
    let bench = Bench::new(None);
    let mut radio = bench.radio("inside");
    let channel_two = [0x08, 0x32, 0x0A, 2, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0];
    let channel_two = Preset::read(&channel_two).expect("it can be used");
    for (hertz, allowed) in [
        // The chip is really a few hertz below it, as it is in upstream.
        (433_000_000, Ok(())),
        (433_600_000, Ok(())),
        (433_600_200, outside),
        // Where the signal goes is allowed, and where the person asked for is not.
        (432_900_000, outside),
    ] {
        run(async {
            let mut tuned = radio.tune(&channel_two, at(hertz)).await.expect("it tunes");
            assert_eq!(tuned.send(&rules).await.map(drop), allowed, "{hertz} Hz");
        });
    }
    for (hertz, allowed) in [(433_944_000, Ok(())), (433_945_000, outside)] {
        run(async {
            let mut tuned = radio.tune(&Preset::MSK, at(hertz)).await.expect("it tunes");
            assert_eq!(tuned.send(&rules, Payload::new(&[1]).expect("it fits")).await, allowed, "{hertz} Hz");
        });
    }
    // Every one of ours may be sent from the very start of a band.
    run(async {
        let mut tuned = radio.tune(&Preset::FM476, at(433_000_000)).await.expect("it tunes");
        assert_eq!(tuned.send(&rules).await.map(drop), Ok(()));
    });
}

#[test]
fn packets_come_in_whole_or_not_at_all() {
    let longest = [7; LONGEST_PACKET];
    let bench = Bench::new(None);
    let mut radio = bench.radio("inside");
    run(async {
        let mut tuned = radio.tune(&Preset::GFSK, at(433_920_000)).await.expect("it tunes");
        let mut receiving = tuned.receive().await.expect("it listens");
        let mut buffer = [0; LONGEST_PACKET];
        for (payload, quality) in [(&b"Hi"[..], 5), (&longest, 127), (b"There", 0)] {
            // An empty one means nothing, one that is too long is not for us, and one with a wrong checksum is damaged.
            bench.chip().hear(&[], 0, 0x80);
            assert!(poll(receiving.next(&mut buffer), 5).is_none());
            bench.chip().hear(&[0; LONGEST_PACKET + 1], 0, 0x80);
            assert!(poll(receiving.next(&mut buffer), 5).is_none());

            bench.chip().hear(payload, 0xD8, quality);
            assert!(poll(receiving.next(&mut buffer), 5).is_none());

            bench.chip().hear(payload, 0xD8, quality | 0x80);
            let received = receiving.next(&mut buffer).await.expect("it came");
            assert_eq!(&buffer[..received.length], payload);
            assert_eq!(received.quality, quality);
            assert_eq!(received.strength.dbm(), -94);
        }
    });
}

#[test]
fn what_an_earlier_job_left_in_the_chip_is_not_a_packet() {
    let bench = Bench::new(None);
    let mut radio = bench.radio("inside");
    let mut buffer = [0; LONGEST_PACKET];
    run(async {
        let mut tuned = radio.tune(&Preset::GFSK, at(433_920_000)).await.expect("it tunes");
        let receiving = tuned.receive().await.expect("it listens");
        bench.chip().hear(b"Old", 0, 0x80);
        drop(receiving);
        let mut receiving = tuned.receive().await.expect("it listens");
        bench.chip().hear(b"Newer", 0, 0x80);
        assert_eq!(receiving.next(&mut buffer).await.expect("it came").length, 5);
        for garbage in [&[9, 1, 2, 3, 0, 0x80][..], &[7; 64]] {
            bench.chip().garble(garbage);
            assert!(poll(receiving.next(&mut buffer), 5).is_none());
        }
        bench.chip().hear(b"Newest", 0, 0x80);
        assert_eq!(receiving.next(&mut buffer).await.expect("it came").length, 6);
        drop(receiving);

        let [dropped, whole] = [&b"Dropped"[..], b"Whole"].map(|bytes| Payload::new(bytes).expect("it fits"));
        assert!(poll(tuned.send(&EUROPE, dropped), 1).is_none());
        assert_eq!(tuned.send(&EUROPE, whole).await, Ok(()));
    });
    assert_eq!(bench.chip().sent, [b"\x05Whole"]);
}

/// Another job may have the processor for as long as a frame takes, and a packet can be over before anybody looks.
#[test]
fn a_packet_is_gone_when_send_says_so_however_late_it_looks() {
    let longest = [7; LONGEST_PACKET];
    for (late, interrupted) in [(0, 0), (2_000, 0), (5_000, 0), (15_000, 0), (33_000, 0), (0, 150), (0, 400)] {
        for preset in [Preset::GFSK, Preset::MSK] {
            for length in [1, 5, 20, LONGEST_PACKET] {
                for (fault, sent, packets) in [(None, Ok(()), 1), (Some(Fault::Mute), Err(Trouble::Stuck), 0)] {
                    let bench = Bench::new(fault);
                    bench.chip().late = late;
                    bench.chip().interrupted = interrupted;
                    let mut radio = bench.radio("inside");
                    let mut tuned = run(radio.tune(&preset, at(433_920_000))).expect("it tunes");
                    let payload = Payload::new(&longest[..length]).expect("it fits");
                    assert_eq!(
                        run(tuned.send(&EUROPE, payload)),
                        sent,
                        "{length} bytes, {late} and {interrupted} us late"
                    );
                    assert_eq!(bench.chip().sent.len(), packets, "{length} bytes, {late} and {interrupted} us late");
                }
            }
        }
    }
}

#[test]
fn a_packet_that_came_before_the_first_look_is_not_lost() {
    let bench = Bench::new(None);
    let mut radio = bench.radio("inside");
    let mut tuned = run(radio.tune(&Preset::GFSK, at(433_920_000))).expect("it tunes");
    let mut receiving = pin!(tuned.receive());
    assert!(poll(receiving.as_mut(), 1).is_none());
    bench.chip().hear(b"Early", 0, 0x80);
    let mut receiving = run(receiving).expect("it listened");
    let mut buffer = [0; LONGEST_PACKET];
    assert_eq!(run(receiving.next(&mut buffer)).expect("it came").length, 5);
    assert!(buffer.starts_with(b"Early"));
}

#[test]
fn a_check_says_what_is_wrong() {
    let check = |fault| {
        let bench = Bench::new(fault);
        run(bench.radio("module").check(&mut bench.clone()))
    };
    assert_eq!(check(None), Ok(Identity { part: 0, version: 20 }));
    assert_eq!(check(Some(Fault::Absent)), Err(Trouble::Absent));
    assert_eq!(check(Some(Fault::Shorted)), Err(Trouble::Absent));
    assert_eq!(check(Some(Fault::DataWire)), Err(Trouble::DataPin));
}

#[test]
fn a_frequency_that_the_chip_cannot_hold_is_not_used() {
    let bench = Bench::new(Some(Fault::NoLock));
    let tuned = run(bench.radio("inside").tune(&Preset::AM650, at(281_000_000))).map(drop);
    assert_eq!(tuned, Err(Trouble::NoLock));
    bench.chip().assert_rest();

    // The chip calibrates again on its way to a signal, and that can fail too.
    let bench = Bench::new(None);
    let mut radio = bench.radio("inside");
    run(async {
        let mut tuned = radio.tune(&Preset::AM650, at(433_920_000)).await.expect("it tunes");
        bench.chip().fault = Some(Fault::NoLock);
        assert_eq!(tuned.receive().await.map(drop), Err(Trouble::NoLock));
        bench.chip().fault = None;
        let mut tuned = tuned.retune(at(433_920_000)).await.expect("it tunes");
        bench.chip().fault = Some(Fault::NoLock);
        assert_eq!(tuned.send(&EUROPE).await.map(drop), Err(Trouble::NoLock));
    });
    bench.chip().fault = None;
    run(async {
        let mut tuned = radio.tune(&Preset::GFSK, at(433_920_000)).await.expect("it tunes");
        let mut receiving = tuned.receive().await.expect("it listens");
        bench.chip().hear(b"Last", 0, 0x80);
        bench.chip().fault = Some(Fault::NoLock);
        let mut buffer = [0; LONGEST_PACKET];
        assert_eq!(receiving.next(&mut buffer).await.expect("it came").length, 4);
        assert_eq!(receiving.next(&mut buffer).await, Err(Trouble::NoLock));
    });
}

/// The person pulls a module out while it waits, and puts it back. It answers, and is tuned to 800 MHz.
#[test]
fn a_module_that_lost_its_power_does_not_send() {
    let bench = Bench::new(None);
    let mut radio = bench.radio("module");
    run(async {
        let mut tuned = radio.tune(&Preset::AM650, at(433_920_000)).await.expect("it tunes");
        bench.chip().lose_power();
        assert_eq!(tuned.send(&EUROPE).await.map(drop), Err(Trouble::Absent));
    });
    assert!(bench.chip().air.is_empty());
    bench.chip().assert_rest();

    // The same, while a packet goes out.
    run(async {
        let mut tuned = radio.tune(&Preset::GFSK, at(433_920_000)).await.expect("it tunes");
        let mut sending = pin!(tuned.send(&EUROPE, Payload::new(&[7; LONGEST_PACKET]).expect("it fits")));
        assert!(poll(sending.as_mut(), 20).is_none());
        bench.chip().lose_power();
        assert_eq!(sending.await, Err(Trouble::Absent));
    });
}

#[test]
fn a_module_that_lost_its_power_does_not_go_on_as_if_nothing_was() {
    let bench = Bench::new(None);
    let mut radio = bench.radio("module");
    run(async {
        let mut tuned = radio.tune(&Preset::GFSK, at(433_920_000)).await.expect("it tunes");
        let mut receiving = tuned.receive().await.expect("it listens");
        bench.chip().lose_power();
        assert_eq!(receiving.next(&mut [0; LONGEST_PACKET]).await, Err(Trouble::Absent));
    });
    run(async {
        let mut tuned = radio.tune(&Preset::AM650, at(433_920_000)).await.expect("it tunes");
        let mut receiving = tuned.receive().await.expect("it listens");
        assert_eq!(receiving.confirm(), Ok(()));
        bench.chip().lose_power();
        assert_eq!(receiving.confirm(), Err(Trouble::Absent));
    });
    run(async {
        let mut tuned = radio.tune(&Preset::AM650, at(433_920_000)).await.expect("it tunes");
        let mut sending = tuned.send(&EUROPE).await.expect("it sends");
        assert_eq!(sending.confirm(), Ok(()));
        bench.chip().lose_power();
        assert_eq!(sending.confirm(), Err(Trouble::Absent));
    });
}

#[test]
fn a_chip_that_does_not_stop_is_reset() {
    let bench = Bench::new(None);
    let mut radio = bench.radio("amplifier");
    run(async {
        let mut tuned = radio.tune(&Preset::AM650, at(433_920_000)).await.expect("it tunes");
        let sending = tuned.send(&EUROPE).await.expect("it sends");
        bench.chip().fault = Some(Fault::Stubborn);
        drop(sending);
        assert_eq!(tuned.receive().await.map(drop), Err(Trouble::Stuck));
    });
    bench.chip().assert_rest();
}

#[test]
fn a_chip_that_does_not_start_is_not_waited_for() {
    let bench = Bench::new(Some(Fault::Mute));
    let mut radio = bench.radio("inside");
    run(async {
        let mut tuned = radio.tune(&Preset::AM650, at(433_920_000)).await.expect("it tunes");
        assert_eq!(tuned.receive().await.map(drop), Err(Trouble::Stuck));
        assert_eq!(tuned.send(&EUROPE).await.map(drop), Err(Trouble::Stuck));
    });
}

/// Ours is written as numbers, and the one of the pretend chip field by field.
#[test]
fn a_reset_leaves_what_the_data_sheet_says() {
    for (address, value) in (0..).zip(RESET) {
        let register = Register::at(address).expect("there is a setting");
        assert_eq!(Registers::RESET.get(register), value, "{register:?}");
    }
}

#[test]
fn a_preset_from_a_file_only_sets_what_is_a_setting() {
    let end = [0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0];
    let read = |settings: &[u8]| Preset::<Direct>::read(&[settings, &end].concat()).map(drop);
    assert_eq!(read(&[0x08, 0x32]), Ok(()));
    // The order to send, in the place of an address.
    assert_eq!(read(&[0x35, 0x00]), Err(Problem::Address(0x35)));
    assert_eq!(read(&[0x08, 0x05]), Err(Problem::Packets));
    assert_eq!(Preset::read(&[0x08, 0x32, 0, 0, 0x6F, 0, 0, 0, 0, 0, 0, 0]), Err(Problem::Power(0x6F)));
    for length in 0..2 + end.len() {
        assert_eq!(Preset::read(&[&[0x08, 0x32][..], &end].concat()[..length]), Err(Problem::Short), "{length}");
    }
}
