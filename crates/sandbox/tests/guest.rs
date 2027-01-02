// SPDX-License-Identifier: GPL-3.0-only

//! What an app may say and ask, with a made-up app that says anything, and files on a card in memory.

#[path = "guest/air.rs"]
mod air;
#[path = "guest/cards.rs"]
mod cards;
#[path = "guest/computer.rs"]
mod computer;
#[path = "guest/driver.rs"]
mod driver;
#[path = "guest/wires.rs"]
mod wires;

use std::{
    cell::RefCell,
    collections::VecDeque,
    future::{Future, pending, poll_fn, ready},
    rc::Rc,
};

use embassy_futures::{
    join::join,
    select::{Either, select},
};
use oxiflipper_calls::{
    Call, DESK, Did, Event, NO_MORE, OnBluetooth, REQUEST, Reader, Request, Rest, Tune, Writer, entries, read_reply,
};
use oxiflipper_design::{Action, Key, Line, Signal, Touch, Turn};
use oxiflipper_kit::{
    self as kit, Battery, BatteryDetails, Block, Clock, Crypt, DateTime, Deed, Fact, Glow, Hours, Language, LogLevel,
    Modules, NamedBy, Naming, NoKey, NoRandom, Note, Order, Over, Pitch, Refusal, Rgb, Right, Rights, SAMPLES,
    SerialPort, Sound, Space, Stroke, Trouble, Units, bluetooth::Name,
};
use oxiflipper_ports::{Desk, Slot, serve};
use oxiflipper_pretend::{Device, Served, Tasks};
use oxiflipper_sandbox::{
    Cage, Can, Comes, Drivers, End, Fault, Gets, Guest, Home, Left, Now, Screen, Slots, Window, serve as serve_app,
};
use oxiflipper_storage::Storage;

#[path = "guest/nfc.rs"]
mod nfc;

/// Has these drivers there while the app does something.
async fn with<T>(window: &Window, mut drivers: impl Drivers, work: impl Future<Output = T>) -> T {
    match select(serve_app(window, &mut drivers, &mut [0; REQUEST]), work).await {
        Either::First(never) => match never {},
        Either::Second(done) => done,
    }
}

/// The app, whatever it runs in.
type App<'a, C, S, D> = Guest<'a, 'a, C, Served<'static>, S, D>;

/// Tells the app something, and says what `hear` made of what it did.
async fn tell<T>(
    guest: &mut App<'_, impl Cage, impl Sound, impl kit::Device + Slots>,
    event: Event<'_>,
    now: Now,
    hear: impl Fn(Did<'_>) -> T,
) -> Result<T, End> {
    let length = guest.begin(&event, false, &now)?;
    let length = guest.cross(length).await?;
    let mut heard = None;
    guest.said(length, &mut |did| heard = Some(hear(did)))?;
    Ok(heard.expect("it did something"))
}

/// An idle app hears of what a driver does here, which gives its own word of it too. None is that its screen stays.
async fn comes<T>(
    guest: &mut App<'_, impl Cage, impl Sound, impl kit::Device + Slots>,
    driver: impl Future<Output = T>,
) -> (Result<Option<()>, End>, T) {
    let window = guest.window();
    let app = async {
        poll_fn(|cx| window.poll_comes(cx)).await;
        let (event, is_led) = match window.take().expect("it came") {
            Comes::News { is_key } => (Event::News(Rest::FOLLOWS), is_key),
            Comes::Pulses { part, most } => (Event::Pulses { part, most }, false),
            Comes::Strokes { from, most } => (Event::Strokes { from, most }, false),
        };
        let length = guest.begin(&event, is_led, &NOW)?;
        let length = guest.cross(length).await?;
        match event {
            Event::News(_) => guest.said(length, &mut |_| ()).map(Some),
            _ => guest.gives(length).await.map(|()| None),
        }
    };
    let driver = async {
        window.idle(ready(())).await.expect("it has nothing to do");
        driver.await
    };
    join(app, driver).await
}

/// One thing that the app does when it gets its turn. It sees the answer to the one before on the desk.
type Step = Box<dyn FnMut(&mut [u8], usize) -> Left>;

struct Script {
    desk: [u8; DESK],
    steps: VecDeque<Step>,
    /// After each look at the desk something else is there, as if the app still ran.
    is_restless: bool,
}

impl Script {
    fn next(&mut self, length: usize) -> Left {
        self.steps.pop_front().map_or(Left::Hung, |mut step| step(&mut self.desk, length))
    }
}

impl Cage for Script {
    fn desk(&mut self) -> &mut [u8] {
        &mut self.desk
    }

    async fn run(&mut self, _: Gets, length: usize) -> Left {
        self.next(length)
    }
}

/// Lends the desk once as the app left it. Then it is full of what would be out of bounds everywhere.
struct Restless(Script);

impl Cage for Restless {
    fn desk(&mut self) -> &mut [u8] {
        if std::mem::replace(&mut self.0.is_restless, true) {
            self.0.desk.fill(0xFF);
        }
        &mut self.0.desk
    }

    async fn run(&mut self, _: Gets, length: usize) -> Left {
        let left = self.0.next(length);
        self.0.is_restless = false;
        left
    }
}

fn left(call: Call, length: usize) -> Left {
    Left::Called { number: call.number(), length: length as u32 }
}

fn write(desk: &mut [u8], write: impl FnOnce(&mut Writer<'_>)) -> usize {
    let mut to = Writer::new(desk);
    write(&mut to);
    to.finish().expect("it is short")
}

/// Says this, and shows a word.
fn says(did: Did<'static>, wakes: Option<u32>) -> Step {
    Box::new(move |desk, _| {
        let length = write(desk, |to| {
            to.put(did);
            to.put(false);
            to.put(true);
            to.put(wakes);
            to.put(None::<u8>);
            to.raw(&screen());
        });
        left(Call::Next, length)
    })
}

/// A screen on which OK does this.
fn offers(action: Action<'static>) -> Step {
    Box::new(move |desk, _| {
        let length = write(desk, |to| {
            to.put(Did::Moved);
            to.put(false);
            to.put(false);
            to.put(None::<u32>);
            to.put(None::<u8>);
            to.put(true);
            to.put("Board");
            to.put(None::<u8>);
            to.put(false);
            to.put(Some(action));
            [None::<u8>; 5].into_iter().for_each(|part| to.put(part));
            to.put(5_u8);
            to.put("Word");
        });
        left(Call::Next, length)
    })
}

/// The person presses what OK does.
const OK: Event<'static> = Event::Touch { touch: Touch::Press(Key::Ok), is_ok: true };

/// A page with a word, and nothing else that a screen can have.
fn screen() -> Vec<u8> {
    let mut bytes = [0; 64];
    let length = write(&mut bytes, |to| {
        to.put(false);
        to.put("Title");
        to.put(None::<u8>);
        to.put(false);
        [None::<u8>; 6].into_iter().for_each(|part| to.put(part));
        to.put(5_u8);
        to.put("Word");
    });
    bytes[..length].to_vec()
}

fn asks(request: Request<'static>) -> Step {
    Box::new(move |desk, _| {
        let length = write(desk, |to| to.put(request));
        left(Call::Ask, length)
    })
}

/// Looks at the answer to what it asked for, and asks for the next thing.
fn hears(what: &'static str, reply: Result<(), Trouble>, mut then: Step) -> Step {
    Box::new(move |desk, length| {
        let mut from = Reader::new(&desk[..length]);
        assert_eq!(read_reply(&mut from), Ok(reply), "{what}");
        then(desk, length)
    })
}

fn script(steps: Vec<Step>) -> Script {
    Script { desk: [0; DESK], steps: steps.into(), is_restless: false }
}

const NOW: Now = Now {
    time: 5000,
    language: Language::English,
    units: Units::Metric,
    name: Name::EMPTY,
    turn: Turn::Landscape,
    clock: CLOCK,
    battery: BATTERY,
    naming: Naming { by: NamedBy::Date, is_word_first: true },
};
const BATTERY: Battery = Battery { percent: None, is_charging: false };
const CLOCK: Clock =
    Clock { time: DateTime::from_seconds(0), millisecond: 0, hours: Hours::Day, order: Order::DayMonthYear };

/// A speaker and a device that take nothing.
struct Mute;

impl Sound for Mute {
    fn play(&mut self, _: &[Note]) -> usize {
        0
    }

    fn add(&mut self, _: &[Note]) -> usize {
        0
    }

    fn stream(&mut self, _: u32) -> bool {
        false
    }

    fn stop(&mut self) {}
}

impl kit::Device for Mute {
    fn light(&mut self, _: Option<Glow>) {}

    fn blink(&mut self, _: Rgb, _: u16) {}

    fn vibrate(&mut self, _: &[u16]) -> usize {
        0
    }

    fn backlight(&mut self, _: Option<u8>) {}

    fn random_bytes(&mut self, _: &mut [u8]) -> Result<(), NoRandom> {
        Err(NoRandom)
    }

    fn did(&mut self, _: Deed) {}

    fn log_level(&mut self) -> Option<LogLevel> {
        None
    }

    fn log(&mut self, _: LogLevel, _: &str) {}

    fn micros(&mut self) -> u32 {
        0
    }

    fn own_key(&mut self) -> Result<[u8; 32], NoKey> {
        Ok([7; 32])
    }
}

/// It has a key in slot 12, which changes each byte by one.
impl Slots for Mute {
    async fn work(&mut self, slot: u8, _: Crypt, _: &Block, blocks: &mut [Block]) -> Result<(), NoKey> {
        blocks.as_flattened_mut().iter_mut().for_each(|byte| *byte += 1);
        if slot == 12 { Ok(()) } else { Err(NoKey::Empty) }
    }
}

/// A device that knows something of itself, and whose app may not know which one it is.
struct Known;

impl Slots for Known {}

impl kit::Device for Known {
    fn light(&mut self, _: Option<Glow>) {}

    fn blink(&mut self, _: Rgb, _: u16) {}

    fn vibrate(&mut self, _: &[u16]) -> usize {
        0
    }

    fn backlight(&mut self, _: Option<u8>) {}

    fn random_bytes(&mut self, _: &mut [u8]) -> Result<(), NoRandom> {
        Err(NoRandom)
    }

    fn did(&mut self, _: Deed) {}

    fn fact(&mut self, fact: Fact) -> Option<Line> {
        fact.right().is_none().then(|| Line::of("1.0"))
    }

    fn battery_details(&mut self) -> Option<BatteryDetails> {
        let (millivolts, milliamperes, temperature) = (1, -1, 3);
        Some(BatteryDetails { millivolts, milliamperes, temperature, left: 4, fits: 5, health: 6 })
    }

    fn modules(&mut self) -> Modules {
        Modules { wifi: SerialPort::Second, ..Modules::default() }
    }

    fn log_level(&mut self) -> Option<LogLevel> {
        None
    }

    fn log(&mut self, _: LogLevel, _: &str) {}

    fn micros(&mut self) -> u32 {
        0
    }
}

struct Room {
    device: &'static Device,
    desks: &'static [Desk; 2],
    served: Served<'static>,
}

impl Room {
    fn new() -> Self {
        let device: &Device = Box::leak(Box::new(Device::new()));
        let desks: &[Desk; 2] = Box::leak(Box::new([Desk::new(), Desk::new()]));
        let both: &[&Desk; 2] = Box::leak(Box::new([&desks[0], &desks[1]]));
        let storage: &RefCell<_> = Box::leak(Box::new(RefCell::new(Storage::new(device.card.clone()))));
        let served = Served::new(serve(async || storage.borrow_mut(), both, Box::leak(Box::default()), &device.clock));
        device.card.put("nfc/Casa.nfc", b"card");
        device.card.put("apps_data/other/secret.txt", b"theirs");
        device.card.put("apps_data/mine/old.txt", b"before");
        Self { device, desks, served }
    }

    /// Lets something use the card until it is done.
    fn run<T>(&self, work: impl Future<Output = T>) -> T {
        let done = RefCell::new(None);
        {
            let mut tasks = Tasks::new();
            tasks.add(self.served.task());
            tasks.add(async {
                Slot::new(&self.desks[1]).mount().await.expect("a card");
                *done.borrow_mut() = Some(work.await);
            });
            tasks.settle();
        }
        done.into_inner().expect("it ends")
    }

    fn home(&self) -> Home<'_> {
        self.home_with(Rights::NONE)
    }

    fn home_with(&self, rights: Rights) -> Home<'_> {
        Home::new(&self.desks[0], "mine", rights, Some("/ext/nfc/Casa.nfc")).expect("the names are short")
    }

    /// The end of the app after these steps, or that it goes on.
    fn play(&self, steps: Vec<Step>) -> Result<(), End> {
        let screen = Screen::new();
        let window = &Window::shut();
        let mut guest = Guest::new(script(steps), self.home(), &self.served, Mute, Mute, &screen, window);
        self.run(tell(&mut guest, Event::Wake, NOW, |_| ()))
    }
}

#[test]
fn a_name_never_leads_out_of_the_folder_of_the_app() {
    let room = Room::new();
    let all = |room: &Room| {
        ["nfc", "apps_data", "apps_data/other"].map(|folder| {
            let mut names = room.device.card.names(folder);
            names.sort();
            names
        })
    };
    let before = all(&room);
    for name in [
        "/apps_data/other/secret.txt",
        "/ext/apps_data/other/secret.txt",
        "/ext/apps_data/mine/../other/secret.txt",
        "/ext/apps_data/mine2/secret.txt",
        "/ext/apps_data/mine",
        "/ext/",
        "/ext",
        "/extra",
        "../other/secret.txt",
        "a/../../other/secret.txt",
        "..",
        "./..",
        "\\..\\other\\secret.txt",
        "//nfc/Casa.nfc",
        "a//b",
        "a\0b",
        "",
    ] {
        let bad = |what: &'static str, mut then: Step| -> Step {
            Box::new(move |desk, length| {
                let reply = read_reply(&mut Reader::new(&desk[..length])).expect("a reply");
                assert!(reply.is_err(), "{what} {name:?}");
                then(desk, length)
            })
        };
        let steps = vec![
            asks(Request::Read { name, from: 0, most: 16 }),
            bad("read", asks(Request::Save { name, over: Over::Itself })),
            bad("save", asks(Request::Delete { name })),
            bad("delete", asks(Request::Rename { name, to: "new.txt" })),
            bad("rename", asks(Request::Rename { name: "old.txt", to: name })),
            bad("rename to", says(Did::Stay, None)),
        ];
        assert_eq!(room.play(steps), Ok(()), "{name:?}");
    }
    assert_eq!(all(&room), before);
    assert_eq!(room.device.card.names("apps_data/mine"), ["old.txt"]);
}

#[test]
fn an_app_keeps_its_own_files() {
    let room = Room::new();
    let begin = |name| asks(Request::Save { name, over: Over::Nothing });
    let (piece, keep) = (asks(Request::Piece(b"mine")), asks(Request::Keep));
    let steps = vec![
        // Its folder is not there before the first save.
        begin("a.txt"),
        hears("a piece", Ok(()), piece),
        hears("the end", Ok(()), keep),
        hears("saved", Ok(()), begin("a.txt")),
        hears("there is one", Err(Trouble::Taken), asks(Request::Rename { name: "a.txt", to: "b.txt" })),
        hears("renamed", Ok(()), asks(Request::Read { name: "a.txt", from: 0, most: 16 })),
        hears("no more", Err(Trouble::Gone), begin("c.txt")),
        hears("another", Ok(()), asks(Request::Keep)),
        hears("saved", Ok(()), asks(Request::Rename { name: "c.txt", to: "b.txt" })),
        hears("there is one", Err(Trouble::Taken), asks(Request::Delete { name: "c.txt" })),
        hears("deleted", Ok(()), says(Did::Stay, None)),
    ];
    let screen = Screen::new();
    let home = Home::new(&room.desks[0], "new", Rights::NONE, None).expect("the name is short");
    let window = &Window::shut();
    let mut guest = Guest::new(script(steps), home, &room.served, Mute, Mute, &screen, window);
    let end = room.run(tell(&mut guest, Event::Wake, NOW, |_| ()));
    assert_eq!(end, Ok(()));
    assert_eq!(room.device.card.names("apps_data/new"), ["b.txt"]);
    assert_eq!(room.device.card.file("apps_data/new/b.txt"), Some(b"mine".to_vec()));
}

#[test]
fn the_file_that_the_person_chose_can_only_be_read() {
    let room = Room::new();
    let name = "/ext/nfc/Casa.nfc";
    let steps = vec![
        asks(Request::Read { name, from: 1, most: 16 }),
        Box::new(move |desk: &mut [u8], length| {
            assert_eq!(&desk[..length], b"\0ard");
            asks(Request::Save { name, over: Over::Itself })(desk, length)
        }),
        hears("save", Err(Trouble::NotAllowed), asks(Request::Delete { name })),
        hears("delete", Err(Trouble::NotAllowed), says(Did::Stay, None)),
    ];
    assert_eq!(room.play(steps), Ok(()));
    assert_eq!(room.device.card.file("nfc/Casa.nfc"), Some(b"card".to_vec()));
}

/// Each right opens the card for what it says, and for nothing else.
#[test]
fn a_right_opens_the_rest_of_the_card() {
    let room = Room::new();
    let secret = "/ext/apps_data/other/secret.txt";
    let screen = Screen::new();
    let play = |rights, steps| {
        let window = &Window::shut();
        let guest = &mut Guest::new(script(steps), room.home_with(rights), &room.served, Mute, Mute, &screen, window);
        assert_eq!(room.run(tell(guest, Event::Wake, NOW, |_| ())), Ok(()));
    };
    let steps = vec![
        asks(Request::Size { name: secret }),
        hears("size", Ok(()), asks(Request::Delete { name: secret })),
        hears("delete", Err(Trouble::NotAllowed), says(Did::Stay, None)),
    ];
    play(Rights::NONE.with(Right::AllFiles), steps);
    let steps = vec![
        asks(Request::Read { name: secret, from: 0, most: 16 }),
        hears("read", Err(Trouble::NotAllowed), asks(Request::Add { name: "/ext/subghz/new/Casa.sub", bytes: b"one" })),
        // Its own folder by the whole name.
        hears("add", Ok(()), asks(Request::Rename { name: "/ext/apps_data/mine/old.txt", to: "/ext/nfc/old.txt" })),
        hears("rename", Ok(()), says(Did::Stay, None)),
    ];
    play(Rights::NONE.with(Right::Write), steps);
    assert_eq!(room.device.card.file("subghz/new/Casa.sub"), Some(b"one".to_vec()));
    assert_eq!(room.device.card.file("nfc/old.txt"), Some(b"before".to_vec()));
}

/// Who has these can say that they are the phone of the person.
#[test]
fn no_right_opens_the_pairings() {
    let room = Room::new();
    room.device.card.put(".int/.bt.keys", b"keys");
    room.device.card.put("apps_data/hid_ble/.bt_hid.keys", b"keys");
    room.device.card.put("apps_data/mine/.bt_serial.keys", b"keys");
    let screen = Screen::new();
    let rights = Rights::NONE.with(Right::AllFiles).with(Right::Write);
    let names = [
        "/ext/.int/.bt.keys",
        "/ext/INT~1/BT~1.KEY",
        "/ext/apps_data/hid_ble/.bt_hid.keys",
        "/ext/apps_data/hid_ble/BT_HID~1.KEY",
        "/ext/apps_data/bad_kb/.BT_HID.Keys.bad",
        ".bt_serial.keys",
    ];
    for name in names {
        let refused = |what, then| hears(what, Err(Trouble::NotAllowed), then);
        let steps = vec![
            asks(Request::Read { name, from: 0, most: 16 }),
            refused("read", asks(Request::Rename { name, to: "mine.txt" })),
            refused("rename", asks(Request::Rename { name: "old.txt", to: name })),
            refused("put there", says(Did::Stay, None)),
        ];
        let mut home = room.home_with(rights);
        if name.starts_with('/') {
            home.choose(&Line::of(name));
        }
        let window = &Window::shut();
        let mut guest = Guest::new(script(steps), home, &room.served, Mute, Mute, &screen, window);
        let end = room.run(tell(&mut guest, Event::Wake, NOW, |_| ()));
        assert_eq!(end, Ok(()), "{name}");
    }
    assert_eq!(room.device.card.file(".int/.bt.keys"), Some(b"keys".to_vec()));
}

#[test]
fn a_large_file_is_changed_in_its_place_and_at_its_end() {
    let room = Room::new();
    let steps = vec![
        asks(Request::Write { name: "old.txt", at: 4, bytes: b"!!!!" }),
        Box::new(|desk: &mut [u8], length| {
            assert_eq!(&desk[..length], [0, 2, 0], "the file gets no longer");
            asks(Request::Add { name: "old.txt", bytes: b" and after" })(desk, length)
        }),
        hears("add", Ok(()), asks(Request::Size { name: "old.txt" })),
        Box::new(|desk: &mut [u8], length| {
            assert_eq!(&desk[..length], [0, 16, 0, 0, 0]);
            asks(Request::Add { name: "log/new.txt", bytes: b"" })(desk, length)
        }),
        hears("a new one", Ok(()), asks(Request::Replace { name: "old.txt", to: "log/new.txt" })),
        hears("replace", Ok(()), asks(Request::Lengthen { name: "log/disk.img", size: 3_000 })),
        hears("there is none", Err(Trouble::Gone), asks(Request::Add { name: "log/disk.img", bytes: b"disk" })),
        hears("add", Ok(()), asks(Request::Lengthen { name: "log/disk.img", size: 1 << 20 })),
        Box::new(|desk: &mut [u8], length| {
            // A part of it, so that the app can say how far it is.
            assert_eq!(&desk[..length], [&[0], &(32 * 8192_u32).to_le_bytes()[..]].concat());
            asks(Request::Lengthen { name: "log/disk.img", size: 32 * 8192 + 10 })(desk, length)
        }),
        Box::new(|desk: &mut [u8], length| {
            assert_eq!(&desk[..length], [&[0], &(32 * 8192_u32 + 10).to_le_bytes()[..]].concat());
            asks(Request::Lengthen { name: "log/disk.img", size: 0 })(desk, length)
        }),
        Box::new(|desk: &mut [u8], length| {
            let is_longer = [&[0], &(32 * 8192_u32 + 10).to_le_bytes()[..]].concat();
            assert_eq!(&desk[..length], is_longer, "it says how long the file is");
            says(Did::Stay, None)(desk, length)
        }),
    ];
    assert_eq!(room.play(steps), Ok(()));
    assert_eq!(room.device.card.names("apps_data/mine"), ["log"]);
    let mut disk = vec![0; 32 * 8192 + 10];
    disk[..4].copy_from_slice(b"disk");
    assert!(room.device.card.file("apps_data/mine/log/disk.img") == Some(disk));
    assert_eq!(room.device.card.file("apps_data/mine/log/new.txt"), Some(b"befo!! and after".to_vec()));
}

#[test]
fn an_app_makes_folders_and_puts_one_file_behind_another() {
    let room = Room::new();
    let steps = vec![
        asks(Request::MakeFolder { name: "" }),
        hears("its own", Ok(()), asks(Request::MakeFolder { name: "one/two" })),
        hears("folders", Ok(()), asks(Request::MakeFolder { name: "One" })),
        hears("again", Ok(()), asks(Request::MakeFolder { name: "old.txt" })),
        hears("a file", Err(Trouble::Taken), asks(Request::MakeFolder { name: "/ext/subghz" })),
        hears("elsewhere", Err(Trouble::NotAllowed), asks(Request::MakeFolder { name: "../other/one" })),
        hears("out of it", Err(Trouble::BadName), asks(Request::Delete { name: "one" })),
        hears("not empty", Err(Trouble::Protected), asks(Request::Delete { name: "one/two" })),
        // From the file that the person chose, and only that one.
        hears(
            "empty",
            Ok(()),
            asks(Request::AddFrom { name: "one/new.txt", from: "/ext/nfc/Casa.nfc", at: 1, most: 700 }),
        ),
        Box::new(|desk: &mut [u8], length| {
            assert_eq!(&desk[..length], [0, 3, 0]);
            asks(Request::AddFrom { name: "one/new.txt", from: "old.txt", at: 0, most: 2 })(desk, length)
        }),
        Box::new(|desk: &mut [u8], length| {
            assert_eq!(&desk[..length], [0, 2, 0]);
            let from = "/ext/apps_data/other/secret.txt";
            asks(Request::AddFrom { name: "one/new.txt", from, at: 0, most: 2 })(desk, length)
        }),
        hears(
            "a secret",
            Err(Trouble::NotAllowed),
            asks(Request::AddFrom { name: "/ext/nfc/Casa.nfc", from: "old.txt", at: 0, most: 2 }),
        ),
        hears("to it", Err(Trouble::NotAllowed), asks(Request::Shorten { name: "one/new.txt", size: 4 })),
        hears("shorter", Ok(()), asks(Request::Shorten { name: "one/new.txt", size: 9 })),
        hears("no longer", Ok(()), asks(Request::Shorten { name: "/ext/nfc/Casa.nfc", size: 0 })),
        hears("not its own", Err(Trouble::NotAllowed), says(Did::Stay, None)),
    ];
    assert_eq!(room.play(steps), Ok(()));
    assert_eq!(room.device.card.names("apps_data/mine/one"), ["new.txt"]);
    assert_eq!(room.device.card.file("apps_data/mine/one/new.txt"), Some(b"ardb".to_vec()));
}

/// Each answer goes on where the one before ended, whatever the card calls that place.
#[test]
fn a_long_folder_comes_in_several_answers() {
    let room = Room::new();
    let mut expected: Vec<String> = (0..70).map(|number| format!("one of many files {number}.txt")).collect();
    expected.iter().for_each(|name| room.device.card.put(&format!("apps_data/mine/long/{name}"), name.as_bytes()));
    let found = Rc::new(RefCell::new(Vec::new()));
    let list = |from| asks(Request::List { folder: "long", from });
    let mut steps = vec![list(0)];
    for _ in 0..10 {
        let found = found.clone();
        steps.push(Box::new(move |desk, length| {
            let mut from = Reader::new(&desk[..length]);
            assert_eq!(read_reply(&mut from), Ok(Ok(())));
            let next: u32 = from.take().expect("where it goes on");
            for entry in entries(&mut from) {
                let entry = entry.expect("an entry");
                assert_eq!((entry.size as usize, entry.is_folder), (entry.name.len(), false));
                found.borrow_mut().push(entry.name.to_owned());
            }
            if next == NO_MORE { says(Did::Moved, None)(desk, length) } else { list(next)(desk, length) }
        }));
    }
    steps.push(Box::new(|_, _| panic!("it had no end")));
    assert_eq!(room.play(steps), Ok(()));
    let mut found = found.take();
    found.sort();
    expected.sort();
    assert_eq!(found, expected);
}

#[test]
fn an_app_asks_for_the_room_on_the_card() {
    let room = Room::new();
    let steps: Vec<Step> = vec![
        asks(Request::Space),
        Box::new(|desk, length| {
            let mut from = Reader::new(&desk[..length]);
            assert_eq!(read_reply(&mut from), Ok(Ok(())));
            let space: Space = from.take().expect("two numbers");
            assert!(space.free > 0 && space.free < space.total, "{space:?}");
            says(Did::Stay, None)(desk, length)
        }),
    ];
    assert_eq!(room.play(steps), Ok(()));
}

#[test]
fn an_app_gives_samples_and_its_screen_stays() {
    /// Takes one note, and says that a stream plays.
    struct Heard<'a>(&'a RefCell<Vec<Note>>);
    impl Sound for Heard<'_> {
        fn play(&mut self, notes: &[Note]) -> usize {
            self.0.borrow_mut().extend_from_slice(notes);
            1
        }

        fn add(&mut self, _: &[Note]) -> usize {
            0
        }

        fn stream(&mut self, rate: u32) -> bool {
            rate == 8000
        }

        fn stop(&mut self) {}
    }

    let room = Room::new();
    let notes = [Note::new(Pitch::hertz(440), 5), Note::rest(9)];
    let steps: Vec<Step> = vec![
        Box::new(move |desk, _| {
            let length = write(desk, |to| to.put(Request::Play(Tune::new(&notes, &mut [0; _]))));
            left(Call::Ask, length)
        }),
        Box::new(|desk, length| {
            assert_eq!(&desk[..length], [0, 1], "it took one");
            asks(Request::Stream { rate: 8000 })(desk, length)
        }),
        Box::new(|desk, length| {
            assert_eq!(&desk[..length], [0, 1], "it plays");
            says(Did::Moved, None)(desk, length)
        }),
        Box::new(|desk, _| left(Call::Next, write(desk, |to| to.raw(&[1, 0, 0xFF, 0xFF])))),
        Box::new(|desk, _| left(Call::Next, write(desk, |to| to.raw(&[1, 0, 0xFF])))),
    ];
    let (screen, heard) = (Screen::new(), RefCell::new(Vec::new()));
    let window = &Window::shut();
    let mut guest = Guest::new(script(steps), room.home(), &room.served, Heard(&heard), Mute, &screen, window);
    assert_eq!(room.run(tell(&mut guest, Event::Wake, NOW, |did| did == Did::Moved)), Ok(true));
    let mut samples = [0; SAMPLES];
    let gives = |guest: &mut App<'_, _, _, _>, samples: &mut _| {
        let length = guest.begin(&Event::Samples, false, &NOW)?;
        let length = room.run(guest.cross(length))?;
        guest.samples(length, samples)
    };
    assert_eq!(gives(&mut guest, &mut samples), Ok(2));
    assert_eq!(samples[..3], [1, -1, 0]);
    assert!(screen.show(&mut |_| {}));
    assert_eq!(gives(&mut guest, &mut samples), Err(End::Nonsense));
    assert_eq!(room.run(tell(&mut guest, Event::Wake, NOW, |_| ())), Err(End::Nonsense));
    assert_eq!(heard.take(), notes);
}

#[test]
fn an_app_reads_what_the_device_says_of_itself() {
    let expects = |what: &'static [u8], mut then: Step| -> Step {
        Box::new(move |desk, length| {
            assert_eq!(&desk[..length], what);
            then(desk, length)
        })
    };
    let steps = vec![
        asks(Request::Fact(Fact::Version)),
        expects(b"\0\x01\x03\x001.0", asks(Request::Fact(Fact::Chip))),
        expects(b"\0\0", asks(Request::BatteryDetails)),
        expects(b"\0\x01\x01\0\xFF\xFF\x03\0\x04\0\x05\0\x06", asks(Request::Modules)),
        // The second port, the first one, and the number of the pin.
        expects(b"\0\x01\0\x04", says(Did::Stay, None)),
    ];
    let (room, screen) = (Room::new(), Screen::new());
    let window = &Window::shut();
    let mut guest = Guest::new(script(steps), room.home(), &room.served, Mute, Known, &screen, window);
    assert_eq!(room.run(tell(&mut guest, Event::CardChanged, NOW, |_| ())), Ok(()));
}

/// The file from before stays, whatever the app does instead of the end of a new one.
#[test]
fn a_file_that_is_half_saved_is_never_there() {
    let save = || asks(Request::Save { name: "old.txt", over: Over::Itself });
    let go_on = |then| hears("it takes a piece", Ok(()), then);
    let ends: Vec<(Step, End)> = vec![
        (Box::new(|_, _| Left::Hung), End::Hung),
        (Box::new(|_, _| Left::Broke(Fault::Stack)), End::Broke(Fault::Stack)),
        (says(Did::Stay, None), End::Nonsense),
        (asks(Request::Delete { name: "old.txt" }), End::Nonsense),
        (save(), End::Nonsense),
        (Box::new(|_, _| left(Call::Ask, REQUEST + 1)), End::Nonsense),
    ];
    let room = Room::new();
    for (step, end) in ends {
        assert_eq!(room.play(vec![save(), go_on(asks(Request::Piece(b"after"))), go_on(step)]), Err(end));
        assert_eq!(room.device.card.file("apps_data/mine/old.txt"), Some(b"before".to_vec()));
    }
    // What fills a piece is the app's own code, so this is where it may notice a mistake of its own.
    for pieces in 0..2 {
        let mut steps = vec![save()];
        steps.extend((0..pieces).map(|_| go_on(asks(Request::Piece(b"after")))));
        steps.push(go_on(Box::new(|_, _| left(Call::Fail, 0x1a2c))));
        assert_eq!(room.play(steps), Err(End::Failed(0x1a2c)));
        assert_eq!(room.device.card.file("apps_data/mine/old.txt"), Some(b"before".to_vec()));
    }
    let whole = vec![
        save(),
        go_on(asks(Request::Piece(b"aft"))),
        go_on(asks(Request::Piece(b"er"))),
        go_on(asks(Request::Keep)),
        go_on(says(Did::Stay, None)),
    ];
    assert_eq!(room.play(whole), Ok(()));
    assert_eq!(room.device.card.file("apps_data/mine/old.txt"), Some(b"after".to_vec()));
}

#[test]
fn a_length_or_a_call_that_no_app_has_ends_it() {
    let room = Room::new();
    let of = |number, length| -> Step { Box::new(move |_, _| Left::Called { number, length }) };
    for step in [
        of(0, DESK as u32 + 1),
        of(0, u32::MAX),
        of(0, 0),
        of(1, REQUEST as u32 + 1),
        of(1, u32::MAX),
        of(1, 0),
        of(4, 0),
        of(u32::MAX, 0),
        asks(Request::Piece(b"that nobody waits for")),
        asks(Request::Keep),
    ] {
        assert_eq!(room.play(vec![step]), Err(End::Nonsense));
    }
}

/// The desk is the app's memory, so what was looked at there may be something else a moment later. Each message is used as
/// it was at the one time that it was copied.
#[test]
fn what_changes_after_it_was_copied_changes_nothing() {
    let room = Room::new();
    let name = "new.txt";
    let steps = vec![
        asks(Request::Save { name, over: Over::Nothing }),
        asks(Request::Piece(b"right")),
        asks(Request::Keep),
        says(Did::Moved, Some(9000)),
    ];
    let screen = Screen::new();
    let window = &Window::shut();
    let mut guest = Guest::new(Restless(script(steps)), room.home(), &room.served, Mute, Mute, &screen, window);
    // Something may be on the desk only once for each turn of the app, and the firmware writes what it says there too.
    let did = room.run(tell(&mut guest, Event::Wake, NOW, |did| did == Did::Moved));
    assert_eq!(did, Ok(true));
    assert_eq!(room.device.card.file("apps_data/mine/new.txt"), Some(b"right".to_vec()));
    assert_eq!((screen.wakes(), screen.keeps_light()), (Some(9000), true));
    assert!(screen.show(&mut |_| {}));
}

#[test]
fn an_app_that_is_over_stays_over() {
    let room = Room::new();
    let screen = Screen::new();
    let window = &Window::shut();
    let steps = vec![says(Did::Stay, None), says(Did::Closed, None)];
    let mut guest = Guest::new(script(steps), room.home(), &room.served, Mute, Mute, &screen, window);
    let mut hears = |event| room.run(tell(&mut guest, event, NOW, |_| ()));
    assert_eq!(hears(Event::Wake), Ok(()));
    assert_eq!(hears(Event::Back), Ok(()));
    assert_eq!(hears(Event::Wake), Err(End::Stopped));

    /// Never comes out.
    struct Forever([u8; DESK]);
    impl Cage for Forever {
        fn desk(&mut self) -> &mut [u8] {
            &mut self.0
        }
        async fn run(&mut self, _: Gets, _: usize) -> Left {
            pending().await
        }
    }
    let window = &Window::shut();
    let mut guest = Guest::new(Forever([0; DESK]), room.home(), &room.served, Mute, Mute, &screen, window);
    room.run(select(tell(&mut guest, Event::Wake, NOW, |_| ()), async {}));
    assert_eq!(room.run(tell(&mut guest, Event::Wake, NOW, |_| ())), Err(End::Stopped));
}

#[test]
fn an_app_does_not_say_that_something_is_sent() {
    let room = Room::new();
    let screen = Screen::new();
    let window = &Window::shut();
    let mut guest = Guest::new(
        script(vec![says(Did::Says(Signal::Sending), None)]),
        room.home(),
        &room.served,
        Mute,
        Mute,
        &screen,
        window,
    );
    assert_eq!(room.run(tell(&mut guest, Event::Wake, NOW, |did| did == Did::Moved)), Ok(true));
}

/// Also when the clock goes round, and for a time that is over.
#[test]
fn an_app_sleeps_a_little_between_two_turns() {
    let room = Room::new();
    let screen = Screen::new();
    for (time, wakes, then) in [
        (5000, 5000, 5010),
        (5000, 4000, 5010),
        (5000, 5500, 5500),
        (u32::MAX - 3, 1, 6),
        (u32::MAX - 3, 50, 50),
        (3, u32::MAX - 100, 13),
    ] {
        let window = &Window::shut();
        let mut guest = Guest::new(
            script(vec![says(Did::Progress, Some(wakes))]),
            room.home(),
            &room.served,
            Mute,
            Mute,
            &screen,
            window,
        );
        assert_eq!(room.run(tell(&mut guest, Event::Wake, Now { time, ..NOW }, |_| ())), Ok(()));
        assert_eq!(screen.wakes(), Some(then), "{time}, {wakes}");
    }
}

#[test]
fn what_an_app_hears_does_not_put_off_what_it_waits_for() {
    let room = Room::new();
    let screen = Screen::new();
    let steps = (0..4).map(|_| says(Did::Stay, Some(5000))).collect();
    let window = &Window::shut();
    let mut guest = Guest::new(script(steps), room.home(), &room.served, Mute, Mute, &screen, window);
    for (time, event, then) in [
        (4995, Event::Wake, 5005),
        (5003, Event::ClockSet, 5005),
        (5020, Event::ClockSet, 5005),
        (5021, Event::Wake, 5031),
    ] {
        assert_eq!(room.run(tell(&mut guest, event, Now { time, ..NOW }, |_| ())), Ok(()));
        assert_eq!(screen.wakes(), Some(then), "{time}");
    }
}

/// Whoever types asks again and again, and the last ones are fewer.
#[test]
fn an_app_gives_strokes_and_its_screen_stays() {
    let room = Room::new();
    let gives = |count: usize| -> Step {
        Box::new(move |desk: &mut [u8], _| {
            let length = write(desk, |to| {
                to.put(count as u8);
                (0..count).for_each(|_| to.put(Stroke::Letter('a')));
            });
            left(Call::Next, length)
        })
    };
    let steps = vec![
        says(Did::Stay, Some(9000)),
        asks(Request::RandomBytes { most: 4 }),
        hears("a chip that gives none", Ok(()), gives(2)),
        gives(3),
    ];
    let screen = Screen::new();
    let window = &Window::shut();
    let mut guest = Guest::new(script(steps), room.home(), &room.served, Mute, Mute, &screen, window);
    let mut into = [Stroke::Rest(0); 2];
    room.run(async {
        assert_eq!(tell(&mut guest, Event::Wake, NOW, |_| ()).await, Ok(()));
        let typed = comes(&mut guest, window.strokes(7, &mut into)).await;
        assert_eq!(typed, (Ok(None), Some(&[Stroke::Letter('a'); 2][..])));
        assert_eq!(screen.wakes(), Some(9000));
        let typed = comes(&mut guest, window.strokes(9, &mut into)).await;
        assert_eq!(typed, (Err(End::Nonsense), None), "more than it was asked for");
    });
}

/// A call that nobody can do has its answer too. One that is no role is not one to go on from where somebody reads it.
#[test]
fn the_hardware_answers_and_the_app_goes_on() {
    let room = Room::new();
    let expects = |answer, then| driver::expects(Some(answer), then);
    let refused = |then| expects(Err(Refusal::NotPossible), then);
    let ask = |ask: OnBluetooth<'static>| -> Step {
        Box::new(move |desk, _| {
            let length = write(desk, |to| {
                to.put(Request::Bluetooth(Rest::FOLLOWS));
                to.put(ask);
            });
            left(Call::Ask, length)
        })
    };
    /// It has all of them, and does nothing with any.
    struct Idle;
    impl Drivers for Idle {}
    let all = Rights::NONE.with(Right::Accessory);
    let play = |steps, is_there| {
        let (screen, window) = (Screen::new(), &Window::new(all, all));
        let mut guest = Guest::new(script(steps), room.home(), &room.served, Mute, Mute, &screen, window);
        let app = tell(&mut guest, Event::Wake, NOW, |_| ());
        room.run(async { if is_there { with(window, Idle, app).await } else { app.await } })
    };
    let steps = || vec![ask(OnBluetooth::Forget), refused(ask(OnBluetooth::Forget)), refused(says(Did::Stay, None))];
    assert_eq!(play(steps(), false), Ok(()));
    assert_eq!(play(steps(), true), Ok(()));

    // One that comes when the app first asks for it, and could not the time before.
    let (screen, window) = (Screen::new(), &Window::new(all, all));
    let broken = expects(Err(Refusal::Broken), ask(OnBluetooth::Forget));
    let steps = vec![ask(OnBluetooth::Forget), broken, refused(says(Did::Stay, None))];
    let mut guest = Guest::new(script(steps), room.home(), &room.served, Mute, Mute, &screen, window);
    let lacks = || poll_fn(|cx| window.poll_lacks(cx, Can::BLUETOOTH));
    let brings = async {
        lacks().await;
        window.cannot(Refusal::Broken);
        lacks().await;
        serve_app(window, &mut Idle, &mut [0; REQUEST]).await
    };
    let app = async { select(brings, tell(&mut guest, Event::Wake, NOW, |_| ())).await };
    assert!(matches!(room.run(app), Either::Second(Ok(()))));
    let bad = Box::new(|desk: &mut [u8], _| {
        let length = write(desk, |to| {
            to.put(Request::Bluetooth(Rest::FOLLOWS));
            // A role, and a number that none has.
            to.raw(&[0, 1, 0, 9]);
        });
        left(Call::Ask, length)
    });
    assert_eq!(play(vec![ask(OnBluetooth::Forget), refused(bad)], true), Err(End::Nonsense));
}

/// Writes down what gets into the log, up to what matters.
struct Book<'a>(&'a RefCell<Vec<(LogLevel, String)>>);

impl Slots for Book<'_> {}

impl kit::Device for Book<'_> {
    fn light(&mut self, _: Option<Glow>) {}

    fn blink(&mut self, _: Rgb, _: u16) {}

    fn vibrate(&mut self, _: &[u16]) -> usize {
        0
    }

    fn backlight(&mut self, _: Option<u8>) {}

    fn random_bytes(&mut self, _: &mut [u8]) -> Result<(), NoRandom> {
        Err(NoRandom)
    }

    fn did(&mut self, _: Deed) {}

    fn log_level(&mut self) -> Option<LogLevel> {
        Some(LogLevel::Info)
    }

    fn log(&mut self, level: LogLevel, text: &str) {
        self.0.borrow_mut().push((level, text.to_owned()));
    }

    fn micros(&mut self) -> u32 {
        0
    }
}

/// A line that ends in the middle could look like one of the firmware, and a terminal does what some letters say.
#[test]
fn the_log_has_what_an_app_says_in_one_line_and_why_it_ended() {
    let room = Room::new();
    let says = |level, text| asks(Request::Log { level, text });
    let fails: Step = Box::new(|_, _| left(Call::Fail, 0x1a2c));
    let steps = vec![says(LogLevel::Info, "one\r\n\x1b[31mtwo"), says(LogLevel::Debug, "too much"), fails];
    let (log, screen) = (RefCell::new(Vec::new()), Screen::new());
    let window = &Window::shut();
    let mut guest = Guest::new(script(steps), room.home(), &room.served, Mute, Book(&log), &screen, window);
    assert_eq!(room.run(tell(&mut guest, Event::Wake, NOW, |_| ())), Err(End::Failed(0x1a2c)));
    drop(guest);
    let expected = [(LogLevel::Info, "one   [31mtwo"), (LogLevel::Error, "It failed at 0x1a2c")];
    assert_eq!(log.into_inner(), expected.map(|(level, text)| (level, text.to_owned())));
}

/// Whatever the app says, only the person has something else opened, and only what the app may read.
#[test]
fn nothing_opens_by_itself() {
    let room = Room::new();
    let open = Did::Open { file: "old.txt", comes_back: true };
    let screen = Screen::new();
    for (event, wanted) in [(Event::Back, open), (Event::Wake, Did::Closed)] {
        let window = &Window::shut();
        let mut guest =
            Guest::new(script(vec![says(open, None)]), room.home(), &room.served, Mute, Mute, &screen, window);
        assert_eq!(room.run(tell(&mut guest, event, NOW, |did| did == wanted)), Ok(true));
        assert_eq!(room.run(tell(&mut guest, Event::Wake, NOW, |_| ())), Err(End::Stopped));
    }
    let home = room.home();
    let whole = |file| home.whole(file).map(|file| file.as_str().to_owned());
    assert_eq!(whole("old.txt"), Ok("/ext/apps_data/mine/old.txt".to_owned()));
    assert_eq!(whole("/ext/nfc/Casa.nfc"), Ok("/ext/nfc/Casa.nfc".to_owned()));
    assert_eq!(whole("/ext/apps_data/other/secret.txt"), Err(Trouble::NotAllowed));
    assert_eq!(whole("/assets/a.txt"), Err(Trouble::BadName));
}

#[test]
fn a_key_of_the_chip_is_used_only_where_it_is_an_apps() {
    let room = Room::new();
    let use_slot = |slot| asks(Request::UseSlot { slot, crypt: Crypt::Encrypt, start: [0; 16], blocks: &[1; 32] });
    let sees = |answer: Vec<u8>, mut then: Step| -> Step {
        Box::new(move |desk, length| {
            assert_eq!(desk[..length], answer);
            then(desk, length)
        })
    };
    let steps = vec![
        asks(Request::OwnKey),
        sees([&[0, 0][..], &[7; 32]].concat(), use_slot(12)),
        sees([&[0, 0][..], &[2; 32]].concat(), use_slot(11)),
        // Nothing of the blocks comes back.
        sees(vec![0, 1, 0], use_slot(13)),
        sees(vec![0, 1, 0], says(Did::Stay, None)),
    ];
    assert_eq!(room.play(steps), Ok(()));
    let half = asks(Request::UseSlot { slot: 12, crypt: Crypt::Encrypt, start: [0; 16], blocks: &[1; 17] });
    assert_eq!(room.play(vec![half]), Err(End::Nonsense));
    let many = asks(Request::UseSlot { slot: 12, crypt: Crypt::Encrypt, start: [0; 16], blocks: &[1; 17 * 16] });
    assert_eq!(room.play(vec![many]), Err(End::Nonsense));
}
