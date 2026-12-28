// SPDX-License-Identifier: GPL-3.0-only

//! The shell of the device with two areas, a person who presses its keys, and whoever does the works.

use core::{
    cell::Cell,
    future::poll_fn,
    mem::MaybeUninit,
    task::{Context, Poll},
};

use embassy_time::{Instant, Timer};
use oxiflipper_app::{Job as AppJob, Needs, News, Runner, Why};
use oxiflipper_area_badusb::Badusb;
use oxiflipper_area_pins::Pins;
use oxiflipper_design::{Frame, Key, Text, Turn};
use oxiflipper_firmware_modules::{BadusbPorts, Job, Part, PinsPorts, Works};
use oxiflipper_ports::{Files, Slot};
use oxiflipper_protocol::oxi::{BadusbType, BadusbTypeBy, ProblemCode, Request};
use oxiflipper_ui::{Ending, Language, Order, Place, Settings, Shell, Ticket, Told, Work as _};

use areas::{Found, Held, System, Work};

use crate::{
    loader::Loaded,
    outside::{Always, Computer, Header, NoCard, Nothing, Time},
    store::{Lent, Store},
};

pub mod areas {
    oxiflipper_ui::areas! {
        // A real one would only take the stack that it takes to make it.
        first front: Front = oxiflipper_ui::Planned;
        badusb: Badusb = oxiflipper_area_badusb::Badusb;
        pins: Pins = oxiflipper_area_pins::Pins;
    }

    impl From<oxiflipper_area_badusb::Found> for Found {
        fn from(found: oxiflipper_area_badusb::Found) -> Self {
            Self::Badusb(found)
        }
    }

    impl From<oxiflipper_area_pins::Found> for Found {
        fn from(found: oxiflipper_area_pins::Found) -> Self {
            Self::Pins(found)
        }
    }
}

/// What a work is given with: the memory of its area, the number of the part that does it, and the code of that, which is in
/// flash when there is none.
type Given = (Order<Work>, Held<Lent>, u8, Option<Loaded<'static>>);

/// Between the shell and the works.
pub struct Bench {
    jobs: Runner<Given, Found, 2>,
    /// What the last work had of its area, on the way back, and how it ended.
    over: Cell<Option<(Place, Held<Lent>, Ending)>>,
    computer: Computer,
    header: Header,
}

impl Bench {
    pub fn new() -> Self {
        Self { jobs: Runner::new(), over: Cell::new(None), computer: Computer::default(), header: Header::default() }
    }

    /// The task that has the drivers.
    pub async fn works(&self) {
        loop {
            let (running, (Order { work, permit, place, .. }, mut held, part, code)) = self.jobs.next().await;
            let (stop, permit) = (running.stop(), permit.as_ref());
            let ended = match (&work, &mut held) {
                (Work::Badusb(work), Held::Badusb(held)) => {
                    let mut keyboard = &self.computer;
                    let files = Files::new(&NoCard);
                    let ports = BadusbPorts { files, keyboard: &mut keyboard, clock: &Time, random: &Always(7) };
                    let job =
                        Job { work, ports, held: &mut **held, permit, stop, change: &|| None, tell: running.tell() };
                    let in_flash = async |job| match part {
                        0 => <Badusb as Part<0>>::perform(job).await,
                        _ => <Badusb as Part<1>>::perform(job).await,
                    };
                    running.run(&Time, || does(code, job, in_flash)).await
                }
                (Work::Pins(work), Held::Pins(held)) => {
                    let mut header = &self.header;
                    let ports = PinsPorts {
                        pins: &mut header,
                        power: &mut Nothing,
                        wires: &mut Nothing,
                        bridge: &mut Nothing,
                        ear: &mut Nothing,
                        reader: &mut Nothing,
                        modules: &Nothing,
                        files: Files::new(&NoCard),
                        slot: Slot::new(&NoCard),
                        clock: &Time,
                    };
                    let job =
                        Job { work, ports, held: &mut **held, permit, stop, change: &|| None, tell: running.tell() };
                    // Nobody opens the other part, and the flash has no room for its works beside all the rest.
                    running.run(&Time, || does(code, job, <Pins as Part<0>>::perform)).await
                }
                _ => defmt::panic!("a work has the memory of another area"),
            };
            self.over.set(Some((place, held, ended.unwrap_or(Ending::Stopped))));
        }
    }
}

async fn does<'j, A: Works>(
    code: Option<Loaded<'static>>,
    job: Job<'j, A>,
    in_flash: impl AsyncFnOnce(Job<'j, A>) -> Ending,
) -> Ending {
    let Some(code) = code else { return in_flash(job).await };
    let begun = code.of::<A>().and_then(|module| module.begin(job));
    defmt::unwrap!(begun, "there is no memory for the work").await
}

/// By then nothing says any more that a program did something. Its mark moves, so no picture with it is as another.
const ACTED: u32 = 2500;

pub struct Device<'s> {
    shell: &'s mut Shell<System<Lent>>,
    store: &'static Store,
    bench: &'s Bench,
    jobs: u32,
}

/// What came of using both areas.
#[derive(Default)]
pub struct Done {
    pub typed: Text<16>,
    /// Of the pin: before OK, while it is down, and after it.
    pub levels: [bool; 3],
    pub pictures: [Frame; 3],
}

/// Where the shell is made, because it is too large to be moved there.
pub type Room = MaybeUninit<Shell<System<Lent>>>;

impl<'s> Device<'s> {
    pub fn new(room: &'s mut Room, store: &'static Store, bench: &'s Bench) -> Self {
        let settings = Settings::new(Language::English, Turn::Landscape);
        Self { shell: Shell::new_in(room, || System::new(Lent(store)), settings), store, bench, jobs: 0 }
    }

    pub async fn does_all(&mut self, done: &mut Done) {
        let Bench { computer, header, .. } = self.bench;
        let request =
            BadusbType { text: "STRINGLN Hi 5", layout: "", by: BadusbTypeBy::Cable, anyway: false, path: "" };
        let order = self.once_there(|device| device.ask(&Request::BadusbType(request))).await;
        self.start(order);
        self.wait(4000).await;
        done.typed = computer.typed.take();
        self.once_there(|device| device.shell.open("badusb", None)).await;
        self.wait(ACTED).await;
        done.pictures[0] = self.shell.draw();
        self.press(Key::Back, 50).await;
        self.press(Key::Back, 50).await;

        // The person goes to the pin: what a program opens has the mark that moves for as long as it goes on.
        self.once_there(|device| device.shell.open("pins", None)).await;
        self.wait(ACTED).await;
        self.press(Key::Down, 50).await;
        self.press(Key::Ok, 50).await;
        self.wait(ACTED).await;
        (done.pictures[1], done.levels[0]) = (self.shell.draw(), header.is_high.get());
        self.shell.down(Key::Ok, now());
        self.wait(1000).await;
        (done.pictures[2], done.levels[1]) = (self.shell.draw(), header.is_high.get());
        self.shell.up(Key::Ok, now());
        self.wait(400).await;
        done.levels[2] = header.is_high.get();
        self.press(Key::Back, 50).await;
        self.press(Key::Back, 50).await;
    }

    /// Asks for it as a program does: once more when the code was on its way, and later when the person just pressed Back.
    async fn once_there<T>(&mut self, mut asks: impl FnMut(&mut Self) -> Result<T, ProblemCode>) -> T {
        loop {
            match asks(self) {
                Ok(done) => return done,
                Err(ProblemCode::Busy | ProblemCode::StoppedByPerson) => self.turn().await,
                Err(code) => defmt::panic!("it does not open: {}", code as u32),
            }
        }
    }

    fn ask(&mut self, request: &Request<'_>) -> Result<Order<Ticket>, ProblemCode> {
        self.shell.ask(self.jobs + 1, request, None).inspect(|_| self.jobs += 1)
    }

    async fn press(&mut self, key: Key, milliseconds: u32) {
        self.shell.down(key, now());
        self.wait(milliseconds).await;
        self.shell.up(key, now());
        self.wait(400).await;
    }

    async fn wait(&mut self, milliseconds: u32) {
        let start = now();
        while now().wrapping_sub(start) < milliseconds {
            self.turn().await;
        }
    }

    /// Ten milliseconds of the device: the shell says what it wants, and hears what came of it.
    async fn turn(&mut self) {
        Timer::after_millis(10).await;
        self.shell.tick(now());
        let part = self.shell.loading().filter(|loading| loading.failed.is_none()).map(|loading| loading.part);
        if let Some(part) = part {
            let how = self.store.bring(part).await;
            self.shell.arrived(how);
        }
        let jobs = &self.bench.jobs;
        if let Some(number) = jobs.front().filter(|number| !self.shell.wants(*number)) {
            jobs.stop(number, Why::Person);
        }
        if jobs.front().is_none() {
            let number = self.jobs + 1;
            if let Some(order) = self.shell.order(|_| Some(number)) {
                self.jobs = number;
                self.start(order);
            }
        }
        poll_fn(|context| {
            self.hear(context);
            Poll::Ready(())
        })
        .await;
    }

    fn start(&mut self, order: Order<Ticket>) {
        let part = order.work.part.part;
        let order = defmt::unwrap!(self.shell.whole(order), "its screen is gone");
        let number = order.number;
        let held = defmt::unwrap!(self.shell.lend(order.place), "somebody else has it");
        let effect = order.work.effect();
        let job = AppJob { number, effect, needs: Needs::NOTHING, work: (order, held, part, self.store.code()) };
        defmt::assert!(self.bench.jobs.start(job).is_ok(), "another work goes on");
    }

    fn hear(&mut self, context: &mut Context<'_>) {
        while let Poll::Ready((number, news)) = self.bench.jobs.poll_news(context) {
            let told = match news {
                News::Fact(found) => Told::Found(found),
                News::Progress(progress) => Told::Progress { done: progress.done, total: progress.total },
                News::Ended(end) => {
                    let (place, held, ending) = defmt::unwrap!(self.bench.over.take(), "it never began");
                    self.shell.give_back(place, held);
                    Told::Over(if end.why.is_some() { Ending::Stopped } else { ending })
                }
            };
            self.shell.tell(number, told);
        }
    }
}

fn now() -> u32 {
    Instant::now().as_millis() as u32
}
