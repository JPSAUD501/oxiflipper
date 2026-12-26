// SPDX-License-Identifier: GPL-3.0-only

//! A theme from the first key to its file on the card, with keys and with a program. The card is a pretend one with real
//! files, and all else is what runs on the device.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use oxiflipper_app::{Job, Needs, News, Progress, Runner, Why};
use oxiflipper_area_look::{self as look, Bench, Block, Header, Kind, Loaded, PREPARED, Summary, Tools, Worn};
use oxiflipper_catalog::{Found, System, Work};
use oxiflipper_design::{Icon, Key, Text, Turn};
use oxiflipper_packs::Letters;
use oxiflipper_ports::{Desk, Files, Slot, serve};
use oxiflipper_pretend::Tasks;
use oxiflipper_protocol::oxi::{JobFound, LookCheckResultWhy, LookThemes, LookUse, ProblemCode, Request};
use oxiflipper_storage::Storage;
use oxiflipper_ui::{Ending, Language, Order, Permit, SdCard, Told, Work as _};

mod device;

use device::Device;

const RAIN: &str = "asset_packs/Rain";

/// What is to be done, and what lets it.
struct Todo {
    work: look::Work,
    permit: Option<Permit>,
}

/// What lives in a `static` of the firmware.
struct Room {
    device: oxiflipper_pretend::Device,
    desks: [Desk; 2],
    jobs: Runner<Todo, look::Found, 2>,
    /// How the last work ended, unless it was stopped.
    ended: Cell<Option<Result<(), ProblemCode>>>,
}

impl Room {
    fn new() -> Self {
        Self {
            device: oxiflipper_pretend::Device::new(),
            desks: [Desk::new(), Desk::new()],
            jobs: Runner::new(),
            ended: Cell::new(None),
        }
    }

    /// A theme with an icon of ours, one that ends early, and one that has no place here.
    fn with_rain() -> Self {
        let room = Self::new();
        let icon = icon();
        for (name, bytes) in
            [("Archive/dir_10px", &icon[..]), ("Archive/ir_10px", &icon[..12]), ("NFC/Other_10x10", &icon[..])]
        {
            room.device.card.put(&format!("{RAIN}/Icons/{name}.bmx"), bytes);
        }
        room
    }

    /// How the prepared file of the theme starts, and what comes after that.
    fn prepared(&self) -> Option<(Header, Vec<u8>)> {
        let mut file = self.device.card.file(&format!("{RAIN}/{PREPARED}"))?;
        let rest = file.split_off(Header::BYTES);
        Some((Header::read(&file).expect("a file of this version"), rest))
    }
}

/// 10 by 10 dots, all of them dark, as they are when they are not packed.
fn icon() -> Vec<u8> {
    let size = [10_u32, 10].into_iter().flat_map(u32::to_le_bytes);
    size.chain([0]).chain([0xFF; 20]).collect()
}

/// The task that does the work.
async fn works(room: &Room) {
    let mut bench = Box::new(Bench::new());
    loop {
        let (running, Todo { work, permit }) = room.jobs.next().await;
        let (stop, tell) = (running.stop(), running.tell::<look::Found>());
        let mut files = Files::new(&room.desks[0]);
        let tools = Tools { files: &mut files, bench: &mut bench, backlight: &room.device.backlight };
        let job = || stop.race(|| look::work(&work, permit.as_ref(), tools, &tell));
        let ended = running.run(&room.device.clock, job).await;
        room.ended.set(ended.and_then(Result::ok));
    }
}

/// All that is not the device.
struct World<'r> {
    room: &'r Room,
    tasks: Tasks<'r>,
    jobs: u32,
    /// How many more steps the tasks take before all of them stand still.
    steps: usize,
}

struct Stage<'r> {
    device: Device,
    world: World<'r>,
}

impl World<'_> {
    fn mount(&mut self) {
        let room = self.room;
        self.tasks.add(async { Slot::new(&room.desks[1]).mount().await.expect("a card with files") });
        self.tasks.settle();
    }

    fn begin(&mut self, order: Order<Work>) {
        let Order { number, work: Work::Look(work), permit, .. } = order else { panic!("nothing else has any work") };
        self.jobs = number;
        let (effect, needs) = (work.effect(), Needs::NOTHING);
        self.room.jobs.start(Job { number, effect, needs, work: Todo { work, permit } }).expect("nothing else runs");
    }

    fn run(&mut self, device: &mut Device) {
        let (jobs, next) = (&self.room.jobs, self.jobs + 1);
        if let Some(order) = device.shell.order(|_| jobs.front().is_none().then_some(next)) {
            self.begin(order);
        }
        loop {
            if let Some(number) = jobs.front()
                && !device.shell.wants(number)
            {
                jobs.stop(number, Why::Person);
            }
            let goes_on = self.steps > 0 && self.tasks.step();
            while let Poll::Ready((number, news)) = jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
                device.shell.tell(
                    number,
                    match news {
                        News::Fact(found) => Told::Found(Found::Look(found)),
                        News::Progress(Progress { done, total }) => Told::Progress { done, total },
                        News::Ended(_) => Told::Over(match self.room.ended.take() {
                            Some(Ok(())) => Ending::Done,
                            Some(Err(code)) => Ending::Failed(code),
                            None => Ending::Stopped,
                        }),
                    },
                );
            }
            if !goes_on {
                break;
            }
            self.steps -= 1;
        }
    }
}

impl<'r> Stage<'r> {
    fn new(room: &'r Room) -> Self {
        let mut tasks = Tasks::new();
        tasks.add(async {
            let storage = RefCell::new(Storage::new(room.device.card.clone()));
            serve(async || storage.borrow_mut(), &[&room.desks[0], &room.desks[1]], &room.device.clock).await
        });
        tasks.add(works(room));
        let mut world = World { room, tasks, jobs: 0, steps: usize::MAX };
        world.mount();
        let mut device = Device::new(System::default(), Turn::Landscape, Language::English);
        device.shell.sd_card(SdCard::Ready { serial: 1, has_trash: false });
        Self { device, world }
    }

    /// The person is on this screen for a while.
    fn open(&mut self, name: &str) {
        self.device.shell.open(name, None).expect("nothing goes on");
        self.read();
    }

    /// The person takes the time to see what came.
    fn read(&mut self) {
        self.device.wait_and(1000, &mut |device| self.world.run(device));
    }

    fn press(&mut self, keys: &[Key]) {
        for key in keys {
            self.device.press_for(*key, 50, &mut |device| self.world.run(device));
        }
    }

    /// The link takes what a program asks for, and it is done to its end.
    fn ask(&mut self, request: &Request<'_>) -> Result<(), ProblemCode> {
        let order = self.device.shell.ask(self.world.jobs + 1, request, None)?;
        self.world.begin(order);
        self.world.run(&mut self.device);
        Ok(())
    }

    fn theme(&self) -> &str {
        self.device.shell.settings.look.theme.as_str()
    }
}

#[test]
fn a_theme_is_prepared_once_and_without_what_is_wrong_in_it() {
    let room = Room::with_rain();
    let mut stage = Stage::new(&room);
    stage.open("look.themes");
    assert!(room.prepared().is_none(), "to look at the list writes nothing");
    stage.press(&[Key::Down, Key::Ok]);
    assert_eq!((stage.device.screen().as_str(), stage.theme()), ("look.theme.used", "Rain"));

    let (Header { summary, .. }, blocks) = room.prepared().expect("it was prepared");
    assert_eq!(summary, Summary { icons: 1, left_out: 1, unused: 1, ..Summary::default() });
    let name = b"Archive/dir_10px";
    let block = Block { kind: Kind::Icon, name: name.len() as u8, bytes: 2 + 20 };
    let rows = [0xFF, 0b1100_0000].repeat(10);
    assert_eq!(blocks, [&block.write()[..], name, &[10, 10], &rows].concat());

    // The files are the same, so it is there at once.
    let written = room.device.card.written();
    stage.read();
    stage.press(&[Key::Back, Key::Up, Key::Ok]);
    assert_eq!(stage.theme(), "");
    stage.read();
    stage.press(&[Key::Down, Key::Ok]);
    assert_eq!((stage.device.screen().as_str(), stage.theme()), ("look.themes", "Rain"));
    assert_eq!(room.device.card.written(), written);

    // The person mended the one that ended early.
    room.device.card.put(&format!("{RAIN}/Icons/Archive/ir_10px.bmx"), &icon());
    // One made for us wins over the one of Momentum, wherever it comes on the card.
    let small = [&[1, 0, 0, 0, 1, 0, 0, 0, 0][..], &[1]].concat();
    room.device.card.put(&format!("{RAIN}/Icons/Oxi/Folder.bmx"), &small);
    stage.world.mount();
    stage.read();
    stage.press(&[Key::Ok]);
    let (Header { summary, .. }, _) = room.prepared().expect("it was prepared");
    assert_eq!(summary, Summary { icons: 2, unused: 2, ..Summary::default() });
    let (_, theme) = worn::<4096>(&mut stage);
    assert_eq!(theme.icon(Icon::Folder).map(|icon| icon.width()), Some(1));
}

/// Does something after this many steps of a theme that is being prepared. Says whether it was still going on.
fn interrupted(steps: usize, interrupt: impl Fn(&Room, &mut Stage<'_>)) -> bool {
    let room = Room::with_rain();
    let mut stage = Stage::new(&room);
    let names = room.device.card.names(RAIN);
    stage.open("look.themes");
    stage.press(&[Key::Down]);
    stage.world.steps = steps;
    stage.press(&[Key::Ok]);
    if stage.device.screen() != "look.theme.using" {
        return false;
    }
    interrupt(&room, &mut stage);
    assert_eq!(stage.theme(), "", "after {steps} steps");
    // The file may be whole already. If it is not, there is nothing of it.
    if room.prepared().is_none() {
        assert_eq!(room.device.card.names(RAIN), names, "after {steps} steps");
    }
    true
}

#[test]
fn a_theme_that_stops_halfway_leaves_the_one_before() {
    let mut steps = (0..).step_by(23);
    let stops = steps.by_ref().take_while(|steps| {
        interrupted(*steps, |_, stage| {
            stage.press(&[Key::Back]);
            stage.world.steps = usize::MAX;
            stage.device.wait_and(100, &mut |device| stage.world.run(device));
            assert_eq!(stage.device.screen(), "look.themes");
        })
    });
    assert!(stops.count() > 5, "it was never stopped halfway");
}

#[test]
fn a_card_that_is_pulled_out_leaves_the_theme_before() {
    let pulls = (0..).step_by(23).take_while(|steps| {
        interrupted(*steps, |room, stage| {
            room.device.card.pull_out();
            stage.device.shell.sd_card(SdCard::Missing);
            stage.world.steps = usize::MAX;
            stage.device.wait_and(100, &mut |device| stage.world.run(device));
            assert_eq!(stage.device.screen(), "sdcard.gone", "after {steps} steps");
        })
    });
    assert!(pulls.count() > 5, "it was never pulled out halfway");
}

/// Reads the prepared file of Rain as a start of the device does.
fn worn<const ROOM: usize>(stage: &mut Stage<'_>) -> (Loaded, Worn<ROOM>) {
    let read = Rc::new(RefCell::new(None));
    let (room, to) = (stage.world.room, read.clone());
    stage.world.tasks.add(async move {
        let mut worn = Worn::new();
        let loaded = worn.load(&mut Files::new(&room.desks[1]), &Text::of("Rain")).await;
        to.replace(Some((loaded.expect("the card is fine"), worn)));
    });
    stage.world.tasks.settle();
    read.take().expect("it was read")
}

#[test]
fn a_prepared_theme_is_read_back_for_the_drawing() {
    let room = Room::with_rain();
    let letters = oxiflipper_golden::open("packs/letters");
    let case =
        letters.cases().iter().find(|case| case.get("path").ends_with("/Secondary.u8f")).expect("it was recorded");
    room.device.card.put(&format!("{RAIN}/Fonts/Secondary.u8f"), &case.hex("font"));
    let mut stage = Stage::new(&room);
    assert_eq!(worn::<4096>(&mut stage).0, Loaded::NotPrepared);
    stage.open("look.themes");
    stage.press(&[Key::Down, Key::Ok]);

    let (loaded, theme) = worn::<4096>(&mut stage);
    assert_eq!(loaded, Loaded::Worn { left_out: 0 });
    let folder = theme.icon(Icon::Folder).expect("the theme has it");
    assert_eq!((folder.width(), folder.height(), folder.dots().count()), (10, 10, 100));
    assert!(theme.icon(Icon::Remote).is_none(), "it ended early");
    let text = String::from_utf8(case.quoted("text")).expect("it is a text");
    let font = theme.letters(Letters::Regular).expect("the theme has them");
    assert_eq!(font.width(&text).to_string(), case.get("width"));
    assert!(theme.letters(Letters::Bold).is_none());

    // Too little room for the letters, and enough for the icon.
    let (loaded, theme) = worn::<64>(&mut stage);
    assert_eq!(loaded, Loaded::Worn { left_out: 1 });
    assert!(theme.letters(Letters::Regular).is_none() && theme.icon(Icon::Folder).is_some());

    // Somebody else cut it, so it is not used, and choosing the theme writes it again.
    let path = format!("{RAIN}/{PREPARED}");
    let whole = room.device.card.file(&path).expect("it was prepared");
    room.device.card.put(&path, &whole[..whole.len() - 1]);
    stage.world.mount();
    let (loaded, theme) = worn::<4096>(&mut stage);
    assert_eq!(loaded, Loaded::NotPrepared);
    assert!(theme.icon(Icon::Folder).is_none() && theme.letters(Letters::Regular).is_none());
    stage.read();
    assert_eq!(stage.ask(&Request::LookUse(LookUse { name: "Rain" })), Ok(()));
    assert_eq!(worn::<4096>(&mut stage).0, Loaded::Worn { left_out: 0 });
}

#[test]
fn a_program_lists_the_themes_and_uses_one() {
    let room = Room::with_rain();
    room.device.card.put("asset_packs/momentum/Icons/Archive/dir_10px.bmx", &icon());
    let mut stage = Stage::new(&room);
    assert_eq!(stage.ask(&Request::LookUse(LookUse { name: "../Rain" })), Err(ProblemCode::NotFound));
    assert_eq!(stage.ask(&Request::LookUse(LookUse { name: "Rain" })), Ok(()));
    let JobFound::LookUse(result) = stage.device.shell.found() else { panic!("another answer") };
    let parts = result.parts.expect("it says what is in it");
    assert_eq!((result.before, parts.icons, parts.left_out, parts.unused), ("", 1, 1, 1));
    assert_eq!(
        (parts.files.trim_end(), parts.left[0].why),
        ("Icons/Archive/ir_10px.bmx", LookCheckResultWhy::CutShort)
    );
    assert_eq!(stage.theme(), "Rain");

    stage.read();
    assert_eq!(stage.ask(&Request::LookThemes(LookThemes { after: "" })), Ok(()));
    let JobFound::LookThemes(result) = stage.device.shell.found() else { panic!("another answer") };
    let themes: Vec<_> = result.names.lines().zip(result.themes).collect();
    let themes = themes.iter().map(|(name, theme)| (*name, theme.is_in_use, theme.is_prepared, theme.icons));
    assert_eq!(themes.collect::<Vec<_>>(), [("momentum", false, false, 0), ("Rain", true, true, 1)]);
}

#[test]
fn the_light_shows_a_color_before_it_is_chosen() {
    let room = Room::new();
    let mut stage = Stage::new(&room);
    stage.device.shell.settings.look.has_color = true;
    let before = stage.device.shell.settings.look.lights();
    stage.open("look.light");
    // All three lights, and red comes after orange.
    stage.press(&[Key::Down, Key::Ok, Key::Down]);
    assert_eq!(room.device.backlight.now(), [[255, 0, 0]; 3]);
    assert_eq!(stage.device.shell.settings.look.lights(), before);
    stage.press(&[Key::Ok]);
    assert_eq!(stage.device.shell.settings.look.lights().map(|color| color.0), [[255, 0, 0]; 3]);
}
