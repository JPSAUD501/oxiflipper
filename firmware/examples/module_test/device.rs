// SPDX-License-Identifier: GPL-3.0-only

//! The shell of the device with two areas, a person who presses its keys, and whoever does the works.

use core::{
    alloc::Layout,
    cell::Cell,
    future::poll_fn,
    mem::{ManuallyDrop, MaybeUninit},
    ptr::NonNull,
    task::{Context, Poll},
};

use embassy_futures::select::{Either, select};
use embassy_time::{Instant, Timer};
use oxiflipper_app::{Job as AppJob, Needs, News, Runner, Why};
use oxiflipper_area_badusb::Badusb;
use oxiflipper_area_pins::Pins;
use oxiflipper_design::{Frame, Key, STEP, Text, Turn};
use oxiflipper_firmware_modules::{BadusbPorts, Errand, Head, Part, PinsPorts};
use oxiflipper_ports::{Files, Slot};
use oxiflipper_protocol::oxi::{BadusbType, BadusbTypeBy, ProblemCode, Request};
use oxiflipper_ui::{
    Block as _, Ending, Language, Order, Place, Registry as _, Settings, Shell, Ticket, Told, Work as _,
};

use areas::{Areas, System};

use crate::{
    arena::Arena,
    loader::Loaded,
    outside::{Always, Computer, Header, NoCard, Nothing, Time},
    rooms::Erased,
    slips::{Found, OnLine, Work},
    store::{Lent, Store},
};

pub mod areas {
    oxiflipper_ui::areas! {
        // A real one would only take the stack that it takes to make it.
        first front: Front = oxiflipper_ui::Planned;
        badusb: Badusb = oxiflipper_area_badusb::Badusb;
        pins: Pins = oxiflipper_area_pins::Pins;
    }
}

/// What a work is given with: the memory of its area, and the code of the part that does it, which is in flash when there is
/// none.
type Given = (Order<Work>, Erased<()>, Option<Loaded>);

/// Between the shell and the works.
pub struct Bench {
    arena: &'static Arena,
    jobs: Runner<Given, Found, 2>,
    /// What the last work had of its area, on the way back, and how it ended.
    over: Cell<Option<(Place, Erased<()>, Ending)>>,
    computer: Computer,
    header: Header,
}

impl Bench {
    pub fn new(arena: &'static Arena) -> Self {
        let (computer, header) = (Computer::default(), Header::default());
        Self { arena, jobs: Runner::new(), over: Cell::new(None), computer, header }
    }

    /// The task that has the drivers.
    pub async fn works(&self) {
        loop {
            let (running, (Order { work, permit, place, .. }, mut held, code)) = self.jobs.next().await;
            let (stop, permit) = (running.stop(), permit.as_ref());
            let part = work.part().map_or(0, |part| part.part);
            let line = OnLine { work: &work, tell: running.tell(), change: &|| None };
            let seen = defmt::unwrap!(work.seen());
            let errand = Errand { work: seen, held: held.open().first, permit, stop, line: &line };
            let ended = match (work.look::<Badusb>(), work.look::<Pins>()) {
                (Some(_), _) => {
                    let mut keyboard = &self.computer;
                    let files = Files::new(&NoCard);
                    let ports = BadusbPorts { files, keyboard: &mut keyboard, clock: &Time, random: &Always(7) };
                    running.run(&Time, || does::<Badusb>(self.arena, part, code, errand, ports)).await
                }
                (_, Some(_)) => {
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
                    running.run(&Time, || does::<Pins>(self.arena, part, code, errand, ports)).await
                }
                _ => defmt::panic!("it is of neither"),
            };
            self.over.set(Some((place, held, ended.unwrap_or(Ending::Stopped))));
        }
    }
}

async fn does<'j, A: Part<0> + Part<1>>(
    arena: &'static Arena,
    part: u8,
    code: Option<Loaded>,
    errand: Errand<'j>,
    ports: A::Ports<'j>,
) -> Ending {
    let block = |room: Option<Layout>| {
        defmt::unwrap!(room.and_then(|room| arena.block(room)), "there is no memory for the work")
    };
    if let Some(code) = code {
        let place = block(code.room());
        return defmt::unwrap!(code.begin::<A>(place, errand, ports), "it is the code of another area").await;
    }
    let head = if part == 0 { const { &Head::new::<A, 0>() } } else { const { &Head::new::<A, 1>() } };
    let (place, ports) = (block(head.room()), ManuallyDrop::new(ports));
    // SAFETY: both are heads of this area, in the flash, and the block is as large as this one says. The ports are of that
    // area, and nobody has them after this.
    let begun = unsafe { head.begin(A::CARD.name, place.start(), errand, NonNull::from(&ports).cast()) };
    defmt::unwrap!(begun, "it is the code of another area").await
}

/// By then nothing says any more that a program did something.
const ACTED: u32 = 2500;
/// What goes on by itself keeps the mark of the program that opened it. The mark goes round the edge, and after so many
/// steps it is where it was.
const ROUND: u32 = 10;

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

        self.once_there(|device| device.shell.open("pins.pin", None)).await;
        self.wait(ACTED).await;
        while !(now() / STEP).is_multiple_of(ROUND) {
            self.turn().await;
        }
        self.turn().await;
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
        let news = select(self.store.shelves.news(), Timer::after_millis(10)).await;
        self.shell.tick(now());
        if let Either::First(how) = news {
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
        let (part, effect) = (order.work.part, order.work.effect());
        let order = defmt::unwrap!(self.shell.whole(order).ok(), "its screen is gone");
        let number = order.number;
        let held = defmt::unwrap!(self.shell.lend(order.place), "somebody else has it");
        let area = Areas::CARDS.get(usize::from(part.area)).map_or("", |card| card.name());
        let work = (order, held, self.store.code(area, part.part));
        let job = AppJob { number, effect, needs: Needs::NOTHING, work };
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
