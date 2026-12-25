//! What the firmware does around the jobs, with a pretend device: the task of the card, the task that works, and a link.

use std::cell::{Cell, RefCell};
use std::task::{Context, Poll, Waker};

use oxiflipper_app::{By, Job, Needs, News, Reach, Runner, Why};
use oxiflipper_link::{Areas, End, Link, MOST_PAIRINGS};
use oxiflipper_ports::{Desk, Files, Folder, Permit, Sender, Slot, serve};
use oxiflipper_pretend::{Device, Tasks};
use oxiflipper_protocol::oxi::JobFound;
use oxiflipper_storage::Storage;

use crate::jobs::{Fact, Held, learn, save, send};

pub const FOLDER: Folder = Folder::new("infrared");
pub const REMOTE: &str = "tv.ir";
pub const ON_CARD: &str = "infrared/tv.ir";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Work {
    Learn,
    Save { name: &'static str },
    Send { button: usize },
}

impl Work {
    pub const ALL: [Self; 3] = [Self::Learn, Self::Save { name: "A" }, Self::Send { button: 0 }];

    fn job(self, number: u32) -> Job<Self> {
        let (reach, needs) = match self {
            Self::Learn => (Reach::Reads, Needs::INFRARED),
            Self::Save { .. } => (Reach::Reads, Needs::NOTHING),
            Self::Send { .. } => (Reach::Sends, Needs::INFRARED),
        };
        Job { number, by: By::Person, reach, needs, work: self }
    }
}

/// The key that was pressed on a screen that says what it sends.
struct Pressed;

impl Permit for Pressed {}

pub type Jobs = Runner<Work, Fact, 2>;

/// What lives in a `static` of the firmware.
pub struct Room {
    pub device: Device,
    pub jobs: Jobs,
    desks: [Desk; 2],
    is_mounted: Cell<bool>,
}

impl Room {
    pub fn new() -> Self {
        Self {
            device: Device::new(),
            jobs: Jobs::new(),
            desks: [Desk::new(), Desk::new()],
            is_mounted: Cell::new(false),
        }
    }
}

pub struct Stage<'r> {
    room: &'r Room,
    pub tasks: Tasks<'r>,
    pub link: RefCell<Link<1>>,
    worker: usize,
    pub steps: usize,
    news: Vec<(u32, News<Fact>)>,
}

/// Everything that a job may have was given back.
#[track_caller]
pub fn nothing_is_borrowed(room: &Room) {
    assert!(!room.device.ear.is_listening(), "it still listens");
    assert!(!room.device.emitter.is_sending(), "it still sends");
    let _all = room.jobs.lend(Needs::SUBGHZ_OUTSIDE.and(Needs::SERIAL).expect("they share nothing")).expect("free");
}

impl<'r> Stage<'r> {
    pub fn new(room: &'r Room) -> Self {
        let mut tasks = Tasks::new();
        tasks.add(async {
            let mut storage = Storage::new(room.device.card.clone());
            serve(&mut storage, &[&room.desks[0], &room.desks[1]], &room.device.clock).await
        });
        let link = RefCell::new(Link::new(Areas::NONE, [None; MOST_PAIRINGS], 1));
        let worker = tasks.add(work(room));
        let mut stage = Self { room, tasks, link, worker, steps: 0, news: Vec::new() };
        stage.mount();
        stage
    }

    /// The card is in the slot again.
    pub fn mount(&mut self) {
        let Room { desks, is_mounted, .. } = self.room;
        is_mounted.set(false);
        self.tasks.add(async {
            is_mounted.set(Slot::new(&desks[1]).mount().await.is_ok());
        });
        self.tasks.settle();
        assert!(is_mounted.get());
    }

    /// Starts a job of the person, with the number that the link gives.
    pub fn start(&mut self, work: Work) -> u32 {
        let number = self.link.borrow_mut().begin("infrared").expect("nothing else runs");
        self.room.jobs.start(work.job(number)).expect("nothing else runs");
        number
    }

    /// One turn of the device: a task that is awake, or else the time until the next one. It says no when nothing is
    /// left to happen.
    pub fn step(&mut self) -> bool {
        let clock = &self.room.device.clock;
        let goes_on = self.tasks.step() || {
            let next = clock.next();
            next.into_iter().for_each(|next| clock.set_time(next));
            next.is_some()
        };
        self.steps += usize::from(goes_on);
        self.look();
        goes_on
    }

    /// The screen and the link take what was told.
    pub fn look(&mut self) {
        while let Poll::Ready((number, news)) = self.room.jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
            if let News::Ended(end) = news {
                let end = if end.why.is_some() { End::Stopped } else { End::Done };
                self.link.borrow_mut().end(number, end, JobFound::default());
            }
            self.news.push((number, news));
        }
    }

    /// Goes on until nothing is left to happen.
    pub fn finish(&mut self) {
        const MANY: usize = 100_000;
        assert!((0..MANY).any(|_| !self.step()), "it never ends");
    }

    pub fn is_over(&self) -> bool {
        self.room.jobs.front().is_none()
    }

    /// The firmware drops the task that works, and starts it again.
    pub fn restart_worker(&mut self) {
        self.tasks.drop(self.worker);
        self.worker = self.tasks.add(work(self.room));
    }

    pub fn take_news(&mut self) -> Vec<(u32, News<Fact>)> {
        std::mem::take(&mut self.news)
    }

    /// Does a job to its end, and gives the facts that it told.
    pub fn does(&mut self, work: Work) -> Vec<Fact> {
        self.take_news();
        let number = self.start(work);
        self.finish();
        self.facts(number)
    }

    /// The facts since the last time, which are all of this job. The last piece of news is its end.
    #[track_caller]
    pub fn facts(&mut self, number: u32) -> Vec<Fact> {
        let mut news = self.take_news();
        assert!(matches!(news.pop(), Some((_, News::Ended(_)))), "it did not end");
        assert!(news.iter().all(|(of, _)| *of == number), "news of another job");
        news.into_iter()
            .filter_map(|(_, news)| match news {
                News::Fact(fact) => Some(fact),
                _ => None,
            })
            .collect()
    }

    pub fn stop(&self, why: Why) {
        if let Some(number) = self.room.jobs.front() {
            self.room.jobs.stop(number, why);
        }
    }
}

/// The task that has the drivers.
async fn work(room: &Room) {
    let mut held = Held::new();
    loop {
        let running = room.jobs.next().await;
        let (stop, tell) = (running.stop(), running.tell::<Fact>());
        let clock = &room.device.clock;
        let path = FOLDER.path(REMOTE).expect("a name");
        match running.job().work {
            Work::Learn => {
                let mut ear = room.device.ear.clone();
                running.run(clock, || learn(&mut ear, stop, &mut held, &tell)).await;
            }
            Work::Save { name } => {
                let files = Files::new(&room.desks[0]);
                running.run(clock, || save(files, path, name, &held, stop, &tell)).await;
            }
            Work::Send { button } => {
                let mut emitter = room.device.emitter.clone();
                let sender = Sender::new(&mut emitter, &Pressed, stop);
                let files = Files::new(&room.desks[0]);
                running.run(clock, || send(files, sender, path, button, &mut held, stop, &tell)).await;
            }
        }
    }
}
