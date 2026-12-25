// SPDX-License-Identifier: GPL-3.0-only

//! The 125 kHz area from the first key to the file that stays and the blank that is written, with the real worker over a
//! pretend coil. The card, the clock and the SD card are pretend ones, and all else is what runs on the device.

use std::cell::Cell;
use std::task::{Context, Poll, Waker};

use oxiflipper_app::{Job, Needs, News, Runner, Why};
use oxiflipper_area_rfid as rfid;
use oxiflipper_catalog::{Found, System, Work};
use oxiflipper_design::{Key, Turn};
use oxiflipper_ports::{self as ports, Desk, Files, Slot, serve};
use oxiflipper_pretend::{Device as Pretend, Tasks};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_rfid::{Card, Encoder, Protocol};
use oxiflipper_signal::Pulse;
use oxiflipper_storage::Storage;
use oxiflipper_ui::{Ending, Language, Order, Told, Work as _};

mod device;

use device::Device;

/// Stands for the permit of the shell: it is made only where there was one, and nobody outside here can make one.
struct Allowed;

impl ports::Permit for Allowed {}

/// What lives in a `static` of the firmware.
struct Room {
    pretend: Pretend,
    jobs: Runner<Order<Work>, rfid::Found, 2>,
    desks: [Desk; 2],
    is_mounted: Cell<bool>,
    /// How the last job ended: done, or a problem, or dropped.
    ending: Cell<Option<Result<(), ProblemCode>>>,
}

/// The task that has the drivers, one job at a time.
async fn work(room: &Room) {
    loop {
        let (running, Order { work, permit, .. }) = room.jobs.next().await;
        let Work::Rfid(work) = work else { panic!("it is of the 125 kHz area") };
        let (stop, tell) = (running.stop(), running.tell::<rfid::Found>());
        let permit = permit.map(|_| Allowed);
        let mut coil = room.pretend.coil.clone();
        let clock = &room.pretend.clock;
        let ports = rfid::Ports {
            files: Files::new(&room.desks[0]),
            coil: &mut coil,
            clock,
            random: &room.pretend.random,
            permit: permit.as_ref(),
        };
        room.ending.set(running.run(clock, || rfid::work(&work, ports, stop, &tell)).await);
    }
}

/// The job that goes on, and how it stops.
struct Going {
    number: u32,
    why: Why,
    is_told: bool,
}

/// All that is not the shell: the device, the tasks, and the card that is held to the antenna.
struct World {
    room: &'static Room,
    tasks: Tasks<'static>,
    going: Option<Going>,
    jobs: u32,
    /// The card that the test holds to the antenna, and whether it is held only once a write has gone out.
    card: Option<(Encoder, bool)>,
    /// Whether the coil was fed in this turn already.
    fed: bool,
}

impl World {
    fn new() -> Self {
        let room: &'static Room = Box::leak(Box::new(Room {
            pretend: Pretend::new(),
            jobs: Runner::new(),
            desks: [Desk::new(), Desk::new()],
            is_mounted: Cell::new(false),
            ending: Cell::new(None),
        }));
        let mut tasks = Tasks::new();
        tasks.add(async move {
            let mut storage = Storage::new(room.pretend.card.clone());
            serve(&mut storage, &[&room.desks[0], &room.desks[1]], &room.pretend.clock).await
        });
        tasks.add(work(room));
        let mut world = Self { room, tasks, going: None, jobs: 0, card: None, fed: false };
        world.mount();
        world
    }

    /// The card is in the slot.
    fn mount(&mut self) {
        let room = self.room;
        room.is_mounted.set(false);
        self.tasks.add(async move {
            room.is_mounted.set(Slot::new(&room.desks[1]).mount().await.is_ok());
        });
        self.tasks.settle();
        assert!(room.is_mounted.get(), "the card is mounted");
    }

    /// A computer puts a file on the card, and the device mounts it again.
    fn put(&mut self, path: &str, text: &str) {
        self.room.pretend.card.put(path, text.as_bytes());
        self.mount();
    }

    /// The card that is held to the antenna from now on.
    fn hold(&mut self, card: Card, after_write: bool) {
        self.card = Some((card.encoder(), after_write));
    }

    fn begin(&mut self, order: Order<Work>) {
        let number = order.number;
        let effect = order.work.effect();
        let why = if effect > Effect::Listens { Why::LetGo } else { Why::Person };
        self.room.jobs.start(Job { number, effect, needs: Needs::RFID, work: order }).expect("nothing else runs");
        self.going = Some(Going { number, why, is_told: false });
    }

    /// Does all that there is to do now.
    fn run(&mut self, device: &mut Device) {
        self.room.pretend.clock.set_time(device.now.into());
        self.fed = false;
        loop {
            if self.going.is_none() {
                let begin = |_: &Work| {
                    self.jobs += 1;
                    Some(self.jobs)
                };
                let Some(order) = device.shell.order(begin) else { return };
                self.begin(order);
                continue;
            }
            if !self.go_on(device) {
                return;
            }
        }
    }

    /// One turn, and whether anything happened.
    fn go_on(&mut self, device: &mut Device) -> bool {
        let Some(going) = &mut self.going else { return false };
        let number = going.number;
        let has_job = self.room.jobs.front() == Some(number);
        if !device.shell.wants(number) {
            if !has_job {
                device.shell.tell(number, Told::Over(Ending::Stopped));
                self.going = None;
                return true;
            }
            if !std::mem::replace(&mut going.is_told, true) {
                self.room.jobs.stop(number, going.why);
            }
        }
        match self.room.jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready((_, News::Fact(found))) => {
                device.shell.tell(number, Told::Found(Found::Rfid(found)));
            }
            Poll::Ready((_, News::Progress(progress))) => {
                device.shell.tell(number, Told::Progress { done: progress.done, total: progress.total });
            }
            Poll::Ready((_, News::Ended(_))) => {
                let ending = match self.room.ending.take() {
                    Some(Ok(())) => Ending::Done,
                    Some(Err(code)) => Ending::Failed(code),
                    None => Ending::Stopped,
                };
                device.shell.tell(number, Told::Over(ending));
                self.going = None;
            }
            Poll::Pending => {
                self.feed();
                return self.tasks.step();
            }
        }
        true
    }

    /// Holds the card to the antenna once per turn, so the worker reads a steady stream as the clock moves on.
    fn feed(&mut self) {
        if self.fed {
            return;
        }
        let coil = &self.room.pretend.coil;
        let Some((encoder, after_write)) = &mut self.card else { return };
        if !coil.is_energized() || (*after_write && coil.writes().iter().all(|write| write.gaps.is_empty())) {
            return;
        }
        let batch: Vec<Pulse> = encoder.by_ref().take(64).collect();
        coil.present(batch);
        self.fed = true;
    }
}

/// Whoever runs the work: it asks after every key and every tick.
struct Port {
    device: Device,
    world: World,
}

impl Port {
    fn new() -> Self {
        let device = Device::new(System::default(), Turn::Landscape, Language::English);
        Self { device, world: World::new() }
    }

    fn run(&mut self) {
        self.world.run(&mut self.device);
    }

    fn wait(&mut self, milliseconds: u32) {
        self.device.wait_and(milliseconds, &mut |device| self.world.run(device));
    }

    fn press(&mut self, keys: &[Key]) {
        for key in keys {
            self.device.press_for(*key, 50, &mut |device| self.world.run(device));
        }
    }

    fn open(&mut self, screen: &str, path: Option<&str>) {
        self.device.shell.open(screen, path).expect("it opens");
        self.run();
    }

    fn screen(&mut self) -> String {
        self.device.screen()
    }

    /// Gets to the row with these words and presses OK on it.
    fn choose(&mut self, words: &str) {
        let look = self.device.shell.look(0);
        let steps = look.lend(|screen| {
            use oxiflipper_protocol::oxi::ScreenContent;
            let ScreenContent::Rows(rows) = screen.content else { panic!("{} has no rows", screen.name) };
            let at = rows.rows.iter().position(|row| row.is_selected).expect("a row is selected");
            let want = rows
                .rows
                .iter()
                .position(|row| row.text.is_some_and(|text| text.text == words))
                .unwrap_or_else(|| panic!("{words} is not in {:?}", screen.name));
            want.abs_diff(at)
        });
        (0..steps).for_each(|_| self.press(&[Key::Down]));
        self.press(&[Key::Ok]);
    }

    fn file(&self, path: &str) -> Option<String> {
        self.world.room.pretend.card.file(path).map(|bytes| String::from_utf8(bytes).expect("it is text"))
    }
}

fn a_card() -> Card {
    Card::new(Protocol::Em4100, &[0x12, 0x34, 0x56, 0x78, 0x9A]).expect("a valid EM4100")
}

#[test]
fn a_card_is_read_from_the_coil_and_saved_to_a_file() {
    let mut port = Port::new();
    port.world.hold(a_card(), false);
    // The first screen of the area listens for a card.
    port.open("rfid.read", None);
    // The field settles and the card is read.
    port.wait(4000);
    // What was read, its name, and then saved.
    port.press(&[Key::Ok]);
    port.wait(500);
    port.press(&[Key::Ok]);
    // The card is on the SD card, and the screen says so before it goes back to the card.
    port.wait(800);
    assert_eq!(port.screen(), "rfid.saved", "{}", port.screen());
    port.wait(1500);
    let file = port.file("lfrfid/Office.rfid").expect("the card is on the SD card");
    assert!(file.contains("Key type: EM4100"), "{file}");
    assert!(file.contains("Data: 12 34 56 78 9A"), "{file}");
}

#[test]
fn a_saved_card_is_copied_to_a_blank_and_read_back() {
    let mut port = Port::new();
    port.world
        .put("lfrfid/Source.rfid", "Filetype: Flipper RFID key\nVersion: 1\nKey type: EM4100\nData: 12 34 56 78 9A\n");
    // The blank answers only once a write has gone out to it.
    port.world.hold(a_card(), true);
    // Open the saved card.
    port.open("", Some("/ext/lfrfid/Source.rfid"));
    port.wait(1000);
    // Its facts, then its menu, then the copy.
    port.press(&[Key::Down]);
    port.wait(500);
    port.press(&[Key::Ok]);
    port.wait(500);
    port.choose("Copy");
    port.wait(500);
    // Start the copy, and let it write a blank and read it back.
    port.press(&[Key::Ok]);
    port.wait(8000);
    let writes = port.world.room.pretend.coil.writes();
    let image = a_card().t5577().expect("a reader hears it");
    let gaps: Vec<Pulse> = image.write(None, None).expect("it fits").collect();
    assert!(writes.iter().any(|write| write.gaps == gaps), "a T5577 write went out: {writes:?}");
    assert!(port.screen().starts_with("rfid.copy"), "{}", port.screen());
}

impl Port {
    /// Whether a file is on the SD card, by its path under the folder of the area. Works for the binary `.raw` files too.
    fn has(&self, path: &str) -> bool {
        self.world.room.pretend.card.file(path).is_some()
    }

    /// Starts a recording of the card that is held: to the recordings list, the Record row, then start.
    fn start_recording(&mut self) {
        self.world.hold(a_card(), false);
        self.open("rfid.recordings", None);
        self.wait(500);
        // The first row of the list makes a new recording, and then OK starts it.
        self.press(&[Key::Ok]);
        self.wait(200);
        self.press(&[Key::Ok]);
    }
}

#[test]
fn a_recording_is_made_in_both_halves_and_kept() {
    let mut port = Port::new();
    port.start_recording();
    // Both halves, five seconds each after the field settles.
    port.wait(13000);
    assert!(port.has("lfrfid/Record 1.ask.raw"), "the first half is on the card");
    assert!(port.has("lfrfid/Record 1.psk.raw"), "the second half is on the card");
    assert_ne!(port.screen(), "rfid.not.recorded", "it did not fail");
}

#[test]
fn a_recording_stopped_in_the_second_half_keeps_nothing() {
    let mut port = Port::new();
    port.start_recording();
    // Far enough that the first half is whole and the second one is under way.
    port.wait(7000);
    assert!(port.has("lfrfid/Record 1.ask.raw"), "the first half was written");
    // Back stops it, and nothing half done is kept.
    port.press(&[Key::Back]);
    port.wait(1500);
    assert!(!port.has("lfrfid/Record 1.ask.raw"), "the first half is taken away");
    assert!(!port.has("lfrfid/Record 1.psk.raw"), "the second half is taken away");
    assert_eq!(port.screen(), "rfid.record.ready", "it goes back to the ready screen: {}", port.screen());
}
