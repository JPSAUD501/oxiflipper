// SPDX-License-Identifier: GPL-3.0-only

//! One job after another, by somebody who does not know what the chip was doing.

use oxiflipper_cc1101::{
    Airtime, Direct, Frequency, LONGEST_PACKET, Path, Payload, Place, Preset, Range, Refusal, Rules, Station, Trouble,
    Tuner,
};

use crate::pretend::Bench;

const RULES: Rules<'static> = Rules { range: Range::Usual, place: Place::Ignored };

fn station<M>(preset: Preset<M>, hertz: u32) -> Station<M> {
    Station::new(preset, Frequency::new(hertz).expect("the chip has it"))
}

/// Every step to every other one, with the same preset and with another, ends where it should.
#[test]
fn it_goes_from_anything_to_anything() {
    type Step = for<'a> fn(&mut Tuner<'a, Bench, Direct>, &Station<Direct>, &'a Airtime) -> Result<(), Trouble>;
    const SILENT: u8 = 1;
    const LISTENING: u8 = 13;
    const ON_AIR: u8 = 19;
    let steps: [(Step, u8); 3] = [
        (|tuner, to, _| tuner.tune(to), SILENT),
        (|tuner, to, _| tuner.listen(to), LISTENING),
        (|tuner, to, airtime| tuner.send(to, &RULES, airtime), ON_AIR),
    ];
    let here = station(Preset::AM650, 433_920_000);
    for (first, _) in steps {
        for (second, state) in steps {
            let isolated = Station { isolated: true, ..here };
            for there in [here, isolated, station(Preset::AM650, 868_350_000), station(Preset::FM476, 433_920_000)] {
                let (bench, airtime) = (Bench::new(None), Airtime::new(|| 0));
                let mut tuner = Tuner::new(bench.radio("inside"));
                first(&mut tuner, &here, &airtime).expect("it does it");
                second(&mut tuner, &there, &airtime).expect("it does it from there too");
                let seen = bench.chip().seen();
                assert_eq!(seen.state, state);

                let fresh = Bench::new(None);
                let mut alone = Tuner::new(fresh.radio("inside"));
                second(&mut alone, &there, &airtime).expect("it does it");
                assert_eq!(seen, fresh.chip().seen(), "nothing of the first step is left");

                tuner.rest();
                bench.chip().assert_rest();
            }
        }
    }
}

#[test]
fn a_refused_signal_leaves_a_chip_that_still_listens() {
    let (bench, airtime) = (Bench::new(None), Airtime::new(|| 0));
    let mut tuner = Tuner::new(bench.radio("inside"));
    let here = station(Preset::AM650, 433_920_000);
    tuner.listen(&here).expect("it listens");
    let nowhere = Rules { place: Place::Unknown, ..RULES };
    assert_eq!(tuner.send(&here, &nowhere, &airtime), Err(Trouble::Refused(Refusal::UnknownPlace)));
    assert!(bench.chip().air.is_empty());
    assert_eq!(tuner.strength(), None);
    tuner.listen(&here).expect("it listens again");
    assert!(tuner.strength().is_some());
}

/// Whoever tests the ways to the antenna has the chip on one that does not fit its frequency, also from one frequency to
/// the next.
#[test]
fn a_path_that_was_chosen_stays_for_as_long_as_it_is_wanted() {
    let (bench, airtime) = (Bench::new(None), Airtime::new(|| 0));
    let mut tuner = Tuner::new(bench.radio("inside"));
    // The pin of the chip that is half of the switch, and the one of the processor that is the other.
    let faces = |bench: &Bench| {
        let chip = bench.chip();
        (chip.registers[0], chip.switch)
    };
    let usual = Preset::AM650;
    let fresh = |hertz| {
        let bench = Bench::new(None);
        let _receiving =
            bench.radio("inside").tune(&usual, station(usual, hertz).frequency).map(|tuned| tuned.receive());
        faces(&bench)
    };
    tuner.through(Some(Path::High));
    for hertz in [433_920_000, 434_420_000] {
        tuner.listen(&station(usual, hertz)).expect("it listens");
        assert_eq!(faces(&bench), fresh(868_350_000));
        tuner.send(&station(usual, hertz), &RULES, &airtime).expect("it sends");
        assert_eq!(faces(&bench), fresh(868_350_000));
    }
    tuner.through(None);
    tuner.listen(&station(usual, 433_920_000)).expect("it listens");
    assert_eq!(faces(&bench), fresh(433_920_000));
}

/// The person pulls the module out while it listens, and puts it back.
#[test]
fn a_module_that_was_away_starts_over() {
    let bench = Bench::new(None);
    let mut tuner = Tuner::new(bench.radio("module"));
    let here = station(Preset::AM650, 433_920_000);
    tuner.listen(&here).expect("it listens");
    bench.chip().lose_power();
    assert_eq!(tuner.strength(), None);
    tuner.listen(&here).expect("it listens again");
    assert!(tuner.strength().is_some());

    // The same, for one that nobody asked meanwhile.
    tuner.tune(&here).expect("it is silent");
    bench.chip().lose_power();
    tuner.tune(&station(Preset::AM650, 434_420_000)).expect("it starts over by itself");
}

#[test]
fn packets_go_both_ways_after_a_signal() {
    let (bench, airtime) = (Bench::new(None), Airtime::new(|| 0));
    let mut signals: Tuner<'_, _, Direct> = Tuner::new(bench.radio("inside"));
    signals.send(&station(Preset::AM650, 433_920_000), &RULES, &airtime).expect("it sends");
    let mut tuner = Tuner::empty();
    let here = station(Preset::GFSK, 433_920_000);
    assert!(tuner.listen(&here).is_err(), "it has no chip yet");
    signals.lend(&mut tuner);
    bench.chip().assert_rest();
    let mut buffer = [0; LONGEST_PACKET];
    for _ in 0..2 {
        tuner.listen(&here).expect("it listens");
        assert_eq!(tuner.look(&mut buffer), Ok(None));
        assert_eq!(tuner.is_hearing(), Ok(false));
        bench.chip().hear(b"Question", 0, 0x80);
        assert_eq!(tuner.is_hearing(), Ok(true));
        let received = tuner.look(&mut buffer).expect("it works").expect("it came");
        assert_eq!(&buffer[..received.length], b"Question");

        tuner.send(&here, &RULES, &airtime, Payload::new(b"Answer").expect("it fits")).expect("it leaves");
        assert_eq!(tuner.look(&mut buffer), Err(Trouble::Stuck), "it does not listen while it sends");
        bench.chip().wait(1_000);
        assert_eq!(tuner.is_gone(), Ok(false));
        bench.chip().wait(20_000);
        assert_eq!(tuner.is_gone(), Ok(true));
    }
    assert_eq!(bench.chip().sent, [b"\x06Answer", b"\x06Answer"]);
}
