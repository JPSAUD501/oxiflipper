// SPDX-License-Identifier: GPL-3.0-only

//! A pretend device with a card and the engine, and what the area would hear of a script.

use std::cell::{Cell, RefCell, RefMut};
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use oxiflipper_app::{Job, Needs, News, Runner, Running, Why};
use oxiflipper_area_scripts::engine::{AtHand, Console, Drivers, Engine, Lent, PATHS, Ports, Standing};
use oxiflipper_area_scripts::{
    Act, END, Found, ListRow, LooksPorts, Made as Screen, Run, Said, Uses, Work, Wrong, look,
};
use oxiflipper_design::Line;
use oxiflipper_ports::codes::Cipher;
use oxiflipper_ports::{Desk, Files, Here, ImageSlot, Limits, Permit, Slot, Stand, serve};
use oxiflipper_pretend::{Device, Tasks, standing};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_script_library::code;
use oxiflipper_storage::Storage;
use oxiflipper_ui::{Ending, Language, Work as _};

pub struct Room {
    pub device: Device,
    pub jobs: Runner<Work, Found, 2>,
    pub desks: [Desk; 2],
    pub images: ImageSlot<'static>,
    /// How the last job ended.
    pub ending: Cell<Option<Ending>>,
    pub language: Cell<Language>,
    /// Something else needs the memory of a script that is paused, and how that went.
    pub wants_memory: Cell<bool>,
    pub put_away: Cell<Option<Result<(), ProblemCode>>>,
    pub console: Console,
    /// Whether the person said yes to what the page of the script says.
    pub has_yes: Cell<bool>,
}

/// What the engine asks by itself: chance, and a clock that stands still.
static CHIP: oxiflipper_script::Device =
    oxiflipper_script::Device { random: || 4, now: || Some(1_798_292_730_007), ahead: |_| 0 };

struct Yes;

impl Permit for Yes {}

/// Leaves each block as it is, because the key of the chip is only in the chip.
struct NoKeys;

impl Cipher for NoKeys {
    fn decrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        block
    }

    fn encrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        block
    }
}

/// What the engine has on the device only for some scripts.
fn lent<T: Default>() -> Option<RefMut<'static, T>> {
    Some(Box::leak(Box::<RefCell<T>>::default()).borrow_mut())
}

/// The task of the device that has the scripts.
async fn works(room: &'static Room) {
    let machine = AtHand::<{ 48 * 1024 }, { 16 * 1024 }>::new(|part| code(part.file()), |_| 10 * 1024);
    let mut engine = Engine::new(machine, &CHIP);
    engine.lend(Lent { stored: lent(), wired: lent(), typing: lent() });
    let kept = Rc::new(RefCell::new((engine, oxiflipper_subghz::Engine::default(), Standing::default())));
    loop {
        let (running, work) = room.jobs.next().await;
        let (running, kept) = (Rc::new(running), kept.clone());
        let job = running.clone();
        let does = || standing(move |here| does(room, &mut kept.borrow_mut(), &job, work, here));
        room.ending.set(running.run(&room.device.clock, does).await);
    }
}

type Kept = (Engine<AtHand<{ 48 * 1024 }, { 16 * 1024 }>>, oxiflipper_subghz::Engine, Standing);

fn does(room: &Room, kept: &mut Kept, job: &Running<'_, Work, Found, 2>, work: Work, here: &dyn Here) -> Ending {
    let (engine, codes, standing) = kept;
    let Device { clock, battery, random, person, header, .. } = &room.device;
    let (mut pins, mut serial, mut wires) = (header.pins.clone(), header.ear.clone(), header.wires.clone());
    let (mut keyboard, mut disk) = (room.device.keyboard.clone(), room.device.disk.clone());
    let (mut radio, here) = (room.device.radio.clone(), Stand::new(here, job.stop()));
    let mut ports = Ports {
        files: Files::new(&room.desks[0]),
        images: Some(&room.images),
        clock,
        paths: PATHS,
        battery,
        random,
        person,
        name: "Oxi",
        language: room.language.get(),
        console: Some(&room.console),
        standing,
        here,
        drivers: Drivers {
            permit: room.has_yes.get().then_some(&Yes as &dyn Permit),
            pins: Some(&mut pins),
            serial: Some(&mut serial),
            wires: Some(&mut wires),
            keyboard: Some(&mut keyboard),
            beacons: Some(&room.device.beacons),
            disk: Some(&mut disk),
            radio: Some(&mut radio),
            cipher: Some(&mut NoKeys),
            codes: Some(codes),
            limits: Limits::Region,
        },
    };
    if room.wants_memory.take() {
        room.put_away.set(Some(engine.put_away(ports.files.at(here))));
        assert!(room.put_away.get() != Some(Ok(())) || !engine.holds());
    }
    if work.looks() {
        let ports = LooksPorts { files: Files::new(&room.desks[0]), here, standing: ports.standing };
        let ending = look(&work, ports, &job.tell());
        if !work.runs() || ending != Ending::Done {
            return ending;
        }
    }
    ports.standing.begins(&work);
    let changes = job.changes();
    engine.work(&work, &mut ports, &|| changes.take(), &job.tell())
}

/// The area as far as the engine knows it: what it asks for, and all that it was told of the last work.
pub struct Stage {
    pub room: &'static Room,
    pub tasks: Tasks<'static>,
    pub number: u32,
    pub run: Run,
    pub found: Vec<Found>,
}

pub const SCRIPT: &str = "/ext/apps/Scripts/x.js";

impl Stage {
    pub fn new(room: &'static Room, files: &[(&str, &[u8])]) -> Self {
        for (path, bytes) in files {
            room.device.card.put(path, bytes);
        }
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
    pub fn put(&mut self, path: &str, bytes: &[u8]) {
        let room = self.room;
        room.device.card.put(path, bytes);
        self.tasks.add(async { Slot::new(&room.desks[1]).mount().await.expect("it is a card") });
        self.tasks.settle();
    }

    pub fn start(&mut self, work: Work) {
        self.number += 1;
        self.found.clear();
        let job = Job { number: self.number, effect: work.effect(), needs: Needs::NOTHING, work };
        self.room.jobs.start(job).expect("nothing else runs");
    }

    /// Takes what was told, and says whether there was something.
    pub fn look(&mut self) -> bool {
        let before = self.found.len();
        while let Poll::Ready((_, news)) = self.room.jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
            if let News::Fact(fact) = news {
                self.found.push(fact);
            }
        }
        self.found.len() > before
    }

    pub fn wait(&mut self, milliseconds: u64) {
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
    pub fn does(&mut self, work: Work) -> Ending {
        self.start(work);
        self.wait(60_000);
        assert!(self.room.jobs.front().is_none(), "it never ends");
        self.room.ending.take().expect("it ended")
    }

    /// Begins the script, or goes on with it.
    pub fn begin(&mut self, is_new: bool) {
        self.run = Run { turn: self.run.turn + 1, is_new, said: Said::default(), ..self.run.clone() };
        self.start(Work::Run(self.run.clone()));
        self.wait(0);
    }

    /// The person did something on the screen of the script.
    pub fn act(&mut self, act: Act) {
        self.run.said.push(act);
        self.found.clear();
        assert!(self.room.jobs.change(self.number, Work::Run(self.run.clone())));
        // So often another screen is told.
        self.wait(50);
    }

    pub fn typed(&mut self, text: &str, act: Act) {
        self.run.typed = Line::of(text);
        self.act(act);
    }

    pub fn pause(&mut self) {
        self.room.jobs.stop(self.number, Why::Person);
        self.wait(0);
        assert_eq!(self.room.ending.take(), Some(Ending::Stopped));
    }

    /// The last screen that was told.
    #[track_caller]
    pub fn shows(&self) -> (&str, &Screen) {
        let shows = self.found.iter().rev().find_map(|found| match found {
            Found::Shows(shows) => Some((shows.title.as_str(), &shows.what)),
            _ => None,
        });
        shows.unwrap_or_else(|| panic!("there is no other screen in {:?}", self.found))
    }

    /// The last text that came whole, and where it begins.
    #[track_caller]
    pub fn text(&self) -> (String, u32) {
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

    pub fn rows(&self) -> Vec<&ListRow> {
        self.found
            .iter()
            .filter_map(|found| match found {
                Found::Row(_, row) => Some(row),
                _ => None,
            })
            .collect()
    }

    pub fn dots(&self) -> Vec<u8> {
        let dots = self.found.iter().filter_map(|found| match found {
            Found::Dots(_, dots) => Some(dots),
            _ => None,
        });
        dots.flatten().copied().collect()
    }

    /// Runs a script to its end, and gives what it printed and how it ended.
    pub fn ends(&mut self) -> (String, Option<Wrong>) {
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

/// One for each test, which has it for as long as it runs.
pub fn room() -> &'static Room {
    Box::leak(Box::new(Room {
        device: Device::new(),
        jobs: Runner::new(),
        desks: [Desk::new(), Desk::new()],
        images: ImageSlot::new(),
        ending: Cell::new(None),
        language: Cell::new(Language::English),
        wants_memory: Cell::new(false),
        put_away: Cell::new(None),
        console: Console::default(),
        has_yes: Cell::new(true),
    }))
}

pub fn example(name: &str) -> Vec<u8> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../crates/script/tests/scripts/modules");
    std::fs::read(format!("{folder}/{name}")).expect("the example is there")
}

/// Runs one script.
pub fn outcome(files: &[(&str, &[u8])]) -> (String, Option<Wrong>) {
    Stage::new(room(), files).ends()
}
