// SPDX-License-Identifier: GPL-3.0-only

//! A script from the first key to its last line, with keys and with a program. The card and the clock are pretend ones,
//! and all else is what runs on the device: the shell, the area, the queue of the jobs and the engine.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use crate::device::{Device, System};
use oxiflipper_app::{Job, News, Runner, Why};
use oxiflipper_area_scripts::engine::{AtHand, Console, Drivers, Engine, Lent, PATHS, Ports, Standing};
use oxiflipper_area_scripts::{Found as InScript, LooksPorts, Work as OfScript, look};
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{Key, Turn};
use oxiflipper_ports::{Desk, Files, Here, ImageSlot, Slot, Stand, serve};
use oxiflipper_pretend::{Device as Hardware, Tasks, standing};
use oxiflipper_protocol::oxi::{
    JobFound, ProblemCode, Request, ScreenContent, ScriptRun, ScriptRunResult, ScriptRunResultEnd as End,
};
use oxiflipper_script_library::code;
use oxiflipper_storage::Storage;
use oxiflipper_ui::{By, Ending, Language, Told, Work as _, settings::Menu};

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
    images: ImageSlot<'static>,
    ending: Cell<Option<Ending>>,
    console: Console,
}

/// What the engine asks by itself: chance, and a clock that stands still.
static CHIP: oxiflipper_script::Device =
    oxiflipper_script::Device { random: || 4, now: || Some(1_798_292_730_007), ahead: |_| 0 };

/// The task of the device that has the scripts.
async fn works(room: &'static Room) {
    let machine = AtHand::<{ 48 * 1024 }, { 16 * 1024 }>::new(|part| code(part.file()), |_| 10 * 1024);
    let mut engine = Engine::new(machine, &CHIP);
    let stored = Some(Box::leak(Box::new(RefCell::default())).borrow_mut());
    let wired = Some(Box::leak(Box::new(RefCell::default())).borrow_mut());
    engine.lend(Lent { stored, wired, typing: Some(Box::leak(Box::new(RefCell::default())).borrow_mut()) });
    let kept = Rc::new(RefCell::new((engine, Standing::default())));
    let Hardware { clock, battery, random, person, .. } = &room.hardware;
    loop {
        let (running, work) = room.jobs.next().await;
        let (running, kept) = (Rc::new(running), kept.clone());
        let job = running.clone();
        let does = move |here: &dyn Here| {
            let (changes, here) = (job.changes(), Stand::new(here, job.stop()));
            let (engine, standing) = &mut *kept.borrow_mut();
            let files = || Files::new(&room.desks[0]);
            if work.looks() {
                let ending = look(&work, LooksPorts { files: files(), here, standing }, &job.tell());
                if !work.runs() || ending != Ending::Done {
                    return ending;
                }
            }
            let mut ports = Ports {
                files: files(),
                images: Some(&room.images),
                clock,
                paths: PATHS,
                battery,
                random,
                person,
                name: "Oxi",
                language: Language::English,
                console: Some(&room.console),
                standing,
                here,
                drivers: Drivers::default(),
            };
            engine.work(&work, &mut ports, &|| changes.take(), &job.tell())
        };
        room.ending.set(running.run(clock, || standing(does)).await);
    }
}

/// The device, and whoever joins the shell to the jobs.
struct Stage {
    room: &'static Room,
    tasks: Tasks<'static>,
    device: Device,
    jobs: u32,
    going: Option<u32>,
    /// What ran, and for whom.
    ran: Vec<(String, By)>,
}

impl Stage {
    fn new(room: &'static Room, script: &str) -> Self {
        room.hardware.card.put(PATH.trim_start_matches("/ext/"), script.as_bytes());
        let mut tasks = Tasks::new();
        tasks.add(async {
            let storage = RefCell::new(Storage::new(room.hardware.card.clone()));
            serve(
                async || storage.borrow_mut(),
                &[&room.desks[0], &room.desks[1]],
                Box::leak(Box::default()),
                &room.hardware.clock,
            )
            .await
        });
        tasks.add(async { Slot::new(&room.desks[1]).mount().await.expect("it is a card") });
        tasks.settle();
        tasks.add(works(room));
        let device = Device::new(System::default(), Turn::Landscape, Language::English);
        Self { room, tasks, device, jobs: 0, going: None, ran: Vec::new() }
    }

    fn start(&mut self, number: u32, work: Work, by: By) {
        let Work::Scripts(work) = work else { panic!("nothing else has any work") };
        self.ran.push((work.name().into(), by));
        let job = Job { number, effect: work.effect(), needs: work.needs(), work };
        self.room.jobs.start(job).expect("nothing else runs");
        (self.jobs, self.going) = (number, Some(number));
    }

    /// Does all that there is to do now.
    fn run(&mut self) {
        loop {
            if let Some(number) = self.going {
                if let Some(order) = self.device.change(number)
                    && let Work::Scripts(work) = order.work
                {
                    self.room.jobs.change(number, work);
                } else if !self.device.shell.wants(number) {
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
                self.device.shell.tell(number, told);
            }
            if self.going.is_none()
                && let Some(order) = self.device.order(|_| Some(self.jobs + 1))
            {
                self.start(order.number, order.work, order.by);
            } else if !is_new {
                return;
            }
        }
    }

    fn wait(&mut self, milliseconds: u32) {
        for _ in 0..milliseconds / 10 {
            self.device.now += 10;
            self.room.hardware.clock.set_time(self.device.now.into());
            self.device.shell.tick(self.device.now);
            self.run();
        }
    }

    fn press(&mut self, key: Key) {
        self.device.shell.down(key, self.device.now);
        self.run();
        self.wait(50);
        self.device.shell.up(key, self.device.now);
        self.run();
        self.wait(400);
    }

    fn screen(&mut self) -> String {
        self.device.screen()
    }

    /// All that a program reads there.
    fn read(&mut self) -> String {
        self.device.shell.look(0).lend(|screen| format!("{:?} {:?}", screen.title, screen.content))
    }

    #[track_caller]
    fn choose(&mut self, row: &str) {
        let look = self.device.shell.look(0);
        let node = look.lend(|screen| {
            let ScreenContent::Rows(rows) = screen.content else { panic!("{} has no rows", screen.name) };
            rows.rows.iter().find(|other| other.text.is_some_and(|text| text.text == row)).map(|row| row.node)
        });
        assert_eq!(self.device.shell.choose(look.revision(), node.expect("there is such a row")), Ok(()));
        self.run();
        self.wait(400);
    }

    fn ask(&mut self) -> Result<(), ProblemCode> {
        let order =
            self.device.ask(self.jobs + 1, &Request::ScriptRun(ScriptRun { path: PATH, anyway: false }), None)?;
        self.start(order.number, order.work, order.by);
        self.run();
        self.wait(400);
        Ok(())
    }
}

/// One for each test, which has it for as long as it runs.
fn room() -> &'static Room {
    Box::leak(Box::new(Room {
        hardware: Hardware::new(),
        jobs: Runner::new(),
        desks: [Desk::new(), Desk::new()],
        images: ImageSlot::new(),
        ending: Cell::new(None),
        console: Console::default(),
    }))
}

#[test]
fn a_script_is_read_run_paused_and_left_with_keys() {
    let page = goes_all_the_way(LAMPS);
    assert!(!page.contains("transmits"), "{page}");
}

/// One yes is for all of its screens, and there is another one after a pause.
#[test]
fn a_script_that_sends_says_so_and_goes_the_same_way() {
    let page =
        goes_all_the_way(&format!("{LAMPS}function other() {{ require(\"subghz\").transmitFile(\"/ext/a.sub\"); }}\n"));
    assert!(page.contains("This script transmits"), "{page}");
}

/// Its first line asks for a version that is not made yet, and Back is no to that.
#[test]
fn a_script_that_may_not_work_runs_only_when_the_person_wants_it() {
    let room = room();
    let mut stage = Stage::new(room, "checkSdkCompatibility(9, 0);\nprint(\"It ran\");");
    stage.device.shell.open("", Some(PATH)).expect("this opens such files");
    stage.wait(1000);
    stage.press(Key::Ok);
    assert_eq!(stage.screen(), "scripts.fit");
    stage.press(Key::Back);
    assert_eq!(stage.screen(), "scripts.script");
    assert!(stage.going.is_none(), "it goes on");
    stage.press(Key::Ok);
    assert_eq!(stage.screen(), "scripts.fit", "it begins again and does not go on where it was");
    stage.press(Key::Ok);
    assert!(stage.read().contains("It ran"), "{}", stage.read());
}

/// A person who wants menus like those of a DSi has them in scripts too, and its keys go from side to side.
#[test]
fn the_menu_of_a_script_has_the_style_that_the_person_chose() {
    let room = room();
    let lamps = LAMPS.replace(
        "gui/submenu\").makeWith({ header: \"Lamps\" }, [\"Desk\", \"Bed\"])",
        "gui/menu\").makeWith({}, [
        { icon: require(\"gui/icon\").getBuiltin(\"js_script_10px\"), label: \"Desk\" },
        { icon: require(\"gui/icon\").getBuiltin(\"js_script_10px\"), label: \"Bed\" }])",
    );
    let mut stage = Stage::new(room, &lamps);
    stage.device.shell.settings.look.menu = Menu::Dsi;
    stage.device.shell.open("", Some(PATH)).expect("this opens such files");
    stage.wait(1000);
    stage.press(Key::Ok);
    assert_eq!(stage.screen(), "scripts.view.menu");
    assert!(stage.read().contains("Desk"), "{}", stage.read());
    stage.press(Key::Right);
    stage.press(Key::Ok);
    assert!(stage.read().contains("Number 1 is off"), "{}", stage.read());
}

/// Gives what its page says before it runs.
fn goes_all_the_way(script: &str) -> String {
    let room = room();
    let mut stage = Stage::new(room, script);
    stage.device.shell.open("", Some(PATH)).expect("this opens such files");
    stage.wait(1000);
    assert_eq!(stage.screen(), "scripts.script");
    assert!(stage.ran.iter().all(|(name, _)| name == "script.read"), "to open it runs nothing");
    let page = stage.read();
    stage.press(Key::Ok);
    assert!(stage.read().contains("Lamps"), "{}", stage.read());
    stage.press(Key::Down);
    stage.press(Key::Ok);
    assert!(stage.read().contains("Number 1 is off"), "{}", stage.read());

    // Back never reaches the script, and what it had is there when it goes on.
    stage.press(Key::Back);
    assert_eq!(stage.screen(), "scripts.paused");
    stage.wait(5000);
    stage.choose("Go on");
    assert!(stage.read().contains("Number 1 is off"), "{}", stage.read());

    stage.press(Key::Back);
    stage.press(Key::Ok);
    assert_eq!(stage.screen(), "scripts.done");
    assert!(stage.read().contains("No more lamps"), "{}", stage.read());
    stage.press(Key::Back);
    assert_eq!(stage.screen(), "scripts.script");
    stage.press(Key::Back);
    assert!(stage.screen().starts_with("home."), "{}", stage.screen());
    page
}

#[test]
fn a_program_runs_a_script_and_the_person_can_stop_it() {
    let room = room();
    let mut stage = Stage::new(room, LAMPS);
    assert_eq!(stage.ask(), Ok(()));
    assert_eq!(stage.ran, [("script.run".into(), By::Agent)]);
    stage.choose("Desk");
    assert!(stage.read().contains("Number 0 is off"), "{}", stage.read());
    let runs = ScriptRunResult { end: End::Runs, line: 0, about: "" };
    assert_eq!(stage.device.shell.found().message, JobFound::ScriptRun(runs));
    stage.press(Key::Back);
    assert!(stage.going.is_none(), "it goes on");
    assert_eq!(stage.ask(), Err(ProblemCode::StoppedByPerson));
}

#[test]
fn a_program_hears_what_was_wrong_and_where() {
    let room = room();
    let mut stage = Stage::new(room, "let a = 1;\nprint(b);");
    assert_eq!(stage.ask(), Ok(()));
    assert_eq!(stage.screen(), "scripts.failed");
    let wrong = ScriptRunResult { end: End::Failed, line: 2, about: "b" };
    assert_eq!(stage.device.shell.found().message, JobFound::ScriptRun(wrong));
}
