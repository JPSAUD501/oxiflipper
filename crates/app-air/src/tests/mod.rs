// SPDX-License-Identifier: GPL-3.0-only

//! What an app gets to do with the air when things come in an order or at a time that it does not choose.

mod device;

use std::{format, vec::Vec};

use oxiflipper_calls::{OnAir, Row};
use oxiflipper_kit::{Ban, By, Lasts, Part, Refusal};
use oxiflipper_signal::{Carrier, Pulse};

use self::device::{ON, World, endless};
use crate::LONGEST;

const LIGHT: Carrier = Carrier { frequency: 38_000, duty: 330_000 };

/// In milliseconds.
fn length(pulses: &[Pulse]) -> u64 {
    pulses.iter().map(|pulse| u64::from(pulse.length())).sum::<u64>() / 1_000
}

#[test]
fn a_signal_in_pieces_goes_out_whole() {
    let world = World::new();
    let all: Vec<Pulse> = (0..300).map(|at| Pulse::new((at % 2 == 0).into(), 300 + at)).collect();
    let pieces: Vec<_> = all.chunks(128).collect();
    world.app(
        async |app, world| {
            for (at, piece) in pieces.iter().enumerate() {
                assert!(world.plays().is_empty(), "nothing goes out before the last piece");
                let pulses = Row::new(piece).expect("a row has 128");
                let goes_on = at + 1 < pieces.len();
                let what = OnAir::SendPulses { pulses, on: ON, lasts: Lasts::Times(2), goes_on };
                assert_eq!(app.ask(what).await, Ok(()));
            }
        },
        |_, wait| wait(1_000),
    );
    let [play] = &world.plays()[..] else { panic!("one signal: {:?}", world.plays()) };
    assert_eq!(play.pulses, [&all[..], &all[..]].concat());
    assert_eq!(*world.log.borrow(), ["Ended(SubGhz, Whole)"]);
}

#[test]
fn a_signal_is_as_long_as_the_app_makes_it_and_ends_where_it_is_late() {
    for (is_late, ending) in [(false, "Whole"), (true, "Refused(NotPossible)")] {
        let world = World::new();
        let made: Vec<Pulse> = (1..=200).map(|at| Pulse::new((at % 2 == 1).into(), at * 10)).collect();
        world.makes.replace(made.clone());
        world.hangs.set(is_late);
        world.app(
            async |app, _| {
                let what = OnAir::MakeInfrared { carrier: LIGHT, lasts: Lasts::UntilStopped };
                assert_eq!(app.ask(what).await, Ok(()));
            },
            |_, wait| wait(1_000),
        );
        let plays = world.plays();
        let sent = plays.concat_pulses();
        assert!(made.starts_with(&sent));
        // Those that wait for the rest of their 8 ms do not go out without it.
        assert!(sent.len() == made.len() || is_late && length(&made[sent.len()..]) < 8);
        assert!(world.is_at_rest());
        assert_eq!(*world.log.borrow(), [format!("Ended(Infrared, {ending})")]);
    }
}

#[test]
fn back_and_the_lock_end_a_signal_in_the_middle_of_a_pulse() {
    for is_locked in [false, true] {
        let world = World::new();
        world.app(
            async |app, _| {
                let long = [Pulse::high(500_000), Pulse::low(500_000)];
                let pulses = Row::new(&long).expect("it is short");
                let what = OnAir::SendPulses { pulses, on: ON, lasts: Lasts::UntilStopped, goes_on: false };
                assert_eq!(app.ask(what).await, Ok(()));
            },
            |air, wait| {
                wait(100);
                assert!(world.device().radio.emitter.is_sending());
                if is_locked {
                    air.lock(true);
                } else {
                    assert!(air.leave(), "Back did its work");
                }
                wait(0);
                assert!(world.is_at_rest());
                assert!(!air.leave(), "there is nothing left");
            },
        );
        assert_eq!(world.plays().concat_pulses(), [Pulse::high(100_000)]);
        assert_eq!(*world.log.borrow(), ["Ended(SubGhz, Stopped)"]);
    }
}

#[test]
fn nothing_goes_out_for_longer_than_the_firmware_itself_would() {
    let world = World::new();
    world.app(
        async |app, world| {
            assert_eq!(app.ask(endless()).await, Ok(()));
            // It tries again as soon as it can.
            while !world.is_at_rest() || world.log.borrow().is_empty() {
                world.sleep(100).await;
            }
            let time_up = Err(Refusal::NotAllowed(Ban::Airtime { minutes: 1 }));
            assert_eq!(app.ask(endless()).await, time_up);
            world.sleep(LONGEST).await;
            assert_eq!(app.ask(endless()).await, Ok(()));
        },
        |_, wait| wait(LONGEST * 5 / 2),
    );
    let lengths: Vec<u64> = world.plays().iter().map(|play| length(&play.pulses)).collect();
    assert_eq!(lengths[0], LONGEST);
    assert_eq!(lengths.len(), 2);
    assert_eq!(world.log.borrow()[0], "Ended(SubGhz, Refused(NotAllowed(Airtime { minutes: 1 })))");
}

#[test]
fn who_needs_the_radio_more_takes_it_and_the_app_hears_so() {
    let world = World::new();
    world.app(
        async |app, world| {
            assert_eq!(app.ask(endless()).await, Ok(()));
            while world.log.borrow().is_empty() {
                world.sleep(10).await;
            }
            assert!(matches!(app.ask(OnAir::Listen { on: ON }).await, Err(Refusal::InUse(_))));
            world.bench.want(false);
            assert_eq!(app.ask(OnAir::Listen { on: ON }).await, Ok(()));
        },
        |_, wait| {
            wait(100);
            world.bench.want(true);
            wait(0);
            assert!(world.is_at_rest());
            wait(1_000);
            assert!(world.device().radio.ear.is_listening());
        },
    );
    assert_eq!(*world.log.borrow(), ["Lost(SubGhz, InUse(Other))"]);
}

#[test]
fn a_remote_only_sends_a_step_that_is_in_its_file() {
    const REMOTE: &str = "Filetype: Flipper SubGhz Key File\nVersion: 1\nFrequency: 433420000\n\
        Preset: FuriHalSubGhzPresetOok650Async\nProtocol: Somfy Telis\nBit: 56\nKey: 00 A7 81 81 C3 D9 ED BB\n";
    let press = || OnAir::PressFile {
        file: "subghz/gate.sub",
        key: oxiflipper_ports::codes::Key::Ok,
        step: oxiflipper_ports::codes::Step::By(1),
        radio: ON.radio,
        lasts: Lasts::Once,
    };
    for has_room in [true, false] {
        let world = World::new();
        world.device().card.put("subghz/gate.sub", REMOTE.as_bytes());
        world.app(
            async |app, world| {
                if !has_room {
                    world.device().card.fail_after(0, oxiflipper_storage::Fault::Damaged);
                }
                assert_eq!(app.ask(press()).await.is_ok(), has_room);
                let file = world.device().card.file("subghz/gate.sub").expect("it is there");
                assert_eq!(file != REMOTE.as_bytes(), has_room);
            },
            |_, wait| wait(2_000),
        );
        assert_eq!(world.plays().is_empty(), !has_room);
    }
}

#[test]
fn an_app_that_is_slow_to_take_what_it_hears_loses_nothing() {
    let world = World::new();
    let all: Vec<Pulse> = (0..199).map(|at| Pulse::new((at % 2 == 0).into(), 300 + at)).collect();
    world.app(
        async |app, _| {
            assert_eq!(app.ask(OnAir::ListenRaw { on: ON, silence: 5_000 }).await, Ok(()));
        },
        |air, wait| {
            wait(10);
            world.device().radio.ear.give(all.clone());
            world.device().radio.ear.give_silence();
            // It hears nothing under the lock, and goes on after it.
            wait(10);
            air.lock(true);
            wait(10);
            assert!(world.is_at_rest());
            air.lock(false);
            wait(10);
            assert!(world.device().radio.ear.is_listening());
        },
    );
    let rows = [&all[..128], &all[128..]].map(|row| format!("Pulses(SubGhz, {row:?})"));
    assert_eq!(*world.log.borrow(), [&rows[..], &["Silence(SubGhz)".into()]].concat());
}

#[test]
fn the_radio_is_silent_once_the_app_has_stopped_it() {
    let world = World::new();
    world.app(
        async |app, world| {
            assert_eq!(app.ask(endless()).await, Ok(()));
            world.sleep(50).await;
            app.stop(Part::SubGhz).await;
            assert!(world.is_at_rest());
        },
        |_, wait| wait(1_000),
    );
    assert_eq!(length(&world.plays().concat_pulses()), 50);
    assert!(world.log.borrow().is_empty(), "it knows that itself");
}

#[test]
fn what_an_app_hears_goes_on_after_it_sent_something() {
    let world = World::new();
    world.app(
        async |app, world| {
            assert_eq!(app.ask(OnAir::ListenRaw { on: ON, silence: 5_000 }).await, Ok(()));
            let light = app.ask(OnAir::MakeInfrared { carrier: LIGHT, lasts: Lasts::Once }).await;
            assert_eq!(light, Err(Refusal::InUse(By::App(Part::SubGhz))), "the two share a timer");
            assert_eq!(app.ask(endless()).await, Ok(()));
            assert!(!world.device().radio.ear.is_listening());
            world.sleep(50).await;
        },
        |air, wait| {
            wait(100);
            air.leave();
            wait(10);
            assert!(world.device().radio.ear.is_listening());
            world.device().radio.ear.give([Pulse::high(700), Pulse::low(300)]);
            world.device().radio.ear.give_silence();
            wait(10);
        },
    );
    let log = world.log.borrow();
    assert_eq!(log[0], "Ended(SubGhz, Stopped)");
    assert!(log[1].starts_with("Pulses(SubGhz"), "{log:?}");
}

trait Plays {
    fn concat_pulses(&self) -> Vec<Pulse>;
}

impl Plays for Vec<oxiflipper_pretend::Play> {
    fn concat_pulses(&self) -> Vec<Pulse> {
        self.iter().flat_map(|play| play.pulses.clone()).collect()
    }
}
