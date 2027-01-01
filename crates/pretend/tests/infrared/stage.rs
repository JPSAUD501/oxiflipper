//! What the firmware does around the jobs, with a pretend device: who decides what is done, a link with programs, and the
//! task of the card.

use std::cell::{Cell, RefCell};
use std::task::{Context, Poll, Waker};

use oxiflipper_app::{InUse, Job, Needs, News, Runner, Why};
use oxiflipper_client::{
    oxi::{Message, message::Body},
    pb::{Main, main::Content},
    request, result,
};
use oxiflipper_link::{
    Area, Areas, Decision, End, MOST_PAIRINGS, Manners, SessionId,
    typed::{self as link, Link},
};
use oxiflipper_ports::{self as ports, Desk, Folder, Random as _, Slot, serve};
use oxiflipper_pretend::{Device, Tasks};
use oxiflipper_protocol::{
    Written,
    oxi::{ActorWay, Effect, Operation, ProblemCode},
};
use oxiflipper_storage::Storage;
use prost::Message as _;
use serde_json::{Value, json};

use crate::{jobs::Fact, worker::work};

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

    const fn effect(self) -> Effect {
        match self {
            Self::Learn => Effect::Listens,
            Self::Save { .. } => Effect::Changes,
            Self::Send { .. } => Effect::Sends,
        }
    }

    const fn needs(self) -> Needs {
        match self {
            Self::Learn | Self::Send { .. } => Needs::INFRARED,
            Self::Save { .. } => Needs::NOTHING,
        }
    }
}

/// As the one of the shell: it cannot be copied, and nobody outside of this file can make one.
pub struct Permit(());

impl ports::Permit for Permit {}

/// What is to be done, and what lets it.
pub struct Order {
    pub work: Work,
    pub permit: Option<Permit>,
}

impl Order {
    /// A key was pressed on a screen that says what it does, or a program that the person paired asked for it.
    fn asked(work: Work) -> Self {
        Self { work, permit: (work.effect() > Effect::Listens).then_some(Permit(())) }
    }
}

pub type Jobs = Runner<Order, Fact, 2>;

/// What lives in a `static` of the firmware.
pub struct Room {
    pub device: Device,
    pub jobs: Jobs,
    pub desks: [Desk; 2],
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
    pub link: Link<'static, 2>,
    worker: usize,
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
            let storage = RefCell::new(Storage::new(room.device.card.clone()));
            serve(
                async || storage.borrow_mut(),
                &[&room.desks[0], &room.desks[1]],
                Box::leak(Box::default()),
                &room.device.clock,
            )
            .await
        });
        let areas = Areas::NONE.with(Area::Signals);
        let link = Link::new(Box::leak(Box::default()), areas, [None; MOST_PAIRINGS], 1);
        let worker = tasks.add(work(room));
        let mut stage = Self { room, tasks, link, worker, news: Vec::new() };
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

    /// The person presses a key, and the job gets the number that the link gives.
    pub fn start(&mut self, work: Work) -> u32 {
        self.start_with(Order::asked(work))
    }

    pub fn start_with(&mut self, order: Order) -> u32 {
        let number = self.link.begin("infrared", order.work.effect()).expect("nothing else runs");
        self.put(number, order).expect("nothing else runs");
        number
    }

    fn put(&self, number: u32, order: Order) -> Result<(), InUse> {
        let (effect, needs) = (order.work.effect(), order.work.needs());
        self.room.jobs.start(Job { number, effect, needs, work: order })
    }

    /// A program comes over the cable, and the person pairs it.
    pub fn connect(&mut self, program: &str) -> SessionId {
        let manners = Manners { asks: true, works_locked: false };
        let session = self.link.open(ActorWay::Usb, manners).expect("a free place");
        assert!(self.ask(session, "pair", json!({ "program": program }))["token"].is_string());
        session
    }

    /// Does what a program asks for, and gives the answer.
    pub fn ask(&mut self, session: SessionId, operation: &str, arguments: Value) -> Value {
        let body = Body::Request(request(operation, arguments).expect("a request"));
        let main = Main { content: Some(Content::Oxi(Message { body: Some(body) })), ..Default::default() };
        let bytes = main.encode_length_delimited_to_vec();
        assert_eq!(self.link.feed(session, &bytes), bytes.len());
        self.hear_link();
        let mut said = [0; 1024];
        let length = self.link.take(session, &mut said);
        let main = Main::decode_length_delimited(&said[..length]).expect("one answer");
        match main.content {
            Some(Content::Oxi(Message { body: Some(Body::Reply(reply)) })) => result(&reply),
            other => panic!("not a reply: {other:?}"),
        }
    }

    /// Does what the link says.
    fn hear_link(&mut self) {
        while let Some(order) = self.link.next(self.room.device.clock.time()) {
            match order {
                link::Order::Start { job, asked, .. } if asked.operation() == Some(Operation::SignalSend) => {
                    if self.put(job, Order::asked(Work::Send { button: 0 })).is_err() {
                        self.link.end(job, End::Failed(ProblemCode::Busy), Written::default());
                    }
                }
                link::Order::Stop { job, code } => {
                    self.room.jobs.stop(job, Why::Link(code));
                }
                link::Order::Ask(question) => {
                    let mut token = [0; 16];
                    self.room.device.random.fill(&mut token).expect("it never runs out");
                    self.link.decide(question.number, Decision::Yes(token));
                }
                link::Order::Close(_) => {}
                other => panic!("nobody asked for this: {other:?}"),
            }
        }
    }

    /// One turn of the device: a task that is awake, or else the time until the next one. It says no when nothing is
    /// left to happen.
    pub fn step(&mut self) -> bool {
        self.hear_link();
        let clock = &self.room.device.clock;
        let goes_on = self.tasks.step() || {
            let next = clock.next().into_iter().chain(self.link.wakes_at()).min();
            next.into_iter().for_each(|next| clock.set_time(next));
            next.is_some()
        };
        self.look();
        goes_on
    }

    /// The screen and the link take what was told.
    pub fn look(&mut self) {
        while let Poll::Ready((number, news)) = self.room.jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
            if let News::Ended(end) = news {
                let end = match end.why {
                    None | Some(Why::LetGo) if end.is_whole => End::Done,
                    None | Some(Why::LetGo) => End::Failed(ProblemCode::Failed),
                    Some(Why::Person | Why::Link(_) | Why::GaveWay) => End::Stopped,
                };
                self.link.end(number, end, Written::default());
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
