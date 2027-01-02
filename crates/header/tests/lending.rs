// SPDX-License-Identifier: GPL-3.0-only

//! Who has a pin when several want it, whatever the order in which they come and go.

#![allow(clippy::unwrap_used, reason = "a test that cannot go on has failed")]

use core::task::{Poll, Waker};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering::Relaxed},
    },
    task::Wake,
};

use oxiflipper_header::{Lending, Lost, Manner, Parts, Pin, Why};
use proptest::prelude::*;

type Table = Lending<&'static str, 4, 4>;

fn open() -> Table {
    let mut table = Table::new();
    table.open();
    table
}

fn has(table: &mut Table, number: u32) -> bool {
    table.poll(number, None) == Poll::Ready(Ok(()))
}

#[test]
fn a_name_is_there_for_as_long_as_one_of_its_loans() {
    let mut table = open();
    let ask = |table: &mut Table, by, pin| table.ask(by, Parts::pin(pin), Manner::Asks, false).unwrap();
    let first = ask(&mut table, "first", Pin::A7);
    let pins = [Pin::A6, Pin::A4, Pin::B3];
    for name in ["second", "third", "fourth", "fifth", "sixth"] {
        let [one, other, last] = pins.map(|pin| ask(&mut table, name, pin));
        table.give_back(one);
        table.give_back(last);
        assert_eq!(table.user(Parts::pin(Pin::A4)), Some(&name));
        assert_eq!(table.user(Parts::pin(Pin::A7)), Some(&"first"));
        table.give_back(other);
    }
    table.give_back(first);
    assert_eq!(table.user(Parts::pin(Pin::A7)), None);
}

#[test]
fn pins_that_have_nothing_in_common_are_lent_at_once() {
    let mut table = open();
    let led = table.ask("LED", Parts::pin(Pin::A7), Manner::Asks, false).unwrap();
    let gps = table.ask("GPS", Parts::SERIAL, Manner::Asks, false).unwrap();
    assert!(has(&mut table, led) && has(&mut table, gps));
    assert_eq!(table.ask("script", Parts::pins([Pin::A6, Pin::Rx]), Manner::Asks, false), Err(Some(&"GPS")));
    assert_eq!(table.user(Parts::pin(Pin::A7)), Some(&"LED"));
    assert_eq!(table.user(Parts::pin(Pin::A6)), None);
}

#[test]
fn who_takes_over_waits_until_the_last_pin_is_back() {
    let mut table = open();
    let gps = table.ask("GPS", Parts::SERIAL, Manner::Asks, false).unwrap();
    assert!(has(&mut table, gps));
    assert!(table.take_out(gps, Parts::pin(Pin::Rx), Parts::NOTHING));
    let script = table.ask("script", Parts::pin(Pin::Rx), Manner::TakesOver, false).unwrap();
    assert_eq!(table.poll_lost(gps, None), Poll::Ready(Lost::TakenAway));
    assert_eq!(table.user(Parts::pin(Pin::Rx)), Some(&"script"));
    assert!(!table.take_out(gps, Parts::pin(Pin::Tx), Parts::NOTHING), "one that is told to go can take more");
    assert!(!has(&mut table, script));
    // The loan goes first, and the driver only after it.
    table.give_back(gps);
    assert!(!has(&mut table, script));
    table.put_back(gps, Parts::pin(Pin::Rx));
    assert!(has(&mut table, script));
}

#[test]
fn a_port_that_waits_for_a_module_lets_go_until_there_is_one() {
    let mut table = open();
    let port = table.ask("module", Parts::SERIAL, Manner::Behind, false).unwrap();
    assert!(has(&mut table, port));
    assert_eq!(table.user(Parts::SERIAL), None);
    let gps = table.ask("GPS", Parts::SERIAL, Manner::Asks, false).unwrap();
    assert_eq!(table.poll_lost(port, None), Poll::Ready(Lost::TakenAway));
    table.give_back(port);
    assert!(has(&mut table, gps));

    // It asks again right away, and somebody who comes later goes first.
    let port = table.ask("module", Parts::SERIAL, Manner::Behind, false).unwrap();
    let script = table.ask("script", Parts::SERIAL, Manner::TakesOver, false).unwrap();
    table.give_back(gps);
    assert!(!has(&mut table, port) && has(&mut table, script));
    assert_eq!(table.poll_lost(port, None), Poll::Pending, "it had nothing to let go of");
    table.give_back(script);
    assert!(has(&mut table, port));

    table.stay_behind(port, false);
    assert_eq!(table.ask("GPS", Parts::SERIAL, Manner::Asks, false), Err(Some(&"module")));
    table.stay_behind(port, true);
    assert!(table.ask("GPS", Parts::SERIAL, Manner::Asks, false).is_ok());
}

#[test]
fn a_part_of_the_bench_is_only_for_who_brings_it() {
    let mut table = open();
    let wave = Parts::pin(Pin::A7).and(Parts::TIMER_1);
    let job = table.ask("job", Parts::pin(Pin::A7), Manner::Asks, false).unwrap();
    assert!(has(&mut table, job));
    assert!(!table.take_out(job, wave, Parts::NOTHING));
    table.bring(Parts::OF_THE_BENCH);
    assert!(table.take_out(job, wave, Parts::OF_THE_BENCH));
    assert!(!table.take_out(job, Parts::TIMER_1, Parts::OF_THE_BENCH));
    // Nothing of it holds up the pins of the header.
    table.put_back(job, wave);
    table.give_back(job);
    let other = table.ask("other", Parts::pin(Pin::A7), Manner::Asks, false).unwrap();
    assert!(has(&mut table, other));
    assert!(table.take_out(other, wave, Parts::OF_THE_BENCH));
}

#[test]
fn a_short_circuit_ends_only_what_is_fed() {
    let mut table = open();
    let module = table.ask("module", Parts::SERIAL, Manner::Asks, true).unwrap();
    let led = table.ask("LED", Parts::pin(Pin::A7), Manner::Asks, false).unwrap();
    assert!(has(&mut table, module) && has(&mut table, led));
    table.no_power(Why::TooMuchCurrent);
    assert_eq!(table.poll_lost(module, None), Poll::Ready(Lost::NoPower(Why::TooMuchCurrent)));
    assert_eq!(table.poll_lost(led, None), Poll::Pending);
    let again = table.ask("module", Parts::SERIAL, Manner::Asks, true).unwrap();
    table.give_back(module);
    assert!(has(&mut table, again), "the one that asks after the fault has nothing to do with it");
}

#[derive(Default)]
struct Bell(AtomicU32);

impl Wake for Bell {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Relaxed);
    }
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Ask { pins: u8, manner: Manner },
    TakeOut { place: usize, pin: usize },
    PutBack { place: usize },
    GiveBack { place: usize },
}

struct Job {
    number: u32,
    pins: Vec<Pin>,
    out: Vec<Pin>,
    is_over: bool,
    bell: Arc<Bell>,
    waker: Waker,
    is_ready: bool,
}

const PINS: [Pin; 4] = [Pin::A7, Pin::A6, Pin::A4, Pin::B3];

fn steps() -> impl Strategy<Value = Step> {
    let manner = prop_oneof![Just(Manner::Asks), Just(Manner::TakesOver), Just(Manner::Behind)];
    prop_oneof![
        3 => (1..16_u8, manner).prop_map(|(pins, manner)| Step::Ask { pins, manner }),
        2 => (0..4_usize, 0..4_usize).prop_map(|(place, pin)| Step::TakeOut { place, pin }),
        1 => (0..4_usize).prop_map(|place| Step::PutBack { place }),
        2 => (0..4_usize).prop_map(|place| Step::GiveBack { place }),
    ]
}

proptest! {
    /// No pin has two owners, whoever waits is woken when it is time, and in the end everybody was served.
    #[test]
    fn whatever_they_do(steps in prop::collection::vec(steps(), 1..60)) {
        let mut table = open();
        let mut jobs: Vec<Job> = Vec::new();
        for step in steps {
            match step {
                Step::Ask { pins, manner } => {
                    let pins: Vec<Pin> =
                        PINS.into_iter().enumerate().filter(|(bit, _)| pins & 1 << bit != 0).map(|(_, pin)| pin).collect();
                    let parts = pins.iter().fold(Parts::NOTHING, |parts, pin| parts.and(Parts::pin(*pin)));
                    if let Ok(number) = table.ask("job", parts, manner, false) {
                        let bell = Arc::new(Bell::default());
                        let waker = Waker::from(bell.clone());
                        let is_ready = table.poll(number, Some(&waker)).is_ready();
                        jobs.push(Job { number, pins, out: Vec::new(), is_over: false, bell, waker, is_ready });
                    }
                }
                Step::TakeOut { place, pin } => {
                    if let Some(job) = jobs.get_mut(place)
                        && table.take_out(job.number, Parts::pin(PINS[pin]), Parts::NOTHING)
                    {
                        prop_assert!(job.pins.contains(&PINS[pin]) && !job.is_over);
                        job.out.push(PINS[pin]);
                    }
                }
                Step::PutBack { place } => {
                    if let Some(job) = jobs.get_mut(place)
                        && let Some(pin) = job.out.pop()
                    {
                        table.put_back(job.number, Parts::pin(pin));
                    }
                }
                Step::GiveBack { place } => {
                    if let Some(job) = jobs.get_mut(place) {
                        table.give_back(job.number);
                        job.is_over = true;
                    }
                }
            }
            jobs.retain(|job| !(job.is_over && job.out.is_empty()));
            // Only one that was woken looks again.
            for job in jobs.iter_mut().filter(|job| !job.is_over && !job.is_ready) {
                let was_woken = job.bell.0.swap(0, Relaxed) > 0;
                let is_ready = table.poll(job.number, None).is_ready();
                prop_assert!(was_woken || !is_ready, "it was its turn, and nobody told it");
                job.is_ready = is_ready;
                _ = table.poll(job.number, Some(&job.waker));
            }
            let out: Vec<Pin> = jobs.iter().flat_map(|job| job.out.iter().copied()).collect();
            prop_assert!(PINS.iter().all(|pin| out.iter().filter(|other| *other == pin).count() <= 1));
        }
        // Whoever is told to go goes, one after the other.
        while !jobs.is_empty() {
            let Some(place) = jobs.iter().position(|job| table.poll(job.number, None).is_ready() || job.is_over) else {
                return Err(TestCaseError::fail("they wait for each other"));
            };
            let job = jobs.remove(place);
            for pin in &job.out {
                table.put_back(job.number, Parts::pin(*pin));
            }
            table.give_back(job.number);
        }
        prop_assert!(table.ask("last", Parts::pins(PINS), Manner::Asks, false).is_ok());
    }
}
