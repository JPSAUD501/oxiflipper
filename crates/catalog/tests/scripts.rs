// SPDX-License-Identifier: GPL-3.0-only

//! A script from the first key to its last line, with keys and with a program. The card and the clock are pretend ones,
//! and all else is what runs on the device: the shell, the area, the queue of the jobs and the engine.

use std::cell::{Cell, RefCell};
use std::task::{Context, Poll, Waker};

use oxiflipper_app::{Job, Needs, News, Runner, Why};
use oxiflipper_area_home as home;
use oxiflipper_area_scripts::engine::{AtHand, Console, Engine, Ports};
use oxiflipper_area_scripts::{Found as InScript, Work as OfScript};
use oxiflipper_catalog::{Found, System, Work};
use oxiflipper_design::{Key, Turn};
use oxiflipper_ports::{Desk, Files, ImageSlot, Slot, serve};
use oxiflipper_pretend::{Device as Hardware, Tasks};
use oxiflipper_protocol::oxi::{
    JobFound, ProblemCode, Request, ScreenContent, ScriptRun, ScriptRunResult, ScriptRunResultEnd as End,
};
use oxiflipper_storage::Storage;
use oxiflipper_ui::{By, Ending, Language, Settings, Shell, Told, Work as _};

const PATH: &str = "/ext/apps/Scripts/lamps.js";
/// Which lamp, then what it says about that one. "Screen before" ends it.
const LAMPS: &str = r#"let loop = require("event_loop");
let gui = require("gui");
let lamps = require("gui/submenu").makeWith({ header: "Lamps" }, ["Desk", "Bed"]);
let one = require("gui/dialog").makeWith({ header: "Lamp", center: "Well" });
loop.subscribe(lamps.chosen, function (_sub, index, gui, one) {
    one.set("text", "Number " + index.toString() + " is off");
    gui.viewDispatcher.switchTo(one);
}, gui, one);
loop.subscribe(gui.viewDispatcher.navigation, function (_sub, _, loop) {
    loop.stop();
}, loop);
gui.viewDispatcher.switchTo(lamps);
loop.run();
print("No more lamps");
"#;

struct Room {
    hardware: Hardware,
    jobs: Runner<OfScript, InScript, 2>,
    desks: [Desk; 2],
    images: ImageSlot,
    ending: Cell<Option<Ending>>,
    console: Console,
}

/// The task of the device that has the scripts.
async fn works(room: &Room) {
    let mut printed = vec![0; 8 * 1024];
    let mut engine = Engine::new(AtHand::<{ 48 * 1024 }, { 16 * 1024 }>::new(), &mut printed);
    let Hardware { clock, battery, random, person, .. } = &room.hardware;
    loop {
        let (running, work) = room.jobs.next().await;
        let (stop, tell, changes) = (running.stop(), running.tell(), running.changes());
        let (files, language) = (Files::new(&room.desks[0]), Language::English);
        let mut ports = Ports {
            files,
            images: &room.images,
            clock,
            battery,
            random,
            person,
            name: "Oxi",
            language,
            library: "/ext/.int/script",
            console: &room.console,
        };
        let ending = running.run(clock, || engine.work(work, &mut ports, || changes.take(), stop, &tell)).await;
        room.ending.set(ending);
    }
}

/// The device, and whoever joins the shell to the jobs.
struct Device<'r> {
    room: &'r Room,
    tasks: Tasks<'r>,
    shell: Shell<System>,
    jobs: u32,
    going: Option<u32>,
    /// What ran, and for whom.
    ran: Vec<(&'static str, By)>,
}

impl<'r> Device<'r> {
    fn new(room: &'r Room, script: &str) -> Self {
        room.hardware.card.put(PATH.trim_start_matches("/ext/"), script.as_bytes());
        for name in ["lists.js", "texts.js"] {
            let path = format!("{}/../script/library/{name}", env!("CARGO_MANIFEST_DIR"));
            room.hardware.card.put(&format!(".int/script/{name}"), &std::fs::read(path).expect("the engine has it"));
        }
        let mut tasks = Tasks::new();
        tasks.add(async {
            let storage = RefCell::new(Storage::new(room.hardware.card.clone()));
            serve(async || storage.borrow_mut(), &[&room.desks[0], &room.desks[1]], &room.hardware.clock).await
        });
        tasks.add(async { Slot::new(&room.desks[1]).mount().await.expect("it is a card") });
        tasks.settle();
        tasks.add(works(room));
        let shell = Shell::of_scene(System::default(), Settings::new(Language::English, Turn::Landscape));
        Self { room, tasks, shell, jobs: 0, going: None, ran: Vec::new() }
    }

    fn start(&mut self, number: u32, work: Work, by: By) {
        let Work::Scripts(work) = work else { panic!("nothing else has any work") };
        self.ran.push((work.name(), by));
        let job = Job { number, effect: work.effect(), needs: Needs::NOTHING, work };
        self.room.jobs.start(job).expect("nothing else runs");
        (self.jobs, self.going) = (number, Some(number));
    }

    /// Does all that there is to do now.
    fn run(&mut self) {
        loop {
            if let Some(number) = self.going {
                if let Some(order) = self.shell.change(number)
                    && let Work::Scripts(work) = order.work
                {
                    self.room.jobs.change(number, work);
                } else if !self.shell.wants(number) {
                    self.room.jobs.stop(number, Why::Person);
                }
            }
            self.tasks.settle();
            let mut is_new = false;
            while let Poll::Ready((number, news)) = self.room.jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
                is_new = true;
                let told = match news {
                    News::Fact(fact) => Told::Found(Found::Scripts(fact)),
                    News::Progress(progress) => Told::Progress { done: progress.done, total: progress.total },
                    News::Ended(_) => {
                        self.going = None;
                        Told::Over(self.room.ending.take().unwrap_or(Ending::Stopped))
                    }
                };
                self.shell.tell(number, told);
            }
            if self.going.is_none()
                && let Some(order) = self.shell.order(|_| Some(self.jobs + 1))
            {
                self.jobs = order.number;
                if let Work::Home(_) = order.work {
                    // The first screen looks for rows, and has none here.
                    self.shell.tell(order.number, Told::Found(Found::Home(home::Found::Count(0))));
                    self.shell.tell(order.number, Told::Over(Ending::Done));
                } else {
                    self.start(order.number, order.work, order.by);
                }
            } else if !is_new {
                return;
            }
        }
    }

    fn wait(&mut self, milliseconds: u32) {
        for _ in 0..milliseconds / 10 {
            let now = self.room.hardware.clock.time() + 10;
            self.room.hardware.clock.set_time(now);
            self.shell.tick(now as u32);
            self.run();
        }
    }

    fn press(&mut self, key: Key) {
        self.shell.down(key, self.room.hardware.clock.time() as u32);
        self.run();
        self.wait(50);
        self.shell.up(key, self.room.hardware.clock.time() as u32);
        self.run();
        self.wait(400);
    }

    fn screen(&mut self) -> String {
        self.shell.look(0).name().to_owned()
    }

    /// All that a program reads there.
    fn read(&mut self) -> String {
        self.shell.look(0).lend(|screen| format!("{:?} {:?}", screen.title, screen.content))
    }

    #[track_caller]
    fn choose(&mut self, row: &str) {
        let look = self.shell.look(0);
        let node = look.lend(|screen| {
            let ScreenContent::Rows(rows) = screen.content else { panic!("{} has no rows", screen.name) };
            rows.rows.iter().find(|other| other.text.is_some_and(|text| text.text == row)).map(|row| row.node)
        });
        assert_eq!(self.shell.choose(look.revision(), node.expect("there is such a row")), Ok(()));
        self.run();
        self.wait(400);
    }

    fn ask(&mut self) -> Result<(), ProblemCode> {
        let order =
            self.shell.ask(self.jobs + 1, &Request::ScriptRun(ScriptRun { path: PATH, anyway: false }), None)?;
        self.start(order.number, order.work, order.by);
        self.run();
        self.wait(400);
        Ok(())
    }
}

fn room() -> Room {
    Room {
        hardware: Hardware::new(),
        jobs: Runner::new(),
        desks: [Desk::new(), Desk::new()],
        images: ImageSlot::new(),
        ending: Cell::new(None),
        console: Console::default(),
    }
}

#[test]
fn a_script_is_read_run_paused_and_left_with_keys() {
    let page = goes_all_the_way(LAMPS);
    assert!(!page.contains("transmits"), "{page}");
}

/// One yes is for all of its screens, and there is another one after a pause.
#[test]
fn a_script_that_sends_says_so_and_goes_the_same_way() {
    let page = goes_all_the_way(&format!("{LAMPS}function other() {{ require(\"subghz\"); }}\n"));
    assert!(page.contains("This script transmits"), "{page}");
}

/// Gives what its page says before it runs.
fn goes_all_the_way(script: &str) -> String {
    let room = room();
    let mut device = Device::new(&room, script);
    device.shell.open("", Some(PATH)).expect("this opens such files");
    device.wait(1000);
    assert_eq!(device.screen(), "scripts.script");
    assert!(device.ran.iter().all(|(name, _)| *name == "script.read"), "to open it runs nothing");
    let page = device.read();
    device.press(Key::Ok);
    assert!(device.read().contains("Lamps"), "{}", device.read());
    device.press(Key::Down);
    device.press(Key::Ok);
    assert!(device.read().contains("Number 1 is off"), "{}", device.read());

    // Back never reaches the script, and what it had is there when it goes on.
    device.press(Key::Back);
    assert_eq!(device.screen(), "scripts.paused");
    device.wait(5000);
    device.choose("Go on");
    assert!(device.read().contains("Number 1 is off"), "{}", device.read());

    device.press(Key::Back);
    device.press(Key::Ok);
    assert_eq!(device.screen(), "scripts.done");
    assert!(device.read().contains("No more lamps"), "{}", device.read());
    device.press(Key::Back);
    assert_eq!(device.screen(), "scripts.script");
    device.press(Key::Back);
    assert!(device.screen().starts_with("home."), "{}", device.screen());
    page
}

#[test]
fn a_program_runs_a_script_and_the_person_can_stop_it() {
    let room = room();
    let mut device = Device::new(&room, LAMPS);
    assert_eq!(device.ask(), Ok(()));
    assert_eq!(device.ran, [("script.run", By::Agent)]);
    device.choose("Desk");
    assert!(device.read().contains("Number 0 is off"), "{}", device.read());
    let runs = ScriptRunResult { end: End::Runs, line: 0, about: "" };
    assert_eq!(device.shell.found(), JobFound::ScriptRun(runs));
    device.press(Key::Back);
    assert!(device.going.is_none(), "it goes on");
    assert_eq!(device.ask(), Err(ProblemCode::StoppedByPerson));
}

#[test]
fn a_program_hears_what_was_wrong_and_where() {
    let room = room();
    let mut device = Device::new(&room, "let a = 1;\nprint(b);");
    assert_eq!(device.ask(), Ok(()));
    assert_eq!(device.screen(), "scripts.failed");
    let wrong = ScriptRunResult { end: End::Failed, line: 2, about: "b" };
    assert_eq!(device.shell.found(), JobFound::ScriptRun(wrong));
}
