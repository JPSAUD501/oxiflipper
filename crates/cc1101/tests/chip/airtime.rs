// SPDX-License-Identifier: GPL-3.0-only

//! The time on the air, over many jobs.

use std::cell::Cell;

use oxiflipper_cc1101::{
    Airtime, Band, Frequency, Payload, Place, Preset, Radio, Range, Refusal, Region, Rules, Trouble,
};

use crate::pretend::{Bench, run};

const MINUTE: u64 = 60_000;

thread_local! {
    /// In milliseconds. Each test has a thread of its own.
    static NOW: Cell<u64> = const { Cell::new(0) };
}

fn wait(milliseconds: u64) {
    NOW.set(NOW.get() + milliseconds);
}

fn at(hertz: u32) -> Frequency {
    Frequency::new(hertz).expect("the chip has it")
}

/// A signal for so long, by a job that is dropped.
fn send(bench: &Bench, airtime: &Airtime, rules: &Rules<'_>, hertz: u32, milliseconds: u64) -> Result<(), Trouble> {
    let radio: Radio<Bench> = bench.radio("inside");
    let tuned = radio.tune(&Preset::AM650, at(hertz)).expect("it tunes");
    let _sending = tuned.send(rules, airtime).map_err(|failed| failed.trouble)?;
    wait(milliseconds);
    Ok(())
}

#[test]
fn the_time_of_all_jobs_together_ends_and_comes_back() {
    let (bench, airtime) = (Bench::new(None), Airtime::new(|| NOW.get()));
    let bands = [Band { from: 433_050_000, to: 434_790_000, power: 12, duty: 10 }, Region::JAPAN.bands()[0]];
    let rules = Rules { range: Range::Usual, place: Place::Bands(&bands) };
    let hertz = 433_920_000;
    // A tenth of an hour, a minute at a time, and four of quiet after each.
    for _ in 0..6 {
        assert_eq!(airtime.allows(&rules, at(hertz)), Ok(()));
        assert_eq!(send(&bench, &airtime, &rules, hertz, MINUTE), Ok(()));
        wait(4 * MINUTE);
    }
    let air = bench.chip().air.len();
    // It is half past. The first minute is forgotten in the step of five minutes after an hour.
    let time_up = Refusal::TimeUp { minutes: 35 };
    assert_eq!(airtime.allows(&rules, at(hertz)), Err(time_up));
    assert_eq!(send(&bench, &airtime, &rules, hertz, 0), Err(Trouble::Refused(time_up)));
    let tuned = bench.radio("inside").tune(&Preset::GFSK, at(hertz)).expect("it tunes");
    let packet = tuned.send(&rules, &airtime, Payload::new(b"Hi").expect("it fits"));
    assert_eq!(packet.err().map(|failed| failed.trouble), Some(Trouble::Refused(time_up)));
    assert_eq!(bench.chip().air.len(), air, "nothing went on the air");

    // Another range has its own, and who ignores the region has no limit.
    assert_eq!(airtime.allows(&rules, at(315_000_000)), Ok(()));
    assert_eq!(airtime.allows(&Rules { place: Place::Ignored, ..rules }, at(hertz)), Ok(()));

    wait(35 * MINUTE - 1);
    assert_eq!(airtime.allows(&rules, at(hertz)), Err(Refusal::TimeUp { minutes: 1 }));
    wait(1);
    assert_eq!(airtime.allows(&rules, at(hertz)), Ok(()));
    // After a day nothing is left of it.
    wait(24 * 60 * MINUTE);
    assert_eq!(send(&bench, &airtime, &rules, hertz, 6 * MINUTE - 2), Ok(()));
    assert_eq!(airtime.allows(&rules, at(hertz)), Ok(()));
}

#[test]
fn a_signal_that_goes_on_is_told_when_its_time_ends() {
    let (bench, airtime) = (Bench::new(None), Airtime::new(|| NOW.get()));
    let region = Region::EUROPE;
    let rules = Rules { range: Range::Usual, place: Place::of(Some(&region)) };
    wait(7 * MINUTE);
    let tuned = bench.radio("inside").tune(&Preset::AM650, at(433_920_000)).expect("it tunes");
    let mut sending = tuned.send(&rules, &airtime).expect("it sends");
    for _ in 0..29 {
        wait(MINUTE);
        assert_eq!(sending.confirm(), Ok(()));
    }
    wait(MINUTE);
    // It began at seven minutes, and the first five minutes of that are forgotten at an hour and ten.
    let time_up = Refusal::TimeUp { minutes: 33 };
    assert_eq!(sending.confirm(), Err(Trouble::Refused(time_up)));
    drop(sending);
    bench.chip().assert_rest();
    assert_eq!(airtime.allows(&rules, at(433_920_000)), Err(time_up));
    assert_eq!(airtime.allows(&rules, at(868_350_000)), Ok(()));
}

/// Its time ends when it is gone, and not when somebody looks at the chip again.
#[test]
fn a_packet_that_is_gone_does_not_count_on() {
    let (bench, airtime) = (Bench::new(None), Airtime::new(|| NOW.get()));
    let region = Region::EUROPE;
    let rules = Rules { range: Range::Usual, place: Place::of(Some(&region)) };
    let tuned = bench.radio("inside").tune(&Preset::GFSK, at(433_920_000)).expect("it tunes");
    let mut sending = tuned.send(&rules, &airtime, Payload::new(b"Hi").expect("it fits")).expect("it leaves");
    run(sending.gone()).expect("it is gone");
    wait(40 * MINUTE);
    drop(sending);
    assert_eq!(airtime.allows(&rules, at(433_920_000)), Ok(()));
}
