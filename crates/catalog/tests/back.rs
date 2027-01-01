// SPDX-License-Identifier: GPL-3.0-only

//! Back stops a program and leads out, whatever goes on. No case is written down here: a person, a program and whoever
//! does the work each do anything at any moment, on every screen of every area.
//!
//! Each seed is one walk from every screen. `OXIFLIPPER_BACK_SEEDS=500..3000` takes others than the few of each day, for a
//! run at night. A walk that fails is made as short as it gets, and then says each thing that was done.

use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    env, fmt, mem,
    ops::Range,
    panic,
    rc::Rc,
    sync::Mutex,
    thread,
};

use oxiflipper_area_files as files;
use oxiflipper_area_infrared as infrared;
use oxiflipper_area_nfc as nfc;
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{HOLD, Key, Line, Signal, Touch, Turn, system::CLOSING};
use oxiflipper_files::Place as InFile;
use oxiflipper_infrared::{Message, Protocol};
use oxiflipper_pretend::Heap;
use oxiflipper_protocol::oxi::{Effect, JobFound, ProblemCode, Request, ScreenContent, SignalSend, TagRead};
use oxiflipper_ui::{
    App, Around, BadCard, Beside, By, Change, Code, Device, Ending, Favorites, Groups, Has, Kinds, Language, Lets,
    Nature, Needs, NoOptions, Order, Permit, Place, Problem, Reason, Says, SdCard, Settings, Shell, Shown, Spot,
    Ticket, Told, Unchanged, Work as _, Written,
    options::Kind,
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
    type Picture = &'static mut oxiflipper_ui::LentPicture;
    type Home = <System as App>::Home;

    fn at_home(&mut self) -> Self::Home {
        self.system.at_home()
    }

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
        if beside == Beside::Disk {
            let work = files::Work::Lend { path: Line::of("/ext/a.img"), is_read_only: false };
            return Some(Wanted::MadeUp(Box::new(Work::Files(work))));
        }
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

    fn found(&self) -> Written<JobFound<'_>> {
        self.system.found()
    }

    fn options(&self) -> &dyn Groups {
        self.system.options()
    }

    fn options_mut(&mut self) -> Option<&mut dyn Groups> {
        self.system.options_mut()
    }
}

fn listen() -> infrared::Work {
    infrared::Work::Learn {
        hear_as: infrared::HearAs::Automatic,
        session: 1,
        most: None,
        learned: None,
        path: Line::default(),
        language: Language::English,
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
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.0
    }

    fn below(&mut self, most: u32) -> u32 {
        (self.next() >> 16) % most
    }

    fn one<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.below(of.len() as u32) as usize]
    }

    /// The seed of other numbers, which have nothing to do with these.
    fn seed(&mut self) -> u32 {
        let next = self.next();
        (next ^ next >> 15).wrapping_mul(0x2C1B_3C6D)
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

/// How whoever does the work is, until then. After that it does all that there is to do at once.
#[derive(Clone, Copy)]
enum Worker {
    /// It hears of nothing and says nothing.
    IsAway(u32),
    /// Something else still has what a job needs, so none begins.
    HasNoRoom(u32),
}

struct Play<'a> {
    shell: Shell<Stage>,
    random: Random,
    now: u32,
    going: Option<Going>,
    beside: Vec<Going>,
    jobs: u32,
    worker: Worker,
    turns: Turns,
    /// The person turned one on, so not all that a program began there ends with it.
    is_turned: bool,
    /// What it does comes to an end by itself, at any moment.
    is_ending: bool,
    /// By what each key is on the device. The person may turn it with a key down.
    down: [bool; 6],
    /// Since when nothing does what the screen says.
    idle: Option<u32>,
    /// A program did something since the last Back or the lock.
    is_asked: bool,
    /// When Back took a job from a program.
    stopped: Option<u32>,
    /// What came by itself, with its number. Each does once, because the same one twice looks as if Back did nothing.
    guests: Vec<(usize, u32)>,
    /// All that was done, in words.
    done: &'a RefCell<Vec<String>>,
}

const CODE: [Key; 4] = [Key::Up; 4];

impl<'a> Play<'a> {
    /// Between two ticks while something may go on.
    const TICK: u32 = 10;
    /// The same while nobody does anything, and nothing ends by itself.
    const SLOW_TICK: u32 = 50;

    fn new(scene: System, next: Option<System>, mut random: Random, done: &'a RefCell<Vec<String>>) -> Self {
        let mut settings = Settings::new(Language::English, random.one(&Turn::ALL));
        settings.lock.after = random.one(&[LockAfter::Never, LockAfter::Never, LockAfter::Seconds10]);
        settings.code = if random.below(3) == 0 { Code::new(&CODE) } else { None };
        settings.sound = Some(true);
        let turns = Turns::default();
        let mut shell = Shell::new(Stage { system: scene, scene: 0, next, turns: turns.clone() }, settings);
        shell.has = Has { volume: true, light: true, bluetooth: true, turn_off: true };
        Self {
            shell,
            random,
            now: 0,
            going: None,
            beside: Vec::new(),
            jobs: 0,
            worker: Worker::IsAway(0),
            turns,
            is_turned: false,
            is_ending: true,
            down: [false; 6],
            idle: None,
            is_asked: false,
            stopped: None,
            guests: Vec::new(),
            done,
        }
    }

    fn says(&self, what: fmt::Arguments<'_>) {
        self.done.borrow_mut().push(format!("{:>6} {what}", self.now));
    }

    fn is_away(&self) -> bool {
        matches!(self.worker, Worker::IsAway(until) if self.now < until)
    }

    fn has_no_room(&self) -> bool {
        matches!(self.worker, Worker::HasNoRoom(until) if self.now < until)
    }

    /// All that there is to do now, after so many milliseconds.
    fn run(&mut self, passed: u32) {
        if let Some(record) = self.shell.lock_to_keep() {
            self.shell.lock_is_kept(&record, true);
        }
        if self.is_away() {
            return;
        }
        if let Some(mut going) = self.going.take() {
            let number = going.order.number;
            if let Some(order) = self.shell.change(number) {
                going.order = self.real(order);
            }
            let is_wanted = self.shell.wants(number);
            assert!(!is_wanted || self.shell.app().place() == going.order.place, "it is for another screen");
            let ending = if !is_wanted {
                going.takes = going.takes.saturating_sub(passed);
                (going.takes == 0).then_some(Ending::Stopped)
            } else if self.is_ending {
                self.go_on(&going.order.work, number)
            } else {
                None
            };
            match ending {
                Some(ending) => {
                    self.says(format_args!("{} ends: {ending:?}", going.order.work.name()));
                    self.shell.tell(number, Told::Over(ending));
                }
                None => self.going = Some(going),
            }
        }
        // It asks all the time, and has no number to give while the job before still ends.
        let number = (self.going.is_none() && !self.has_no_room()).then_some(self.jobs + 1);
        if let Some(order) = self.shell.order(|_| number) {
            self.begin(order);
        }
        self.run_beside(passed);
    }

    fn run_beside(&mut self, passed: u32) {
        for mut going in core::mem::take(&mut self.beside) {
            let number = going.order.number;
            if let Some(order) = self.shell.change(number) {
                going.order = self.real(order);
            }
            if !self.shell.wants(number) {
                going.takes = going.takes.saturating_sub(passed);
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
    fn of_program(&mut self) -> Vec<(u32, String)> {
        let is_turned = self.is_turned;
        let of_program = |going: &&Going| {
            let is_of_person = is_turned && going.order.beside.is_some_and(Beside::lasts);
            going.order.by == By::Agent && !is_of_person && !going.is_touched
        };
        let all = self.going.iter().chain(&self.beside).filter(of_program);
        let all: Vec<_> = all.map(|going| (going.order.number, going.order.work.name().to_owned())).collect();
        all.into_iter().filter(|(number, _)| self.shell.wants(*number)).collect()
    }

    /// The OK that comes now turns something on or off, when the picture says that it sends.
    fn turns(&mut self) {
        let turn = (self.random.one(&[Beside::FiveVolts, Beside::Disk, Beside::Beacon]), self.random.below(3) != 0);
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

    /// Something of the device is over the screen of the area, and nothing goes on behind it.
    fn is_covered(&mut self) -> bool {
        let look = self.shell.look(0);
        self.shell.is_locked() || look.name() == "quick" || look.name().starts_with("app.")
    }

    fn real(&mut self, order: Order<Wanted>) -> Order<Work> {
        let Order { number, work, by, permit, place, beside } = order;
        match work {
            Wanted::MadeUp(work) => Order { number, work: *work, by, permit, place, beside },
            Wanted::Real(_, work) => {
                let ticket = Order { number, work, by, permit, place, beside };
                let mut work = Err(Ending::Stopped);
                self.shell.went_on(|app| {
                    work = app.system.work_of(&ticket);
                    Change::Stay
                });
                let work = work.expect("its screen is on");
                Order { number, work, by, permit: ticket.permit, place, beside }
            }
        }
    }

    fn begin(&mut self, order: Order<Wanted>) {
        let order = self.real(order);
        let name = order.work.name();
        self.says(format_args!("{name} begins, for {:?}", order.by));
        assert!(order.by == By::Person || self.is_asked, "{name} is for a program that Back stopped");
        assert!(order.permit.as_ref().is_none_or(|permit| Permit::by(permit) == order.by), "{name}");
        self.jobs = order.number;
        // A key that is down already may still do something there.
        let is_touched = order.permit.is_none() && self.down != [false; 6];
        let going = Going { order, takes: self.random.one(&[10, 100, 600, 2_000]), is_touched };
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
            let ways = self.random.below(4);
            return Some(match ways {
                0 => Ending::Done,
                1 => Ending::Stopped,
                _ => Ending::Failed(self.random.one(&FAILURES)),
            });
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
            self.says(format_args!("{} finds something", work.name()));
            self.shell.tell(number, Told::Found(found));
        } else if chance < 6 {
            self.says(format_args!("{} gets further", work.name()));
            self.shell.tell(number, Told::Progress { done: self.now % 10, total: 10 });
        } else if chance == 6 {
            let may = matches!(self.shell.lets(number, Effect::Sends), Lets::Yes(_));
            self.says(format_args!("{} asks to send: {may}", work.name()));
        }
        None
    }

    fn wait(&mut self, milliseconds: u32) {
        self.wait_by(Self::TICK, milliseconds);
    }

    /// Until what says that something is done is gone, and no key is ignored any more because the screen changed.
    fn rest(&mut self) {
        const MOST: usize = 40;
        for _ in 0..MOST {
            let before = self.shell.revision();
            self.wait_by(Self::SLOW_TICK, 500);
            // Nothing ends by itself behind the lock.
            let is_over = self.shell.app().nature().end.is_none() || self.is_covered();
            // What the screen before asked for may still end, and only then does this one begin.
            let is_ended = self.going.as_ref().is_none_or(|going| self.shell.wants(going.order.number));
            if self.shell.revision() == before && is_over && is_ended {
                return;
            }
        }
    }

    fn wait_by(&mut self, tick: u32, milliseconds: u32) {
        for _ in 0..milliseconds / tick {
            self.now += tick;
            self.shell.tick(self.now);
            self.run(tick);
            self.look_for_what_goes_on();
        }
        // Nothing of a program goes on after the lock, however it came.
        self.is_asked &= !self.shell.is_locked();
    }

    /// The screen never says for long that something goes on when nothing does. It does while the device turns off, and
    /// until the next tick when something came over it.
    fn look_for_what_goes_on(&mut self) {
        // While a key is down, or the job before still ends, what the screen wants waits.
        let may_begin = self.going.is_none() && self.down == [false; 6] && !self.is_away() && !self.has_no_room();
        let app = self.shell.app();
        let says =
            || matches!(app.nature().says, Says::Signal(Signal::Working | Signal::Sending) | Says::SendingWhileHeld);
        let is_waited_for = || app.work().is_some_and(|work| work.effect() <= Effect::Listens);
        if !may_begin || !says() && !is_waited_for() || self.is_covered() || self.shell.is_off() {
            self.idle = None;
        } else if self.now - *self.idle.get_or_insert(self.now) > CLOSING {
            panic!("nothing does what the screen of {} says", self.shell.look(0).name());
        }
    }

    /// The key is named as it is on the device.
    fn down(&mut self, key: Key) {
        let meant = self.shell.settings.turn.key(key);
        self.says(format_args!("{meant:?} goes down"));
        self.down[key as usize] = true;
        self.uses(key);
        let going = self.of_program();
        // A real switch turns with the arrows as well.
        self.is_turned |= matches!(meant, Key::Ok | Key::Left | Key::Right) && self.sends();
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
            if let Some((_, name)) = going.into_iter().find(|(number, _)| self.shell.wants(*number)) {
                panic!("{name} goes on for the program");
            }
        }
        self.run(0);
    }

    /// The person uses the screen. A row opens as OK goes up, and the job may have begun while the key was down.
    fn uses(&mut self, key: Key) {
        if let Some(going) = self.going.as_mut().filter(|_| key != Key::Back) {
            going.is_touched |= going.order.permit.is_none();
        }
    }

    fn up(&mut self, key: Key) {
        self.says(format_args!("{:?} comes up", self.shell.settings.turn.key(key)));
        self.down[key as usize] = false;
        self.uses(key);
        self.shell.up(key, self.now);
        self.run(0);
    }

    /// Any of the things that a program can ask for.
    fn ask(&mut self) {
        let key = self.random.one(&Key::ALL);
        self.turns();
        let (what, done) = match self.random.below(13) {
            0 => ("opens a scene", self.shell.open(SCENE, None)),
            1 => {
                let name = self.random.one(&["infrared.learn", "infrared", "settings", "home.more"]);
                (name, self.shell.open(name, None))
            }
            2 => ("opens a file", self.shell.open("", Some("/ext/infrared/TV.ir"))),
            3 | 4 => ("sends", self.send()),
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
                ("chooses a row", done)
            }
            6 => {
                let asked = self.shell.ask(self.jobs + 1, &Request::TagRead(TagRead::default()), None);
                self.is_asked |= asked.is_ok();
                ("reads a tag", asked.map(|order| self.begin(order)))
            }
            7 => {
                let beside = self.random.one(&[Beside::FiveVolts, Beside::Beacon]);
                ("turns on or off", self.shell.turn_for_program(beside, self.random.below(3) != 0))
            }
            8 => ("changes a setting", self.change()),
            _ => ("presses a key", self.shell.press_key(0, key, self.random.below(2) == 0)),
        };
        self.turns.take();
        self.says(format_args!("a program {what} ({key:?}): {done:?}"));
        let is_refused = self.stopped.is_some_and(|since| self.now - since < 10_000);
        assert!(!is_refused || done == Err(ProblemCode::StoppedByPerson), "{done:?}");
        self.is_asked |= done.is_ok();
        self.run(0);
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

    /// Any setting is something else, or what it was at first. The screens may be about it.
    fn change(&mut self) -> Result<(), ProblemCode> {
        let mut all = Vec::new();
        self.shell.each_setting(&mut |group, setting| all.push((format!("{group}.{}", setting.key), setting.kind)));
        let (name, kind) = all.swap_remove(self.random.below(all.len() as u32) as usize);
        let is_more = self.random.below(2) == 0;
        let to = match kind {
            Kind::Switch => Some(if is_more { "on" } else { "off" }.to_owned()),
            Kind::Choice(names) => {
                let keys: Vec<_> = names.iter().map(|(key, _)| *key).collect();
                Some(self.random.one(&keys).to_owned())
            }
            Kind::Number { least, most, .. } => Some(if is_more { most } else { least }.to_string()),
            Kind::Text { .. } | Kind::Color => None,
        };
        self.says(format_args!("{name} is to be {to:?}"));
        self.shell.change_for_program(&name, to.as_deref()).map_err(|why| match why {
            Unchanged::NotNow(code) => code,
            Unchanged::Unset(_) => ProblemCode::Invalid,
        })
    }

    /// Something comes by itself, or does not wait any more.
    fn visit(&mut self) {
        let guests: Vec<_> = System::guests().collect();
        let which = self.random.below(guests.len() as u32) as usize;
        if self.random.below(3) == 0 {
            self.says(format_args!("what came last does not wait"));
            self.guests.last().into_iter().for_each(|(_, number)| self.shell.withdraw(*number));
        } else if self.guests.iter().all(|(other, _)| *other != which) {
            self.says(format_args!("something comes: {:?} of {}", guests[which].rank(), guests[which].area()));
            self.guests.extend(self.shell.come(guests[which].scene()).ok().map(|number| (which, number)));
        }
        while self.shell.reply(|_| true).is_some() {}
        self.run(0);
    }

    /// A mod opens, which has the display then, or is over.
    fn load(&mut self) {
        // It opens from a screen, and nothing leads away from what is critical.
        if self.shell.app().nature().says == Says::Critical || self.shell.is_locked() {
            return;
        }
        let name = Line::of("Snake");
        let what = self.random.below(3);
        self.says(format_args!("a mod {}", ["opens", "breaks", "is there"][what as usize]));
        match what {
            0 => self.shell.opens(name),
            1 => self.shell.did_not_open(name, Problem::new(Reason::Stopped, Line::default())),
            _ => self.shell.has_opened(),
        }
        self.shell.said();
        self.run(0);
    }

    fn put(&mut self, card: SdCard) {
        self.says(format_args!("the card is {card:?}"));
        // Whoever reads it may hear of it first.
        if card == SdCard::Missing
            && self.random.below(2) == 0
            && let Some(going) = self.going.take_if(|going| going.order.work.effect() != Effect::Critical)
        {
            self.shell.tell(going.order.number, Told::Over(Ending::Failed(ProblemCode::NoCard)));
        }
        self.shell.sd_card(card);
        self.run(0);
    }

    /// Anything that can happen.
    fn step(&mut self) {
        match self.random.below(26) {
            0..=5 => self.ask(),
            6..=11 => {
                let key = self.random.one(&Key::ALL);
                if self.down[key as usize] { self.up(key) } else { self.down(key) }
            }
            // An agent gets nowhere while a key is down.
            12..=13 => self.let_go(),
            14 => {
                self.says(format_args!("it locks"));
                self.shell.lock();
                // What breaks when it stops halfway keeps its screen.
                self.is_asked &= !self.shell.is_locked();
                self.run(0);
            }
            15 => {
                let serial = self.random.below(2);
                let ready = SdCard::Ready { serial, has_trash: true };
                let card = self.random.one(&[SdCard::Missing, SdCard::Reading, SdCard::Bad(BadCard::Read), ready]);
                self.put(card);
            }
            16..=18 => {
                let (key, time) = (self.random.one(&Key::ALL), self.random.one(&[0, 50, HOLD]));
                self.let_go();
                self.down(key);
                self.wait(time);
                self.up(key);
            }
            19 => {
                let time = self.now + self.random.one(&[20, 100, 1_000]);
                self.worker = self.random.one(&[Worker::IsAway(time), Worker::HasNoRoom(time)]);
                self.says(format_args!("no work gets on until {time}"));
            }
            20 => self.visit(),
            21 => self.load(),
            22 => {
                match self.going.as_ref().map(|going| going.order.number).filter(|_| self.random.below(2) == 0) {
                    Some(number) => {
                        let is_stopped = self.shell.stop(number);
                        self.says(format_args!("a program stops the job: {is_stopped}"));
                    }
                    None => {
                        self.says(format_args!("the program is gone"));
                        self.shell.program_left();
                    }
                }
                self.run(0);
            }
            _ => {
                let time = self.random.one(&[0, 10, 50, 200, HOLD, 2_500]);
                self.wait(time);
            }
        }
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

    /// The same, once it was there for a while, because a key is not for what came by itself just before it. Some never
    /// stay the same, such as one that counts.
    fn read_settled(&mut self) -> String {
        const MOST: usize = 4;
        let mut seen = self.read();
        for _ in 0..MOST {
            self.wait_by(Self::SLOW_TICK, 1_000);
            let before = mem::replace(&mut seen, self.read());
            if before == seen {
                break;
            }
        }
        seen
    }

    /// The key is named as the person sees it.
    fn press(&mut self, key: Key, time: u32) {
        let key = self.shell.settings.turn.pressed(key);
        self.down(key);
        self.wait(time);
        self.up(key);
    }

    fn unlock(&mut self) {
        const MOST: usize = 20;
        let mut is_held = false;
        for _ in 0..MOST {
            if !self.shell.is_locked() {
                return;
            }
            let name = self.shell.look(0).name().to_owned();
            if name == "lock.passcode" {
                self.wait(self.shell.settings.tries.wait() + 100);
                CODE.into_iter().for_each(|key| self.press(key, 50));
            } else {
                // It asks for no passcode when there is none, or only the keys are locked. Then it has to be held.
                self.press(Key::Back, if is_held { HOLD } else { 50 });
            }
            is_held = name == "lock" && !is_held;
            self.rest();
        }
        panic!("nothing opens {}", self.shell.look(0).name());
    }

    /// What Back cannot stop comes to its end.
    fn finish(&mut self) {
        if self.shell.app().nature().says == Says::Critical
            && let Some(going) = self.going.take()
        {
            self.shell.tell(going.order.number, Told::Over(Ending::Done));
            self.rest();
        }
    }

    /// Nobody but the person does anything any more, and no job ends by itself. Only one Back may be for the program.
    fn go_home(&mut self) {
        const MOST: usize = 24;
        self.says(format_args!("only the person is left"));
        self.let_go();
        self.is_ending = false;
        self.worker = Worker::IsAway(0);
        self.rest();
        // It may be on its way to turning off.
        self.wait(CLOSING);
        self.shell.settings.lock.after = LockAfter::Never;
        if self.shell.is_off() {
            return self.is_quiet();
        }
        // The person may have chosen another one on the way, and nobody here knows which.
        if self.shell.settings.code.is_some_and(|code| !code.is(&CODE)) {
            return;
        }
        for at in 0..MOST {
            self.unlock();
            self.finish();
            let before = self.read_settled();
            // The device starts again.
            if self.shell.app().nature().says == Says::Critical {
                return;
            }
            // Nothing is under this one.
            if before.starts_with("home.dolphin") {
                return self.is_quiet();
            }
            assert!(at < MOST, "{MOST} times Back, and it is still on {before}");
            let picture = self.shell.draw();
            self.press(Key::Back, 50);
            self.rest();
            // The accents of a letter are only in the picture.
            if at > 0 && self.read() == before && self.shell.draw() == picture {
                let name = before.split(' ').next().unwrap_or_default();
                panic!("Back does nothing on {name}: number {}, {before}", at + 1);
            }
        }
        panic!("Back does not lead out of {}", self.shell.look(0).name());
    }

    /// The person left all of it, so what still goes on is of the first screen, or was turned on by them. When it took no
    /// Back to get there, it may be of a program, too.
    fn is_quiet(&mut self) {
        let is_of_program = |by| by == By::Agent && self.is_asked && !self.shell.is_off();
        let may_go_on = |Order { work, by, place, beside, .. }: &Order<Work>| {
            let is_first = place.opening == 0 && work.effect() <= Effect::Listens;
            is_of_program(*by) || beside.map_or(is_first, Beside::lasts)
        };
        let all = self.going.iter().chain(&self.beside).map(|going| &going.order);
        let others: Vec<_> =
            all.filter(|order| !may_go_on(order)).map(|order| (order.number, order.work.name())).collect();
        for (number, name) in others {
            assert!(!self.shell.wants(number), "{name} goes on for nobody");
        }
    }
}

const FAILURES: [ProblemCode; 14] = [
    ProblemCode::Failed,
    ProblemCode::NoCard,
    ProblemCode::CardUnreadable,
    ProblemCode::Full,
    ProblemCode::FolderFull,
    ProblemCode::CardLocked,
    ProblemCode::InTheWay,
    ProblemCode::NotFound,
    ProblemCode::Exists,
    ProblemCode::Changed,
    ProblemCode::Damaged,
    ProblemCode::Protected,
    ProblemCode::Busy,
    ProblemCode::Region,
];

/// One walk from one screen, which goes the same way each time. Each step has a seed of its own, so the others stay as
/// they are when one is left out.
#[derive(Clone)]
struct Walk {
    seed: u32,
    /// Which of the scenes it begins on.
    scene: usize,
    steps: Vec<u32>,
}

/// What went wrong, and all that was done until then.
struct Fault {
    says: String,
    done: Vec<String>,
}

impl Fault {
    /// Two walks with the same of this have the same fault: where it was found, and on which screen.
    fn kind(&self) -> &str {
        self.says.split_once(": number").map_or(&self.says, |(kind, _)| kind)
    }
}

impl Walk {
    fn new(seed: u32, scene: usize) -> Self {
        let mut random = Random(seed.wrapping_mul(7_919).wrapping_add(scene as u32));
        let count = random.below(60);
        Self { seed, scene, steps: (0..count).map(|_| random.seed()).collect() }
    }

    fn go(&self, first: System, scene: System, done: &RefCell<Vec<String>>) {
        // Only a key begins that, and nothing but its end leads out.
        if first.nature().says == Says::Critical {
            return;
        }
        let Self { seed, scene: number, .. } = *self;
        // The person opened it, a program did, or a program does something over it.
        let is_theirs = seed % 3 != 1;
        let first = if is_theirs { first } else { System::default() };
        let random = Random(seed.wrapping_mul(104_729).wrapping_add(number as u32));
        let mut play = Play::new(first, Some(scene), random, done);
        if !is_theirs {
            assert_eq!(play.shell.open(SCENE, None), Ok(()));
            play.is_asked = true;
        } else if seed % 3 == 2 {
            play.is_ending = false;
            // On a screen that is at work it is refused.
            let _ = play.send();
        }
        let name = play.shell.look(0).name().to_owned();
        play.says(format_args!("the screen is {name}"));
        let wait = play.random.one(&[10, 100, 3_000]);
        play.wait(wait);
        play.is_ending = seed.is_multiple_of(2);
        for step in &self.steps {
            if play.shell.is_off() {
                break;
            }
            play.random = Random(*step);
            play.step();
        }
        play.go_home();
    }

    fn fault(&self, first: System, scene: System) -> Option<Fault> {
        let done = RefCell::default();
        IS_WALKING.set(true);
        let end = panic::catch_unwind(panic::AssertUnwindSafe(|| self.go(first, scene, &done)));
        IS_WALKING.set(false);
        end.err()?;
        Some(Fault { says: SAID.take(), done: done.into_inner() })
    }

    fn again(&self) -> Option<Fault> {
        self.fault(one_scene(self.scene), one_scene(self.scene))
    }

    /// Without the steps that the same fault does not need.
    fn shorten(mut self, kind: &str) -> Self {
        let mut size = self.steps.len();
        while size > 0 {
            let mut at = 0;
            while at < self.steps.len() {
                let mut shorter = self.clone();
                shorter.steps.drain(at..self.steps.len().min(at + size));
                if shorter.again().is_some_and(|fault| fault.kind() == kind) {
                    self = shorter;
                } else {
                    at += size;
                }
            }
            size /= 2;
        }
        self
    }
}

thread_local! {
    /// What the last walk that failed on this thread said.
    static SAID: RefCell<String> = RefCell::default();
    /// Whether what panics on this thread is a walk. The other tests are in the same program, and speak for themselves.
    static IS_WALKING: Cell<bool> = const { Cell::new(false) };
}

/// Every scene, in the same order each time. All of them are made at once, because one alone takes as long.
fn scenes() -> Vec<Box<System>> {
    let mut all = Vec::new();
    System::scenes(&mut |_, system| all.push(Box::new(system)));
    all
}

fn one_scene(number: usize) -> System {
    *scenes().swap_remove(number)
}

/// Those of each day are few, because everybody waits for them.
fn seeds() -> Range<u32> {
    let Ok(range) = env::var("OXIFLIPPER_BACK_SEEDS") else { return 0..24 };
    let ends = range.split_once("..").and_then(|(first, end)| Some(first.parse().ok()?..end.parse().ok()?));
    ends.expect("OXIFLIPPER_BACK_SEEDS is two numbers, as in 500..3000")
}

#[test]
fn back_stops_a_program_and_leads_out_whatever_goes_on() {
    let usual = panic::take_hook();
    panic::set_hook(Box::new(move |info| if IS_WALKING.get() { SAID.set(info.to_string()) } else { usual(info) }));
    let next = Mutex::new(seeds());
    // The first walk that had each fault, and how many did.
    let faults = Mutex::new(BTreeMap::<String, (Walk, u32)>::new());
    // There are many scenes, so each core takes its share of the walks.
    thread::scope(|all| {
        for _ in 0..thread::available_parallelism().map_or(1, usize::from) {
            all.spawn(|| {
                while let Some(seed) = { next.lock().expect("no thread stopped").next() } {
                    for (number, (first, scene)) in scenes().into_iter().zip(scenes()).enumerate() {
                        let walk = Walk::new(seed, number);
                        if let Some(fault) = walk.fault(*first, *scene) {
                            let mut faults = faults.lock().expect("no thread stopped");
                            faults.entry(fault.kind().to_owned()).or_insert((walk, 0)).1 += 1;
                        }
                    }
                }
            });
        }
    });
    let faults = faults.into_inner().expect("no thread stopped");
    let mut report = String::new();
    for (kind, (walk, count)) in &faults {
        let walk = walk.clone().shorten(kind);
        let Fault { says, done } = walk.again().expect("it is the same each time");
        let Walk { seed, scene, .. } = walk;
        report += &format!("\n{says}\n{count} times, first from seed {seed} on scene {scene}:\n{}\n", done.join("\n"));
    }
    assert!(faults.is_empty(), "{} faults\n{report}", faults.len());
}
