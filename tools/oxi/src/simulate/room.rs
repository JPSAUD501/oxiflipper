// SPDX-License-Identifier: GPL-3.0-only

//! Whoever does the jobs of the simulated device. Each work is done by what does it on a real one, and only the parts
//! under it are pretend ones.

use std::cell::{Cell, RefCell};

use oxiflipper_app::Tell;
use oxiflipper_archive::WINDOW;
use oxiflipper_area_diagnostics as diagnostics;
use oxiflipper_area_files as files;
use oxiflipper_area_find as find;
use oxiflipper_area_home::{self as home, mine};
use oxiflipper_area_login as login;
use oxiflipper_area_mods as mods;
use oxiflipper_catalog::{Areas, Found, Work};
use oxiflipper_foreman::{Foreman, Side, Spot};
use oxiflipper_ports::{
    Asking, Charge, Clock, Desk, Files, ImageSlot, Stop,
    bench::{Inside as _, Power},
    serve,
};
use oxiflipper_pretend::{Card, Device, Disk, Heap, KeyChip, Mods, Tasks, run};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_services::calendar;
use oxiflipper_storage::{Stamp, Storage};
use oxiflipper_u2f::Hid;
use oxiflipper_ui::{Ending, Order, Permit, Told};
use oxiflipper_update::{Extraction, Workspace};
use tokio::sync::Mutex;

/// How many facts of a job wait until somebody looks.
const FACTS: usize = 8;
const SIDES: usize = Side::ALL.len();
/// How often a screen that watches the finder tag looks at it, in milliseconds.
const LOOKS: u64 = 200;
/// From 1970, where the files count from, to 2000, where the clock does.
const SINCE_1970: u32 = 946_684_800;

pub type System = oxiflipper_catalog::System<Heap>;
pub type Held = oxiflipper_catalog::Held<Heap>;
pub type Jobs = Foreman<Areas, Heap, FACTS, SIDES>;
type Running<'f> = oxiflipper_foreman::Running<'f, Areas, Heap, FACTS>;
pub type Desks = [Desk; 3];

/// The desk of each one who uses the files, by its place.
const FRONT: usize = 0;
pub const KEEPER: usize = 1;
const SHELL: usize = 2;

/// What the device is made of. It is there while the device is off, too.
pub struct Body {
    pub parts: Device,
    pub mods: Mods,
    /// The number of its chip. A program keeps the secret of a pairing by that.
    pub chip: String,
    key_chip: RefCell<KeyChip>,
    /// When its clock was at 0, in seconds since 2000.
    began: Cell<u32>,
    /// When a file changed for the last time, in seconds since 1970.
    changed: Cell<u32>,
}

impl Body {
    /// With what a person could have saved. All of it is made up. It is on the cable of a computer.
    pub fn new(chip: String) -> Self {
        let parts = Device::new();
        let remote = "Filetype: IR signals file\nVersion: 1\n#\nname: Power\ntype: parsed\nprotocol: NEC\n\
                      address: 04 00 00 00\ncommand: 08 00 00 00\n";
        parts.card.put("infrared/Television.ir", remote.as_bytes());
        run(async {
            let mut storage = Storage::new(parts.card.clone());
            storage.mount().await?;
            for folder in [".int", "nfc", "subghz"] {
                storage.make_folder(folder).await?;
            }
            storage.unmount().await
        })
        .expect("a new card has room");
        parts.cable.plug_in();
        let mods = Mods::new(parts.card.clone());
        for (folder, name) in [("Games", "Pebbles"), ("Games", "Four in a row"), ("Tools", "Counter")] {
            mods.put(folder, name);
        }
        // Each run begins on the first of December of 2026, a Tuesday, at 12:00.
        let noon = Stamp { year: 2026, month: 12, day: 1, hour: 12, minute: 0, second: 0 };
        let began = calendar::seconds(noon).expect("there is such a day");
        let key_chip = RefCell::new(KeyChip { own: None, ..KeyChip::default() });
        let body = Self { parts, mods, chip, key_chip, began: Cell::new(began), changed: Cell::new(0) };
        body.parts.clock.set_date(body.date());
        body.parts.battery.set(Charge { percent: Some(body.power().percent), is_charging: false });
        body
    }

    pub fn power(&self) -> Power {
        self.parts.bench.power().expect("a pretend chip always answers")
    }

    pub fn date(&self) -> Stamp {
        calendar::at(self.began.get() + self.seconds())
    }

    /// `date` is one that there is.
    pub fn set_date(&self, date: Stamp) {
        if let Some(now) = calendar::seconds(date) {
            self.began.set(now.saturating_sub(self.seconds()));
            self.parts.clock.set_date(self.date());
        }
    }

    fn seconds(&self) -> u32 {
        (self.parts.clock.time() / 1_000) as u32
    }

    /// A file is not what it was. No two of these are at the same time.
    pub fn files_changed(&self) {
        let now = SINCE_1970 + self.began.get() + self.seconds();
        self.changed.set(now.max(self.changed.get() + 1));
    }

    pub fn files_changed_at(&self) -> u32 {
        self.changed.get()
    }
}

/// What there is from one start to the next.
pub struct Room<'b> {
    pub body: &'b Body,
    pub desks: &'b Desks,
    pub storage: Mutex<Storage<Card>>,
    /// Of the finder tag.
    pub keeper: Mutex<find::Keeper<'b>>,
    /// The file that has the finder tag which was there before the last one.
    pub replaced: RefCell<String>,
    pub jobs: Jobs,
    /// Which part of its area has the code of the job in front.
    pub part: Cell<u8>,
    /// The finder tag did something, so it has to be looked after.
    pub has_moved: Cell<bool>,
    /// The archive that a program lets the device take apart.
    pub unpacking: Mutex<Option<(Extraction, Box<Workspace>)>>,
    /// For what is in a disk image.
    images: ImageSlot<'static>,
    disk: RefCell<Disk>,
    /// Of the key to log in with.
    pub asking: Asking,
    /// The program that asked for something last.
    pub who: RefCell<String>,
}

/// What the worker in front keeps from one work to the next.
struct Own {
    /// Where a packed archive comes out.
    window: Box<[u8; WINDOW]>,
    hid: Box<Hid>,
}

impl<'b> Room<'b> {
    pub fn new(body: &'b Body, desks: &'b Desks) -> Self {
        let Device { card, clock, beacons, .. } = &body.parts;
        body.files_changed();
        Self {
            body,
            desks,
            storage: Mutex::new(Storage::new(card.clone())),
            keeper: Mutex::new(find::Keeper::new(find::Parts { card: &desks[KEEPER], clock, finding: beacons })),
            replaced: RefCell::default(),
            jobs: Jobs::new(),
            part: Cell::new(0),
            has_moved: Cell::new(false),
            unpacking: Mutex::default(),
            images: ImageSlot::new(),
            disk: RefCell::new(body.parts.disk.clone()),
            asking: Asking::new(),
            who: RefCell::default(),
        }
    }

    /// Where whoever has the screens asks for files.
    pub fn desk(&self) -> &'b Desk {
        &self.desks[SHELL]
    }

    /// Whoever works here, side by side.
    pub fn tasks(&self) -> Tasks<'_> {
        let clock = &self.body.parts.clock;
        let mut tasks = Tasks::new();
        tasks.add(async {
            let [front, keeper, shell] = self.desks;
            serve(async || self.storage.lock().await, &[front, keeper, shell], Box::leak(Box::default()), clock).await
        });
        tasks.add(async {
            let mut own = Own { window: Box::new([0; WINDOW]), hid: Box::new(Hid::new(0)) };
            let work = async |running: &Running<'_>, order: &Order<Work>, held: Option<&mut Held>| {
                self.front(&mut own, running, order, held).await
            };
            self.jobs.work_with(Spot::Front, clock, work).await
        });
        tasks.add(async {
            let work = async |running: &Running<'_>, order: &Order<Work>, _: Option<&mut Held>| {
                self.beacon(running, order).await
            };
            self.jobs.work_with(Spot::Beside(Side::Beacon), clock, work).await
        });
        for side in [Side::FiveVolts, Side::Listening, Side::Asked] {
            let work = async |running: &Running<'_>, order: &Order<Work>, _: Option<&mut Held>| match &order.work {
                Work::Find(work) => self.find(work, order.permit.as_ref(), running.stop(), &running.tell()).await,
                _ => Ending::Failed(ProblemCode::Unsupported),
            };
            tasks.add(self.jobs.work_with(Spot::Beside(side), clock, work));
        }
        tasks
    }

    async fn front(
        &self,
        own: &mut Own,
        running: &Running<'_>,
        order: &Order<Work>,
        held: Option<&mut Held>,
    ) -> Ending {
        let Device { clock, bench, ear, emitter, cable, .. } = &self.body.parts;
        let (desk, stop, permit) = (&self.desks[FRONT], running.stop(), order.permit.as_ref());
        let part = self.part.get();
        match (&order.work, held) {
            (Work::Home(_) | Work::Mine(_), _) => {
                let (mut card, mut found) = (Files::new(desk), Vec::new());
                let mut mods = oxiflipper_ports::mods::Mods::new(&self.body.mods);
                let does = async || match &order.work {
                    Work::Home(work) => {
                        home::run(&mut card, &mut mods, work, &System::has_screen, &mut |one| {
                            found.push(Found::Home(one))
                        })
                        .await
                    }
                    Work::Mine(work) => {
                        mine::run(&mut card, &mut mods, work, &System::has_screen, &mut |one| {
                            found.push(Found::Mine(one))
                        })
                        .await
                    }
                    _ => Ok(()),
                };
                let done = stop.race(does).await.map(|done| done.map_or_else(Ending::Failed, |()| Ending::Done));
                for one in found {
                    running.tell().fact(one).await;
                }
                done.unwrap_or(Ending::Stopped)
            }
            (Work::Files(work), Some(Held::Files(held))) => {
                let tell = &running.tell();
                let worker = files::Worker { card: desk, images: Some(&self.images), clock, stop, tell };
                if let files::Work::Lend { .. } = work {
                    files::Lends { clock, stop, tell, disk: &self.disk }.run(work, permit).await
                } else {
                    worker.run(part, work, held, permit, Some(&mut own.window)).await
                }
            }
            (Work::Diagnostics(work), Some(Held::Diagnostics(held))) => {
                let [mut body, mut air, mut coil, mut cable, mut reader] = [(); 5].map(|()| bench.clone());
                let tell = running.tell();
                let done = if part != 0 {
                    let ports = diagnostics::job::ReachPorts {
                        clock,
                        inside: bench,
                        air: &mut air,
                        coil: &mut coil,
                        cable: &mut cable,
                        reader: &mut reader,
                        ear: &mut ear.clone(),
                        pin: &mut emitter.clone(),
                    };
                    diagnostics::job::run_reach(work, permit, ports, held, stop, &tell).await
                } else {
                    let later = || match running.changes().take()?.work {
                        Work::Diagnostics(work) => Some(work),
                        _ => None,
                    };
                    let ports = diagnostics::job::Ports { clock, inside: bench, body: &mut body, card: desk };
                    diagnostics::job::run(work, &later, permit, ports, stop, &tell).await
                };
                match done {
                    Err(code) => Ending::Failed(code),
                    Ok(()) => over(stop),
                }
            }
            (Work::Login(work), _) => {
                let (mut chip, files) = (self.body.key_chip.borrow().clone(), Files::new(desk));
                match *work {
                    login::Work::Serve { insists } => {
                        let (cable, chip) = (&mut cable.clone(), &mut chip);
                        let (hid, asking) = (&mut *own.hid, &self.asking);
                        let parts = login::job::Parts { cable, files, chip, clock, hid, asking };
                        login::job::serve(parts, insists, stop, &running.tell()).await;
                    }
                    login::Work::Make { start } => {
                        let Some(permit) = permit else { return Ending::Failed(ProblemCode::Refused) };
                        let room = own.hid.room();
                        login::job::make(files, &mut chip, clock, room, start, permit, &running.tell()).await;
                    }
                }
                *self.body.key_chip.borrow_mut() = chip;
                over(stop)
            }
            (Work::Mods(work), _) => {
                let mut told = Vec::new();
                let mut shelf = oxiflipper_ports::mods::Mods::new(&self.body.mods);
                let permit = permit.map(|permit| permit as &dyn oxiflipper_ports::Permit);
                let mut hear = |one: Told<mods::Found>| told.push(one);
                let done = stop.race(|| work.run(&mut shelf, permit, &mut hear)).await;
                let tell = running.tell();
                for one in told {
                    match one {
                        Told::Found(one) => tell.fact(Found::Mods(one)).await,
                        Told::Progress { done, total } => tell.progress(done, total),
                        Told::Over(_) => {}
                    }
                }
                done.unwrap_or(Ending::Stopped)
            }
            (Work::Find(work), _) => self.find(work, permit, stop, &running.tell()).await,
            // Nobody does those here yet, and the screen and the program hear that.
            _ => Ending::Failed(ProblemCode::Unsupported),
        }
    }

    /// It goes on until nobody wants it, and meanwhile the shell may want another one.
    async fn beacon(&self, running: &Running<'_>, first: &Order<Work>) -> Ending {
        let mut next = None;
        loop {
            let order: &Order<Work> = next.as_ref().unwrap_or(first);
            let Work::Find(work) = &order.work else { return Ending::Failed(ProblemCode::Unsupported) };
            let (who, mut found) = (self.who.borrow().clone(), Vec::new());
            let mut tell = |one| found.push(one);
            let ending = self.keeper.lock().await.work(work, order.permit.as_ref(), &who, &mut tell).await;
            for one in found {
                running.tell().fact(Found::Find(one)).await;
            }
            self.has_moved.set(true);
            if let Some(ending) = ending {
                return ending;
            }
            let changes = running.changes();
            match running.stop().race(|| changes.next()).await {
                Ok(order) => next = Some(order),
                Err(_) => return Ending::Stopped,
            }
        }
    }

    async fn find(&self, work: &find::Work, permit: Option<&Permit>, stop: &Stop, tell: &Tell<'_, Found>) -> Ending {
        let (who, mut found) = (self.who.borrow().clone(), Vec::new());
        let ending = self.keeper.lock().await.work(work, permit, &who, &mut |one| found.push(one)).await;
        for one in found {
            if let find::Found::Replaced(file) = &one {
                self.replaced.replace(file.as_str().to_owned());
            }
            tell.fact(Found::Find(one)).await;
        }
        if let Some(ending) = ending {
            return ending;
        }
        let (mut watching, clock): (_, &dyn Clock) = (find::Watching::default(), &self.body.parts.clock);
        loop {
            let standing = watching.look(&*self.keeper.lock().await);
            if let Some(standing) = standing {
                tell.fact(Found::Find(find::Found::Standing(standing))).await;
            }
            if stop.race(|| clock.sleep(LOOKS)).await.is_err() {
                return Ending::Stopped;
            }
        }
    }
}

/// Of a work that only ends by itself when there is nothing more to do.
fn over(stop: &Stop) -> Ending {
    if stop.is_wanted() { Ending::Done } else { Ending::Stopped }
}
