// SPDX-License-Identifier: GPL-3.0-only

//! In which order the device ends, and that nothing keeps it on.

use std::{cell::RefCell, future::pending};

use embassy_sync::blocking_mutex::raw::NoopRawMutex;
use oxiflipper_ports::Clock;
use oxiflipper_pretend::{Clock as Hands, Device, Tasks};
use oxiflipper_whole::{End, Ending, Kind, Next, Parts, Settings, Step, Wiped};

type Whole = Ending<NoopRawMutex>;

struct Pretend {
    clock: Hands,
    hangs: bool,
    /// What happened, and when.
    done: RefCell<Vec<(&'static str, u64)>>,
}

impl Pretend {
    fn new(hangs: bool) -> Self {
        Self { clock: Device::new().clock, hangs, done: RefCell::default() }
    }

    fn note(&self, what: &'static str) {
        self.done.borrow_mut().push((what, self.clock.time()));
    }

    async fn part(&self, what: &'static str) {
        self.note(what);
        if self.hangs {
            pending().await
        }
        let clock: &dyn Clock = &self.clock;
        clock.sleep(10).await;
    }

    /// Something that goes on, and takes this long to end when it is told to.
    async fn work(&self, ending: &Whole, kind: Kind, what: &'static str, takes: u64) {
        let _working = ending.begin(kind).expect("the device is on");
        ending.begun().await;
        let clock: &dyn Clock = &self.clock;
        clock.sleep(takes).await;
        self.note(what);
    }
}

impl Parts for Pretend {
    async fn write_settings(&self) {
        self.part("settings").await;
    }

    async fn erase_settings(&self, tells: Option<Wiped>) {
        self.part(if tells == Some(Wiped::Whole) { "erased, and told" } else { "erased" }).await;
    }

    async fn release_card(&self) {
        self.part("card").await;
    }

    async fn rest_radios(&self) {
        self.part("radios").await;
    }

    async fn put_lights_out(&self) {
        self.part("lights").await;
    }
}

async fn run(ending: &Whole, parts: &Pretend, late: &RefCell<Vec<Step>>) {
    let next = ending.run(&parts.clock, parts, &mut |step| late.borrow_mut().push(step)).await;
    parts.note(if next == Next::Off { "off" } else { "again" });
}

#[test]
fn all_work_ends_before_anything_is_written() {
    let (ending, parts, late) = (Whole::new(), Pretend::new(false), RefCell::default());
    let mut tasks = Tasks::new();
    tasks.add(run(&ending, &parts, &late));
    tasks.add(parts.work(&ending, Kind::Job, "job", 900));
    tasks.add(parts.work(&ending, Kind::Guest, "guest", 200));
    // Longer than the others may take.
    tasks.add(parts.work(&ending, Kind::Critical, "format", 20_000));
    tasks.run_for(&parts.clock, 5_000);
    assert!(parts.done.borrow().is_empty(), "it ended by itself");

    ending.ask(End::then(Next::Off));
    assert!(ending.begin(Kind::Job).is_none(), "something new began while the device ends");
    // The first one decides.
    ending.ask(End::then(Next::Again));
    tasks.run_for(&parts.clock, 30_000);
    let order = [
        ("guest", 5_200),
        ("job", 5_900),
        ("format", 25_000),
        ("settings", 25_000),
        ("card", 25_010),
        ("radios", 25_020),
        ("lights", 25_030),
        ("off", 25_040),
    ];
    assert_eq!(*parts.done.borrow(), order);
    assert_eq!(*late.borrow(), []);
}

#[test]
fn what_hangs_does_not_keep_the_device_on() {
    let (ending, parts, late) = (Whole::new(), Pretend::new(true), RefCell::default());
    let mut tasks = Tasks::new();
    tasks.add(run(&ending, &parts, &late));
    for kind in [Kind::Job, Kind::Guest, Kind::Critical] {
        tasks.add(parts.work(&ending, kind, "work", u64::MAX));
    }
    tasks.settle();
    ending.ask(End::then(Next::Again));
    tasks.run_for(&parts.clock, 100_000);
    let order = [("settings", 60_000), ("card", 63_500), ("radios", 66_500), ("lights", 67_500), ("again", 68_500)];
    assert_eq!(*parts.done.borrow(), order);
    let [job, guest, critical] = [Kind::Job, Kind::Guest, Kind::Critical].map(Step::Work);
    assert_eq!(*late.borrow(), [job, guest, critical, Step::Settings, Step::Card, Step::Radios, Step::Lights]);
}

/// The battery can be empty in the middle of it.
#[test]
fn what_a_person_wants_erased_is_erased_whoever_ends_the_device() {
    let (ending, parts, late) = (Whole::new(), Pretend::new(false), RefCell::default());
    let mut tasks = Tasks::new();
    tasks.add(run(&ending, &parts, &late));
    tasks.add(async {
        let _working = ending.begin(Kind::Critical).expect("the device is on");
        let clock: &dyn Clock = &parts.clock;
        clock.sleep(5_000).await;
        ending.ask(End { next: Next::Again, settings: Settings::Erased(Some(Wiped::Whole)) });
    });
    tasks.run_for(&parts.clock, 1_000);
    ending.ask(End::then(Next::Off));
    tasks.run_for(&parts.clock, 10_000);
    let done: Vec<_> = parts.done.borrow().iter().map(|(what, _)| *what).collect();
    assert_eq!(done, ["erased, and told", "card", "radios", "lights", "off"]);
}
