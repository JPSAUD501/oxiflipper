// SPDX-License-Identifier: GPL-3.0-only

//! A key that is read and written while it comes and goes. The other side is our own emulated key, so this shows that
//! the two fit together and that a loss is noticed, and not that a real key does the same.

use oxiflipper_edges::Key as _;
use oxiflipper_ibutton::{
    Copied, Copying, Dallas, Found, Host, Image, Job, Key, LARGEST, Model, Reading, Rom, Slave, Slot, Writing,
};
use oxiflipper_signal::Level;
use proptest::prelude::*;

use crate::bus::Bus;
use crate::{pattern, rom};

const MODELS: [Model; 3] = [Model::Ds1992, Model::Ds1996, Model::Ds1971];

fn key(model: Model, serial: u8) -> Dallas {
    Dallas::of(rom(model.family().unwrap_or(0x42), [serial, 2, 3, 4, 5, 6]))
}

fn size(model: Model) -> usize {
    model.memory().map_or(0, |(_, size)| size)
}

#[test]
fn a_key_is_read_with_its_memory() {
    for model in [Model::Ds1990, Model::Ds1420, Model::Generic, Model::Ds1992, Model::Ds1996, Model::Ds1971] {
        let mut content = pattern(size(model));
        let expected = content.clone();
        let mut bus = Bus::new(Slave::new(key(model, 1), &mut content));
        let mut memory = [0; LARGEST];
        let mut host = Host::new(Reading::new(&mut memory));
        bus.run(&mut host);
        assert_eq!(host.outcome(), Some(&Found::Whole(key(model, 1))));
        assert!(!host.job().is_crowded());
        assert_eq!(memory[..size(model)], expected);
    }
}

/// A family of zero is one that upstream never finds, because it takes it for the end of its search.
#[test]
fn a_key_of_the_family_zero_is_found() {
    let rom = rom(0, [1, 2, 3, 4, 5, 6]);
    let mut bus = Bus::new(Slave::new(Dallas::of(rom), &mut []));
    let mut memory = [0; LARGEST];
    let mut host = Host::new(Reading::new(&mut memory));
    bus.run(&mut host);
    assert_eq!(host.outcome(), Some(&Found::Whole(Dallas { model: Model::Generic, rom })));
}

#[test]
fn a_number_with_a_wrong_check_is_told_apart() {
    let rom = Rom([0x01, 2, 3, 4, 5, 6, 7, 8]);
    let mut bus = Bus::new(Slave::new(Dallas::of(rom), &mut []));
    let mut memory = [0; LARGEST];
    let mut host = Host::new(Reading::new(&mut memory));
    bus.run(&mut host);
    assert_eq!(host.outcome(), Some(&Found::Wrong(rom)));
    bus.leaves_at = 0;
    host.again();
    bus.run(&mut host);
    assert_eq!(host.outcome(), Some(&Found::Nothing));
}

/// Both answer at once to a command that is for all of them.
#[test]
fn one_of_two_keys_is_read_without_the_other() {
    let (mut first, mut second) = (pattern(8192), vec![0x55; 8192]);
    let expected = first.clone();
    let mut bus = Bus::new([
        Slave::new(key(Model::Ds1996, 2), &mut first).expect("it has all of its memory"),
        Slave::new(key(Model::Ds1996, 1), &mut second).expect("it has all of its memory"),
    ]);
    let mut memory = [0; LARGEST];
    let mut host = Host::new(Reading::new(&mut memory));
    bus.run(&mut host);
    assert_eq!(host.outcome(), Some(&Found::Whole(key(Model::Ds1996, 2))));
    assert!(host.job().is_crowded());
    assert_eq!(memory[..], expected);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Whenever it goes, what was read is right, and the rest is read when it is back.
    #[test]
    fn a_key_that_was_taken_away_is_read_to_its_end_later(model in prop::sample::select(&MODELS[..]), leaves: u32) {
        let mut content = pattern(size(model));
        let expected = content.clone();
        let mut memory = [0; LARGEST];
        let mut bus = Bus::new(Slave::new(key(model, 1), &mut content));
        bus.run(&mut Host::new(Reading::new(&mut memory)));
        let whole = bus.slots;

        memory = [0; LARGEST];
        bus.slots = 0;
        // Not in the last byte: it ends in ones, and those sound like a key that is gone.
        bus.leaves_at = 300 + leaves as usize % (whole - 8 - 300);
        let mut host = Host::new(Reading::new(&mut memory));
        bus.run(&mut host);
        prop_assert_eq!(host.outcome(), Some(&Found::Part(key(model, 1))));
        let read = host.job().read();
        bus.slots = 0;
        bus.leaves_at = usize::MAX;
        host.again();
        bus.run(&mut host);
        prop_assert_eq!(host.outcome(), Some(&Found::Whole(key(model, 1))));
        prop_assert!(read == 0 || bus.slots < whole);
        prop_assert_eq!(&memory[..size(model)], &expected[..]);
    }

    /// One bit that was seen wrong anywhere after the number was found does not get into the memory.
    #[test]
    fn a_page_is_only_believed_when_it_comes_twice(at in 300usize..4000) {
        let mut content = pattern(128);
        let expected = content.clone();
        let mut memory = [0; LARGEST];
        let mut bus = Bus::new(Slave::new(key(Model::Ds1992, 1), &mut content));
        bus.noise = vec![at];
        let mut host = Host::new(Reading::new(&mut memory));
        bus.run(&mut host);
        let (found, read) = (*host.outcome().expect("it is over"), host.job().read());
        prop_assert!(matches!(found, Found::Whole(_) | Found::Part(_)), "{found:?}");
        prop_assert_eq!(&memory[..read], &expected[..read]);
    }

    /// A bad contact says anything, to either side.
    #[test]
    fn nothing_on_the_wire_stops_the_program(
        model in prop::sample::select(&MODELS[..]),
        levels in prop::collection::vec(any::<bool>(), 1..4000),
        commands in prop::collection::vec((0usize..8, any::<[u8; 4]>()), 0..40),
        lows in prop::collection::vec(0u32..1500, 0..200),
    ) {
        fn run<J: Job>(job: J, levels: &[bool]) {
            let mut host = Host::new(job);
            for is_high in levels.iter().cycle().take(20_000) {
                host.saw(if *is_high { Level::High } else { Level::Low });
                if host.slot().is_none() {
                    host.again();
                }
            }
        }
        let mut content = pattern(size(model));
        let mut memory = [0; LARGEST];
        run(Reading::new(&mut memory), &levels);
        run(Writing::new(key(model, 1).rom, Model::Ds1990.blanks()), &levels);
        let image = Image::new(Key::Dallas(key(model, 1)), &memory).expect("it has all of its memory");
        run(Copying::new(image, key(model, 2).rom).expect("both have a memory"), &levels);

        let mut slave = Slave::new(key(model, 1), &mut content).expect("it has all of its memory");
        for (command, rest) in commands {
            for byte in [0xCC, [0x0F, 0xAA, 0x55, 0xF0, 0x33, 0x3C, 0x69, 0xFF][command]].iter().chain(&rest) {
                for bit in 0..8 {
                    slave.answer();
                    slave.rose(if byte >> bit & 1 == 1 { 1 } else { 60 });
                }
            }
            slave.rose(480);
            slave.rose(100);
        }
        for low in lows {
            slave.answer();
            slave.rose(low);
        }
    }

    /// The other key keeps its number, and has the memory in the end, however often it goes. What is there while it is
    /// gone is not touched.
    #[test]
    fn a_memory_is_copied_in_as_many_visits_as_it_takes(
        model in prop::sample::select(&MODELS[..]), visits in prop::collection::vec(300usize..60_000, 0..4)
    ) {
        let source = pattern(size(model));
        let image = Image::new(Key::Dallas(key(model, 1)), &source).expect("it has all of its memory");
        let mut target = vec![0; size(model)];
        let mut bus = Bus::new(Slave::new(key(model, 9), &mut target));
        let mut of_another = vec![0x55; size(model)];
        let mut other = Bus::new(Slave::new(key(model, 8), &mut of_another));
        let mut host = Host::new(Copying::new(image, key(model, 9).rom).expect("both have a memory"));
        for leaves in visits {
            bus.leaves_at = bus.slots + leaves;
            bus.run(&mut host);
            let written = host.job().written();
            prop_assert_eq!(&bus.keys[0].memory()[..written], &source[..written]);
            let is_whole = written == source.len();
            prop_assert_eq!(host.outcome(), Some(&if is_whole { Copied::Whole } else { Copied::Part }));
            host.again();
            other.run(&mut host);
            prop_assert_eq!(host.outcome(), Some(&Copied::Other(key(model, 8).rom)));
            prop_assert!(other.keys[0].memory().iter().all(|byte| *byte == 0x55));
            host.again();
        }
        bus.leaves_at = usize::MAX;
        bus.run(&mut host);
        prop_assert_eq!(host.outcome(), Some(&Copied::Whole));
        prop_assert_eq!(bus.keys[0].memory(), source);
    }
}

#[test]
fn a_memory_only_goes_to_a_key_that_can_have_it() {
    let source = pattern(128);
    let image = Image::new(Key::Dallas(key(Model::Ds1992, 1)), &source).expect("it has all of its memory");
    for model in [Model::Ds1996, Model::Ds1971, Model::Ds1990] {
        assert!(Copying::new(image, key(model, 1).rom).is_none());
    }
    // It has no memory, but that is not known before it was tried.
    let rom = key(Model::Generic, 1).rom;
    let mut bus = Bus::new(Slave::new(Dallas::of(rom), &mut []));
    let mut host = Host::new(Copying::new(image, rom).expect("nothing is known of it"));
    bus.run(&mut host);
    assert_eq!(host.outcome(), Some(&Copied::Refused));
    bus.leaves_at = 0;
    host.again();
    bus.run(&mut host);
    assert_eq!(host.outcome(), Some(&Copied::Nothing));
}

/// A wire that is held low, and one on which something is that only says that it is there.
#[test]
fn something_without_a_number_is_told_from_nothing() {
    for (level_of, found) in [
        ((|_| Level::High) as fn(Slot) -> Level, Found::Nothing),
        (|_| Level::Low, Found::Unknown),
        (|slot| if slot.low >= 480 { Level::Low } else { Level::High }, Found::Unknown),
    ] {
        let mut memory = [0; LARGEST];
        let mut host = Host::new(Reading::new(&mut memory));
        while let Some(slot) = host.slot() {
            host.saw(level_of(slot));
        }
        assert_eq!(host.outcome(), Some(&found));
    }
}
