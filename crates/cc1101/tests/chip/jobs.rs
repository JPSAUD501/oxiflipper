// SPDX-License-Identifier: GPL-3.0-only

//! What a job leaves behind, however it ends.

use oxiflipper_cc1101::{
    Airtime, Band, Direct, Failed, Frequency, Identity, LONGEST_PACKET, Payload, Place, Preset, Problem, Radio, Range,
    Refusal, Region, Register, Registers, Rules, Trouble,
};

use crate::pretend::{Bench, Fault, RESET, give_way, poll, run};

const PLACES: [&str; 3] = ["inside", "module", "amplifier"];

fn europe() -> Rules<'static> {
    const EUROPE: &Region = &Region::EUROPE;
    Rules { range: Range::Usual, place: Place::of(Some(EUROPE)) }
}

fn at(hertz: u32) -> Frequency {
    Frequency::new(hertz).expect("the chip has it")
}

fn payload(bytes: &[u8]) -> Payload<'_> {
    Payload::new(bytes).expect("it fits")
}

/// Of a device that sent nothing yet, and for which no time goes by.
fn unused() -> Airtime {
    Airtime::new(|| 0)
}

/// Why it did not work, and the chip for the next one.
fn failed<T>(step: Result<T, Failed<Bench>>) -> (Trouble, Radio<Bench>) {
    match step {
        Ok(_) => panic!("it worked"),
        Err(Failed { trouble, radio }) => (trouble, radio),
    }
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
                assert!(times > 5, "it gives way often enough to be dropped");
                break;
            }
        }
    }
}

#[test]
fn a_signal_that_is_dropped_anywhere_leaves_the_chip_at_rest() {
    drop_everywhere(async |bench, place| {
        let airtime = unused();
        let mut radio = bench.radio(place);
        radio.check(&mut bench.clone()).expect("it is there");
        bench.chip().assert_rest();
        let tuned = radio.tune(&Preset::AM650, at(433_920_000)).expect("it tunes");
        give_way().await;
        let receiving = tuned.receive().expect("it listens");
        give_way().await;
        let tuned = receiving.stop().expect("it stops");
        give_way().await;
        let tuned = tuned.retune(at(868_350_000)).expect("it tunes");
        give_way().await;
        let sending = tuned.send(&europe(), &airtime).expect("it sends");
        give_way().await;
        let tuned = sending.stop().expect("it stops");
        give_way().await;
        let radio = tuned.receive().expect("it listens").off();
        bench.chip().assert_rest();
        give_way().await;
        drop(radio);
    });
}

#[test]
fn a_packet_that_is_dropped_anywhere_leaves_the_chip_at_rest() {
    drop_everywhere(async |bench, place| {
        let airtime = unused();
        let tuned = bench.radio(place).tune(&Preset::GFSK, at(433_920_000)).expect("it tunes");
        let mut sending = tuned.send(&europe(), &airtime, payload(b"Open")).expect("it goes out");
        sending.gone().await.expect("it is gone");
        let mut receiving = sending.stop().expect("it stops").receive().expect("it listens");
        bench.chip().hear(b"Opened", 0, 0x80);
        receiving.next(&mut [0; LONGEST_PACKET]).await.expect("it came");
    });
}

#[test]
fn nothing_goes_on_the_air_where_it_may_not() {
    let nowhere = Rules { place: Place::Unknown, ..europe() };
    for (rules, hertz, refusal) in [
        (nowhere, 433_920_000, Refusal::UnknownPlace),
        (europe(), 315_000_000, Refusal::OutsideBands),
        (europe(), 380_000_000, Refusal::OutsideUsualRange),
    ] {
        let (bench, airtime) = (Bench::new(None), unused());
        let tuned = bench.radio("inside").tune(&Preset::AM650, at(hertz)).expect("it tunes");
        let (trouble, radio) = failed(tuned.send(&rules, &airtime));
        assert_eq!(trouble, Trouble::Refused(refusal));
        let tuned = radio.tune(&Preset::GFSK, at(hertz)).expect("it tunes");
        assert_eq!(failed(tuned.send(&rules, &airtime, payload(&[1]))).0, Trouble::Refused(refusal));
        assert!(bench.chip().air.is_empty());
        bench.chip().assert_rest();
    }
}

/// The offset of MSK is 55.5 kHz, and a channel is 199.951 kHz wide after a reset.
#[test]
fn a_preset_does_not_move_the_signal_out_of_a_band() {
    let bands = [Band { from: 433_000_000, to: 434_000_000, power: 12, duty: 50 }];
    let rules = Rules { range: Range::Usual, place: Place::Bands(&bands) };
    let outside = Some(Trouble::Refused(Refusal::OutsideBands));
    let (bench, airtime) = (Bench::new(None), unused());
    let tuned = |preset: &Preset<Direct>, hertz| bench.radio("inside").tune(preset, at(hertz)).expect("it tunes");
    let trouble = |preset, hertz| tuned(preset, hertz).send(&rules, &airtime).err().map(|failed| failed.trouble);
    let channel_two = [0x08, 0x32, 0x0A, 2, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0];
    let channel_two = Preset::<Direct>::read(&channel_two).expect("it can be used");
    for (hertz, expected) in [
        // The chip is really a few hertz below it, as it is in upstream.
        (433_000_000, None),
        (433_600_000, None),
        (433_600_200, outside),
        // Where the signal goes is allowed, and where the person asked for is not.
        (432_900_000, outside),
    ] {
        assert_eq!(trouble(&channel_two, hertz), expected, "{hertz} Hz");
    }
    for (hertz, expected) in [(433_944_000, None), (433_945_000, outside)] {
        let tuned = bench.radio("inside").tune(&Preset::MSK, at(hertz)).expect("it tunes");
        let sent = tuned.send(&rules, &airtime, payload(&[1]));
        assert_eq!(sent.err().map(|failed| failed.trouble), expected, "{hertz} Hz");
    }
    // Every one of ours may be sent from the very start of a band.
    assert_eq!(trouble(&Preset::FM476, 433_000_000), None);
}

#[test]
fn packets_come_in_whole_or_not_at_all() {
    let longest = [7; LONGEST_PACKET];
    let bench = Bench::new(None);
    let tuned = bench.radio("inside").tune(&Preset::GFSK, at(433_920_000)).expect("it tunes");
    let mut receiving = tuned.receive().expect("it listens");
    run(async {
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
    let (bench, airtime) = (Bench::new(None), unused());
    let tuned = bench.radio("inside").tune(&Preset::GFSK, at(433_920_000)).expect("it tunes");
    let mut buffer = [0; LONGEST_PACKET];
    let receiving = tuned.receive().expect("it listens");
    bench.chip().hear(b"Old", 0, 0x80);
    let mut receiving = receiving.stop().expect("it stops").receive().expect("it listens");
    bench.chip().hear(b"Newer", 0, 0x80);
    assert_eq!(run(receiving.next(&mut buffer)).expect("it came").length, 5);
    for garbage in [&[9, 1, 2, 3, 0, 0x80][..], &[7; 64]] {
        bench.chip().garble(garbage);
        assert!(poll(receiving.next(&mut buffer), 5).is_none());
    }
    bench.chip().hear(b"Newest", 0, 0x80);
    assert_eq!(run(receiving.next(&mut buffer)).expect("it came").length, 6);

    let tuned = receiving.stop().expect("it stops");
    let stopped = tuned.send(&europe(), &airtime, payload(b"Stopped")).expect("it leaves").stop().expect("it stops");
    let mut whole = stopped.send(&europe(), &airtime, payload(b"Whole")).expect("it leaves");
    assert_eq!(run(whole.gone()), Ok(()));
    assert_eq!(bench.chip().sent, [b"\x05Whole"]);
}

/// It is asked again and again whether a packet came, and one that does not listen would have none for ever.
#[test]
fn a_chip_that_stops_to_listen_says_so() {
    for (fault, trouble) in
        [(Fault::Mute, Trouble::Stuck), (Fault::Shorted, Trouble::Stuck), (Fault::Absent, Trouble::Absent)]
    {
        let bench = Bench::new(None);
        let tuned = bench.radio("inside").tune(&Preset::GFSK, at(433_920_000)).expect("it tunes");
        let mut receiving = tuned.receive().expect("it listens");
        let mut buffer = [0; LONGEST_PACKET];
        for is_whole in [0, 0x80] {
            bench.chip().hear(b"Last", 0, is_whole);
            assert_eq!(poll(receiving.next(&mut buffer), 5).is_some(), is_whole != 0);
        }
        bench.chip().hear(b"More", 0, 0);
        bench.chip().fault = Some(fault);
        assert_eq!(run(receiving.next(&mut buffer)), Err(trouble), "{fault:?}");
    }
}

/// Another job may have the processor for as long as a frame takes, and a packet can be over before anybody looks.
#[test]
fn a_packet_is_gone_when_send_says_so_however_late_it_looks() {
    let longest = [7; LONGEST_PACKET];
    for (late, interrupted) in [(0, 0), (2_000, 0), (5_000, 0), (15_000, 0), (33_000, 0), (0, 150), (0, 400)] {
        for preset in [Preset::GFSK, Preset::MSK] {
            for length in [1, 5, 20, LONGEST_PACKET] {
                for (fault, gone, packets) in [(None, Ok(()), 1), (Some(Fault::Mute), Err(Trouble::Stuck), 0)] {
                    let (bench, airtime) = (Bench::new(fault), unused());
                    bench.chip().late = late;
                    bench.chip().interrupted = interrupted;
                    let tuned = bench.radio("inside").tune(&preset, at(433_920_000)).expect("it tunes");
                    let mut sending = tuned.send(&europe(), &airtime, payload(&longest[..length])).expect("it leaves");
                    assert_eq!(run(sending.gone()), gone, "{length} bytes, {late} and {interrupted} us late");
                    assert_eq!(bench.chip().sent.len(), packets, "{length} bytes, {late} and {interrupted} us late");
                }
            }
        }
    }
}

#[test]
fn a_packet_that_came_before_the_first_look_is_not_lost() {
    let bench = Bench::new(None);
    let tuned = bench.radio("inside").tune(&Preset::GFSK, at(433_920_000)).expect("it tunes");
    bench.chip().coming = Some(b"Early");
    let mut receiving = tuned.receive().expect("it listened");
    let mut buffer = [0; LONGEST_PACKET];
    assert_eq!(run(receiving.next(&mut buffer)).expect("it came").length, 5);
    assert!(buffer.starts_with(b"Early"));
}

/// The second look of the frequency analyzer. A screen, a key and the light go on around it, so no step may hold the
/// processor for long.
#[test]
fn the_analyzer_finds_a_remote_in_31_hops_without_starting_over() {
    const HOPS: u32 = 31;
    let bench = Bench::new(None);
    // A remote at 433.94 MHz, weaker with each step of 397 Hz from there.
    bench.chip().around = |word| Some((-40 - (word.abs_diff(1093795) / 20) as i32).max(-128) as i8 as u8);
    let mut longest = 0;
    let mut timed = |bench: &Bench, since: u64| longest = longest.max(bench.chip().now - since);

    let first = at(433_920_000 - 300_000);
    let tuned = bench.radio("inside").tune(&Preset::SCAN_NARROW, first).expect("it tunes");
    timed(&bench, 0);
    let mut receiving = tuned.isolate().receive().expect("it listens");
    let mut loudest = None;
    for hop in 0..HOPS {
        let since = bench.chip().now;
        let tuned = receiving.stop().expect("it stops").retune(at(first.hertz() + hop * 20_000)).expect("it tunes");
        receiving = tuned.receive().expect("it listens");
        timed(&bench, since);
        bench.chip().wait(2_000);
        loudest = loudest.max(Some((receiving.strength().expect("it answers"), receiving.frequency())));
        assert!(!bench.chip().asleep && !bench.chip().switch, "it stays awake, and without the antenna");
    }
    assert_eq!(loudest.map(|(_, frequency)| frequency), Some(at(433_940_000)));
    assert!(longest < 2_500, "a step takes {longest} us");
    drop(receiving);
    bench.chip().assert_rest();
}

#[test]
fn a_check_says_what_is_wrong() {
    let check = |fault| {
        let bench = Bench::new(fault);
        let found = bench.radio("module").check(&mut bench.clone());
        assert!(bench.chip().now < 10_000, "it takes {} us", bench.chip().now);
        found
    };
    assert_eq!(check(None), Ok(Identity { part: 0, version: 20 }));
    assert_eq!(check(Some(Fault::Absent)), Err(Trouble::Absent));
    assert_eq!(check(Some(Fault::Shorted)), Err(Trouble::Stranger { written: 0x2C, read: 0 }));
    assert_eq!(check(Some(Fault::DataWire)), Err(Trouble::DataPin));
}

#[test]
fn a_frequency_that_the_chip_cannot_hold_is_not_used() {
    let (bench, airtime) = (Bench::new(Some(Fault::NoLock)), unused());
    let (trouble, radio) = failed(bench.radio("inside").tune(&Preset::AM650, at(281_000_000)));
    assert_eq!(trouble, Trouble::NoLock);
    bench.chip().assert_rest();

    // The chip calibrates again on its way to a signal, and that can fail too.
    bench.chip().fault = None;
    let tuned = radio.tune(&Preset::AM650, at(433_920_000)).expect("it tunes");
    bench.chip().fault = Some(Fault::NoLock);
    let (trouble, radio) = failed(tuned.receive());
    assert_eq!(trouble, Trouble::NoLock);
    bench.chip().fault = None;
    let tuned = radio.tune(&Preset::AM650, at(433_920_000)).expect("it tunes");
    bench.chip().fault = Some(Fault::NoLock);
    let (trouble, radio) = failed(tuned.send(&europe(), &airtime));
    assert_eq!(trouble, Trouble::NoLock);
    bench.chip().assert_rest();

    bench.chip().fault = None;
    let tuned = radio.tune(&Preset::GFSK, at(433_920_000)).expect("it tunes");
    let mut receiving = tuned.receive().expect("it listens");
    bench.chip().hear(b"Last", 0, 0x80);
    bench.chip().fault = Some(Fault::NoLock);
    let mut buffer = [0; LONGEST_PACKET];
    assert_eq!(run(receiving.next(&mut buffer)).expect("it came").length, 4);
    assert_eq!(run(receiving.next(&mut buffer)), Err(Trouble::NoLock));
}

/// The person pulls a module out while it waits, and puts it back. It answers, and is tuned to 800 MHz.
#[test]
fn a_module_that_lost_its_power_does_not_send() {
    let (bench, airtime) = (Bench::new(None), unused());
    let tuned = bench.radio("module").tune(&Preset::AM650, at(433_920_000)).expect("it tunes");
    bench.chip().lose_power();
    let (trouble, radio) = failed(tuned.send(&europe(), &airtime));
    assert_eq!(trouble, Trouble::Absent);
    assert!(bench.chip().air.is_empty());
    bench.chip().assert_rest();

    // The same, while a packet goes out.
    let tuned = radio.tune(&Preset::GFSK, at(433_920_000)).expect("it tunes");
    let mut sending = tuned.send(&europe(), &airtime, payload(&[7; LONGEST_PACKET])).expect("it leaves");
    assert!(poll(sending.gone(), 20).is_none());
    bench.chip().lose_power();
    assert_eq!(run(sending.gone()), Err(Trouble::Absent));
}

#[test]
fn a_module_that_lost_its_power_does_not_go_on_as_if_nothing_was() {
    let (bench, airtime) = (Bench::new(None), unused());
    let tuned = bench.radio("module").tune(&Preset::GFSK, at(433_920_000)).expect("it tunes");
    let mut receiving = tuned.receive().expect("it listens");
    bench.chip().lose_power();
    assert_eq!(run(receiving.next(&mut [0; LONGEST_PACKET])), Err(Trouble::Absent));

    let mut receiving =
        receiving.off().tune(&Preset::AM650, at(433_920_000)).expect("it tunes").receive().expect("it does");
    assert_eq!(receiving.confirm(), Ok(()));
    bench.chip().lose_power();
    assert_eq!(receiving.confirm(), Err(Trouble::Absent));

    let tuned = receiving.off().tune(&Preset::AM650, at(433_920_000)).expect("it tunes");
    let mut sending = tuned.send(&europe(), &airtime).expect("it sends");
    assert_eq!(sending.confirm(), Ok(()));
    bench.chip().lose_power();
    assert_eq!(sending.confirm(), Err(Trouble::Absent));

    // It forgot the preset too, so another frequency alone would have it listen for something else.
    let tuned = sending.off().tune(&Preset::AM650, at(433_920_000)).expect("it tunes");
    bench.chip().lose_power();
    assert_eq!(failed(tuned.retune(at(434_420_000))).0, Trouble::Absent);
}

/// Also between a question to it and the answer, where the line says nothing but ones.
#[test]
fn a_module_that_is_pulled_out_at_any_moment_is_missed() {
    let mut buffer = [0; LONGEST_PACKET];
    for after in 0.. {
        let (bench, airtime) = (Bench::new(None), unused());
        let tuned = bench.radio("module").tune(&Preset::GFSK, at(433_920_000)).expect("it tunes");
        let mut receiving = tuned.receive().expect("it listens");
        assert!(poll(receiving.next(&mut buffer), 5).is_none());
        bench.chip().hear(b"Last", 0, 0x80);
        bench.chip().leaves_after = Some(after);
        let mut heard = poll(receiving.next(&mut buffer), 20);
        if matches!(heard, Some(Ok(_))) {
            heard = poll(receiving.next(&mut buffer), 20);
        }
        if heard.is_none() {
            assert!(after > 20, "{after} transfers were all");
            break;
        }
        assert_eq!(heard, Some(Err(Trouble::Absent)), "after {after} transfers");
        drop(receiving);

        bench.chip().fault = None;
        bench.chip().leaves_after = None;
        let tuned = bench.radio("module").tune(&Preset::AM650, at(433_920_000)).expect("it tunes");
        bench.chip().leaves_after = Some(after);
        let missed = match tuned.send(&europe(), &airtime) {
            Err(failed) => Some(failed.trouble),
            Ok(mut sending) => (0..=after).find_map(|_| sending.confirm().err()),
        };
        assert_eq!(missed, Some(Trouble::Absent), "while it sends, after {after} transfers");
    }
}

/// With an amplifier that went on for it, which is ours to turn off.
#[test]
fn a_module_that_is_pulled_out_while_it_sends_costs_little() {
    let (bench, airtime) = (Bench::new(None), unused());
    let tuned = bench.radio("amplifier").tune(&Preset::AM650, at(433_920_000)).expect("it tunes");
    let sending = tuned.send(&europe(), &airtime).expect("it sends");
    assert!(bench.chip().amplifier);
    bench.chip().fault = Some(Fault::Absent);
    let since = bench.chip().now;
    drop(sending);
    assert!(!bench.chip().amplifier);
    assert!(bench.chip().now - since <= 2_000);
}

#[test]
fn a_chip_that_does_not_stop_is_reset() {
    let (bench, airtime) = (Bench::new(None), unused());
    let tuned = bench.radio("amplifier").tune(&Preset::AM650, at(433_920_000)).expect("it tunes");
    let sending = tuned.send(&europe(), &airtime).expect("it sends");
    bench.chip().fault = Some(Fault::Stubborn);
    let since = bench.chip().now;
    assert_eq!(failed(sending.stop()).0, Trouble::Stuck);
    assert!(bench.chip().now - since < 3_000, "nobody waits for it twice");
    bench.chip().assert_rest();
}

#[test]
fn a_chip_that_does_not_start_is_not_waited_for() {
    let (bench, airtime) = (Bench::new(Some(Fault::Mute)), unused());
    let tuned = bench.radio("inside").tune(&Preset::AM650, at(433_920_000)).expect("it tunes");
    let (trouble, radio) = failed(tuned.receive());
    assert_eq!(trouble, Trouble::Stuck);
    let tuned = radio.tune(&Preset::AM650, at(433_920_000)).expect("it tunes");
    assert_eq!(failed(tuned.send(&europe(), &airtime)).0, Trouble::Stuck);
}

/// As the phone's app writes it: a country, and two bands with a start, an end, a power and a share of the time.
#[test]
fn the_file_of_the_phone_gives_the_bands() {
    #[rustfmt::skip]
    const FILE: [u8; 40] = [
        0x0A, 0x02, b'B', b'R',
        0x12, 0x10, 0x08, 0x90, 0xA3, 0xBF, 0xCE, 0x01, 0x10, 0xF0, 0xBC, 0xA9, 0xCF, 0x01, 0x18, 0x0A, 0x20, 0x0A,
        0x12, 0x10, 0x08, 0xC0, 0x95, 0xA7, 0xB4, 0x03, 0x10, 0x80, 0xD0, 0xC0, 0xBA, 0x03, 0x18, 0x0C, 0x20, 0x64,
    ];
    let region = Region::read(&FILE).expect("it is whole");
    assert_eq!(region.country, *b"BR");
    assert_eq!(
        region.bands(),
        [
            Band { from: 433_050_000, to: 434_790_000, power: 10, duty: 10 },
            Band { from: 915_000_000, to: 928_000_000, power: 12, duty: 100 },
        ]
    );
    // One that was cut anywhere but between two bands, one with no country, and one with more bands than there is room for.
    for length in (0..FILE.len()).filter(|length| ![4, 22].contains(length)) {
        assert_eq!(Region::read(&FILE[..length]), None, "{length}");
    }
    assert_eq!(Region::read(&FILE[4..]), None);
    assert_eq!(Region::read(&[&FILE[..4], &FILE[4..22].repeat(7)].concat()), None);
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
    assert_eq!(Preset::<Direct>::read(&[0x08, 0x32, 0, 0, 0x6F, 0, 0, 0, 0, 0, 0, 0]), Err(Problem::Power(0x6F)));
    for length in 0..2 + end.len() {
        assert_eq!(
            Preset::<Direct>::read(&[&[0x08, 0x32][..], &end].concat()[..length]),
            Err(Problem::Short),
            "{length}"
        );
    }
}
