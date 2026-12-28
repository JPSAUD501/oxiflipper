// SPDX-License-Identifier: GPL-3.0-only

//! A disk image that goes to the computer, from the key to the blocks of the card. The one that lends it goes on beside
//! what the person does next, as on the device: with a job in front and another one beside it, over the same card.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use oxiflipper_app::{Job, Needs, News, Runner, Why};
use oxiflipper_area_files::{Found as Fact, Lends, Work as Do, Worker};
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{Key, Turn};
use oxiflipper_ports::{Desk, ImageSlot, Slot, disk::End, serve};
use oxiflipper_pretend::{Device as Hardware, Files, Tasks};
use oxiflipper_protocol::oxi::{DiskLend, DiskLendResultState, JobFound, ProblemCode, Request, ScreenContent};
use oxiflipper_storage::Storage;
use oxiflipper_ui::{App as _, Ending, Language, Order, Place, Told, Work as _};

use crate::device;

use device::{Device, Held, System};

/// Whoever does a job: the one in front, or the one beside it.
#[derive(Default)]
struct Seat {
    desk: Desk,
    /// What to do and with the code of which part. Only the one in front works for a screen that has something to keep.
    runner: Runner<(Order<Work>, u8, Option<Held>), Fact, 4>,
    back: Cell<Option<(Place, Held)>>,
    ending: Cell<Option<Ending>>,
    heard: RefCell<Vec<(u32, Told<Fact>)>>,
}

impl Seat {
    async fn work(&self, hardware: &Hardware) {
        // Without a card the work says so itself.
        let _ = Slot::new(&self.desk).mount().await;
        let (images, disk) = (ImageSlot::new(), RefCell::new(hardware.disk.clone()));
        loop {
            let (running, (order, part, mut held)) = self.runner.next().await;
            let Work::Files(work) = &order.work else { panic!("nothing else has any work") };
            let (tell, clock) = (running.tell(), &hardware.clock);
            let (stop, tell, disk) = (running.stop(), &tell, &disk);
            let worker = Worker { card: &self.desk, images: &images, clock, stop, tell };
            let lends = Lends { clock, stop, tell, disk };
            let permit = order.permit.as_ref();
            let ending = match (&mut held, part) {
                (None, _) => running.run(clock, || lends.run(work, permit)).await,
                (Some(_), _) if matches!(work, Do::Lend { .. }) => running.run(clock, || lends.run(work, permit)).await,
                (Some(Held::Files(held)), 0) => running.run(clock, || worker.look(work, held)).await,
                (Some(Held::Files(held)), 1) => running.run(clock, || worker.run_errand(work, held, permit)).await,
                (Some(Held::Files(_)), _) => running.run(clock, || worker.run_job(work, permit)).await,
                (Some(_), _) => panic!("the screen is of the files"),
            };
            self.back.set(held.map(|held| (order.place, held)));
            self.ending.set(Some(ending.unwrap_or(Ending::Stopped)));
        }
    }

    async fn listen(&self) {
        loop {
            let (number, news) = self.runner.news().await;
            let told = match news {
                News::Fact(found) => Told::Found(found),
                News::Progress(at) => Told::Progress { done: at.done, total: at.total },
                News::Ended(_) => Told::Over(self.ending.take().unwrap_or(Ending::Stopped)),
            };
            self.heard.borrow_mut().push((number, told));
        }
    }
}

struct World {
    hardware: Hardware,
    front: Rc<Seat>,
    beside: Rc<Seat>,
    tasks: Tasks<'static>,
    jobs: u32,
}

impl World {
    fn new(hardware: Hardware) -> Self {
        let files: Files = Rc::new(RefCell::new(Storage::new(hardware.card.clone())));
        hardware.disk.set_files(&files);
        let [front, beside] = [Rc::new(Seat::default()), Rc::new(Seat::default())];
        let mut tasks = Tasks::new();
        let (desks, clock) = ([front.clone(), beside.clone()], hardware.clock.clone());
        tasks.add(async move {
            serve(async || files.borrow_mut(), &[&desks[0].desk, &desks[1].desk], Box::leak(Box::default()), &clock)
                .await;
        });
        for seat in [&front, &beside] {
            let (works, listens, hardware) = (seat.clone(), seat.clone(), hardware.clone());
            tasks.add(async move { works.work(&hardware).await });
            tasks.add(async move { listens.listen().await });
        }
        Self { hardware, front, beside, tasks, jobs: 0 }
    }

    /// What the device does between two looks at its keys.
    fn run(&mut self, device: &mut Device) {
        let clock = &self.hardware.clock;
        self.tasks.run_for(clock, u64::from(device.now).saturating_sub(clock.time()));
        loop {
            let mut is_quiet = true;
            for seat in [&self.front, &self.beside] {
                for (number, told) in seat.heard.take() {
                    is_quiet = false;
                    if let Told::Over(_) = told
                        && let Some((place, held)) = seat.back.take()
                    {
                        device.shell.give_back(place, held);
                    }
                    device.shell.tell(number, told.of(|found| Some(Found::Files(found))).expect("it is of the files"));
                }
                if let Some(number) = seat.runner.front()
                    && !device.shell.wants(number)
                {
                    seat.runner.stop(number, Why::Person);
                }
            }
            let next = self.jobs + 1;
            let number = |seat: &Seat| seat.runner.front().is_none().then_some(next);
            if let Some(order) = device.order(|_| number(&self.front)) {
                (self.jobs, is_quiet) = (next, false);
                start(&self.front, order, device);
            } else if let Some(order) = device.order_beside(|_, _| number(&self.beside)) {
                (self.jobs, is_quiet) = (next, false);
                start(&self.beside, order, device);
            }
            self.tasks.settle();
            if is_quiet {
                return;
            }
        }
    }
}

fn start(seat: &Seat, order: Order<Work>, device: &mut Device) {
    let (number, effect) = (order.number, order.work.effect());
    let held = order.beside.is_none().then(|| device.shell.lend(order.place).expect("nobody else has it"));
    let job = Job { number, effect, needs: Needs::NOTHING, work: (order, device.part, held) };
    assert!(seat.runner.start(job).is_ok(), "nothing goes on there");
}

struct Port {
    device: Device,
    world: World,
}

/// 64 blocks, each with a number of its own.
fn image() -> Vec<u8> {
    (0..64_u8).flat_map(|block| [block; 512]).collect()
}

impl Port {
    fn new(files: &[(&str, &[u8])]) -> Self {
        let hardware = Hardware::new();
        files.iter().for_each(|(path, bytes)| hardware.card.put(path, bytes));
        let device = Device::new(System::default(), Turn::Landscape, Language::English);
        let mut port = Self { device, world: World::new(hardware) };
        port.device.shell.favorites.fill(std::iter::empty());
        port.device.shell.open("files", None).expect("it is there");
        port.wait(500);
        port
    }

    /// The person is on the row that gives this image to the computer.
    fn at_the_row(bytes: &[u8]) -> Self {
        let mut port = Self::new(&[("disks/Pen.img", bytes)]);
        ["disks", "Pen.img"].into_iter().for_each(|row| port.choose(row));
        port.go_to("To the PC");
        port
    }

    /// The computer has it.
    fn lent() -> Self {
        let mut port = Self::at_the_row(&image());
        port.press(Key::Ok);
        assert!(port.sees("On the computer"));
        port
    }

    fn wait(&mut self, milliseconds: u32) {
        self.device.wait_and(milliseconds, &mut |device| self.world.run(device));
    }

    fn press(&mut self, key: Key) {
        self.device.press_for(key, 50, &mut |device| self.world.run(device));
        // What changes something waits until there was time to read it.
        self.wait(500);
    }

    fn go_to(&mut self, words: &str) {
        let first = self.device.selected();
        while self.device.selected() != words {
            self.press(Key::Down);
            assert_ne!(self.device.selected(), first, "there is no {words}");
        }
    }

    fn choose(&mut self, words: &str) {
        self.go_to(words);
        self.press(Key::Ok);
    }

    /// Whether the screen that is on says this.
    fn sees(&mut self, words: &str) -> bool {
        self.device.shell.look(0).lend(|screen| format!("{:?}", screen.content)).contains(words)
    }

    fn file(&self) -> Vec<u8> {
        self.world.hardware.card.file("disks/Pen.img").expect("it is there")
    }

    fn is_lent(&self) -> bool {
        self.world.hardware.disk.lent().is_some()
    }
}

#[test]
fn an_image_goes_to_the_computer_with_ok_and_comes_back_with_what_was_written() {
    let mut port = Port::at_the_row(&image());
    assert!(!port.is_lent(), "nobody pressed OK there yet");
    port.press(Key::Ok);
    assert!(port.sees("On the computer"));
    assert_eq!(port.world.hardware.disk.lent(), Some(("disks/Pen.img".to_owned(), false)));

    // It goes on while the person is somewhere else, and nobody else gets the file.
    port.press(Key::Ok);
    port.choose("Delete");
    port.choose("To trash");
    port.wait(2000);
    assert_eq!(port.device.screen(), "sdcard.in-use");
    assert_eq!(port.file(), image());
    port.press(Key::Back);
    port.world.hardware.disk.write(512, &[0xA5; 512]).expect("the computer writes there");
    port.wait(5000);

    port.device.shell.open("files", None).expect("it is there");
    port.wait(500);
    ["disks", "Pen.img"].into_iter().for_each(|row| port.choose(row));
    port.choose("To the PC");
    port.press(Key::Back);
    port.wait(500);
    assert!(!port.is_lent());
    assert_eq!(port.device.screen(), "files.item");
    let mut written = image();
    written[512..1024].fill(0xA5);
    assert_eq!(port.file(), written);
    port.choose("Delete");
    port.choose("To trash");
    assert!(port.world.hardware.card.names("disks").is_empty(), "it is everybody's again");
}

#[test]
fn back_waits_for_the_file_and_says_what_may_be_missing() {
    let mut port = Port::lent();
    let disk = port.world.hardware.disk.clone();
    disk.write(0, &[1; 512]).expect("the computer writes there");
    port.wait(500);
    disk.set_writing(true);
    port.press(Key::Back);
    assert!(port.sees("Ending"));
    disk.set_writing(false);
    port.wait(300);
    assert!(port.sees("The computer was still writing"));
    // A key that comes with the news is for what was there before.
    port.wait(1000);
    port.press(Key::Back);
    assert_eq!(port.device.screen(), "files.item");
}

#[test]
fn the_person_hears_how_it_ended_wherever_they_are() {
    /// What ends it, what its screen says then, and what a notice says to who is somewhere else.
    type Ends = (fn(&Hardware), &'static str, &'static str);
    let ends: [Ends; 3] = [
        (|hardware| hardware.disk.end(End::Ejected), "All is saved", ""),
        (|hardware| hardware.disk.set_cable(false), "The cable came out", "The cable came out"),
        (
            |hardware| hardware.disk.set_user(Some("Keyboard")),
            "Something else uses the cable",
            "Something else uses the cable",
        ),
    ];
    for (ends, there, elsewhere) in ends {
        let mut port = Port::lent();
        ends(&port.world.hardware);
        port.wait(500);
        assert!(port.sees(there), "{there}");

        let mut port = Port::lent();
        [Key::Ok, Key::Back].into_iter().for_each(|key| port.press(key));
        ends(&port.world.hardware);
        port.wait(500);
        let is_notice = port.device.screen() == "files.lent-over";
        assert_eq!(is_notice, !elsewhere.is_empty(), "{there}");
        assert!(!is_notice || port.sees(elsewhere), "{elsewhere}");
        assert!(!port.is_lent());
    }
}

#[test]
fn what_is_no_disk_says_so() {
    let mut port = Port::at_the_row(b"a note");
    port.press(Key::Ok);
    assert!(port.sees("This file is not a disk"));
    port.press(Key::Back);
    assert_eq!(port.device.screen(), "files.item");
}

#[test]
fn a_new_disk_can_go_to_the_computer_at_once() {
    let mut port = Port::new(&[("disks/Pen.img", &image())]);
    port.choose("disks");
    port.choose("More");
    port.choose("New disk");
    port.choose("1 MB");
    // From the first letter of the keyboard to the last of the commands beside it.
    [Key::Left, Key::Down, Key::Down, Key::Down, Key::Down, Key::Ok].into_iter().for_each(|key| port.press(key));
    port.wait(2000);
    assert_eq!(port.device.screen(), "files.item");
    port.choose("To the PC");
    let disk = port.world.hardware.disk.lent();
    let (path, is_read_only) = disk.expect("it is lent");
    assert!(!is_read_only && path != "disks/Pen.img", "{path}");
    assert_eq!(port.world.hardware.card.file(&path).map(|file| file.len()), Some(1 << 20));
}

#[test]
fn a_program_never_takes_the_cable() {
    let mut port = Port::new(&[("disks/Pen.img", &image())]);
    let request = Request::DiskLend(DiskLend { path: "/ext/disks/Pen.img", read_only: true });
    let mut lend = |user: Option<&str>| {
        port.world.hardware.disk.set_user(user);
        port.world.jobs += 1;
        let order = port.device.ask(port.world.jobs, &request, None).expect("nothing is lent");
        start(&port.world.front, order, &mut port.device);
        port.wait(500);
        let JobFound::DiskLend(found) = port.device.shell.app().found() else { panic!("it says how it is") };
        (found.state, found.user.to_owned(), port.world.hardware.disk.lent())
    };
    assert_eq!(lend(Some("Agent")), (DiskLendResultState::Taken, "Agent".to_owned(), None));
    let file = Some(("disks/Pen.img".to_owned(), true));
    assert_eq!(lend(None), (DiskLendResultState::Lent, String::new(), file));
    assert_eq!(port.device.ask(99, &request, None).err(), Some(ProblemCode::Busy));
    // Back stops a program.
    port.press(Key::Back);
    assert!(!port.is_lent());
    let is_there = port.device.shell.look(0).lend(|screen| matches!(screen.content, ScreenContent::Rows(_)));
    assert!(is_there || port.sees("Stopped"));
}
