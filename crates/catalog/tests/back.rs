// SPDX-License-Identifier: GPL-3.0-only

//! Back stops a program and leads out, whatever goes on. No case is written down here: a person, a program and whoever
//! does the work each do anything at any moment, on every screen of every area.

use oxiflipper_area_files as files;
use oxiflipper_area_infrared as infrared;
use oxiflipper_catalog::{Found, System, Work};
use oxiflipper_design::{HOLD, Key, Line, Signal, Touch, Turn};
use oxiflipper_files::Place as InFile;
use oxiflipper_infrared::{Message, Protocol};
use oxiflipper_protocol::oxi::{Effect, JobFound, ProblemCode, Request, ScreenContent, ScreenKind, SignalSend};
use oxiflipper_ui::{
    App, By, Change, Device, Ending, Favorites, Language, Nature, Order, Permit, Place, Says, Settings, Shell, Shown,
    Spot, Told, Work as _, settings::LockAfter,
};

/// The areas, where a program can also open the scene that is next.
struct Stage {
    system: System,
    next: Option<System>,
}

const SCENE: &str = "scene";

impl App for Stage {
    type Work = Work;
    type Found = Found;

    fn nature(&self) -> Nature {
        self.system.nature()
    }

    fn show(&self, to: &mut Shown<'_>, settings: &Settings, favorites: &Favorites) {
        self.system.show(to, settings, favorites);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, device: &mut Device<'_>) -> Change {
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

    fn work(&self) -> Option<Work> {
        self.system.work()
    }

    fn place(&self) -> Place {
        self.system.place()
    }

    fn begins(&mut self, work: &Work) {
        self.system.begins(work);
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, device: &mut Device<'_>) -> Change {
        self.system.heard(work, told, device)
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
            return Ok(Change::Opened);
        }
        self.system.open(name, file, device)
    }

    fn found(&self) -> JobFound<'_> {
        self.system.found()
    }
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

/// What does the work, one at a time.
struct Going {
    order: Order<Work>,
    /// When nobody wants it any more, it still takes this long to end.
    takes: u32,
}

struct Play {
    shell: Shell<Stage>,
    random: Random,
    now: u32,
    going: Option<Going>,
    jobs: u32,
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
    const SEEN: u32 = 1_500;

    fn new(scene: System, next: Option<System>, seed: u32) -> Self {
        let mut settings = Settings::new(Language::English, Turn::Landscape);
        settings.lock.after = LockAfter::Never;
        Self {
            shell: Shell::new(Stage { system: scene, next }, settings),
            random: Random(seed),
            now: 0,
            going: None,
            jobs: 0,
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
                going.takes = going.takes.saturating_sub(10);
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
    }

    fn is_covered(&mut self) -> bool {
        self.shell.is_locked() || self.shell.look(0).name() == "quick"
    }

    fn begin(&mut self, order: Order<Work>) {
        let name = order.work.name();
        assert!(order.by == By::Person || self.is_asked, "{name} is for a program that Back stopped");
        assert!(order.permit.as_ref().is_none_or(|permit| Permit::by(permit) == order.by), "{name}");
        self.jobs = order.number;
        self.going = Some(Going { order, takes: self.random.one(&[10, 100, 600, 2_000]) });
    }

    /// Finds something, ends in some way, or neither.
    fn go_on(&mut self, work: &Work, number: u32) -> Option<Ending> {
        let chance = self.random.below(200);
        if chance == 0 {
            let endings = [Ending::Done, Ending::Stopped, Ending::Failed(ProblemCode::Failed)];
            return Some(self.random.one(&endings));
        }
        let found = match work {
            Work::Files(_) => Found::Files(files::Found { name: Line::of("TV.ir"), is_folder: chance == 1 }),
            Work::Infrared(infrared::Work::Learn) => {
                let message = Message::new(Protocol::Nec, 4, chance).expect("it fits");
                Found::Infrared(infrared::Found::Heard(infrared::Heard::Known(message)))
            }
            _ => Found::Infrared(infrared::Found::Key { name: Line::of("Vol_up"), place: InFile::START }),
        };
        if chance < 4 {
            self.shell.tell(number, Told::Found(found));
        }
        None
    }

    fn wait(&mut self, milliseconds: u32) {
        for _ in 0..milliseconds / 10 {
            self.now += 10;
            self.shell.tick(self.now);
            self.run();
            self.look_for_what_goes_on();
        }
    }

    /// The screen never says that something goes on when nothing does.
    fn look_for_what_goes_on(&mut self) {
        // While a key is down, or the job before still ends, what the screen wants waits.
        if self.going.is_none() && self.down == [false; 6] && !self.is_covered() {
            let app = self.shell.app();
            let says =
                matches!(app.nature().says, Says::Signal(Signal::Working | Signal::Sending) | Says::SendingWhileHeld);
            let is_waited_for = app.work().is_some_and(|work| work.effect() <= Effect::Listens);
            let name = app.work().map(|work| work.name());
            assert!(!says && !is_waited_for, "nothing does what the screen says: {name:?}");
        }
    }

    fn down(&mut self, key: Key) {
        self.down[key as usize] = true;
        let going = self.going.as_ref().filter(|going| going.order.by == By::Agent).map(|going| going.order.number);
        let was_on = going.is_some_and(|number| self.shell.wants(number));
        self.shell.down(key, self.now);
        if key == Key::Back {
            self.is_asked = false;
            if was_on {
                self.stopped = Some(self.now);
            }
            assert!(!going.is_some_and(|number| self.shell.wants(number)), "the job of the program goes on");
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
        let done = match self.random.below(8) {
            0 => self.shell.open(SCENE, None),
            1 => self.shell.open(self.random.one(&["infrared.learn", "infrared", "settings", "home.menu"]), None),
            2 => self.shell.open("", Some("/ext/infrared/TV.ir")),
            3 | 4 => self.send(),
            5 => {
                let look = self.shell.look(0);
                let nodes = look.lend(|screen| match screen.content {
                    ScreenContent::Rows(rows) => rows.rows.iter().map(|row| row.node).collect(),
                    _ => vec![0],
                });
                let node = if nodes.is_empty() { 0 } else { self.random.one(&nodes) };
                self.shell.choose(look.revision(), node)
            }
            _ => self.shell.press_key(0, key, self.random.below(2) == 0),
        };
        let is_refused = self.stopped.is_some_and(|since| self.now - since < 10_000);
        assert!(!is_refused || done == Err(ProblemCode::StoppedByPerson), "{done:?}");
        self.is_asked |= done.is_ok();
        self.run();
    }

    /// The link takes this, and has one number at a time.
    fn send(&mut self) -> Result<(), ProblemCode> {
        let request = Request::SignalSend(SignalSend { path: "/ext/infrared/TV.ir", button: "Power", times: 1 });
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
            match self.random.below(20) {
                0..=5 => self.ask(),
                6..=11 => {
                    let key = self.random.one(&Key::ALL);
                    if self.down[key as usize] { self.up(key) } else { self.down(key) }
                }
                // An agent gets nowhere while a key is down.
                12..=13 => self.let_go(),
                14 => {
                    self.shell.lock();
                    self.is_asked = false;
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

    /// All that the person reads, and where. The same area may be open twice, and all folders open with the same words.
    fn read(&mut self) -> String {
        let folder = match self.shell.app().work() {
            Some(Work::Files(files::Work::List { folder })) => folder,
            _ => Line::default(),
        };
        let place = (self.shell.app().place(), folder);
        // The letters that a keyboard offers over its keys are only in the picture.
        let is_keyboard = self.shell.look(0).lend(|screen| screen.kind == ScreenKind::Keyboard);
        let frame = is_keyboard.then(|| self.shell.draw());
        let picture: Vec<_> = frame.iter().flat_map(|frame| frame.strips().flatten().copied()).collect();
        self.shell.look(0).lend(|screen| {
            let words = (screen.title, screen.content);
            format!("{} {place:?} {:?} {words:?} {picture:?}", screen.name, screen.says)
        })
    }

    fn back(&mut self) {
        // The lock takes a held one.
        let time = if self.shell.is_locked() { HOLD } else { 50 };
        self.down(Key::Back);
        self.wait(time);
        self.up(Key::Back);
        self.wait(Self::SEEN);
    }

    /// Nobody but the person does anything any more, and no job ends by itself. Only one Back may be for the program.
    fn go_home(&mut self) {
        const MOST: usize = 12;
        self.is_ending = false;
        self.wait(Self::SEEN);
        for at in 0..MOST {
            let before = self.read();
            if before.starts_with("home.dolphin") {
                return;
            }
            self.back();
            assert!(at == 0 || self.read() != before, "Back number {} does nothing on {before}", at + 1);
        }
        panic!("{MOST} times Back, and it is still on {}", self.read());
    }
}

/// Each scene, by its number.
fn scene(number: usize) -> Option<System> {
    let (mut at, mut found) = (0, None);
    System::scenes(&mut |_, system| {
        if at == number {
            found = Some(system);
        }
        at += 1;
    });
    found
}

#[test]
fn back_stops_a_program_and_leads_out_whatever_goes_on() {
    const RUNS: u32 = 60;
    for number in 0.. {
        if scene(number).is_none() {
            break;
        }
        for seed in 0..RUNS {
            let of_scene = || scene(number).expect("it is there");
            // The person opened it, a program did, or a program does something over it.
            let is_theirs = seed % 3 != 1;
            let first = if is_theirs { of_scene() } else { System::default() };
            let mut play = Play::new(first, Some(of_scene()), seed * 7_919 + number as u32);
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
            play.is_ending = seed % 2 == 0;
            let steps = play.random.below(60);
            play.play(steps);
            play.go_home();
        }
    }
}
