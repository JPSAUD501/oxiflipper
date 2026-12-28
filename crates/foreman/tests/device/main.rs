// SPDX-License-Identifier: GPL-3.0-only

//! A shell and the tasks that work for it, from the key to what is free again.

mod made_up;

use std::{
    cell::{Cell, RefCell},
    future::pending,
    mem::take,
    task::{Context, Poll, Waker},
};

use made_up::{Areas, Found, Held, System, Work, jobs, radio};
use oxiflipper_app::Tell;
use oxiflipper_design::Key;
use oxiflipper_foreman::{BESIDE, Counting, Foreman, Numbers, Side, Spot};
use oxiflipper_pretend::{Clock, Device, Heap, Tasks};
use oxiflipper_protocol::oxi::{ProblemCode, Request, ScreenContent, TagRead, TagReadTechnology, TagReadWay};
use oxiflipper_ui::{Beside, Ending, Order, Settings, Shell, Told, settings::LockAfter};

type App = System<Heap>;
type Jobs = Foreman<Areas, 4, 4, Held<Heap>>;

/// How long one code of a signal takes.
const CODE: u64 = 40;

/// The first number of what a program asks for.
const PROGRAM: u32 = 1000;

const LOOK: Request<'_> = Request::TagRead(TagRead { technology: TagReadTechnology::Nfc, way: TagReadWay::AnyWay });

const BUSY: Ending = Ending::Failed(ProblemCode::Busy);

/// What the jobs did, in order.
#[derive(Default)]
struct Log {
    has_radio: Cell<bool>,
    /// Those that begin from now on do not end when they are told to.
    is_slow: Cell<bool>,
    did: RefCell<Vec<&'static str>>,
}

/// Turned on for one job, so it is off when the job is over, however that came.
struct On<'l>(&'l Log);

impl Log {
    fn says(&self, what: &'static str) {
        self.did.borrow_mut().push(what);
    }

    fn turn_on(&self, what: &'static str) -> On<'_> {
        assert!(!self.has_radio.replace(true), "somebody else still has it");
        self.says(what);
        On(self)
    }
}

impl Drop for On<'_> {
    fn drop(&mut self) {
        self.0.has_radio.set(false);
        self.0.says("rest");
    }
}

/// Numbers what a program asks for, and all else as [`Counting`] does.
struct Link<'d> {
    counting: Counting<'d>,
    /// What a program asked for and did not begin yet.
    asked: Vec<u32>,
    /// The number of each job that is over, and how it ended.
    ended: Vec<(u32, Ending)>,
}

impl Numbers<App> for Link<'_> {
    fn order(&mut self, shell: &mut Shell<App>) -> Option<Order<<App as oxiflipper_ui::App>::Work>> {
        while let Some(number) = self.asked.pop() {
            match shell.ask(number, &LOOK, None) {
                Ok(order) => return Some(order),
                Err(code) => self.ended.push((number, Ending::Failed(code))),
            }
        }
        self.counting.order(shell)
    }

    fn number_beside(&mut self) -> u32 {
        Numbers::<App>::number_beside(&mut self.counting)
    }

    fn tell(&mut self, number: u32, told: Told<Found>, shell: &mut Shell<App>) {
        if let Told::Over(ending) = told {
            self.ended.push((number, ending));
        }
        self.counting.tell(number, told, shell);
    }

    fn back(&mut self, shell: &mut Shell<App>) {
        self.counting.back(shell);
    }
}

struct Desk<'d> {
    shell: Shell<App>,
    jobs: &'d Jobs,
    log: &'d Log,
    clock: &'d Clock,
    link: Link<'d>,
    tasks: Tasks<'d>,
}

/// What there is to work with, for as long as one test takes.
struct Room {
    jobs: Jobs,
    log: Log,
    clock: Clock,
}

async fn work(jobs: &Jobs, log: &Log, clock: &dyn oxiflipper_ports::Clock, spot: Spot) {
    jobs.work_with(spot, clock, async |running, order, held| {
        let stop = running.stop();
        let until_stopped = async || {
            if log.is_slow.get() {
                pending::<()>().await;
            }
            stop.race(pending::<()>).await.map_or(Ending::Stopped, |()| Ending::Done)
        };
        match &order.work {
            Work::Trial(jobs::Work::Listen) => {
                let _on = log.turn_on("listen");
                running.tell().fact(jobs::Found(1)).await;
                until_stopped().await
            }
            Work::Trial(jobs::Work::Send) => {
                let _on = log.turn_on("send");
                loop {
                    if stop.race(|| clock.sleep(CODE)).await.is_err() {
                        return Ending::Stopped;
                    }
                    log.says("code");
                    if !stop.is_wanted() {
                        return Ending::Done;
                    }
                }
            }
            Work::Trial(_) => Ending::Failed(ProblemCode::NotFound),
            Work::Radio(radio::Work::Power | radio::Work::Beacon) => until_stopped().await,
            Work::Radio(work) => {
                let _on = log.turn_on(match work {
                    radio::Work::Sweep { .. } => "sweep",
                    radio::Work::Look => "look",
                    _ => "listen beside",
                });
                if let Some(Held::Radio(held)) = held {
                    held.jobs += 1;
                    let tell: Tell<'_, radio::Found> = running.tell();
                    tell.fact(radio::Found(held.jobs)).await;
                }
                until_stopped().await
            }
        }
    })
    .await;
}

impl Room {
    fn new() -> Self {
        Self { jobs: Jobs::new(), log: Log::default(), clock: Device::new().clock }
    }

    fn desk(&self) -> Desk<'_> {
        let Self { jobs, log, clock } = self;
        let mut tasks = Tasks::new();
        for spot in [Spot::Front].into_iter().chain(Side::ALL.map(Spot::Beside)) {
            tasks.add(work(jobs, log, clock, spot));
        }
        let mut settings = Settings::default();
        settings.lock.after = LockAfter::Never;
        let shell = Shell::new(App::default(), settings);
        let link = Link { counting: Counting::new(clock), asked: Vec::new(), ended: Vec::new() };
        let mut desk = Desk { shell, jobs, log, clock, link, tasks };
        desk.wait(1000);
        desk
    }

    /// The person is in the area with the radio, which listens beside its screen.
    fn radio(&self) -> Desk<'_> {
        let mut desk = self.desk();
        desk.press(Key::Right);
        assert_eq!((desk.title().as_str(), desk.did()), ("Jobs 1", vec!["listen beside"]));
        desk
    }
}

impl Desk<'_> {
    fn wait(&mut self, milliseconds: u64) {
        for _ in 0..milliseconds / 10 {
            self.tasks.run_for(self.clock, 10);
            self.hear();
            self.shell.tick(self.now());
            self.shell.picture();
            self.round();
        }
    }

    /// All the news that there is, before anything new begins.
    fn hear(&mut self) {
        while let Poll::Ready(heard) = self.jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
            self.jobs.hear(heard, &mut self.shell, &mut self.link);
        }
    }

    fn round(&mut self) {
        self.jobs.round_with(&mut self.shell, &mut self.link);
    }

    fn now(&self) -> u32 {
        self.clock.time().try_into().expect("the test is short")
    }

    fn down(&mut self, key: Key) {
        match key {
            Key::Back => self.link.back(&mut self.shell),
            _ => self.shell.down(key, self.now()),
        }
        self.round();
    }

    fn up(&mut self, key: Key) {
        self.shell.up(key, self.now());
        self.round();
    }

    fn press(&mut self, key: Key) {
        self.down(key);
        self.wait(50);
        self.up(key);
        self.wait(700);
    }

    /// Presses OK on this row, from the first one.
    fn choose(&mut self, row: usize) {
        (0..row).for_each(|_| self.press(Key::Down));
        self.press(Key::Ok);
    }

    /// A program does what OK does on this row.
    fn chooses_as_program(&mut self, row: usize) {
        let node = self.shell.look(0).lend(|screen| {
            let ScreenContent::Rows(rows) = screen.content else { panic!("it is a list") };
            rows.rows[row].node
        });
        self.shell.choose(0, node).expect("a program may do that");
        self.wait(1000);
    }

    /// A program asks for what has no screen.
    fn ask(&mut self, number: u32) {
        self.link.asked.push(number);
        self.round();
        self.wait(10);
    }

    fn title(&mut self) -> String {
        self.shell.look(0).lend(|screen| screen.title.map(|title| title.text.to_owned())).unwrap_or_default()
    }

    /// Since the last time that somebody asked.
    fn did(&self) -> Vec<&'static str> {
        take(&mut self.log.did.borrow_mut())
    }

    /// Since the last time that somebody asked.
    fn ended(&mut self) -> Vec<(u32, Ending)> {
        take(&mut self.link.ended)
    }

    /// Which places are taken.
    fn beside(&self) -> Vec<Side> {
        Side::ALL.into_iter().filter(|side| self.jobs.beside(*side).is_some()).collect()
    }
}

fn row(work: jobs::Work) -> usize {
    jobs::ROWS.iter().position(|(other, _)| *other == work).expect("it has a row")
}

const POWER: usize = 0;
const SWEEP: usize = 2;

#[test]
fn back_stops_a_job_and_the_same_key_begins_another() {
    let room = Room::new();
    let mut desk = room.desk();
    for number in [1, 2] {
        desk.press(Key::Ok);
        assert_eq!((desk.title().as_str(), desk.did()), ("Heard 1", vec!["listen"]));
        desk.press(Key::Back);
        assert_eq!((desk.title().as_str(), desk.did()), ("Still", vec!["rest"]));
        assert_eq!((desk.jobs.front(), desk.ended()), (None, vec![(number, Ending::Stopped)]));
    }
}

#[test]
fn a_key_that_is_let_go_ends_the_code_and_back_does_not_wait_for_it() {
    for (key, did) in [(Key::Ok, &["send", "code", "rest"][..]), (Key::Back, &["send", "rest"])] {
        let room = Room::new();
        let mut desk = room.desk();
        (0..row(jobs::Work::Fail)).for_each(|_| desk.press(Key::Down));
        desk.down(Key::Ok);
        let begins = (0..200).any(|_| {
            desk.wait(10);
            desk.log.has_radio.get()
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
    let room = Room::new();
    let mut desk = room.desk();
    desk.choose(row(jobs::Work::Fail));
    desk.wait(1000);
    assert_eq!(desk.title(), "Failed");
    assert_eq!(desk.ended(), [(1, Ending::Failed(ProblemCode::NotFound))]);
}

#[test]
fn what_listens_gives_way_to_the_screen_and_goes_on_after_it() {
    let room = Room::new();
    let mut desk = room.radio();
    desk.choose(SWEEP);
    assert_eq!(desk.did(), ["rest", "sweep"], "never both at once");
    assert_eq!(desk.title(), "Jobs 2", "it has what the other one had");
    let front = desk.jobs.front();
    desk.press(Key::Up);
    assert_eq!((desk.jobs.front(), desk.did()), (front, vec![]), "another speed is the same job");
    desk.press(Key::Back);
    assert_eq!((desk.title().as_str(), desk.did()), ("Jobs 3", vec!["rest", "listen beside"]));
    assert_eq!(desk.ended(), [(1, Ending::Stopped)], "nobody hears of the one that waited");
}

/// The old job has a second to end, and the person does not wait for that.
#[test]
fn back_takes_away_an_order_that_waits() {
    let room = Room::new();
    room.log.is_slow.set(true);
    let mut desk = room.radio();
    room.log.is_slow.set(false);
    (0..SWEEP).for_each(|_| desk.press(Key::Down));
    desk.down(Key::Ok);
    desk.up(Key::Ok);
    desk.wait(100);
    assert!(desk.jobs.front() == Some(1) && desk.did().is_empty(), "it waits for the radio");
    desk.down(Key::Back);
    desk.up(Key::Back);
    desk.wait(100);
    assert_eq!((desk.jobs.front(), desk.ended()), (None, vec![(1, Ending::Stopped)]));
    desk.wait(1500);
    assert_eq!(desk.did(), ["rest", "listen beside"], "the sweep never began");
    assert_eq!(desk.title(), "Jobs 2", "and what the area keeps came back from both");
}

#[test]
fn a_program_pushes_aside_only_what_is_of_a_program() {
    let room = Room::new();
    let mut desk = room.radio();
    desk.chooses_as_program(SWEEP);
    assert_eq!((desk.title().as_str(), desk.did(), desk.ended()), ("Failed", vec![], vec![(1, BUSY)]));

    let room = Room::new();
    let mut desk = room.desk();
    desk.shell.open("radio", None).expect("it is there");
    desk.wait(3000);
    desk.chooses_as_program(SWEEP);
    assert_eq!((desk.title().as_str(), desk.did()), ("Jobs 2", vec!["listen beside", "rest", "sweep"]));
}

/// It does not wait, neither for its room nor to go on: the program hears of it each time.
#[test]
fn what_a_program_asked_for_is_refused_or_ends_as_busy() {
    let room = Room::new();
    let mut desk = room.desk();
    desk.ask(PROGRAM);
    desk.ask(PROGRAM + 1);
    assert_eq!(desk.ended(), [(PROGRAM + 1, BUSY)], "one at a time");
    desk.press(Key::Ok);
    assert_eq!((desk.did(), desk.ended()), (vec!["look", "rest", "listen"], vec![(PROGRAM, BUSY)]));
    desk.ask(PROGRAM + 2);
    assert_eq!((desk.did(), desk.ended()), (vec![], vec![(PROGRAM + 2, BUSY)]));
    desk.press(Key::Back);
    // Back stops the program as well, which has to leave the person alone for a while.
    desk.ask(PROGRAM + 3);
    assert_eq!(desk.ended()[1..], [(PROGRAM + 3, Ending::Failed(ProblemCode::StoppedByPerson))]);
    desk.wait(10_000);
    desk.ask(PROGRAM + 4);
    assert_eq!((desk.did(), desk.beside()), (vec!["rest", "look"], vec![Side::Asked]));
}

#[test]
fn the_lock_ends_what_listens_and_keeps_what_the_person_turned_on() {
    let room = Room::new();
    let mut desk = room.radio();
    desk.choose(POWER);
    desk.shell.turn_for_program(Beside::Beacon, true).expect("a program may do that");
    desk.choose(SWEEP);
    assert_eq!(desk.beside(), [Side::FiveVolts, Side::Beacon]);
    desk.did();

    // The one in front and one beside it end in the same round.
    desk.shell.lock();
    desk.round();
    desk.tasks.settle();
    desk.hear();
    desk.round();
    assert_eq!((desk.jobs.front(), desk.beside()), (None, vec![Side::FiveVolts]));
    let [(1, Ending::Stopped), (beacon, Ending::Stopped)] = desk.ended()[..] else { panic!("both ended") };
    assert!(beacon >= BESIDE);
    desk.wait(3000);
    assert_eq!(desk.did(), ["rest"], "nothing listens behind the lock");
}

#[test]
fn a_program_that_goes_away_leaves_what_the_person_does() {
    let room = Room::new();
    let mut desk = room.desk();
    desk.press(Key::Right);
    desk.choose(POWER);
    desk.press(Key::Back);
    desk.shell.turn_for_program(Beside::Beacon, true).expect("a program may do that");
    desk.wait(100);
    desk.log.is_slow.set(true);
    desk.did();
    desk.ended();
    desk.ask(PROGRAM);
    assert_eq!(desk.beside(), [Side::FiveVolts, Side::Beacon, Side::Asked]);

    // One of the two does not end by itself, and the next program finds its place taken until it is dropped.
    desk.shell.program_left();
    desk.round();
    desk.wait(100);
    assert_eq!((desk.beside(), desk.ended().len()), (vec![Side::FiveVolts, Side::Asked], 1));
    desk.ask(PROGRAM + 1);
    assert_eq!(desk.ended(), [(PROGRAM + 1, BUSY)]);
    desk.wait(1500);
    assert_eq!((desk.did(), desk.ended()), (vec!["look", "rest"], vec![(PROGRAM, Ending::Stopped)]));
    desk.ask(PROGRAM + 2);
    assert_eq!(desk.beside(), [Side::FiveVolts, Side::Asked]);
}
