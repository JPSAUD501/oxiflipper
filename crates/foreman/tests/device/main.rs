// SPDX-License-Identifier: GPL-3.0-only

//! A shell and the tasks that work for it, from the key to what is free again.

mod made_up;

use std::{
    cell::{Cell, RefCell},
    future::pending,
    task::{Context, Poll, Waker},
};

use made_up::{System, Work, jobs};
use oxiflipper_app::Needs;
use oxiflipper_design::Key;
use oxiflipper_foreman::{Foreman, Spot};
use oxiflipper_pretend::{Clock, Device, Tasks};
use oxiflipper_protocol::oxi::{ProblemCode, ScreenContent};
use oxiflipper_ui::{By, Ending, Order, Place, Settings, Shell, Told};

type Jobs = Foreman<System, 4, 1>;

/// How long one code of a signal takes.
const CODE: u64 = 40;

/// What the radio did, in order.
#[derive(Default)]
struct Radio {
    is_on: Cell<bool>,
    did: RefCell<Vec<&'static str>>,
}

/// Turned on for one job, so it is off when the job is over, however that came.
struct On<'r>(&'r Radio);

impl Radio {
    fn turn_on(&self, what: &'static str) -> On<'_> {
        assert!(!self.is_on.replace(true), "somebody else still has it");
        self.did.borrow_mut().push(what);
        On(self)
    }
}

impl Drop for On<'_> {
    fn drop(&mut self) {
        self.0.is_on.set(false);
        self.0.did.borrow_mut().push("rest");
    }
}

struct Desk<'d> {
    shell: Shell<System>,
    jobs: &'d Jobs,
    radio: &'d Radio,
    clock: Clock,
    tasks: Tasks<'d>,
    /// The number of each job that is over, whether it gave way, and how it ended.
    ended: Vec<(u32, bool, Ending)>,
}

const fn needs(_: &Work) -> Needs {
    Needs::SUBGHZ
}

async fn work(jobs: &Jobs, radio: &Radio, clock: Clock, spot: Spot) {
    let clock: &dyn oxiflipper_ports::Clock = &clock;
    jobs.work(spot, clock, async |running, order| {
        let (stop, tell) = (running.stop(), running.tell::<jobs::Found>());
        let work = match &order.work {
            Work::Trial(work) => work,
            Work::Other(no) => match *no {},
        };
        match *work {
            jobs::Work::Listen => {
                let _on = radio.turn_on("listen");
                tell.fact(jobs::Found(1)).await;
                match stop.race(pending::<()>).await {
                    Ok(()) => Ending::Done,
                    Err(_) => Ending::Stopped,
                }
            }
            jobs::Work::Send => {
                let _on = radio.turn_on("send");
                loop {
                    if stop.race(|| clock.sleep(CODE)).await.is_err() {
                        return Ending::Stopped;
                    }
                    radio.did.borrow_mut().push("code");
                    if !stop.is_wanted() {
                        return Ending::Done;
                    }
                }
            }
            jobs::Work::Fail => Ending::Failed(ProblemCode::NotFound),
            _ => Ending::Done,
        }
    })
    .await;
}

impl<'d> Desk<'d> {
    fn new(jobs: &'d Jobs, radio: &'d Radio) -> Self {
        let clock = Device::new().clock;
        let mut tasks = Tasks::new();
        for spot in [Spot::Front, Spot::Beside(0)] {
            tasks.add(work(jobs, radio, clock.clone(), spot));
        }
        let shell = Shell::new(System::default(), Settings::default());
        let mut desk = Self { shell, jobs, radio, clock, tasks, ended: Vec::new() };
        desk.wait(1000);
        desk
    }

    fn wait(&mut self, milliseconds: u64) {
        for _ in 0..milliseconds / 10 {
            self.tasks.run_for(&self.clock, 10);
            while let Poll::Ready(heard) = self.jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
                if let Told::Over(ending) = heard.told {
                    self.ended.push((heard.number, heard.gave_way, ending));
                }
                self.shell.tell(heard.number, heard.told);
                self.jobs.round(&mut self.shell, needs);
            }
            self.shell.tick(self.now());
            self.shell.picture();
            self.jobs.round(&mut self.shell, needs);
        }
    }

    fn now(&self) -> u32 {
        self.clock.time().try_into().expect("the test is short")
    }

    fn down(&mut self, key: Key) {
        self.shell.down(key, self.now());
        self.jobs.round(&mut self.shell, needs);
    }

    fn up(&mut self, key: Key) {
        self.shell.up(key, self.now());
        self.jobs.round(&mut self.shell, needs);
    }

    fn press(&mut self, key: Key) {
        self.down(key);
        self.wait(50);
        self.up(key);
        self.wait(700);
    }

    fn choose(&mut self, work: jobs::Work) {
        let row = jobs::ROWS.iter().position(|(other, _)| *other == work).expect("it has a row");
        (0..row).for_each(|_| self.press(Key::Down));
    }

    fn title(&mut self) -> String {
        self.shell.look(0).lend(|screen| screen.title.map(|title| title.text.to_owned())).unwrap_or_default()
    }

    fn did(&self) -> Vec<&'static str> {
        self.radio.did.borrow().clone()
    }

    /// Something that listens beside the screen for this one.
    fn listens_beside(&mut self, by: By) -> u32 {
        let number = self.jobs.number();
        let work = Work::Trial(jobs::Work::Listen);
        let order = Order { number, work, by, permit: None, place: Place::default(), beside: None };
        self.jobs.start_beside(0, order, Needs::SUBGHZ).expect("it is free");
        self.wait(10);
        number
    }
}

#[test]
fn back_stops_a_job_and_the_same_key_begins_another() {
    let (jobs, radio) = (Jobs::new(), Radio::default());
    let mut desk = Desk::new(&jobs, &radio);
    for _ in 0..2 {
        desk.press(Key::Ok);
        assert_eq!((desk.title().as_str(), radio.is_on.get()), ("Heard 1", true));
        desk.press(Key::Back);
        assert_eq!((desk.title().as_str(), radio.is_on.get(), jobs.front()), ("Still", false, None));
    }
    assert_eq!(desk.did(), ["listen", "rest", "listen", "rest"]);
}

#[test]
fn a_key_that_is_let_go_ends_the_code_and_back_does_not_wait_for_it() {
    for (key, did) in [(Key::Ok, &["send", "code", "rest"][..]), (Key::Back, &["send", "rest"])] {
        let (jobs, radio) = (Jobs::new(), Radio::default());
        let mut desk = Desk::new(&jobs, &radio);
        desk.choose(jobs::Work::Fail);
        desk.down(Key::Ok);
        let begins = (0..200).any(|_| {
            desk.wait(10);
            !desk.did().is_empty()
        });
        assert!(begins);
        if key == Key::Ok {
            desk.up(key);
        } else {
            desk.down(key);
        }
        desk.wait(2000);
        assert_eq!(desk.did(), did);
    }
}

#[test]
fn a_job_that_fails_says_why_and_does_not_begin_again() {
    let (jobs, radio) = (Jobs::new(), Radio::default());
    let mut desk = Desk::new(&jobs, &radio);
    desk.choose(jobs::Work::Fail);
    desk.press(Key::Ok);
    desk.wait(1000);
    assert_eq!(desk.title(), "Failed");
    assert_eq!(desk.ended, [(1, false, Ending::Failed(ProblemCode::NotFound))]);
}

#[test]
fn what_a_person_opens_gets_its_room_from_what_listens_beside_it() {
    let (jobs, radio) = (Jobs::new(), Radio::default());
    let mut desk = Desk::new(&jobs, &radio);
    let beside = desk.listens_beside(By::Person);
    desk.press(Key::Ok);
    assert_eq!(desk.did(), ["listen", "rest", "listen"], "never both at once");
    assert_eq!(desk.ended, [(beside, true, Ending::Stopped)]);
    assert_eq!((desk.title().as_str(), jobs.beside(0)), ("Heard 1", None));
}

#[test]
fn a_program_pushes_aside_only_what_is_of_a_program() {
    for (whose, title) in [(By::Person, "Failed"), (By::Agent, "Heard 1")] {
        let (jobs, radio) = (Jobs::new(), Radio::default());
        let mut desk = Desk::new(&jobs, &radio);
        let beside = desk.listens_beside(whose);
        let node = desk.shell.look(0).lend(|screen| {
            let ScreenContent::Rows(rows) = screen.content else { panic!("it is a list") };
            rows.rows[0].node
        });
        desk.shell.choose(0, node).expect("a program may do that");
        desk.wait(1000);
        assert_eq!(desk.title(), title);
        assert_eq!(jobs.beside(0), (whose == By::Person).then_some(beside));
    }
}
