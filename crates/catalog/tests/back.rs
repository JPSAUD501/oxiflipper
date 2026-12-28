// SPDX-License-Identifier: GPL-3.0-only

//! Back stops a program and leads out, whatever goes on. No case is written down here: a person, a program and whoever
//! does the work each do anything at any moment, on every screen of every area.

use std::{cell::Cell, env, rc::Rc, thread};

use oxiflipper_area_files as files;
use oxiflipper_area_infrared as infrared;
use oxiflipper_area_nfc as nfc;
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{HOLD, Key, Line, Signal, Touch, Turn};
use oxiflipper_files::Place as InFile;
use oxiflipper_infrared::{Message, Protocol};
use oxiflipper_pretend::Heap;
use oxiflipper_protocol::oxi::{Effect, JobFound, ProblemCode, Request, ScreenContent, SignalSend, TagRead};
use oxiflipper_ui::{
    App, Around, BadCard, Beside, By, Change, Device, Ending, Favorites, Kinds, Language, Nature, Needs, NoOptions,
    Order, Permit, Place, Says, SdCard, Settings, Shell, Shown, Spot, Ticket, Told, Work as _,
    settings::{self, LockAfter},
};

type System = oxiflipper_catalog::System<Heap>;

/// The areas, where a program can also open the scene that is next. What goes on beside the screen is made up: every other
/// place that opens listens, and an OK that sends turns a switch as well. The real switches are turned, too.
struct Stage {
    system: System,
    /// How many there were. Each one counts its works from the start.
    scene: u32,
    next: Option<System>,
    turns: Turns,
}

/// What the key that is about to go down turns on or off.
type Turns = Rc<Cell<Option<(Beside, bool)>>>;

const SCENE: &str = "scene";

#[derive(Clone, PartialEq)]
enum Wanted {
    /// By an area, in this scene.
    Real(u32, Ticket),
    MadeUp(Box<Work>),
}

impl oxiflipper_ui::Work for Wanted {
    fn effect(&self) -> Effect {
        match self {
            Self::Real(_, work) => work.effect(),
            Self::MadeUp(work) => work.effect(),
        }
    }

    fn name(&self) -> &str {
        match self {
            Self::Real(_, work) => work.name(),
            Self::MadeUp(work) => work.name(),
        }
    }

    fn needs(&self) -> Needs {
        match self {
            Self::Real(_, work) => work.needs(),
            Self::MadeUp(work) => work.needs(),
        }
    }

    fn becomes(&self, next: &Self) -> bool {
        match (self, next) {
            (Self::Real(scene, work), Self::Real(on, next)) => scene == on && work.becomes(next),
            (Self::MadeUp(work), Self::MadeUp(next)) => work.becomes(next),
            _ => false,
        }
    }
}

impl Stage {
    /// The work, when an area of this scene wanted it.
    fn real<'a>(&self, work: &'a Wanted) -> Option<&'a Ticket> {
        match work {
            Wanted::Real(scene, work) if *scene == self.scene => Some(work),
            _ => None,
        }
    }
}

impl App for Stage {
    type Work = Wanted;
    type Found = Found;

    fn nature(&self) -> Nature {
        self.system.nature()
    }

    fn show(&self, to: &mut Shown<'_>, settings: &Settings, favorites: &Favorites) {
        self.system.show(to, settings, favorites);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, device: &mut Device<'_>) -> Change {
        if let Some((beside, is_on)) = self.turns.take().filter(|_| is_ok) {
            Around::new(&mut NoOptions, device, &[]).turns(beside, is_on);
        }
        self.system.touch(touch, is_ok, device)
    }

    fn end(&mut self, device: &mut Device<'_>) -> Change {
        self.system.end(device)
    }

    fn stop(&mut self, device: &mut Device<'_>) -> Change {
        self.system.stop(device)
    }

    fn home(&mut self, device: &mut Device<'_>) {
        self.system.home(device);
    }

    fn work(&self) -> Option<Wanted> {
        self.system.work().map(|work| Wanted::Real(self.scene, work))
    }

    fn place(&self) -> Place {
        self.system.place()
    }

    fn keeps(&mut self) {
        self.system.keeps();
    }

    fn begins(&mut self, work: &Wanted) {
        if let Some(work) = self.real(work) {
            self.system.begins(work);
        }
    }

    fn changes(&mut self, work: &Wanted) {
        if let Some(work) = self.real(work) {
            self.system.changes(work);
        }
    }

    fn heard(&mut self, work: &Wanted, told: Told<Found>, device: &mut Device<'_>) -> Change {
        match self.real(work) {
            Some(work) => self.system.heard(work, told, device),
            None => Change::Stay,
        }
    }

    fn stopped(&mut self, work: &Wanted, done: u32, device: &mut Device<'_>) -> Change {
        match self.real(work) {
            Some(work) => self.system.stopped(work, done, device),
            None => Change::Stay,
        }
    }

    fn beside(&self, beside: Beside) -> Option<(Wanted, Place)> {
        let place = self.system.place();
        let is_listening = place.opening % 2 == 1;
        let work = match beside {
            Beside::Listening => Work::Infrared(listen()),
            Beside::Gps => look_in("/ext/gps"),
            _ => return None,
        };
        is_listening.then_some((Wanted::MadeUp(Box::new(work)), place))
    }

    fn lasting(&self, beside: Beside) -> Option<Wanted> {
        let path = Line::of(if beside == Beside::Beacon { "/ext/beacon" } else { "/ext/power" });
        let what = infrared::What::Named { path, name: Default::default() };
        let how = infrared::How::Held;
        let work = Work::Infrared(infrared::Work::Send { what, how, from: infrared::Through::Inside });
        beside.lasts().then_some(Wanted::MadeUp(Box::new(work)))
    }

    fn sd_card(&mut self, card: SdCard, device: &mut Device<'_>) -> Change {
        self.system.sd_card(card, device)
    }

    fn does(&mut self, request: &Request<'_>, _: &mut Device<'_>) -> Option<Result<Wanted, ProblemCode>> {
        matches!(request, Request::TagRead(_)).then(|| Ok(Wanted::MadeUp(Box::new(look_in("/ext/nfc")))))
    }

    fn ask(&mut self, request: &Request<'_>, device: &mut Device<'_>) -> Result<Change, ProblemCode> {
        self.system.ask(request, device)
    }

    fn go(&mut self, spot: &Spot, device: &mut Device<'_>) -> Result<Change, ProblemCode> {
        self.system.go(spot, device)
    }

    fn has(&self, area: &str) -> bool {
        self.system.has(area)
    }

    fn open(&mut self, name: &str, file: Option<&str>, device: &mut Device<'_>) -> Result<Change, ProblemCode> {
        if name == SCENE {
            self.system = self.next.take().ok_or(ProblemCode::NotFound)?;
            self.scene += 1;
            return Ok(Change::Opened);
        }
        self.system.open(name, file, device)
    }

    fn found(&self) -> JobFound<'_> {
        self.system.found()
    }
}

fn listen() -> infrared::Work {
    infrared::Work::Learn {
        hear_as: infrared::HearAs::Automatic,
        session: 1,
        most: None,
        learned: None,
        path: Line::default(),
    }
}

fn look_in(folder: &str) -> Work {
    let show = files::Show {
        order: settings::Order::FoldersFirst,
        hidden: false,
        files: Kinds::none(),
        without: Line::default(),
    };
    Work::Files(files::Work::List { folder: Line::of(folder), from: files::From::Start, show })
}

/// The same numbers every time.
struct Random(u32);

impl Random {
    fn below(&mut self, most: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 16) % most
    }

    fn one<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.below(of.len() as u32) as usize]
    }
}

/// What does the work: one in front, and one of each kind beside it.
struct Going {
    order: Order<Work>,
    /// When nobody wants it any more, it still takes this long to end.
    takes: u32,
    /// It needs no permit, and the person used its screen since. Then it may be theirs.
    is_touched: bool,
}

struct Play {
    shell: Shell<Stage>,
    random: Random,
    now: u32,
    /// How much time passes from one turn to the next.
    pace: u32,
    going: Option<Going>,
    beside: Vec<Going>,
    jobs: u32,
    turns: Turns,
    /// The person turned one on, so not all that a program began there ends with it.
    is_turned: bool,
    /// What it does comes to an end by itself, at any moment.
    is_ending: bool,
    /// By what each key is on the device. The person may turn it with a key down.
    down: [bool; 6],
    /// A program did something since the last Back or the lock.
    is_asked: bool,
    /// When Back took a job from a program.
    stopped: Option<u32>,
}

impl Play {
    /// What says that something is done is gone by then, and no key is ignored any more because the screen changed.
    const SEEN: u32 = 3_500;

    fn new(scene: System, next: Option<System>, seed: u32) -> Self {
        let mut settings = Settings::new(Language::English, Turn::Landscape);
        settings.lock.after = LockAfter::Never;
        let turns = Turns::default();
        Self {
            shell: Shell::new(Stage { system: scene, scene: 0, next, turns: turns.clone() }, settings),
            random: Random(seed),
            now: 0,
            pace: 10,
            going: None,
            beside: Vec::new(),
            jobs: 0,
            turns,
            is_turned: false,
            is_ending: true,
            down: [false; 6],
            is_asked: false,
            stopped: None,
        }
    }

    /// All that there is to do now.
    fn run(&mut self) {
        if let Some(mut going) = self.going.take() {
            let number = going.order.number;
            let is_wanted = self.shell.wants(number);
            assert!(!is_wanted || self.shell.app().place() == going.order.place, "it is for another screen");
            let ending = if !is_wanted {
                going.takes = going.takes.saturating_sub(self.pace);
                (going.takes == 0).then_some(Ending::Stopped)
            } else if self.is_ending {
                self.go_on(&going.order.work, number)
            } else {
                None
            };
            match ending {
                Some(ending) => _ = self.shell.tell(number, Told::Over(ending)),
                None => self.going = Some(going),
            }
        }
        // It asks all the time, and has no number to give while the job before still ends.
        let number = self.going.is_none().then_some(self.jobs + 1);
        if let Some(order) = self.shell.order(|_| number) {
            self.begin(order);
        }
        self.run_beside();
    }

    fn run_beside(&mut self) {
        for mut going in core::mem::take(&mut self.beside) {
            let number = going.order.number;
            if !self.shell.wants(number) {
                going.takes = going.takes.saturating_sub(self.pace);
                if going.takes == 0 {
                    self.shell.tell(number, Told::Over(Ending::Stopped));
                    continue;
                }
            } else if self.is_ending && self.random.below(100) == 0 {
                self.shell.gave_way(number);
                continue;
            } else if self.is_ending
                && let Some(ending) = self.go_on(&going.order.work, number)
            {
                self.shell.tell(number, Told::Over(ending));
                continue;
            }
            self.beside.push(going);
        }
        let number = self.jobs + 1;
        if let Some(order) = self.shell.order_beside(|_, _| Some(number)) {
            let is_twice = self.beside.iter().any(|going| going.order.beside == order.beside);
            assert!(!is_twice, "two of {:?} go on", order.beside);
            self.begin(order);
        }
    }

    /// The jobs of a program that go on.
    fn of_program(&mut self) -> Vec<u32> {
        let is_turned = self.is_turned;
        let of_program = |going: &&Going| {
            let is_of_person = is_turned && going.order.beside.is_some_and(Beside::lasts);
            going.order.by == By::Agent && !is_of_person && !going.is_touched
        };
        let all = self.going.iter().chain(&self.beside).filter(of_program).map(|going| going.order.number);
        all.collect::<Vec<_>>().into_iter().filter(|number| self.shell.wants(*number)).collect()
    }

    /// The OK that comes now turns something on or off, when the picture says that it sends.
    fn turns(&mut self) {
        let turn = (self.random.one(&[Beside::FiveVolts, Beside::Beacon]), self.random.below(3) != 0);
        let sends = self.sends();
        self.turns.set(sends.then_some(turn));
    }

    fn sends(&mut self) -> bool {
        self.shell.look(0).lend(|screen| {
            let of_row = match screen.content {
                ScreenContent::Rows(rows) => rows.rows.iter().find(|row| row.is_selected).and_then(|row| row.ok),
                _ => None,
            };
            screen.ok.or(of_row).is_some_and(|ok| ok.sends)
        })
    }

    fn is_covered(&mut self) -> bool {
        self.shell.is_locked() || self.shell.look(0).name() == "quick"
    }

    fn begin(&mut self, order: Order<Wanted>) {
        let Order { number, work, by, permit, place, beside } = order;
        let order = match work {
            Wanted::MadeUp(work) => Order { number, work: *work, by, permit, place, beside },
            Wanted::Real(_, work) => {
                let ticket = Order { number, work, by, permit, place, beside };
                let work = self.shell.app().system.work_of(&ticket).expect("its screen is on");
                Order { number, work, by, permit: ticket.permit, place, beside }
            }
        };
        let name = order.work.name();
        assert!(order.by == By::Person || self.is_asked, "{name} is for a program that Back stopped");
        assert!(order.permit.as_ref().is_none_or(|permit| Permit::by(permit) == order.by), "{name}");
        self.jobs = order.number;
        let going = Going { order, takes: self.random.one(&[10, 100, 600, 2_000]), is_touched: false };
        if going.order.beside.is_some() {
            self.beside.push(going);
        } else {
            self.going = Some(going);
        }
    }

    /// Finds something, ends in some way, or neither.
    fn go_on(&mut self, work: &Work, number: u32) -> Option<Ending> {
        let chance = self.random.below(200);
        if chance == 0 {
            let failed = [ProblemCode::Failed, ProblemCode::NoCard, ProblemCode::Full, ProblemCode::CardLocked];
            let endings = [Ending::Done, Ending::Stopped, Ending::Failed(self.random.one(&failed))];
            return Some(self.random.one(&endings));
        }
        let found = match work {
            Work::Files(files::Work::Weigh { .. }) => {
                Found::Files(files::Found::Weighed { is_folder: false, has_something: false, fits_trash: chance == 1 })
            }
            Work::Files(_) if chance == 2 => Found::Files(files::Found::Window { first: 0, total: 1, at: 0 }),
            Work::Files(_) => {
                Found::Files(files::Found::Row { name: Line::of("TV.ir"), is_folder: chance == 1, id: 1 })
            }
            Work::Infrared(infrared::Work::Learn { .. }) => {
                let message = Message::new(Protocol::Nec, 4, chance).expect("it fits");
                Found::Infrared(infrared::Found::Heard(infrared::Heard::Known(message)))
            }
            _ => Found::Infrared(infrared::Found::Key {
                name: Line::of("Vol_up"),
                place: InFile::START,
                state: infrared::State::Known,
            }),
        };
        if chance < 4 {
            self.shell.tell(number, Told::Found(found));
        }
        None
    }

    fn wait(&mut self, milliseconds: u32) {
        for _ in 0..milliseconds / self.pace {
            self.now += self.pace;
            self.shell.tick(self.now);
            self.run();
            self.look_for_what_goes_on();
        }
    }

    /// Until all that was said is gone. What a key did is over soon, and then the shell is asked as seldom as it allows,
    /// because most of the time of this test is spent here.
    fn settle(&mut self) {
        const SOON: u32 = 500;
        self.wait(SOON);
        self.pace = 100;
        self.wait(Self::SEEN - SOON);
        self.pace = 10;
    }

    /// The screen never says that something goes on when nothing does.
    fn look_for_what_goes_on(&mut self) {
        // While a key is down, or the job before still ends, what the screen wants waits.
        if self.going.is_none() && self.down == [false; 6] && !self.is_covered() {
            let app = self.shell.app();
            let says =
                matches!(app.nature().says, Says::Signal(Signal::Working | Signal::Sending) | Says::SendingWhileHeld);
            let is_waited_for = app.work().is_some_and(|work| work.effect() <= Effect::Listens);
            if says || is_waited_for {
                panic!("nothing does what {} says", self.shell.look(0).name());
            }
        }
    }

    fn down(&mut self, key: Key) {
        self.down[key as usize] = true;
        if let Some(going) = self.going.as_mut().filter(|_| key != Key::Back) {
            going.is_touched |= going.order.permit.is_none();
        }
        let going = self.of_program();
        // A real switch turns with the arrows as well.
        self.is_turned |= matches!(key, Key::Ok | Key::Left | Key::Right) && self.sends();
        if key == Key::Ok {
            self.turns();
        }
        self.shell.down(key, self.now);
        self.turns.take();
        // What breaks when it stops halfway goes on.
        if key == Key::Back && (self.is_covered() || self.shell.app().nature().says != Says::Critical) {
            self.is_asked = false;
            if !going.is_empty() {
                self.stopped = Some(self.now);
            }
            assert!(!going.iter().any(|number| self.shell.wants(*number)), "the job of the program goes on");
        }
        self.run();
    }

    fn up(&mut self, key: Key) {
        self.down[key as usize] = false;
        self.shell.up(key, self.now);
        self.run();
    }

    /// Any of the things that a program can ask for.
    fn ask(&mut self) {
        let key = self.random.one(&Key::ALL);
        self.turns();
        let done = match self.random.below(9) {
            0 => self.shell.open(SCENE, None),
            1 => self.shell.open(self.random.one(&["infrared.learn", "infrared", "settings", "home.more"]), None),
            2 => self.shell.open("", Some("/ext/infrared/TV.ir")),
            3 | 4 => self.send(),
            5 => {
                let look = self.shell.look(0);
                let nodes = look.lend(|screen| match screen.content {
                    ScreenContent::Rows(rows) => rows.rows.iter().map(|row| row.node).collect(),
                    _ => vec![0],
                });
                let node = if nodes.is_empty() { 0 } else { self.random.one(&nodes) };
                let revision = look.revision();
                let done = self.shell.choose(revision, node);
                // What it went past on the way is read for it, also when the row is not there in the end.
                self.is_asked |= self.shell.look(0).revision() != revision;
                done
            }
            6 => {
                let asked = self.shell.ask(self.jobs + 1, &Request::TagRead(TagRead::default()), None);
                self.is_asked |= asked.is_ok();
                asked.map(|order| self.begin(order))
            }
            _ => self.shell.press_key(0, key, self.random.below(2) == 0),
        };
        self.turns.take();
        let is_refused = self.stopped.is_some_and(|since| self.now - since < 10_000);
        assert!(!is_refused || done == Err(ProblemCode::StoppedByPerson), "{done:?}");
        self.is_asked |= done.is_ok();
        self.run();
    }

    /// The link takes this, and has one number at a time.
    fn send(&mut self) -> Result<(), ProblemCode> {
        let request =
            Request::SignalSend(SignalSend { path: "/ext/infrared/TV.ir", button: "Power", ..SignalSend::default() });
        if self.going.is_some() {
            return self.shell.press_key(0, Key::Down, false);
        }
        let order = self.shell.ask(self.jobs + 1, &request, None)?;
        self.is_asked = true;
        self.begin(order);
        Ok(())
    }

    fn play(&mut self, steps: u32) {
        for _ in 0..steps {
            match self.random.below(21) {
                0..=5 => self.ask(),
                6..=11 => {
                    let key = self.random.one(&Key::ALL);
                    if self.down[key as usize] { self.up(key) } else { self.down(key) }
                }
                // An agent gets nowhere while a key is down.
                12..=13 => self.let_go(),
                14 => {
                    self.shell.lock();
                    // What breaks when it stops halfway keeps its screen.
                    self.is_asked &= !self.shell.is_locked();
                    self.run();
                }
                15 => {
                    let cards = [
                        SdCard::Missing,
                        SdCard::Reading,
                        SdCard::Bad(BadCard::Read),
                        SdCard::Ready { serial: self.random.below(2), has_trash: true },
                    ];
                    self.shell.sd_card(self.random.one(&cards));
                    self.run();
                }
                _ => {
                    let time = self.random.one(&[0, 10, 50, 200, HOLD, 2_500]);
                    self.wait(time);
                }
            }
        }
        self.let_go();
    }

    fn let_go(&mut self) {
        for key in Key::ALL {
            if self.down[key as usize] {
                self.up(key);
            }
        }
    }

    /// All that the person reads, and where. The same area may be open twice, and all folders open with the same words, as
    /// do all the levels of a card.
    fn read(&mut self) -> String {
        let folder = match self.going.as_ref().map(|going| &going.order.work) {
            Some(Work::Files(files::Work::List { folder, .. })) => folder.clone(),
            Some(Work::Nfc(nfc::Work::List { level, .. })) => Line::from_format(format_args!("{level:?}")),
            _ => Line::default(),
        };
        let place = (self.shell.app().place(), folder);
        self.shell.look(0).lend(|screen| {
            format!("{} {place:?} {:?} {:?} {:?}", screen.name, screen.says, screen.title, screen.content)
        })
    }

    fn back(&mut self) {
        // The lock takes a held one.
        let time = if self.shell.is_locked() { HOLD } else { 50 };
        self.down(Key::Back);
        self.wait(time);
        self.up(Key::Back);
        self.settle();
    }

    /// What Back cannot stop comes to its end.
    fn finish(&mut self) {
        if self.shell.app().nature().says == Says::Critical
            && let Some(going) = self.going.take()
        {
            self.shell.tell(going.order.number, Told::Over(Ending::Done));
            self.settle();
        }
    }

    /// A step that ends by itself may take longer than [`Self::SEEN`], and no key counts right after the one that follows
    /// came.
    fn rest(&mut self) {
        const SETTLED: u32 = 400;
        for _ in 0..10 {
            let before = self.read();
            self.wait(SETTLED);
            if self.read() == before {
                return;
            }
        }
    }

    /// Nobody but the person does anything any more, and no job ends by itself. Only one Back may be for the program.
    fn go_home(&mut self) {
        /// The deepest way is that into a file of an NFC card, which has nine screens under it.
        const MOST: usize = 16;
        self.is_ending = false;
        self.settle();
        for at in 0..MOST {
            self.finish();
            self.rest();
            let before = self.read();
            // The device starts again.
            if self.shell.app().nature().says == Says::Critical {
                return;
            }
            // Nothing is under this one.
            if before.starts_with("home.dolphin") {
                return;
            }
            let picture = self.shell.draw();
            self.back();
            // The accents of a letter are only in the picture.
            assert!(
                at == 0 || self.read() != before || self.shell.draw() != picture,
                "Back number {} does nothing on {before}",
                at + 1
            );
        }
        let last = self.read();
        assert!(last.starts_with("home.dolphin"), "{MOST} times Back, and it is still on {last}");
    }
}

/// Every scene, in the same order each time. All of them are made at once, because one alone takes as long.
fn scenes() -> Vec<Box<System>> {
    let mut all = Vec::new();
    System::scenes(&mut |_, system| all.push(Box::new(system)));
    all
}

#[test]
fn back_stops_a_program_and_leads_out_whatever_goes_on() {
    // It is slow, and everybody waits for it, so only CI plays all of them.
    let runs = if env::var_os("CI").is_some() { 60 } else { 12 };
    // There are many scenes, so each core takes its share of the runs.
    let shares = thread::available_parallelism().map_or(1, |cores| cores.get() as u32);
    thread::scope(|all| {
        for share in 0..shares {
            all.spawn(move || (share..runs).step_by(shares as usize).for_each(play_every_scene));
        }
    });
}

fn play_every_scene(seed: u32) {
    for (number, (first, scene)) in scenes().into_iter().zip(scenes()).enumerate() {
        // Only a key begins that, and nothing but its end leads out.
        if first.nature().says == Says::Critical {
            continue;
        }
        // The person opened it, a program did, or a program does something over it.
        let is_theirs = seed % 3 != 1;
        let first = if is_theirs { *first } else { System::default() };
        let mut play = Play::new(first, Some(*scene), seed * 7_919 + number as u32);
        if !is_theirs {
            assert_eq!(play.shell.open(SCENE, None), Ok(()));
            play.is_asked = true;
        } else if seed % 3 == 2 {
            play.is_ending = false;
            // On a screen that is at work it is refused.
            let _ = play.send();
        }
        let wait = play.random.one(&[10, 100, 3_000]);
        play.wait(wait);
        play.is_ending = seed.is_multiple_of(2);
        let steps = play.random.below(60);
        play.play(steps);
        play.go_home();
    }
}
