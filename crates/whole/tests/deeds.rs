// SPDX-License-Identifier: GPL-3.0-only

//! A job that asks for something of the whole device, and may go away before it is done.

use std::{
    cell::RefCell,
    task::{Context, Poll},
};

use oxiflipper_ports::{
    Clock, Permit,
    machine::{Ask, Chip, Deed, Erase, Machine, Told, Trouble, Whole},
};
use oxiflipper_pretend::{Clock as Hands, Device, Tasks};
use oxiflipper_whole::Deeds;

struct Pretend {
    clock: Hands,
    deeds: Deeds,
    /// What it begins, and what it brings to its end.
    done: RefCell<Vec<(Deed, bool)>>,
}

impl Pretend {
    fn new() -> Self {
        Self { clock: Device::new().clock, deeds: Deeds::new(), done: RefCell::default() }
    }

    /// Four steps, of a second each.
    async fn serve(&self) {
        self.deeds
            .serve(async |what, progress| {
                self.done.borrow_mut().push((what, false));
                let clock: &dyn Clock = &self.clock;
                for step in 1..=4 {
                    clock.sleep(1_000).await;
                    progress(step, 4);
                }
                self.done.borrow_mut().push((what, true));
                if what == Deed::Release { Err(Trouble::NoCard) } else { Ok(Told::Done) }
            })
            .await
    }
}

impl Machine for Pretend {
    fn chip(&self) -> Chip {
        Chip { target: 7, end: 215, options: [0; 128], radio: None }
    }

    fn poll_do(
        &self,
        cx: &mut Context<'_>,
        what: &Deed,
        progress: &mut dyn FnMut(u32, u32),
    ) -> Poll<Result<Told, Trouble>> {
        self.deeds.poll_do(cx, what, progress)
    }

    fn give_up(&self) {
        self.deeds.give_up();
    }
}

struct Yes;
impl Permit for Yes {}

type Said = RefCell<Vec<Result<Told, Trouble>>>;

async fn ask(device: &Pretend, what: Ask, steps: &RefCell<Vec<u32>>, said: &Said) {
    let answer = Whole::new(device).ask(what, &mut |done, _| steps.borrow_mut().push(done)).await;
    said.borrow_mut().push(answer);
}

async fn erase(device: &Pretend, said: &Said) {
    let answer = Whole::new(device).erase(&Yes, Erase::Settings, &mut |_, _| {}).await;
    said.borrow_mut().push(answer);
}

#[test]
fn one_after_the_other_and_each_hears_its_own_answer() {
    let (device, steps, said) = (Pretend::new(), RefCell::default(), Said::default());
    let mut tasks = Tasks::new();
    tasks.add(device.serve());
    tasks.add(async {
        ask(&device, Ask::Measure, &steps, &said).await;
        ask(&device, Ask::Release, &steps, &said).await;
    });
    tasks.run_for(&device.clock, 8_000);
    assert_eq!(*steps.borrow(), [1, 2, 3, 1, 2, 3]);
    assert_eq!(*said.borrow(), [Ok(Told::Done), Err(Trouble::NoCard)]);
}

#[test]
fn what_nobody_waits_for_is_dropped_and_the_next_one_begins() {
    let (device, steps, said) = (Pretend::new(), RefCell::default(), Said::default());
    let mut tasks = Tasks::new();
    tasks.add(device.serve());
    let first = tasks.add(ask(&device, Ask::Measure, &steps, &said));
    tasks.run_for(&device.clock, 1_500);
    tasks.drop(first);
    // The same again, before the first one had the time to end, starts from the beginning.
    tasks.add(ask(&device, Ask::Measure, &steps, &said));
    tasks.run_for(&device.clock, 4_000);
    let measure = Deed::Measure;
    assert_eq!(*device.done.borrow(), [(measure, false), (measure, false), (measure, true)]);
    assert_eq!(said.borrow().len(), 1);
}

#[test]
fn an_erase_goes_on_to_its_end_and_others_wait_for_that() {
    let (device, steps, said) = (Pretend::new(), RefCell::default(), Said::default());
    let mut tasks = Tasks::new();
    tasks.add(device.serve());
    let first = tasks.add(erase(&device, &said));
    tasks.run_for(&device.clock, 1_500);
    tasks.drop(first);
    tasks.add(ask(&device, Ask::Facts, &steps, &said));
    tasks.run_for(&device.clock, 10_000);
    let erase = Deed::Erase(Erase::Settings);
    let order = [(erase, false), (erase, true), (Deed::Facts, false), (Deed::Facts, true)];
    assert_eq!(*device.done.borrow(), order);
    assert_eq!(*said.borrow(), [Ok(Told::Done)], "nobody else gets the answer of the one that is gone");
}
