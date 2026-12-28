// SPDX-License-Identifier: GPL-3.0-only

//! One law, that changes while the device is on.

use oxiflipper_cc1101::{Airtime, Damaged, Frequency, Law, Preset, Refusal, Region, Switches, Trouble};
use oxiflipper_ports::Limits;

use crate::pretend::Bench;

const EVERY: [Limits; 3] = [Limits::Region, Limits::Beyond, Limits::Wider];

fn law(factory: Option<Region>) -> Law {
    Law::new(factory, Airtime::new(|| 0))
}

fn at(hertz: u32) -> Frequency {
    Frequency::new(hertz).expect("the chip has it")
}

/// The file of a country, as the phone's app writes it.
fn file(country: &[u8; 2], bands: &[(u32, u32)]) -> Vec<u8> {
    fn number(bytes: &mut Vec<u8>, field: u8, mut value: u32) {
        bytes.push(field << 3);
        while value > 0x7F {
            bytes.push(value as u8 | 0x80);
            value >>= 7;
        }
        bytes.push(value as u8);
    }
    let mut bytes = vec![0x0A, 2, country[0], country[1]];
    for (from, to) in bands {
        let mut band = Vec::new();
        for (field, value) in [(1, *from), (2, *to), (3, 12), (4, 50)] {
            number(&mut band, field, value);
        }
        bytes.extend([0x12, band.len() as u8]);
        bytes.extend(band);
    }
    bytes
}

#[test]
fn the_file_wins_over_the_factory_for_as_long_as_there_is_one() {
    let law = law(None);
    assert_eq!(law.allows(at(433_920_000), Limits::Wider), Err(Refusal::UnknownPlace));
    let brazil = file(b"BR", &[(433_050_000, 434_790_000)]);
    assert_eq!(law.follow(Some(&brazil)), Ok(()));
    assert_eq!(law.region().map(|region| region.country), Some(*b"BR"));
    assert_eq!(law.allows(at(433_920_000), Limits::Region), Ok(()));
    // Half of a file could be a country with fewer bands.
    for damaged in [&brazil[..brazil.len() - 1], b"", b"no such file"] {
        assert_eq!(law.follow(Some(damaged)), Err(Damaged));
        assert_eq!(law.allows(at(433_920_000), Limits::Region), Ok(()));
    }
    assert_eq!(law.follow(None), Ok(()));
    assert_eq!(law.allows(at(433_920_000), Limits::Region), Err(Refusal::UnknownPlace));
}

#[test]
fn a_new_country_is_for_the_next_signal() {
    let (bench, law) = (Bench::new(None), law(Some(Region::EUROPE)));
    let hertz = at(433_920_000);
    let tuned = bench.radio("inside").tune(&Preset::AM650, hertz).expect("it tunes");
    let mut sending = law.with(Limits::Region, |rules| tuned.send(rules, law.airtime())).expect("it sends");
    assert_eq!(law.follow(Some(&file(b"JP", &[(312_000_000, 315_250_000)]))), Ok(()));
    assert_eq!(sending.confirm(), Ok(()));
    let tuned = sending.stop().expect("it stops");
    let next = law.with(Limits::Region, |rules| tuned.send(rules, law.airtime()));
    assert_eq!(next.err().map(|failed| failed.trouble), Some(Trouble::Refused(Refusal::OutsideBands)));
    assert_eq!(bench.chip().air.len(), 1);
}

/// A job gets what it asks for and the person allows, whichever of the two is less.
#[test]
fn only_the_person_goes_beyond() {
    // Outside of the bands, and outside of the usual ranges too.
    let (near, far) = (at(315_000_000), at(470_000_000));
    let answers = |beyond, wider| {
        let law = law(Some(Region::EUROPE));
        law.switch(Switches { beyond, wider });
        EVERY.map(|limits| [near, far].map(|hertz| law.allows(hertz, limits).is_ok()))
    };
    assert_eq!(answers(false, false), [[false, false], [false, false], [false, false]]);
    assert_eq!(answers(true, false), [[false, false], [true, false], [true, false]]);
    // The bands still count, as with Momentum.
    assert_eq!(answers(false, true), [[false, false], [false, false], [false, false]]);
    assert_eq!(answers(true, true), [[false, false], [true, false], [true, true]]);
}

#[test]
fn no_file_opens_more_than_the_usual_ranges() {
    let law = law(Some(Region::EUROPE));
    law.follow(Some(&file(b"XX", &[(0, u32::MAX)]))).expect("it is a region");
    for limits in EVERY {
        assert_eq!(law.allows(at(315_000_000), limits), Ok(()));
        assert_eq!(law.allows(at(470_000_000), limits), Err(Refusal::OutsideUsualRange));
        assert_eq!(law.allows(at(290_000_000), limits), Err(Refusal::OutsideUsualRange));
    }
}
