// SPDX-License-Identifier: GPL-3.0-only

//! A theme from the first key to its file on the card, with keys and with a program. The card is a pretend one with real
//! files, and all else is what runs on the device.

use std::cell::{Cell, RefCell};
use std::task::{Context, Poll, Waker};

use oxiflipper_app::{Job, Needs, News, Progress, Runner, Why};
use oxiflipper_area_look::{self as look, Bench, Tools};
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{Canvas, Frame, Icon, Key, Moment, Turn, theme::Theme};
use oxiflipper_ports::{Desk, Files, Slot, serve};
use oxiflipper_pretend::{Tasks, ThemePages, ThemeShop};
use oxiflipper_protocol::oxi::{JobFound, LookCheckResultWhy, LookThemes, LookUse, ProblemCode, Request};
use oxiflipper_storage::Storage;
use oxiflipper_theme::{Block, Header, Kind, PREPARED, Summary, ThemeName, Wardrobe};
use oxiflipper_ui::{Ending, Language, Order, Permit, SdCard, Told, Work as _};

use crate::device;

use device::{Device, System};

const RAIN: &str = "asset_packs/Rain";

/// What is to be done, and what lets it.
struct Todo {
    work: look::Work,
    permit: Option<Permit>,
}

/// What lives in a `static` of the firmware.
struct Room {
    device: oxiflipper_pretend::Device,
    desks: [Desk; 3],
    wardrobe: Wardrobe<ThemePages>,
    jobs: Runner<Todo, look::Found, 2>,
    /// How the last work ended, unless it was stopped.
    ended: Cell<Option<Result<(), ProblemCode>>>,
}

impl Room {
    fn new() -> Self {
        let device = oxiflipper_pretend::Device::new();
        Self {
            wardrobe: Wardrobe::new(device.theme_pages.clone(), ThemeName::default()),
            device,
            desks: [Desk::new(), Desk::new(), Desk::new()],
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
        let (backlight, fitting) = (&room.device.backlight, room.wardrobe.fitting());
        let tools = Tools { files: &mut files, bench: &mut bench, backlight, fitting };
        let job = || stop.race(|| look::work(&work, permit.as_ref(), tools, &tell));
        let ended = running.run(&room.device.clock, job).await;
        room.ended.set(ended.and_then(Result::ok));
    }
}

/// The task that has the pages of the theme.
async fn keeps_the_theme(room: &Room) {
    let shop = ThemeShop::new(&room.desks[2], room.device.theme_pages.clone());
    loop {
        room.wardrobe.choice().await;
        // Whoever waits for it hears how it went.
        _ = room.wardrobe.fetch(&shop).await;
    }
}

/// All that is not the device.
struct World<'r> {
    room: &'r Room,
    /// What the screens are drawn with.
    worn: Option<Theme<'static>>,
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
        if let Some(order) = device.next(|_| jobs.front().is_none().then_some(next)) {
            self.begin(order);
        }
        loop {
            self.room.wardrobe.dress(|theme| {
                self.worn = theme;
                device.shell.wear(theme);
            });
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
            self.room.wardrobe.choose(&device.shell.settings.look.theme);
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
            let sheet = Box::leak(Box::default());
            serve(async || storage.borrow_mut(), &room.desks.each_ref(), sheet, &room.device.clock).await
        });
        tasks.add(works(room));
        tasks.add(keeps_the_theme(room));
        let mut world = World { room, worn: None, tasks, jobs: 0, steps: usize::MAX };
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
        let order = self.device.ask(self.world.jobs + 1, request, None)?;
        self.world.begin(order);
        self.world.run(&mut self.device);
        Ok(())
    }

    fn theme(&self) -> &str {
        self.device.shell.settings.look.theme.as_str()
    }

    /// How many dots the folder has on the screens, when a theme has one.
    fn folder(&self) -> Option<usize> {
        let theme = self.world.worn?;
        let mut frame = Frame::new();
        let canvas = Canvas::new(&mut frame, Turn::Landscape, Moment::default()).in_theme(Some(&theme));
        Some(canvas.icon(Icon::Folder).dots().count())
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
    assert_eq!(stage.folder(), Some(81), "the screens have it");

    // The files are the same, so it is there at once.
    let written = room.device.card.written();
    stage.read();
    stage.press(&[Key::Back, Key::Up, Key::Ok]);
    assert_eq!((stage.theme(), stage.folder()), ("", None));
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
    let (Header { summary, .. }, blocks) = room.prepared().expect("it was prepared");
    assert_eq!(summary, Summary { icons: 2, unused: 2, ..Summary::default() });
    let has = |name: &[u8]| blocks.windows(name.len()).any(|there| there == name);
    assert!(has(b"Oxi/Folder") && !has(b"Archive/dir_10px"));
    assert_eq!(stage.folder(), Some(1));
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
    // It is there whole when it no longer needed the card, and else the one before is.
    let is = if stage.device.screen() == "look.theme.used" { ("Rain", Some(81)) } else { ("", None) };
    assert_eq!((stage.theme(), stage.folder()), is, "after {steps} steps");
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
            let is_there = stage.folder().is_some();
            let screen = if is_there { "look.theme.used" } else { "sdcard.gone" };
            assert_eq!(stage.device.screen(), screen, "after {steps} steps");
        })
    });
    assert!(pulls.count() > 5, "it was never pulled out halfway");
}

#[test]
fn a_theme_that_does_not_get_to_the_screens_says_why() {
    let room = Room::with_rain();
    let mut stage = Stage::new(&room);
    stage.open("look.themes");
    room.device.theme_pages.cut_after(3);
    stage.press(&[Key::Down, Key::Ok]);
    assert_eq!((stage.device.screen().as_str(), stage.theme()), ("look.theme.failed", ""));
    room.device.theme_pages.restart();
    // The first one says that it was understood, and the second asks for the same theme again.
    stage.press(&[Key::Ok, Key::Ok]);
    assert_eq!((stage.device.screen().as_str(), stage.folder()), ("look.themes", Some(81)));

    // Somebody else changed the prepared file, and that makes no sense. It is made again.
    let path = format!("{RAIN}/{PREPARED}");
    let whole = room.device.card.file(&path).expect("it was prepared");
    room.device.card.put(&path, &whole[..whole.len() - 1]);
    stage.world.mount();
    stage.read();
    assert_eq!(stage.ask(&Request::LookUse(LookUse { name: "Rain" })), Ok(()));
    assert_eq!(room.device.card.file(&path), Some(whole));
    assert_eq!((stage.theme(), stage.folder()), ("Rain", Some(81)));
}

#[test]
fn a_program_lists_the_themes_and_uses_one() {
    let room = Room::with_rain();
    room.device.card.put("asset_packs/momentum/Icons/Archive/dir_10px.bmx", &icon());
    let mut stage = Stage::new(&room);
    assert_eq!(stage.ask(&Request::LookUse(LookUse { name: "../Rain" })), Err(ProblemCode::NotFound));
    assert_eq!(stage.ask(&Request::LookUse(LookUse { name: "Rain" })), Ok(()));
    let JobFound::LookUse(result) = stage.device.shell.found().message else { panic!("another answer") };
    let parts = result.parts.expect("it says what is in it");
    assert_eq!((result.before, parts.icons, parts.left_out, parts.unused), ("", 1, 1, 1));
    assert_eq!(
        (parts.files.trim_end(), parts.left[0].why),
        ("Icons/Archive/ir_10px.bmx", LookCheckResultWhy::CutShort)
    );
    assert_eq!(stage.theme(), "Rain");

    stage.read();
    assert_eq!(stage.ask(&Request::LookThemes(LookThemes { after: "" })), Ok(()));
    let JobFound::LookThemes(result) = stage.device.shell.found().message else { panic!("another answer") };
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
