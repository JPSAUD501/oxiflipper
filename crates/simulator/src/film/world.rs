// SPDX-License-Identifier: GPL-3.0-only

//! All that is not the shell: the card, the air, the clock, and whoever does the works of the areas, with the same code as
//! on the device. A work that nobody here does fails as it does there, and the film says so at its end.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::ops::ControlFlow;
use std::path::Path;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use oxiflipper_animations::{self as animations, Piece, Tools as PlayTools};
use oxiflipper_app::{Job, Needs, News, Runner, Why};
use oxiflipper_archive::WINDOW;
use oxiflipper_area_badusb as badusb;
use oxiflipper_area_files as files;
use oxiflipper_area_home::{self as home, mine};
use oxiflipper_area_ibutton::{self as ibutton, Shelf};
use oxiflipper_area_infrared as infrared;
use oxiflipper_area_look::{self as look, Bench};
use oxiflipper_area_rfid as rfid;
use oxiflipper_area_settings as settings;
use oxiflipper_area_subghz as subghz;
use oxiflipper_area_update::{self as update, Doing};
use oxiflipper_bundle::{Parts, image, updater};
use oxiflipper_catalog::{Found, Work};
use oxiflipper_codes::{Code, Codes as _, Extra, Pace, Protocol, Saying, Secret};
use oxiflipper_design::theme::Theme;
use oxiflipper_ears::Listener;
use oxiflipper_infrared::{Message, Signal};
use oxiflipper_modules::Needed;
use oxiflipper_packages::{Asker, Own, Ports as PackagePorts};
use oxiflipper_ports::{
    self as ports, Charge, Clock as _, Desk, Files, Here, ImageSlot, Permit as Lets, Slot, Stand,
    machine::Deed,
    mods::{self, Mods},
};
use oxiflipper_pretend::{self as pretend, HeldKey, Tasks, ThemePages, ThemeShop, serve_with_images, standing};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_rescue::{PAGE, Page};
use oxiflipper_rfid::Card;
use oxiflipper_shortcuts::{Brought, List, bring, each, edit};
use oxiflipper_signal::{Pulse, Repeat};
use oxiflipper_storage::{Error, Stamp, Storage};
use oxiflipper_subghz::Engine;
use oxiflipper_theme::{ThemeName, Wardrobe};
use oxiflipper_ui::{
    Arrival, Condition, Date, Ending, NewNames, Order, Place, SdCard, Target, Ticket, Told, Work as _, card_code,
};
use oxiflipper_update::Workspace;

use super::{
    Shell, System,
    parts::{Chip, NoKeys, Slow},
    script::{self, Badge, Event},
};

type Held = oxiflipper_catalog::Held<pretend::Heap>;

/// A Friday, as in the pictures of the documentation.
const NOW: Stamp = Stamp { year: 2026, month: 12, day: 25, hour: 14, minute: 32, second: 0 };
/// The number of the card, which is always the same one.
const SERIAL: u32 = 1;
/// How far a gate is, in tenths of a dBm: as from across a street. Assumed.
const NEAR: i16 = -550;
/// How often a remote of a gate says its code for one press. Assumed: most say it more often.
const TIMES: u32 = 4;
/// How large the firmware of a made-up package is, in pages of the flash. The real one has about as many.
const PAGES: usize = 120;

/// What a work needs that goes to whoever does it.
struct Todo {
    order: Order<Work>,
    /// Which part of the area has the code for it.
    part: u8,
    held: Option<Held>,
}

/// What a work of any area found. The areas know their own, and [`Found`] of the catalog cannot be made from them by
/// itself.
struct Fact(Found);

macro_rules! facts {
    ($($area:ident $line:ident)*) => {
        $(impl From<$area::Found> for Fact {
            fn from(found: $area::Found) -> Self {
                Self(Found::$line(found))
            }
        })*
    };
}

facts! { badusb Badusb files Files ibutton Ibutton infrared Infrared look Look rfid Rfid subghz Subghz update Update }

impl From<Piece> for Fact {
    fn from(piece: Piece) -> Self {
        Self(Found::Home(home::Found::Piece(piece)))
    }
}

/// Nobody has a mod here.
struct NoMods;

impl mods::Shelf for NoMods {
    fn poll_ask(&self, _: &mut Context<'_>, _: &mut mods::Ask<'_>) -> Poll<Result<mods::Answer, mods::Trouble>> {
        Poll::Ready(Err(mods::Trouble::NotFound))
    }

    fn give_up(&self) {}
}

/// What is read of a card that was put in.
struct Mounted {
    favorites: Vec<Target>,
    brought: Brought,
    has_trash: bool,
}

/// What lives in a `static` of the firmware.
pub struct Room {
    pub device: pretend::Device,
    desks: [Desk; 4],
    wardrobe: Wardrobe<ThemePages>,
    /// The disk image that is open, and what its files are read through.
    images: ImageSlot<'static>,
    jobs: Runner<Todo, Fact, 4>,
    /// From the works that do not wait for somebody to look.
    told: RefCell<VecDeque<Told<Found>>>,
    /// What the last work had, on its way back, and how it ended.
    back: RefCell<Option<(Place, Held)>>,
    ending: Cell<Option<Ending>>,
    mounted: RefCell<Option<Result<Mounted, Error>>>,
    /// How the person wants what is new to be called.
    names: Cell<NewNames>,
    /// Where infrared light goes out.
    light: Cell<infrared::Light>,
}

impl Room {
    /// With everything on the card that is in this folder.
    pub fn new(card: &Path) -> Result<&'static Self, String> {
        let device = pretend::Device::new();
        device.clock.set_date(NOW);
        put(&device.card, card, "")?;
        Ok(Box::leak(Box::new(Self {
            wardrobe: Wardrobe::new(device.theme_pages.clone(), ThemeName::default()),
            device,
            desks: [const { Desk::new() }; 4],
            images: ImageSlot::new(),
            jobs: Runner::new(),
            told: RefCell::default(),
            back: RefCell::default(),
            ending: Cell::new(None),
            mounted: RefCell::default(),
            names: Cell::new(NewNames::START),
            light: Cell::default(),
        })))
    }

    /// Reads what the shell wants to know of a card.
    async fn mount(&self) -> Result<Mounted, Error> {
        Slot::new(&self.desks[1]).mount().await?;
        let files = &mut Files::new(&self.desks[1]);
        let mut favorites = Vec::new();
        let add = |_, target| {
            favorites.push(target);
            ControlFlow::Continue(())
        };
        let brought = bring(files).await?;
        each(files, List::Favorites, add).await?;
        let has_trash = self.device.card.names("").iter().any(|name| name == ".trash");
        Ok(Mounted { favorites, brought, has_trash })
    }

    /// The task that has the drivers.
    async fn work(&'static self) {
        let mut memory = Box::new(Memory::new());
        loop {
            let (running, Todo { order, part, mut held }) = self.jobs.next().await;
            let (running, place) = (Rc::new(running), order.place);
            let work = || self.does(order, part, held.as_mut(), &running, &mut memory);
            let ending = running.run(&self.device.clock, work).await;
            self.ending.set(ending);
            *self.back.borrow_mut() = held.map(|held| (place, held));
        }
    }

    async fn does(
        &'static self,
        order: Order<Work>,
        part: u8,
        held: Option<&mut Held>,
        running: &Rc<oxiflipper_app::Running<'static, Todo, Fact, 4>>,
        memory: &mut Memory,
    ) -> Ending {
        let pretend::Device { clock, battery, machine, random, .. } = &self.device;
        let (stop, permit) = (running.stop(), order.permit);
        let desk = &self.desks[0];
        let ended = |done: Result<(), ProblemCode>| done.map_or_else(Ending::Failed, |()| Ending::Done);
        let say = |told| self.told.borrow_mut().push_back(told);
        match (order.work, held) {
            (Work::Home(home::Work::Play(first)), _) => {
                let (changes, tell) = (running.changes(), running.tell::<Piece>());
                let next = || match changes.take()?.order.work {
                    Work::Home(home::Work::Play(play)) => Some(play),
                    _ => None,
                };
                let tools = PlayTools { files: &mut Files::new(desk), clock, random, bench: &mut memory.stage };
                let done = stop.race(|| animations::play(tools, &first, &next, &tell)).await;
                done.map_or(Ending::Stopped, |done| ended(done.map_err(card_code)))
            }
            (Work::Home(work), _) => {
                let mut tell = |found| say(Told::Found(Found::Home(found)));
                let (files, mods) = (&mut Files::new(desk), &mut Mods::new(&NoMods));
                ended(home::run(files, mods, &work, &System::has_screen, &mut tell).await)
            }
            (Work::Mine(work), _) => {
                let mut tell = |found| say(Told::Found(Found::Mine(found)));
                let (files, mods) = (&mut Files::new(desk), &mut Mods::new(&NoMods));
                ended(mine::run(files, mods, &work, &System::has_screen, &mut tell).await)
            }
            (Work::Files(work), Some(Held::Files(held))) => {
                let tell = running.tell();
                let worker = files::Worker { card: desk, images: Some(&self.images), clock, stop, tell: &tell };
                worker.run(part, &work, held, permit.as_ref(), Some(&mut memory.window)).await
            }
            (Work::Subghz(work), Some(Held::Subghz(held))) => {
                let changes = running.changes();
                let tools = subghz::Tools {
                    files: Files::new(desk),
                    clock,
                    radio: &mut self.device.radio.clone(),
                    gps: &mut self.device.gps.clone(),
                    cipher: &mut NoKeys,
                    codes: &mut memory.codes,
                    ears: &mut memory.ears,
                    random,
                    permit: permit.as_ref(),
                    names: self.names.get(),
                    change: &|| match changes.take()?.order.work {
                        Work::Subghz(work) => Some(work),
                        _ => None,
                    },
                };
                ended(subghz::work(part, &work, tools, held, stop, &running.tell()).await)
            }
            (Work::Infrared(work), Some(Held::Infrared(held))) => {
                let (mut ear, mut emitter) = (self.device.ear.clone(), self.device.emitter.clone());
                let pretend::Header { mut pins, mut power, .. } = self.device.header.clone();
                let out = permit.as_ref().filter(|permit| permit.effect() == Effect::Sends).map(|permit| {
                    let sender = ports::Sender::new(&mut emitter, permit, stop);
                    infrared::Out { sender, light: &self.light, power: &mut power, permit }
                });
                let ports =
                    infrared::Ports { files: Files::new(desk), ear: Some(&mut ear), out, pins: &mut pins, clock };
                let tell = running.tell();
                match part {
                    0 => infrared::run(&work, ports, held, stop, &tell).await,
                    1 => infrared::run_learning(&work, ports, held, stop, &tell).await,
                    2 => infrared::run_universal(&work, ports, held, stop, &tell).await,
                    3 => infrared::run_editing(&work, ports, held, stop, &tell).await,
                    4 => infrared::run_saving(&work, ports, held, stop, &tell).await,
                    6 => infrared::run_collecting(&work, ports, held, stop, &tell).await,
                    _ => infrared::run_agent(&work, ports, held, stop, &tell).await,
                }
            }
            (Work::Rfid(work), _) => {
                let (files, coil, tell) = (Files::new(desk), &mut self.device.coil.clone(), running.tell());
                let ports = rfid::Ports { files, coil, clock, random, permit: permit.as_ref() };
                ended(rfid::work(part, &work, ports, stop, &tell).await)
            }
            (Work::Ibutton(work), _) => {
                let mut contact = self.device.contacts.clone();
                let shelf = &mut memory.shelf;
                let mut bench = ibutton::Bench { contact: &mut contact, files: Files::new(desk), clock, shelf };
                let (opening, permit) = (order.place.opening, permit.as_ref());
                bench.run_part(part, &work, opening, permit, stop, &running.tell()).await
            }
            (Work::Badusb(work), Some(Held::Badusb(held))) => {
                let (files, tell) = (Files::new(desk), running.tell());
                if part == 0 {
                    return ended(badusb::work(&work, files, random, stop, &tell).await);
                }
                let mut keyboard = self.device.keyboard.clone();
                let ports = badusb::Ports { files, keyboard: &mut keyboard, clock };
                let changes = running.changes();
                let mut next = || match changes.take()?.order.work {
                    Work::Badusb(work) => Some(work),
                    _ => None,
                };
                ended(badusb::work_script(&work, permit.as_ref(), ports, held, stop, &mut next, &tell).await)
            }
            (Work::Look(work), _) => {
                let (files, bench) = (&mut Files::new(desk), &mut memory.bench);
                let tools =
                    look::Tools { files, bench, backlight: &self.device.backlight, fitting: self.wardrobe.fitting() };
                let tell = running.tell();
                let done = stop.race(|| look::work(&work, permit.as_ref(), tools, &tell)).await;
                done.map_or(Ending::Stopped, ended)
            }
            (Work::Update(work), _) => {
                let job = running.clone();
                let works = move |here: &dyn Here| {
                    let store = &self.device.store;
                    let own = Own { store, chosen: store };
                    let ports = PackagePorts { card: desk, clock, battery, machine, needed: Needed::NOTHING, own };
                    let program = permit.as_ref().and_then(|permit| permit.program()).map(|name| name.as_str());
                    let permit = permit.as_ref().map(|permit| permit as &dyn Lets);
                    let (here, tell, asker) = (Stand::new(here, job.stop()), &job.tell(), Asker { permit, program });
                    update::work(&work, Doing { ports, asker, here, tell }, &mut Box::new(Workspace::new()))
                };
                standing(works).await
            }
            (Work::Settings(work), _) => {
                let mut tell = |told: Told<_>| {
                    if let Some(told) = told.of(|found| Some(Found::Settings(found))) {
                        say(told);
                    }
                };
                settings::run(&work, permit.as_ref(), (clock, machine, &mut Files::new(desk)), stop, &mut tell).await
            }
            _ => Ending::Failed(ProblemCode::Unsupported),
        }
    }
}

/// Of the task that does the works, for those that need much.
struct Memory {
    window: [u8; WINDOW],
    shelf: Shelf,
    bench: Bench,
    stage: animations::Bench,
    codes: Engine,
    ears: Listener,
}

impl Memory {
    fn new() -> Self {
        Self {
            window: [0; WINDOW],
            shelf: Shelf::default(),
            bench: Bench::default(),
            stage: animations::Bench::default(),
            codes: Engine::default(),
            ears: Listener::default(),
        }
    }
}

/// Copies a folder of the computer to the card.
fn put(card: &pretend::Card, from: &Path, to: &str) -> Result<(), String> {
    let entries = fs::read_dir(from).map_err(|error| format!("{}: {error}", from.display()))?;
    let mut entries = entries.collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())?;
    // So that each film is the same each time.
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name();
        let place = format!("{to}{}{}", if to.is_empty() { "" } else { "/" }, name.to_string_lossy());
        if entry.path().is_dir() {
            put(card, &entry.path(), &place)?;
        } else {
            card.put(&place, &fs::read(entry.path()).map_err(|error| error.to_string())?);
        }
    }
    Ok(())
}

/// Why the device goes off for a moment.
pub enum Restart {
    Asked,
    /// The updater runs in between.
    Install,
}

pub struct World {
    room: &'static Room,
    /// What the screens are drawn with.
    worn: Option<Theme<'static>>,
    tasks: Tasks<'static>,
    /// How many works there were.
    jobs: u32,
    /// The change of the favorites that is written now.
    writing: Option<usize>,
    /// What was asked of the machine so far.
    deeds: usize,
    is_card_in: bool,
    /// Nobody ever set the clock.
    is_clock_new: bool,
    /// The date at a moment, and what the clock has to say since then.
    since: (u64, Stamp),
    given: Stamp,
    charge: Charge,
    has_cable: bool,
    /// The works that nobody here does.
    pub undone: BTreeSet<String>,
}

impl World {
    pub fn new(room: &'static Room) -> Self {
        let mut world = Self {
            room,
            worn: None,
            tasks: Tasks::new(),
            jobs: 0,
            writing: None,
            deeds: 0,
            is_card_in: true,
            is_clock_new: false,
            since: (0, NOW),
            given: NOW,
            charge: Charge { percent: Some(78), is_charging: false },
            has_cable: false,
            undone: BTreeSet::new(),
        };
        world.begin();
        world
    }

    fn begin(&mut self) {
        let room = self.room;
        self.tasks = Tasks::new();
        self.writing = None;
        self.tasks.add(async move {
            let pretend::Device { card, clock, .. } = &room.device;
            let [works, shell, favorites, theme] = &room.desks;
            let card = Slow::new(card.clone(), clock.clone());
            serve_with_images(card, &[works, shell, favorites, theme], &room.images, clock).await
        });
        self.tasks.add(room.work());
        self.tasks.add(async move {
            let shop = ThemeShop::new(&room.desks[3], room.device.theme_pages.clone());
            loop {
                room.wardrobe.choice().await;
                // The work that waits for it says how it went.
                _ = room.wardrobe.fetch(&shop).await;
            }
        });
    }

    /// The device was off, so nothing goes on any more. What it was doing is dropped where it was.
    pub fn restart(&mut self, why: &Restart) -> Result<(), String> {
        self.tasks = Tasks::new();
        while self.room.jobs.poll_news(&mut Context::from_waker(Waker::noop())).is_ready() {}
        self.room.told.borrow_mut().clear();
        self.room.back.borrow_mut().take();
        self.room.mounted.borrow_mut().take();
        if matches!(why, Restart::Install) {
            self.install()?;
        }
        self.begin();
        Ok(())
    }

    /// What the device wrote down for the updater.
    pub fn asked(&self) -> Vec<u8> {
        self.room.device.card.file(oxiflipper_updating::ASKED).unwrap_or_default()
    }

    /// What the updater does, with its own code.
    fn install(&self) -> Result<(), String> {
        let mut files = Storage::new(self.room.device.card.clone());
        let mut chip = Chip::new(&firmware(1, 1));
        let device = oxiflipper_update::Device { target: 7, end: Page::COUNT, options: [0; 128], radio: None };
        let myself = updater(&program(2, 0x2000_0000, 300));
        let mut space = Box::new(Workspace::new());
        let end = oxiflipper_update::run(&mut files, &mut chip, &device, None, &myself, &mut space, &mut |_, _| {});
        end.map(drop).map_err(|problem| format!("the update did not work: {problem:?}"))
    }

    /// Whether the shell has to be asked often, because something is on its way.
    pub fn is_busy(&self) -> bool {
        self.room.jobs.front().is_some() || self.writing.is_some()
    }

    /// Says how things are, as the firmware does at its start.
    pub fn greet(&mut self, shell: &mut Shell) {
        shell.wear(self.worn);
        self.condition(shell);
        if self.is_card_in { self.mount(shell) } else { shell.sd_card(SdCard::Missing) }
    }

    fn mount(&mut self, shell: &mut Shell) {
        shell.sd_card(SdCard::Reading);
        let room = self.room;
        self.tasks.add(async move {
            let mounted = room.mount().await;
            *room.mounted.borrow_mut() = Some(mounted);
        });
    }

    /// Goes on to this moment, with everything that comes of it.
    pub fn go(&mut self, to: u32, shell: &mut Shell) {
        let clock = &self.room.device.clock;
        self.tasks.run_for(clock, u64::from(to).saturating_sub(clock.time()));
        self.condition(shell);
        self.room.names.set(NewNames::of(&shell.settings));
        if let Some(mounted) = self.room.mounted.borrow_mut().take() {
            has_mounted(mounted, shell);
        }
        self.write_favorites(shell);
        self.dress(shell);
        while self.step(shell) {
            self.dress(shell);
            self.tasks.settle();
        }
    }

    /// The theme that the settings say, once it is there.
    fn dress(&mut self, shell: &mut Shell) {
        self.room.wardrobe.choose(&shell.settings.look.theme);
        self.room.wardrobe.dress(|theme| {
            self.worn = theme;
            shell.wear(theme);
        });
    }

    /// Says what came of the work that goes on, and begins the next. It says whether there was anything to do.
    fn step(&mut self, shell: &mut Shell) -> bool {
        let jobs = &self.room.jobs;
        if let Some(number) = jobs.front()
            && !shell.wants(number)
        {
            // Back stops at once, and a key that is let go leaves a code whole.
            jobs.stop(number, if shell.is_stopping() { Why::Person } else { Why::LetGo });
            self.tasks.settle();
        }
        if let Poll::Ready((number, news)) = jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
            self.tell(number, shell);
            let told = match news {
                News::Fact(Fact(found)) => Told::Found(found),
                News::Progress(progress) => Told::Progress { done: progress.done, total: progress.total },
                News::Ended(_) => {
                    if let Some((place, held)) = self.room.back.borrow_mut().take() {
                        shell.give_back(place, held);
                    }
                    Told::Over(self.room.ending.take().unwrap_or(Ending::Stopped))
                }
            };
            shell.tell(number, told);
            return true;
        }
        if let Some(number) = jobs.front() {
            self.tell(number, shell);
            let changed = shell.change(number).and_then(|order| {
                let part = order.work.part.part;
                shell.whole(order).ok().map(|order| Todo { order, part, held: None })
            });
            return changed.is_some_and(|todo| jobs.change(number, todo));
        }
        let next = self.jobs + 1;
        let Some(order) = shell.order(|_| Some(next)) else { return false };
        self.jobs = next;
        self.start(order, shell)
    }

    fn start(&mut self, order: Order<Ticket>, shell: &mut Shell) -> bool {
        let part = order.work.part.part;
        let number = order.number;
        let order = match shell.whole(order) {
            Ok(order) => order,
            Err(ending) => {
                shell.tell(number, Told::Over(ending));
                return true;
            }
        };
        if !matches!(
            order.work,
            Work::Home(_)
                | Work::Mine(_)
                | Work::Files(_)
                | Work::Subghz(_)
                | Work::Infrared(_)
                | Work::Rfid(_)
                | Work::Ibutton(_)
                | Work::Badusb(_)
                | Work::Look(_)
                | Work::Update(_)
                | Work::Settings(_)
        ) {
            self.undone.insert(order.work.name().to_owned());
        }
        let (effect, held) = (order.work.effect(), shell.lend(order.place));
        let job = Job { number, effect, needs: Needs::NOTHING, work: Todo { order, part, held } };
        // Nothing else is in front, and nobody lends anything here.
        self.room.jobs.start(job).is_ok()
    }

    fn tell(&self, number: u32, shell: &mut Shell) {
        while let Some(told) = { self.room.told.borrow_mut().pop_front() } {
            shell.tell(number, told);
        }
    }

    /// One change after the other, while the works of the screens go on.
    fn write_favorites(&mut self, shell: &mut Shell) {
        if self.writing.is_some_and(|task| self.tasks.is_over(task)) {
            self.writing = None;
            shell.favorites.is_done();
        }
        if self.writing.is_none()
            && let Some(change) = shell.favorites.next().cloned()
        {
            let room = self.room;
            self.writing = Some(
                self.tasks.add(async move { edit(&mut Files::new(&room.desks[2]), List::Favorites, &change).await }),
            );
        }
    }

    /// What the device was told to do that takes it away for a moment.
    pub fn restarts(&mut self) -> Option<Restart> {
        let deeds = self.room.device.machine.deeds();
        let new = deeds.get(self.deeds..)?.iter().find_map(|deed| match deed {
            Deed::Restart(_) => Some(Restart::Asked),
            Deed::Install => Some(Restart::Install),
            _ => None,
        });
        self.deeds = deeds.len();
        new
    }

    /// The clock of the wall, the battery and the cable.
    fn condition(&mut self, shell: &mut Shell) {
        let clock = &self.room.device.clock;
        if clock.date() != self.given {
            // Somebody set it.
            (self.since, self.is_clock_new) = ((clock.time(), clock.date()), false);
        }
        let (at, date) = self.since;
        self.given = later(date, (clock.time() - at) / 1_000);
        clock.set_date(self.given);
        self.room.device.battery.set(self.charge);
        let condition = shell.condition.get_or_insert_default();
        let Condition { time, seconds, date, battery, charging, has_cable, clock, name, .. } = condition;
        (*battery, *charging, *has_cable) = (self.charge.percent, self.charge.is_charging, self.has_cable);
        *name = oxiflipper_design::Text::of("Tucano");
        if self.is_clock_new {
            return;
        }
        let Stamp { month, day, hour, minute, second, .. } = self.given;
        *time = oxiflipper_design::Text::from_format(format_args!("{hour:02}:{minute:02}"));
        *seconds = second;
        let days = days(self.given);
        // The first of January 1970 was a Thursday.
        *date = Some(Date { weekday: ((days + 4) % 7) as u8, day, month });
        *clock = days * 24 * 3_600 + u64::from(hour) * 3_600 + u64::from(minute) * 60 + u64::from(second);
    }

    /// What comes from outside.
    pub fn happens(&mut self, event: &Event, shell: &mut Shell) -> Result<(), String> {
        let device = &self.room.device;
        match event {
            Event::Remote(message) => {
                if !device.ear.is_listening() {
                    return Err("nothing listens to a remote now".into());
                }
                device.ear.give(remote(message));
                device.ear.give_silence();
            }
            Event::Gate(key) => {
                if !device.radio.ear.is_listening() {
                    return Err("the radio does not listen now".into());
                }
                device.radio.set_strength(NEAR);
                device.radio.ear.give(gate(*key)?);
                device.radio.ear.give_silence();
            }
            Event::Badge(badge) => match badge {
                Badge::Card(card) => device.coil.hold(chip(card)?),
                Badge::Blank => device.coil.hold(pretend::T5577::blank()),
                Badge::Away => drop(device.coil.take_away()),
            },
            Event::ContactKey(rom) => {
                device.contacts.pins().keys = rom.iter().map(|rom| HeldKey::new(*rom, &[])).collect();
            }
            Event::ContactReader => device.contacts.pins().asks += 1,
            Event::Cable(is_in) => {
                self.has_cable = *is_in;
                self.charge.is_charging = *is_in && self.charge.percent != Some(100);
                if *is_in {
                    device.keyboard.connect();
                    device.cable.plug_in();
                } else {
                    device.keyboard.take_away();
                    device.cable.pull_out();
                }
            }
            Event::Battery(percent) => self.charge.percent = Some(*percent),
            Event::Time(None) => {
                self.is_clock_new = true;
                if let Some(condition) = &mut shell.condition {
                    (condition.time, condition.date) = Default::default();
                }
            }
            Event::Time(Some((hour, minute))) => {
                let now = self.given;
                let is_tomorrow = (now.hour, now.minute) > (*hour, *minute);
                let then = Stamp { hour: *hour, minute: *minute, second: 0, ..now };
                let then = later(then, if is_tomorrow { 24 * 3_600 } else { 0 });
                (self.since, self.given) = ((device.clock.time(), then), then);
                device.clock.set_date(then);
            }
            Event::Card(slot) => {
                self.is_card_in = matches!(slot, script::Slot::In);
                match slot {
                    script::Slot::In => {
                        device.card.put_in();
                        self.mount(shell);
                    }
                    script::Slot::Out => {
                        device.card.pull_out();
                        shell.sd_card(SdCard::Missing);
                    }
                    script::Slot::Bad(how) => shell.sd_card(SdCard::Bad(*how)),
                }
            }
            Event::Package(name) => {
                for (file, bytes) in package(name) {
                    device.card.put(&format!("update/new/{file}"), &bytes);
                }
                // A computer wrote to it, so it is another card from then on.
                self.mount(shell);
            }
            Event::Comes(name) => {
                let arrival = arrival(name).ok_or_else(|| format!("{name} does not come by itself"))?;
                shell.come(arrival).map_err(|problem| format!("{name} finds no place: {problem:?}"))?;
            }
            Event::Dolphin(level, anger) => {
                let dolphin = &mut shell.home.dolphin;
                dolphin.set_level(*level);
                dolphin.set_anger(*anger);
            }
        }
        Ok(())
    }
}

fn has_mounted(mounted: Result<Mounted, Error>, shell: &mut Shell) {
    match mounted {
        Ok(Mounted { favorites, brought: Brought { arrows, dolphin }, has_trash }) => {
            shell.home.arrows = arrows;
            if let Some(dolphin) = dolphin {
                shell.home.dolphin = dolphin;
            }
            shell.favorites.fill(favorites.into_iter());
            shell.sd_card(SdCard::Ready { serial: SERIAL, has_trash });
        }
        Err(_) => shell.sd_card(SdCard::Bad(oxiflipper_ui::BadCard::Read)),
    }
}

fn arrival(name: &str) -> Option<Arrival> {
    use oxiflipper_ui::Posed as _;
    Some(match name {
        "alarm" => home::ALARM.scene(),
        "battery-low" => home::BATTERY_LOW.scene(),
        "battery-empty" => home::BATTERY_EMPTY.scene(),
        _ => return None,
    })
}

/// One press of a key of a remote.
fn remote(message: &Message) -> Vec<Pulse> {
    let signal = Signal::Known(*message);
    Repeat::new(signal.play(false), signal.least_sends(), || false).collect()
}

fn gate(key: u64) -> Result<Vec<Pulse>, String> {
    let pace = Extra::Pace(Pace { pulse: 400, guard: None });
    let code = Code::new(Protocol::Princeton, 24, key).ok_or("a gate has 24 bits")?.with(pace);
    let mut codes = Engine::default();
    codes.say(&code, &Secret::None).map_err(|refused| format!("{refused:?}"))?;
    Ok(Repeat::new(Saying(&mut codes), TIMES, || false).chain([Pulse::low(200_000)]).collect())
}

/// A badge that sends this, which is a chip as in most copies.
fn chip(card: &Card) -> Result<pretend::T5577, String> {
    let image = card.t5577().ok_or("no reader would hear that badge")?;
    let mut blocks = [0; 8];
    for (block, data) in blocks.iter_mut().zip(image.blocks()) {
        *block = *data;
    }
    Ok(pretend::T5577::new(blocks))
}

/// A package of ours, whose version is this.
fn package(name: &str) -> BTreeMap<String, Vec<u8>> {
    let resources = [("apps/snake.txt", "a snake"), ("music/ode.txt", "a song")];
    let resources = resources.map(|(path, text)| (path.to_owned(), text.as_bytes().to_vec()));
    let parts = Parts {
        info: name.to_owned(),
        image: Some(firmware(3, PAGES)),
        updater: updater(&program(4, 0x2000_0000, 900)),
        resources: Some(resources.into_iter().collect()),
        news: ["Faster everywhere.\nA new game: Snake.\n", "Mais rápido em tudo.\nUm jogo novo: Snake.\n"]
            .map(|text| Some(text.to_owned())),
        pictures: None,
        time: 1_798_156_800,
    };
    parts.files()
}

/// The flash of a device with a made-up firmware of so many pages.
fn firmware(seed: u32, pages: usize) -> Vec<u8> {
    let start = Page::START + u32::from(Page::FIRMWARE) * PAGE as u32;
    image(&program(1, Page::START, 15_000), &program(seed, start, pages * PAGE))
}

/// Bytes that no other seed gives, and that begin as a program does at this address.
fn program(seed: u32, address: u32, length: usize) -> Vec<u8> {
    let mut now = seed.wrapping_mul(0x9e37_79b9) | 1;
    let next = || {
        now ^= now << 13;
        now ^= now >> 17;
        now ^= now << 5;
        now as u8
    };
    let mut bytes: Vec<u8> = std::iter::repeat_with(next).take(length).collect();
    bytes[..4].copy_from_slice(&0x2002_0000_u32.to_le_bytes());
    bytes[4..8].copy_from_slice(&(address + 0x101).to_le_bytes());
    bytes
}

/// So many seconds after this.
fn later(from: Stamp, seconds: u64) -> Stamp {
    let all = u64::from(from.second) + 60 * (u64::from(from.minute) + 60 * u64::from(from.hour)) + seconds;
    let mut date =
        Stamp { second: (all % 60) as u8, minute: (all / 60 % 60) as u8, hour: (all / 3_600 % 24) as u8, ..from };
    for _ in 0..all / (24 * 3_600) {
        let tomorrow = Stamp { day: date.day + 1, ..date };
        let next_month =
            Stamp { day: 1, month: date.month % 12 + 1, year: date.year + u16::from(date.month == 12), ..date };
        // The day after the last of a month has the number of the first of the next.
        date = if days(tomorrow) == days(next_month) { next_month } else { tomorrow };
    }
    date
}

/// Since the first of January 1970. It counts from March on, so that the day that only some years have is the last one.
fn days(date: Stamp) -> u64 {
    let (year, month) = (u64::from(date.year), u64::from(date.month));
    let (year, month) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let before = 365 * year + year / 4 - year / 100 + year / 400;
    before + (153 * month + 2) / 5 + u64::from(date.day) - 1 - 719_468
}
