// SPDX-License-Identifier: GPL-3.0-only

//! Scripts from the card to what the area hears of them, on a pretend device. Momentum's own examples run as they are.

use std::cell::{Cell, RefCell};
use std::task::{Context, Poll, Waker};

use oxiflipper_app::{Job, Needs, News, Runner, Why};
use oxiflipper_area_scripts::engine::{AtHand, Console, Engine, Ports, Say};
use oxiflipper_area_scripts::{
    Act, END, Fits, Found, ListOf, ListRow, Made as Screen, Press, Refusal, Run, Said, Side, Sort, Use, Uses, Work,
    Wrong,
};
use oxiflipper_design::{Key, Line, Signal, Text};
use oxiflipper_ports::{Desk, Files, ImageSlot, Sign, Slot, serve};
use oxiflipper_pretend::{Device, Said as Told, Tasks};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_script::{Fault, Missing};
use oxiflipper_storage::Storage;
use oxiflipper_ui::{Ending, Language, Work as _};

struct Room {
    device: Device,
    jobs: Runner<Work, Found, 2>,
    desks: [Desk; 2],
    images: ImageSlot,
    /// How the last job ended.
    ending: Cell<Option<Ending>>,
    language: Cell<Language>,
    /// Something else needs the memory of a script that is paused, and how that went.
    wants_memory: Cell<bool>,
    put_away: Cell<Option<Result<(), ProblemCode>>>,
    console: Console,
}

/// Where the files of the engine are on the card.
const LIBRARY: &str = "/ext/.int/script";

/// The task of the device that has the scripts.
async fn works(room: &Room) {
    let mut printed = vec![0; 8 * 1024];
    let mut engine = Engine::new(AtHand::<{ 48 * 1024 }, { 16 * 1024 }>::new(), &mut printed);
    let Device { clock, battery, random, person, .. } = &room.device;
    loop {
        let (running, work) = room.jobs.next().await;
        let (stop, tell, changes) = (running.stop(), running.tell(), running.changes());
        let files = Files::new(&room.desks[0]);
        let mut ports = Ports {
            files,
            images: &room.images,
            clock,
            battery,
            random,
            person,
            name: "Oxi",
            language: room.language.get(),
            library: LIBRARY,
            console: &room.console,
        };
        if room.wants_memory.take() {
            room.put_away.set(Some(engine.put_away(&mut ports.files).await));
            assert!(room.put_away.get() != Some(Ok(())) || !engine.holds());
        }
        let ending = running.run(clock, || engine.work(work, &mut ports, || changes.take(), stop, &tell)).await;
        room.ending.set(ending);
    }
}

/// The area as far as the engine knows it: what it asks for, and all that it was told of the last work.
struct Stage<'r> {
    room: &'r Room,
    tasks: Tasks<'r>,
    number: u32,
    run: Run,
    found: Vec<Found>,
}

const SCRIPT: &str = "/ext/apps/Scripts/x.js";

impl<'r> Stage<'r> {
    fn new(room: &'r Room, files: &[(&str, &[u8])]) -> Self {
        for name in ["lists.js", "texts.js"] {
            let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../crates/script/library");
            let bytes = std::fs::read(format!("{folder}/{name}")).expect("the engine has it");
            room.device.card.put(&format!(".int/script/{name}"), &bytes);
        }
        for (path, bytes) in files {
            room.device.card.put(path, bytes);
        }
        let mut tasks = Tasks::new();
        tasks.add(async {
            let storage = RefCell::new(Storage::new(room.device.card.clone()));
            serve(async || storage.borrow_mut(), &[&room.desks[0], &room.desks[1]], &room.device.clock).await
        });
        tasks.add(async { Slot::new(&room.desks[1]).mount().await.expect("it is a card") });
        tasks.settle();
        tasks.add(works(room));
        let run = Run {
            path: Line::of(SCRIPT),
            turn: 0,
            is_new: true,
            is_sure: false,
            uses: Uses::default(),
            said: Said::default(),
            typed: Line::default(),
            look: END,
        };
        Self { room, tasks, number: 0, run, found: Vec::new() }
    }

    /// Puts a file on the card with a computer, and the card in again.
    fn put(&mut self, path: &str, bytes: &[u8]) {
        let room = self.room;
        room.device.card.put(path, bytes);
        self.tasks.add(async { Slot::new(&room.desks[1]).mount().await.expect("it is a card") });
        self.tasks.settle();
    }

    fn start(&mut self, work: Work) {
        self.number += 1;
        self.found.clear();
        let job = Job { number: self.number, effect: work.effect(), needs: Needs::NOTHING, work };
        self.room.jobs.start(job).expect("nothing else runs");
    }

    /// Takes what was told, and says whether there was something.
    fn look(&mut self) -> bool {
        let before = self.found.len();
        while let Poll::Ready((_, news)) = self.room.jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
            if let News::Fact(fact) = news {
                self.found.push(fact);
            }
        }
        self.found.len() > before
    }

    fn wait(&mut self, milliseconds: u64) {
        let clock = &self.room.device.clock;
        let end = clock.time() + milliseconds;
        loop {
            self.tasks.settle();
            if self.look() {
                continue;
            }
            match clock.next().filter(|next| *next <= end) {
                Some(next) => clock.set_time(next),
                None if clock.time() < end => clock.set_time(end),
                None => return,
            }
        }
    }

    /// Does a work to its end.
    #[track_caller]
    fn does(&mut self, work: Work) -> Ending {
        self.start(work);
        self.wait(60_000);
        assert!(self.room.jobs.front().is_none(), "it never ends");
        self.room.ending.take().expect("it ended")
    }

    /// Begins the script, or goes on with it.
    fn begin(&mut self, is_new: bool) {
        self.run = Run { turn: self.run.turn + 1, is_new, said: Said::default(), ..self.run.clone() };
        self.start(Work::Run(self.run.clone()));
        self.wait(0);
    }

    /// The person did something on the screen of the script.
    fn act(&mut self, act: Act) {
        self.run.said.push(act);
        self.found.clear();
        assert!(self.room.jobs.change(self.number, Work::Run(self.run.clone())));
        // So often another screen is told.
        self.wait(50);
    }

    fn typed(&mut self, text: &str, act: Act) {
        self.run.typed = Line::of(text);
        self.act(act);
    }

    fn pause(&mut self) {
        self.room.jobs.stop(self.number, Why::Person);
        self.wait(0);
        assert_eq!(self.room.ending.take(), Some(Ending::Stopped));
    }

    /// The last screen that was told.
    #[track_caller]
    fn shows(&self) -> (&str, &Screen) {
        let shows = self.found.iter().rev().find_map(|found| match found {
            Found::Shows(shows) => Some((shows.title.as_str(), &shows.what)),
            _ => None,
        });
        shows.unwrap_or_else(|| panic!("there is no other screen in {:?}", self.found))
    }

    /// The last text that came whole, and where it begins.
    #[track_caller]
    fn text(&self) -> (String, u32) {
        let (mut now, mut whole) = (String::new(), None);
        for found in &self.found {
            match found {
                Found::Text(piece) => now += piece.as_str(),
                Found::TextEnds { from, .. } => whole = Some((std::mem::take(&mut now), *from)),
                _ => {}
            }
        }
        whole.expect("there is a text")
    }

    fn rows(&self) -> Vec<&ListRow> {
        self.found
            .iter()
            .filter_map(|found| match found {
                Found::Row(_, row) => Some(row),
                _ => None,
            })
            .collect()
    }

    fn dots(&self) -> Vec<u8> {
        let dots = self.found.iter().filter_map(|found| match found {
            Found::Dots(_, dots) => Some(dots),
            _ => None,
        });
        dots.flatten().copied().collect()
    }

    /// Runs a script to its end, and gives what it printed and how it ended.
    fn ends(&mut self) -> (String, Option<Wrong>) {
        self.begin(true);
        self.wait(60_000);
        let wrong = self.found.iter().find_map(|found| match found {
            Found::Wrong(wrong) => Some(wrong.clone()),
            _ => None,
        });
        assert!(self.room.jobs.front().is_none(), "it never ends");
        self.does(Work::Printed { from: END });
        (self.text().0, wrong)
    }
}

fn room() -> Room {
    Room {
        device: Device::new(),
        jobs: Runner::new(),
        desks: [Desk::new(), Desk::new()],
        images: ImageSlot::new(),
        ending: Cell::new(None),
        language: Cell::new(Language::English),
        wants_memory: Cell::new(false),
        put_away: Cell::new(None),
        console: Console::default(),
    }
}

fn example(name: &str) -> Vec<u8> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../crates/script/tests/scripts/modules");
    std::fs::read(format!("{folder}/{name}")).expect("the example is there")
}

/// Runs one script.
fn outcome(files: &[(&str, &[u8])]) -> (String, Option<Wrong>) {
    Stage::new(&room(), files).ends()
}

const ON_CARD: &str = "apps/Scripts/x.js";

#[test]
fn the_event_loop_example_counts_and_a_pause_takes_none_of_its_time() {
    let room = room();
    let mut stage = Stage::new(&room, &[(ON_CARD, &example("event_loop.js"))]);
    stage.begin(true);
    stage.wait(450);
    assert_eq!(stage.text().0, counted(0..4));
    stage.pause();
    stage.wait(100_000);
    stage.does(Work::Read { path: Line::of(SCRIPT), from: 0 });
    assert_eq!(stage.found, [Found::Paused { path: Line::of(SCRIPT), hears_back: false }]);
    stage.begin(false);
    stage.wait(1149);
    assert!(room.jobs.front().is_some(), "it is over too early");
    stage.wait(1);
    assert_eq!(stage.found.last(), Some(&Found::Ended { line: 0, has_printed: true }));
    stage.does(Work::Printed { from: END });
    let text = stage.text().0;
    assert_eq!(text.lines().filter(|line| line.starts_with("Counter one:")).count(), 16);
    assert_eq!(text.lines().filter(|line| line.starts_with("Counter two:")).count(), 6);
    assert_eq!(text.lines().position(|line| line == "Hi after 1337 ms"), Some(19));
    assert_eq!(text.lines().last(), Some("Counter one: 15"));
}

/// What both timers of the example print in these rounds.
fn counted(rounds: std::ops::Range<u32>) -> String {
    let lines: Vec<String> =
        rounds.flat_map(|at| [format!("Counter two: {at}"), format!("Counter one: {at}")]).collect();
    lines.join("\n")
}

#[test]
fn the_gui_example_goes_through_its_screens() {
    let room = room();
    let mut stage = Stage::new(&room, &[(ON_CARD, &example("gui.js"))]);
    let open = |stage: &mut Stage, row| {
        stage.act(Act::Before);
        stage.act(Act::Row(row, Press::Tap));
    };
    stage.begin(true);
    assert_eq!(stage.shows(), ("Choose a demo", &Screen::List(ListOf::Rows, 14)));
    assert!(stage.found.contains(&Found::HearsBack));

    stage.act(Act::Row(2, Press::Tap));
    let (title, Screen::Text { starts, clears: true, is_free: true, .. }) = stage.shows() else {
        panic!("no keyboard")
    };
    assert_eq!((title, starts.as_str()), ("Enter your name", "Oxi"));
    stage.typed("Ana", Act::Typed);
    assert_eq!(stage.shows().1, &Screen::Question(["", "Hi Flipper! :)", ""].map(Text::of)));
    assert_eq!(stage.text().0, "Hi Ana! :)");
    stage.act(Act::Answer(Side::Center));
    assert_eq!(stage.shows().0, "Choose a demo");

    // The list of files is another screen, so the script waits for it while it is paused.
    stage.act(Act::Row(5, Press::Tap));
    assert!(stage.found.contains(&Found::Picks { folder: Line::of("/ext"), files: Text::of("*") }));
    stage.pause();
    stage.run.typed = Line::of("/ext/nfc/Office.nfc");
    stage.begin(false);
    stage.act(Act::Picked(true));
    assert_eq!(stage.text().0, "You selected:\n/ext/nfc/Office.nfc");

    open(&mut stage, 3);
    let Screen::Bytes { starts, count: 8 } = stage.shows().1 else { panic!("no bytes") };
    assert_eq!(starts[..8], [0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88]);
    stage.typed("1122334455667799", Act::Typed);
    assert_eq!(stage.text().0, "You typed:\n0x1122334455667799");

    open(&mut stage, 9);
    assert_eq!(stage.shows().1, &Screen::List(ListOf::Menu, 3));
    let small = stage.rows()[0].icon.expect("it has a picture");
    assert_eq!((stage.rows()[2].name.as_str(), small.width, small.height), ("three", 14, 14));

    open(&mut stage, 10);
    assert_eq!(stage.shows(), ("Number input", &Screen::Number { starts: 100, least: 0, most: 200 }));
    stage.act(Act::Number(42));
    assert_eq!(stage.text().0, "You typed 42");

    open(&mut stage, 12);
    stage.run.look = 0;
    stage.act(Act::Value(1, 1));
    let row = stage.rows()[1];
    assert_eq!((row.name.as_str(), row.value.as_str(), row.at, row.values), ("Two", "2.0", 1, 2));

    // The second button is the one down and to the right.
    open(&mut stage, 8);
    assert_eq!(stage.shows().1, &Screen::Panel);
    let first = stage.dots();
    stage.act(Act::Key(Key::Down, Press::Down));
    assert_ne!(first, stage.dots());
    stage.act(Act::Key(Key::Ok, Press::Down));
    assert_eq!(stage.text().0, "You selected #1");

    open(&mut stage, 11);
    assert_eq!((stage.shows().0, stage.text().0.as_str()), ("Hello", "I'm going to be gone\nin 2 seconds"));
    stage.wait(2000);
    assert_eq!(stage.shows().0, "Choose a demo");

    stage.act(Act::Row(6, Press::Tap));
    let first = stage.dots();
    stage.wait(500);
    assert_ne!(first, stage.dots(), "the time goes on");
    stage.act(Act::Key(Key::Right, Press::Down));
    stage.act(Act::Key(Key::Right, Press::Up));
    assert_eq!(stage.shows().0, "Choose a demo");
    stage.act(Act::Before);
    assert_eq!(stage.found.last(), Some(&Found::Ended { line: 0, has_printed: false }));
}

#[test]
fn a_file_that_is_loaded_runs_once_and_its_mistake_says_where_it_is() {
    let main = br#"let a = load(__dirname + "/other.js"); let b = load("other.js");
print(a === b, a.add(2, 3), global.loaded, require("math") === require("@flipperdevices/fz-sdk/math"));
a.fail();"#;
    let other = br#"print("once");
({ add: function(a, b) { return a + b; }, fail: function() {
    require("nothing");
} });"#;
    let (printed, wrong) = outcome(&[(ON_CARD, main), ("apps/Scripts/other.js", other)]);
    assert_eq!(printed, "once\ntrue 5 undefined true");
    let wrong = wrong.expect("there is no such module");
    assert_eq!((wrong.why, wrong.about.as_str()), (Refusal::NoModule.fault(), "nothing"));
    assert_eq!((wrong.at.file.as_str(), wrong.at.line, wrong.line), ("other.js", 3, 3));
}

#[test]
fn what_stops_a_script_says_what_it_is_about() {
    let view = "require(\"event_loop\"); require(\"gui\"); ";
    let cases: [(String, Fault, &str); 14] = [
        ("let a = ;".into(), Fault::Syntax, ";"),
        ("\nprint(b);".into(), Fault::NotDefined, "b"),
        ("die(\"enough\");".into(), Fault::Died, "enough"),
        ("throw new Error(\"no lamp\");".into(), Fault::Thrown, "Error: no lamp"),
        ("const a = 1; a = 2;".into(), Fault::Constant, "a"),
        ("print(a); let a = 1;".into(), Fault::TooEarly, "a"),
        ("with (Math) {}".into(), Fault::Unsupported(Missing::With), "with"),
        ("require(\"spi\");".into(), Refusal::Later.fault(), "spi"),
        // It is caught, but nobody said yes to it.
        ("try { require(\"sub\" + \"ghz\"); } catch (error) {}".into(), Refusal::Unsaid.fault(), "subghz"),
        ("load(\"none.js\");".into(), Refusal::Unopened.fault(), "/ext/apps/Scripts/none.js"),
        (format!("{view}require(\"gui/dialog\").makeWith({{ size: 1 }});"), Refusal::NoProperty.fault(), "size"),
        (format!("{view}require(\"gui/loading\").make().addChild(\"a\");"), Refusal::NoRows.fault(), ""),
        (
            format!("{view}require(\"gui/widget\").makeWith({{}}, [{{ element: \"line\", x1: 1 }}]);"),
            Refusal::MissingProperty.fault(),
            "y1",
        ),
        ("require(\"gui/icon\").getBuiltin(\"none\");".into(), Refusal::NoPicture.fault(), "none"),
    ];
    for (source, why, about) in cases {
        let (_, wrong) = outcome(&[(ON_CARD, source.as_bytes())]);
        let wrong = wrong.expect("it is wrong");
        assert_eq!((wrong.why, wrong.about.as_str()), (why, about), "{source}");
        assert_eq!(wrong.line, 1 + source.matches('\n').count() as u32, "{source}");
        assert_eq!(wrong.is_early, matches!(why, Fault::Syntax | Fault::Unsupported(_)), "{source}");
    }
}

#[test]
fn a_loop_without_an_end_can_be_paused_and_ended() {
    let room = room();
    let mut stage = Stage::new(&room, &[(ON_CARD, b"let n = 0;\nwhile (true) { n++; }")]);
    stage.start(Work::Run(Run { turn: 1, ..stage.run.clone() }));
    for _ in 0..1000 {
        stage.tasks.step();
        stage.look();
    }
    stage.pause();
    // Another one does not begin before that one is over.
    stage.run.path = Line::of("/ext/apps/Scripts/y.js");
    stage.begin(true);
    assert_eq!(stage.found, [Found::Paused { path: Line::of(SCRIPT), hears_back: false }]);
    stage.does(Work::End);
    assert_eq!(stage.found, [Found::Ended { line: 2, has_printed: false }]);
    stage.begin(true);
    assert_eq!(room.ending.take(), Some(Ending::Failed(ProblemCode::NotFound)));
}

#[test]
fn a_script_for_another_version_waits_for_the_person() {
    let source =
        b"checkSdkFeatures([\"baseline\", \"ffi\"]); print(sdkCompatibilityStatus(1, 9)); checkSdkCompatibility(0, 2);";
    let room = room();
    let mut stage = Stage::new(&room, &[(ON_CARD, source)]);
    stage.begin(true);
    assert!(stage.found.contains(&Found::DoesNotFit(Fits::Lacks(Text::of("ffi")))));
    stage.act(Act::Anyway);
    assert!(stage.found.contains(&Found::DoesNotFit(Fits::Older(0, 2))));
    stage.wait(100);
    assert_eq!(stage.text().0, "firmwareTooOld");
    stage.act(Act::Anyway);
    assert_eq!(stage.found.last(), Some(&Found::Ended { line: 0, has_printed: true }));
}

#[test]
fn lines_that_are_typed_have_the_names_of_the_ones_before() {
    let room = room();
    let mut stage = Stage::new(&room, &[]);
    let mut says = |line: &str| {
        assert_eq!(stage.does(Work::Try { line: Line::of(line), count: 0, uses: Uses::default() }), Ending::Done);
        let is_wrong = stage.found.iter().any(|found| matches!(found, Found::Wrong(_)));
        (stage.text().0, is_wrong)
    };
    assert_eq!(says("let a = 20;"), ("20".into(), false));
    assert_eq!(says("print(b)"), ("! ReferenceError: b is not defined".into(), false));
    assert_eq!(says("let b: number = a * 2; b"), ("40".into(), false));
    assert_eq!(says("print(\"a is\", a); a + 1"), ("a is 20\n21".into(), false));
}

#[test]
fn the_card_is_read_a_part_at_a_time() {
    let long: String = (1..=400).map(|line| format!("// line {line}\n")).collect();
    let text = format!("let s = require(\"storage\");\nlet r = require('gui/dialog');\n{long}");
    let room = room();
    let files: [(&str, &[u8]); 6] = [
        (ON_CARD, text.as_bytes()),
        ("apps/Scripts/b.js", b""),
        ("apps/Scripts/types.d.ts", b""),
        ("apps/Scripts/games/c.js", b""),
        ("badusb/assets/d.txt", b""),
        ("badusb/Hello.TXT", b""),
    ];
    let mut stage = Stage::new(&room, &files);
    stage.does(Work::List { folder: Text::default(), last: Text::of(SCRIPT) });
    let entry = |name: &str, sort| Found::Entry { name: Line::of(name), sort };
    assert_eq!(
        stage.found,
        [
            Found::First { path: Line::of(SCRIPT), is_paused: false },
            entry("Hello.TXT", Sort::Types),
            entry("b.js", Sort::Program),
            entry("games", Sort::Folder),
        ]
    );
    let path = Line::of(SCRIPT);
    stage.does(Work::Read { path: path.clone(), from: 0 });
    assert_eq!(stage.found[0], Found::Script(Uses::default().with(Use::Files)));
    // Every part is lines of the file, and one after the other they are all of it.
    let mut at = 0;
    while at < text.len() {
        let (part, from) = stage.text();
        assert_eq!(part, text[from as usize..][..part.len()]);
        let end = from as usize + part.len();
        assert!((from as usize) <= at && end > at && text[..end].ends_with('\n'), "{from} {at}");
        at = end;
        stage.does(Work::Read { path: path.clone(), from: at as u32 });
    }
    stage.does(Work::Find { path: path.clone(), line: 300 });
    let at = text.find("// line 298\n").expect("it is there") as u32;
    assert_eq!(stage.found[0], Found::LineAt(at));
    assert!(stage.text().0.contains("// line 298\n"));

    room.device.card.pull_out();
    assert_eq!(stage.does(Work::Read { path, from: 0 }), Ending::Failed(ProblemCode::NoCard));
}

#[test]
fn a_paused_script_gives_its_memory_to_others_and_goes_on_where_it_was() {
    let source = "let n = 0; let loop = require(\"event_loop\");\nloop.subscribe(loop.timer(\"periodic\", 100), function () { print([1, 2].map((one) => one + n++)); });\nloop.run();";
    let room = room();
    let mut stage = Stage::new(&room, &[(ON_CARD, source.as_bytes())]);
    stage.begin(true);
    stage.wait(250);
    stage.pause();
    room.wants_memory.set(true);
    // Another one takes the place, as far as it is known here.
    stage.does(Work::Paths { folder: Text::default(), from: 0 });
    assert_eq!(room.put_away.take(), Some(Ok(())));
    let Some(Found::Listed(listed)) = stage.found.last() else { panic!("there is no list") };
    assert_eq!((listed.paused.as_str(), listed.paths(), listed.next), (SCRIPT, "/ext/apps/Scripts/x.js\n", 0));
    stage.begin(false);
    stage.wait(200);
    assert_eq!(stage.text().0, "1,3\n3,5\n5,7\n7,9");

    // What is not as it was is no script any more.
    stage.pause();
    room.wants_memory.set(true);
    stage.does(Work::Printed { from: END });
    stage.put(".int/.oxi.script", &[0; 48 * 1024]);
    stage.begin(false);
    assert_eq!(room.ending.take(), Some(Ending::Failed(ProblemCode::Changed)));
    stage.begin(false);
    assert_eq!(room.ending.take(), Some(Ending::Failed(ProblemCode::NotFound)));
}

#[test]
fn a_page_says_what_a_script_does_before_it_runs() {
    let says = |source: &str| {
        let room = room();
        let mut stage = Stage::new(&room, &[(ON_CARD, source.as_bytes())]);
        stage.does(Work::Read { path: Line::of(SCRIPT), from: 0 });
        let Found::Script(uses) = stage.found[0] else { panic!("it is not said") };
        uses
    };
    let all = |uses: &[Use]| uses.iter().fold(Uses::default(), |all, one| all.with(*one));
    let far = " ".repeat(250);
    for (source, uses) in [
        ("let gui = require(\"gui\"); radio.setup();", all(&[])),
        ("import { setup } from 'subghz';\nsetup();", all(&[Use::Radio, Use::Power])),
        ("let radio = require(\"subghz\"); radio.setup();", all(&[Use::Radio, Use::Power])),
        ("let radio = require(\"subghz\"); keys.setup(); radio.setRx();", all(&[Use::Radio])),
        ("require(\"@flipperdevices/fz-sdk/badusb\")", all(&[Use::Typing])),
        (&format!("{far}require(\"blebeacon\")"), all(&[Use::Beacon])),
        ("load(__dirname + \"/a.js\")", all(&[Use::Unsaid])),
        ("require(\"sto\" + \"rage\")", all(&[Use::Unsaid])),
        ("things.require(\"storage\"); prerequire(\"storage\")", all(&[])),
    ] {
        assert_eq!(says(source), uses, "{source}");
    }
}

#[test]
fn a_page_that_did_not_say_enough_says_it_after_that() {
    let room = room();
    let mut stage = Stage::new(&room, &[(ON_CARD, b"require(\"sub\" + \"ghz\");")]);
    let wrong = stage.ends().1.expect("nobody said yes to that");
    assert_eq!(wrong.why, Refusal::Unsaid.fault());
    stage.does(Work::Read { path: Line::of(SCRIPT), from: 0 });
    let uses = Uses::default().with(Use::Unsaid).with(Use::Radio);
    assert_eq!(stage.found[0], Found::Script(uses));
    stage.run.uses = uses;
    assert_eq!(stage.ends().1.expect("there is no radio here yet").why, Refusal::Later.fault());
}

#[test]
fn a_copy_has_the_next_name_and_the_same_in_it() {
    let room = room();
    let text = "// one\n".repeat(300);
    let mut stage = Stage::new(&room, &[(ON_CARD, text.as_bytes())]);
    for name in ["x 2.js", "x 3.js"] {
        stage.does(Work::Copy { path: Line::of(SCRIPT) });
        assert_eq!(stage.found, [Found::Copied(Line::from_format(format_args!("/ext/apps/Scripts/{name}")))]);
        assert_eq!(room.device.card.file(&format!("apps/Scripts/{name}")), Some(text.clone().into_bytes()));
    }
}

#[test]
fn a_program_hears_where_a_file_makes_no_sense_and_nothing_of_it_runs() {
    let room = room();
    let mut stage = Stage::new(&room, &[(ON_CARD, b"print(1);\nlet a: number = 2;")]);
    let check = |stage: &mut Stage| {
        stage.does(Work::Check { path: Line::of(SCRIPT) });
        let Some(Found::Checked(checked)) = stage.found.pop() else { panic!("nothing was said") };
        (checked.is_read, checked.is_paused, checked.line, checked.about.as_str().to_owned())
    };
    assert_eq!(check(&mut stage), (true, false, 2, ": number =".into()));
    stage.put(ON_CARD, b"print(1); delay(1000);");
    assert_eq!(check(&mut stage), (true, false, 0, String::new()));
    stage.does(Work::Printed { from: END });
    assert_eq!(stage.text().0, "");
    stage.begin(true);
    stage.pause();
    assert_eq!(check(&mut stage), (false, true, 0, String::new()));
}

/// One that comes with the device, in this language.
fn shipped<'r>(room: &'r Room, name: &str, language: Language) -> Stage<'r> {
    let path = format!("{}/../../assets/card/apps/Scripts/Examples/{name}", env!("CARGO_MANIFEST_DIR"));
    let on_card = format!("apps/Scripts/Examples/{name}");
    room.language.set(language);
    let mut stage = Stage::new(room, &[(&on_card, &std::fs::read(path).expect("it is there"))]);
    stage.run.path = Line::of(&format!("/ext/{on_card}"));
    stage
}

#[test]
fn the_examples_that_come_with_it_work_in_both_languages() {
    let room = room();
    let mut hello = shipped(&room, "Hello.js", Language::Portuguese);
    let (text, wrong) = hello.ends();
    assert_eq!(wrong, None);
    assert!(text.starts_with("Oi! Eu sou Oxi\n") && text.ends_with("3\n2\n1\nIsso é tudo"), "{text}");

    let mut dice = shipped(&room, "Dice.js", Language::English);
    dice.begin(true);
    assert_eq!((dice.shows().0, dice.text().0.as_str()), ("Dice", "Press OK to throw it"));
    dice.act(Act::Answer(Side::Center));
    let side = dice.text().0;
    assert!(["1", "2", "3", "4", "5", "6"].contains(&side.as_str()), "{side}");
    dice.act(Act::Before);
    assert!(dice.found.contains(&Found::Ended { line: 0, has_printed: false }));

    let mut bill = shipped(&room, "Split the bill.js", Language::Portuguese);
    bill.begin(true);
    assert_eq!(bill.shows().0, "A conta");
    bill.act(Act::Number(100));
    bill.act(Act::Number(3));
    assert_eq!((bill.shows().0, bill.text().0.as_str()), ("Cada um paga", "33.34"));
    bill.act(Act::Answer(Side::Center));

    let mut egg = shipped(&room, "Egg timer.ts", Language::English);
    egg.run.look = 0;
    egg.begin(true);
    assert_eq!(egg.rows().iter().map(|row| row.name.as_str()).collect::<Vec<_>>(), ["Soft", "Creamy", "Hard"]);
    egg.act(Act::Row(0, Press::Tap));
    egg.wait(1000 * 60 * 3 + 10_000);
    assert!(egg.text().0.starts_with("2:"), "{}", egg.text().0);
    egg.wait(1000 * 60 * 3);
    assert_eq!((egg.shows().0, egg.text().0.as_str()), ("It is ready", "0:00"));
    egg.act(Act::Answer(Side::Center));
    assert!(egg.found.contains(&Found::Ended { line: 0, has_printed: false }));
}

#[test]
fn a_command_line_gets_all_that_is_printed_however_slowly_it_reads() {
    let room = room();
    // It is many times what there is memory for.
    let mut stage = Stage::new(&room, &[(ON_CARD, b"for (let a = 0; a < 3000; a++) print('line', a);\nlamp();")]);
    room.console.open();
    stage.begin(true);
    let (mut text, mut last) = (String::new(), Vec::new());
    for _ in 0..200_000 {
        let mut into = [0; 80];
        match room.console.said(&mut into) {
            Some(Say::Text(count)) => text += str::from_utf8(&into[..count]).expect("it is text"),
            Some(Say::LineEnd) => text += "\n",
            Some(Say::Error(count) | Say::Trace(count)) => {
                last.push(String::from_utf8_lossy(&into[..count]).into_owned())
            }
            Some(Say::Done) => panic!("it did not go well"),
            None if last.len() == 2 => break,
            None => stage.wait(5),
        }
    }
    let all: String = (0..3000).map(|at| format!("line {at}\n")).collect();
    assert!(text == all, "{} of {}", text.len(), all.len());
    assert_eq!(last, ["Nothing is called lamp", "at x.js:2"]);
}

/// What the person got from the script, with the time of each.
fn heard(stage: &mut Stage, milliseconds: u64) -> Vec<(u64, Told)> {
    let clock = &stage.room.device.clock;
    let first = clock.time();
    let mut heard = Vec::new();
    // Every time of the scripts here is a multiple of this.
    for _ in 0..=milliseconds / 10 {
        stage.wait(0);
        heard.extend(stage.room.device.person.take().into_iter().map(|said| (clock.time() - first, said)));
        stage.wait(10);
    }
    heard
}

#[test]
fn the_notify_example_is_heard_as_it_was_written() {
    let room = room();
    let mut stage = Stage::new(&room, &[(ON_CARD, &example("notify.js"))]);
    stage.begin(true);
    let blink = Told::Own(Sign::Light { color: [255, 0, 0], milliseconds: 10 });
    let mut wanted = vec![(0, Told::Signal(Signal::Failed)), (1000, Told::Signal(Signal::Done))];
    wanted.extend((0..10).map(|at| (2000 + 500 * at, blink)));
    wanted.push((7000, Told::Quiet));
    assert_eq!(heard(&mut stage, 7000), wanted);
}

#[test]
fn signals_come_one_after_the_other_and_wait_with_the_script() {
    let source = br#"let notify = require("notification");
notify.vibrate(200); notify.tone(440, 300); notify.blink("cyan", "long");
print("asked");
notify.light(true);"#;
    let room = room();
    let mut stage = Stage::new(&room, &[(ON_CARD, source)]);
    stage.begin(true);
    let vibration = Told::Own(Sign::Vibration { milliseconds: 200 });
    assert_eq!(heard(&mut stage, 100), [(0, vibration)]);
    assert_eq!(stage.text().0, "asked", "the script goes on while they are given");
    stage.pause();
    assert_eq!(heard(&mut stage, 1000), [(0, Told::Quiet)]);
    stage.begin(false);
    let rest = heard(&mut stage, 1000);
    let said: Vec<Told> = rest.iter().map(|(_, said)| *said).collect();
    let tone = Told::Own(Sign::Tone { hertz: 440, milliseconds: 300 });
    let light = Told::Own(Sign::Light { color: [0, 255, 255], milliseconds: 100 });
    assert_eq!(said, [tone, light, Told::Own(Sign::Display { is_lit: true }), Told::Quiet]);
    assert_eq!([rest[1].0 - rest[0].0, rest[2].0 - rest[1].0], [300, 100]);
}

#[test]
fn a_question_keeps_to_the_lengths_that_the_script_asked() {
    let view = "require(\"event_loop\"); let gui = require(\"gui\"); let text = require(\"gui/text_input\"); let v = ";
    let asked = |properties: &str| {
        let source = format!(
            "{view}text.makeWith({properties}); gui.viewDispatcher.switchTo(v); require(\"event_loop\").run();"
        );
        let room = room();
        let mut stage = Stage::new(&room, &[(ON_CARD, source.as_bytes())]);
        stage.begin(true);
        match stage.shows().1 {
            Screen::Text { least, most, .. } => (*least, *most),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(asked("{}"), (1, 32));
    assert_eq!(asked("{ minLength: 0, maxLength: 100 }"), (0, 100));
    // The text that is there has to fit, whatever the script said before.
    assert_eq!(asked("{ maxLength: 4, defaultText: \"garage\" }"), (1, 6));

    let refused = |then: &str| outcome(&[(ON_CARD, format!("{view}{then}").as_bytes())]).1.expect("it is wrong");
    let wrong = refused("text.makeWith({ defaultText: \"garage\", maxLength: 4 });");
    assert_eq!((wrong.why, wrong.about.as_str()), (Refusal::ShorterThanText.fault(), "maxLength"));
    let wrong = refused("text.makeWith({ defaultText: \"garage\" }); v.set(\"maxLength\", 4);");
    assert_eq!((wrong.why, wrong.about.as_str()), (Refusal::ShorterThanText.fault(), "maxLength"));
}

#[test]
fn the_buttons_of_a_script_say_how_they_were_used() {
    let source = br#"let loop = require("event_loop"); let gui = require("gui");
let menu = require("gui/button_menu").makeWith({ header: "Remote" }, [
    { type: "common", label: "Power" }, { type: "common", label: "Mute" }, { type: "control", label: "New" },
]);
loop.subscribe(menu.input, function(_, input) { print(input.index, input.type); });
gui.viewDispatcher.switchTo(menu);
loop.run();"#;
    let room = room();
    let mut stage = Stage::new(&room, &[(ON_CARD, source)]);
    stage.run.look = 0;
    stage.begin(true);
    assert_eq!(stage.shows(), ("Remote", &Screen::List(ListOf::Buttons, 3)));
    assert_eq!(stage.rows().iter().map(|row| row.is_apart).collect::<Vec<_>>(), [false, false, true]);
    for (row, press) in [
        (1, Press::Down),
        (1, Press::Hold),
        (1, Press::Up),
        (2, Press::Down),
        (2, Press::Up),
        (2, Press::Down),
        (2, Press::Hold),
        (2, Press::Up),
    ] {
        stage.act(Act::Row(row, press));
    }
    stage.wait(100);
    stage.pause();
    stage.does(Work::Printed { from: END });
    assert_eq!(stage.text().0, "1 press\n1 long\n1 release\n2 short\n2 long");
}

#[test]
fn a_script_can_count_on_what_require_gives_and_on_nothing_else() {
    let source =
        br#"print(doesSdkSupport(["baseline", "gui-widget", "gui-textinput-illegalsymbols", "notification-custom"]));
print(doesSdkSupport(["subghz"]), doesSdkSupport(["storage-virtual"]), doesSdkSupport(["ffi"]));
print(require("@next-flip/fz-sdk-mntm/math") === require("math"));"#;
    assert_eq!(outcome(&[(ON_CARD, source)]), ("true\nfalse true false\ntrue".into(), None));
}

#[test]
fn a_widget_keeps_its_columns_and_ends_a_long_text_with_dots() {
    let source = br#"let gui = require("gui"); let loop = require("event_loop");
gui.viewDispatcher.switchTo(require("gui/widget").makeWith({}, [
    { element: "string", x: 0, y: 0, align: "tl", font: "keyboard", text: "iii 1" },
    { element: "string", x: 0, y: 10, align: "tl", font: "keyboard", text: "WWW 1" },
    { element: "text_box", x: 0, y: 40, w: 60, h: 8, align: "tl", font: "secondary", stripToDots: true,
        text: "It is longer than its box" },
]));
loop.run();"#;
    let room = room();
    let mut stage = Stage::new(&room, &[(ON_CARD, source)]);
    stage.begin(true);
    let dots = stage.dots();
    let row = |y: usize| -> String {
        (0..128).map(|x| if dots[16 * y + x / 8] >> (x % 8) & 1 == 1 { '#' } else { ' ' }).collect()
    };
    // The numbers are the fifth letters of both lines.
    for y in 0..7 {
        assert_eq!(row(y)[24..], row(10 + y)[24..]);
    }
    assert!((40..48).any(|y| row(y).trim_end().ends_with("# # #")));
}
