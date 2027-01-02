// SPDX-License-Identifier: GPL-3.0-only

//! One job after another, by somebody who does not know what the chip was doing.

use oxiflipper_cc1101::{
    Airtime, LONGEST_PACKET, Path, Payload, Place, Preset, Radio, Range, Refusal, Rules, Station, Trouble,
};

use crate::pretend::{Bench, Wired, station};

const RULES: Rules<'static> = Rules { range: Range::Usual, place: Place::Ignored };
const HERTZ: u32 = 433_920_000;

/// Every step to every other one, with the same preset and with another, ends where it should.
#[test]
fn it_goes_from_anything_to_anything() {
    type Step = for<'a> fn(&mut Radio<'a, Wired>, &'a Airtime) -> Result<(), Trouble>;
    const SILENT: u8 = 1;
    const LISTENING: u8 = 13;
    const ON_AIR: u8 = 19;
    let steps: [(Step, u8); 3] = [
        (|_, _| Ok(()), SILENT),
        (|radio, _| radio.listen(), LISTENING),
        (|radio, airtime| radio.send(&RULES, airtime), ON_AIR),
    ];
    let here = station(&Preset::AM650, HERTZ);
    for (first, _) in steps {
        for (second, state) in steps {
            let isolated = Station { isolated: true, ..here };
            for there in [here, isolated, station(&Preset::AM650, 868_350_000), station(&Preset::FM476, HERTZ)] {
                let airtime = Airtime::new(|| 0);
                let go = |radio: &mut Radio<'_, Wired>| radio.tune(&there).expect("it goes there");
                let bench = Bench::new(None);
                let mut radio = bench.tuned("inside", &here.preset, HERTZ);
                first(&mut radio, &airtime).expect("it does it");
                go(&mut radio);
                second(&mut radio, &airtime).expect("it does it from there too");
                let seen = bench.chip().seen();
                assert_eq!(seen.state, state);

                let fresh = Bench::new(None);
                let mut alone = fresh.radio("inside");
                go(&mut alone);
                second(&mut alone, &airtime).expect("it does it");
                assert_eq!(seen, fresh.chip().seen(), "nothing of the first step is left");

                radio.rest();
                bench.chip().assert_rest();
            }
        }
    }
}

/// Each step also goes on from the one before by itself, where the chip was tuned last.
#[test]
fn a_refused_signal_leaves_a_chip_that_still_listens() {
    let (bench, airtime) = (Bench::new(None), Airtime::new(|| 0));
    let mut radio = bench.tuned("inside", &Preset::AM650, HERTZ);
    radio.listen().expect("it listens");
    let nowhere = Rules { place: Place::Unknown, ..RULES };
    assert_eq!(radio.send(&nowhere, &airtime), Err(Trouble::Refused(Refusal::UnknownPlace)));
    assert!(bench.chip().air.is_empty());
    assert_eq!(radio.strength(), None);
    radio.listen().expect("it listens again");
    assert!(radio.strength().is_some());
}

/// Whoever tests the ways to the antenna has the chip on one that does not fit its frequency, also from one frequency to
/// the next.
#[test]
fn a_path_that_was_chosen_stays_for_as_long_as_it_is_wanted() {
    let (bench, airtime) = (Bench::new(None), Airtime::new(|| 0));
    let mut radio = bench.radio("inside");
    // The pin of the chip that is half of the switch, and the one of the processor that is the other.
    let faces = |bench: &Bench| {
        let chip = bench.chip();
        (chip.registers[0], chip.switch)
    };
    let usual = Preset::AM650;
    let fresh = |hertz| {
        let bench = Bench::new(None);
        let mut radio = bench.tuned("inside", &usual, hertz);
        radio.listen().expect("it listens");
        faces(&bench)
    };
    radio.through(Some(Path::High));
    for hertz in [HERTZ, 434_420_000] {
        radio.tune(&station(&usual, hertz)).expect("it tunes");
        radio.listen().expect("it listens");
        assert_eq!(faces(&bench), fresh(868_350_000));
        radio.send(&RULES, &airtime).expect("it sends");
        assert_eq!(faces(&bench), fresh(868_350_000));
    }
    radio.through(None);
    radio.tune(&station(&usual, HERTZ)).expect("it tunes");
    radio.listen().expect("it listens");
    assert_eq!(faces(&bench), fresh(HERTZ));
}

/// The person pulls the module out while it listens, and puts it back.
#[test]
fn a_module_that_was_away_starts_over() {
    let bench = Bench::new(None);
    let mut radio = bench.tuned("module", &Preset::AM650, HERTZ);
    radio.listen().expect("it listens");
    bench.chip().lose_power();
    assert_eq!(radio.strength(), None);
    radio.listen().expect("it listens again");
    assert!(radio.strength().is_some());
}

#[test]
fn packets_go_both_ways_after_a_signal() {
    let (bench, airtime) = (Bench::new(None), Airtime::new(|| 0));
    let mut radio = bench.radio("inside");
    assert_eq!(radio.listen(), Err(Trouble::Stuck), "it was tuned nowhere yet");
    radio.tune(&station(&Preset::AM650, HERTZ)).expect("it tunes");
    radio.send(&RULES, &airtime).expect("it sends");
    let here = station(&Preset::GFSK, HERTZ);
    let mut buffer = [0; LONGEST_PACKET];
    for _ in 0..2 {
        radio.wait_at(&here).expect("it listens");
        assert_eq!(radio.look(&mut buffer), Ok(None));
        assert_eq!(radio.is_hearing(), Ok(false));
        bench.chip().hear(b"Question", 0, 0x80);
        radio.wait_at(&here).expect("it goes on");
        assert_eq!(radio.is_hearing(), Ok(true));
        let received = radio.look(&mut buffer).expect("it works").expect("it came");
        assert_eq!(&buffer[..received.length], b"Question");

        radio.send_packet(&RULES, &airtime, Payload::new(b"Answer").expect("it fits")).expect("it leaves");
        assert_eq!(radio.is_hearing(), Ok(false));
        bench.chip().wait(1_000);
        assert_eq!(radio.is_gone(), Ok(false));
        bench.chip().wait(20_000);
        assert_eq!(radio.is_gone(), Ok(true));
    }
    assert_eq!(bench.chip().sent, [b"\x06Answer", b"\x06Answer"]);
    assert_eq!(radio.look(&mut buffer), Err(Trouble::Stuck), "it does not listen after it sent");
}
