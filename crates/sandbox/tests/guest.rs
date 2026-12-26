// SPDX-License-Identifier: GPL-3.0-only

//! What an app may say and ask, with a made-up app that says anything, and files on a card in memory.

use std::{cell::RefCell, collections::VecDeque, future::Future, future::pending};

use embassy_futures::select::select;
use oxiflipper_calls::{
    Call, Called, Crosses, DESK, Did, Event, KeyUse, Learned, Many, Packed, REQUEST, Reader, Request, RfidUse, TRAIN,
    Tune, Use, WireAnswer, WireUse, Writer, entries, read_reply,
};
use oxiflipper_design::{Action, Key, Signal, Touch, Turn};
use oxiflipper_kit::{
    self as kit, Ban, Battery, Clock, DateTime, Deed, Glow, Hours, KeyRole, Language, Lasts, News, NoRandom, Note,
    Order, Over, Part, Pin, Pitch, Refusal, Rgb, Right, Rights, SAMPLES, Sound, Stroke, Trouble, Units, WireTalk,
    bluetooth::Name,
    rfid::{
        Card, Demodulation, Protocol,
        t5577::{Block, Page},
    },
    signal::Pulse,
};
use oxiflipper_ports::{Desk, Files, Slot, serve};
use oxiflipper_pretend::{Device, Tasks};
use oxiflipper_sandbox::{Cage, Drivers, End, Fault, Guest, Home, Left, Now, Screen, Train};
use oxiflipper_storage::Storage;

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

    async fn call(&mut self, length: usize) -> Left {
        self.next(length)
    }

    async fn go_on(&mut self, length: usize) -> Left {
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

    async fn call(&mut self, length: usize) -> Left {
        let left = self.0.next(length);
        self.0.is_restless = false;
        left
    }

    async fn go_on(&mut self, length: usize) -> Left {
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

/// A page with a word, and nothing else that a screen can have.
fn screen() -> Vec<u8> {
    let mut bytes = [0; 64];
    let length = write(&mut bytes, |to| {
        to.put(false);
        to.put("Title");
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
}

struct Room {
    device: Device,
    desks: [Desk; 2],
}

impl Room {
    fn new() -> Self {
        let room = Self { device: Device::new(), desks: [Desk::new(), Desk::new()] };
        room.device.card.put("nfc/Casa.nfc", b"card");
        room.device.card.put("apps_data/other/secret.txt", b"theirs");
        room.device.card.put("apps_data/mine/old.txt", b"before");
        room
    }

    /// Lets something use the card until it is done.
    fn run<T>(&self, work: impl Future<Output = T>) -> T {
        let done = RefCell::new(None);
        {
            let mut tasks = Tasks::new();
            tasks.add(async {
                let storage = RefCell::new(Storage::new(self.device.card.clone()));
                serve(async || storage.borrow_mut(), &[&self.desks[0], &self.desks[1]], &self.device.clock).await
            });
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
        let files = Files::new(&self.desks[0]);
        Home::new(files, "mine", rights, Some("/ext/nfc/Casa.nfc")).expect("the names are short")
    }

    /// The end of the app after these steps, or that it goes on.
    fn play(&self, steps: Vec<Step>) -> Result<(), End> {
        let screen = Screen::new();
        self.run(Guest::new(script(steps), self.home(), Mute, Mute, &screen).tell(Event::Wake, NOW, |_| ()))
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
    let home = Home::new(Files::new(&room.desks[0]), "new", Rights::NONE, None).expect("the name is short");
    let end = room.run(Guest::new(script(steps), home, Mute, Mute, &screen).tell(Event::Wake, NOW, |_| ()));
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
        let guest = &mut Guest::new(script(steps), room.home_with(rights), Mute, Mute, &screen);
        assert_eq!(room.run(guest.tell(Event::Wake, NOW, |_| ())), Ok(()));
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
        hears("replace", Ok(()), asks(Request::Make { name: "log/disk.img", size: 3_000 })),
        hears("make", Ok(()), asks(Request::Make { name: "log/disk.img", size: 1 })),
        hears("there is one", Err(Trouble::Taken), says(Did::Stay, None)),
    ];
    assert_eq!(room.play(steps), Ok(()));
    assert_eq!(room.device.card.names("apps_data/mine"), ["log"]);
    assert_eq!(room.device.card.file("apps_data/mine/log/disk.img").map(|bytes| bytes.len()), Some(3_000));
    assert_eq!(room.device.card.file("apps_data/mine/log/new.txt"), Some(b"befo!! and after".to_vec()));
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
    let mut guest = Guest::new(script(steps), room.home(), Heard(&heard), Mute, &screen);
    assert_eq!(room.run(guest.tell(Event::Wake, NOW, |did| did == Did::Moved)), Ok(true));
    let mut samples = [0; SAMPLES];
    assert_eq!(room.run(guest.samples(NOW, &mut samples)), Ok(2));
    assert_eq!(samples[..3], [1, -1, 0]);
    assert!(screen.show(&mut |_| {}));
    assert_eq!(room.run(guest.samples(NOW, &mut samples)), Err(End::Nonsense));
    assert_eq!(room.run(guest.tell(Event::Wake, NOW, |_| ())), Err(End::Nonsense));
    assert_eq!(heard.take(), notes);
}

#[test]
fn a_long_folder_comes_in_several_answers() {
    let room = Room::new();
    let names: Vec<String> = (0..60).map(|number| format!("{number} is a name with some letters.txt")).collect();
    for name in &names {
        room.device.card.put(&format!("apps_data/mine/many/{name}"), b"1");
    }
    let found = std::rc::Rc::new(RefCell::new(Vec::new()));
    let steps = (0..4).map(|_| {
        let found = found.clone();
        let look = move |desk: &mut [u8], length: usize| {
            let mut from = Reader::new(&desk[..length]);
            if !found.borrow().is_empty() || length > 200 {
                assert_eq!(read_reply(&mut from), Ok(Ok(())));
                let is_all = bool::read(&mut from).expect("it says whether that was all");
                let names = entries(&mut from).map(|entry| entry.expect("an entry").name.to_owned());
                found.borrow_mut().extend(names);
                if is_all {
                    return says(Did::Stay, None)(desk, 0);
                }
            }
            let from = found.borrow().len() as u16;
            let length = write(desk, |to| to.put(Request::List { folder: "many", from }));
            left(Call::Ask, length)
        };
        Box::new(look) as Step
    });
    // The first one only asks.
    let screen = Screen::new();
    let mut guest = Guest::new(script(steps.collect()), room.home(), Mute, Mute, &screen);
    let end = room.run(guest.tell(Event::Back, NOW, |_| ()));
    assert_eq!(end, Ok(()));
    let mut found = found.take();
    found.sort_by_key(|name| names.iter().position(|other| other == name));
    assert_eq!(found, names);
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
        steps.push(go_on(Box::new(|desk, _| left(Call::Fail, write(desk, |to| to.raw(b"app.rs:7"))))));
        let screen = Screen::new();
        let end = room.run(Guest::new(script(steps), room.home(), Mute, Mute, &screen).tell(Event::Wake, NOW, |_| ()));
        let mut place = String::new();
        screen.place(&mut |text| place.push_str(text));
        assert_eq!((end, place.as_str()), (Err(End::Failed), "app.rs:7"));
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
        of(3, 0),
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
    let mut guest = Guest::new(Restless(script(steps)), room.home(), Mute, Mute, &screen);
    // Something may be on the desk only once for each turn of the app, and the firmware writes what it says there too.
    let did = room.run(guest.tell(Event::Wake, NOW, |did| did == Did::Moved));
    assert_eq!(did, Ok(true));
    assert_eq!(room.device.card.file("apps_data/mine/new.txt"), Some(b"right".to_vec()));
    assert_eq!((screen.wakes(), screen.keeps_light()), (Some(9000), true));
    assert!(screen.show(&mut |_| {}));
}

#[test]
fn an_app_that_is_over_stays_over() {
    let room = Room::new();
    let screen = Screen::new();
    let mut guest =
        Guest::new(script(vec![says(Did::Stay, None), says(Did::Closed, None)]), room.home(), Mute, Mute, &screen);
    let mut tell = |event| room.run(guest.tell(event, NOW, |_| ()));
    assert_eq!(tell(Event::Wake), Ok(()));
    assert_eq!(tell(Event::Back), Ok(()));
    assert_eq!(tell(Event::Wake), Err(End::Stopped));

    /// Never comes out.
    struct Forever([u8; DESK]);
    impl Cage for Forever {
        fn desk(&mut self) -> &mut [u8] {
            &mut self.0
        }
        async fn call(&mut self, _: usize) -> Left {
            pending().await
        }
        async fn go_on(&mut self, _: usize) -> Left {
            pending().await
        }
    }
    let mut guest = Guest::new(Forever([0; DESK]), room.home(), Mute, Mute, &screen);
    room.run(select(guest.tell(Event::Wake, NOW, |_| ()), async {}));
    assert_eq!(room.run(guest.tell(Event::Wake, NOW, |_| ())), Err(End::Stopped));
}

#[test]
fn an_app_does_not_say_that_something_is_sent() {
    let room = Room::new();
    let screen = Screen::new();
    let mut guest = Guest::new(script(vec![says(Did::Says(Signal::Sending), None)]), room.home(), Mute, Mute, &screen);
    assert_eq!(room.run(guest.tell(Event::Wake, NOW, |did| did == Did::Moved)), Ok(true));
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
        let mut guest = Guest::new(script(vec![says(Did::Progress, Some(wakes))]), room.home(), Mute, Mute, &screen);
        assert_eq!(room.run(guest.tell(Event::Wake, Now { time, ..NOW }, |_| ())), Ok(()));
        assert_eq!(screen.wakes(), Some(then), "{time}, {wakes}");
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
    let mut guest = Guest::new(script(steps), room.home(), Mute, Mute, &screen);
    let mut into = [Stroke::Rest(0); 2];
    room.run(async {
        assert_eq!(guest.tell(Event::Wake, NOW, |_| ()).await, Ok(()));
        assert_eq!(guest.strokes(NOW, 7, &mut into).await, Ok(&[Stroke::Letter('a'); 2][..]));
        assert_eq!(screen.wakes(), Some(9000));
        assert_eq!(guest.strokes(NOW, 9, &mut into).await, Err(End::Nonsense), "more than it was asked for");
    });
}

/// Writes down what it is asked for, and does all of it.
#[derive(Default)]
struct Bench {
    done: RefCell<Vec<String>>,
    pulses: RefCell<Vec<Pulse>>,
    keeps: bool,
}

impl Drivers for &Bench {
    async fn stop(&mut self, part: Part) {
        self.done.borrow_mut().push(format!("stop {part:?}"));
    }

    fn keeps_sending(&self, _: Part) -> bool {
        self.keeps
    }

    async fn rfid(&mut self, work: RfidUse<'_>, pulses: &mut impl Train) -> Result<(), Refusal> {
        let mut count = 0;
        while let Some(piece) = pulses.next().await {
            count += piece.len();
            self.pulses.borrow_mut().extend_from_slice(piece);
        }
        if count < work.pulses() {
            return Err(Refusal::Damaged);
        }
        self.done.borrow_mut().push(format!("{work:?}"));
        Ok(())
    }

    async fn contact_key(&mut self, work: KeyUse<'_>) -> Result<(), Refusal> {
        self.done.borrow_mut().push(format!("{work:?}"));
        Ok(())
    }

    async fn one_wire(&mut self, work: WireUse<'_>, read: &mut [u8]) -> Result<WireAnswer, Refusal> {
        self.done.borrow_mut().push(format!("{work:?}"));
        read.fill(7);
        Ok(WireAnswer::Done)
    }
}

fn put_use(to: &mut Writer<'_>, work: Use<'_>) {
    to.put(Request::Use(Packed::new(work, &mut [0; REQUEST]).expect("it is short")));
}

fn uses(work: Use<'static>) -> Step {
    Box::new(move |desk, _| left(Call::Ask, write(desk, |to| put_use(to, work))))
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
            to.put("Blank");
            to.put(false);
            to.put(Some(action));
            [None::<u8>; 5].into_iter().for_each(|part| to.put(part));
            to.put(5_u8);
            to.put("Word");
        });
        left(Call::Next, length)
    })
}

/// Looks at how the use before went, and at what else it gave.
fn went(refusal: Option<Refusal>, given: &'static [u8], mut then: Step) -> Step {
    Box::new(move |desk, length| {
        let mut from = Reader::new(&desk[..length]);
        assert_eq!(read_reply(&mut from), Ok(Ok(())));
        assert_eq!((from.take(), from.rest()), (Ok(refusal), given));
        then(desk, length)
    })
}

const CARDS: Rights = Rights::NONE.with(Right::Card).with(Right::Pins);

#[test]
fn what_sends_takes_the_right_and_a_key_that_says_so() {
    let room = Room::new();
    let card = Card::new(Protocol::Em4100, &[1; 5]).expect("it has five bytes");
    let block = Block { page: Page::First, at: 3, data: 7 };
    let (read, write) = (Use::Rfid(RfidUse::Read), Use::Rfid(RfidUse::Write(card)));
    let lock = Use::Rfid(RfidUse::LockBlock { block, password: None });
    let open = Use::OneWire(WireUse::Open(Pin::C1));
    let commands = Many::new(&[]);
    let be = Use::OneWire(WireUse::Be { pin: Pin::C1, number: [1; 8], knows_overdrive: false, commands });
    let (looks, sends) = (Action::press("Write"), Action::press("Write").sends());
    let (ok, up) = (Event::Touch { touch: Touch::Release(Key::Ok), is_ok: true }, Touch::Press(Key::Up));
    let up = Event::Touch { touch: up, is_ok: false };
    let key = Some(Refusal::NotAllowed(Ban::Key));
    let right = |right| Some(Refusal::NotAllowed(Ban::Right(right)));
    for (action, event, named, given, keeps, work, refusal) in [
        (sends, ok, CARDS, CARDS, false, write, None),
        (sends, up, CARDS, CARDS, false, write, key),
        (sends, Event::Wake, CARDS, CARDS, false, write, key),
        (looks, ok, CARDS, CARDS, false, write, key),
        (looks, Event::Wake, CARDS, CARDS, true, write, None),
        // To send, it is enough that the app names the right.
        (sends, ok, CARDS, Rights::NONE, false, write, None),
        (sends, ok, Rights::NONE, CARDS, false, write, right(Right::Card)),
        (looks, Event::Wake, CARDS, CARDS, false, read, None),
        (looks, Event::Wake, CARDS, Rights::NONE, false, read, right(Right::Card)),
        // A lock is for ever.
        (sends, ok, CARDS, CARDS, true, lock, key),
        (sends.commits(), ok, CARDS, CARDS, false, lock, None),
        (looks, Event::Wake, CARDS, CARDS, false, open, None),
        (looks, Event::Wake, CARDS, CARDS, false, be, key),
        (sends, ok, CARDS, CARDS, false, be, None),
        (sends, ok, CARDS, Rights::NONE, false, be, right(Right::Pins)),
        (looks, Event::Wake, CARDS, CARDS, true, Use::KeepSending(Part::Usb), Some(Refusal::NotPossible)),
        (looks, Event::Wake, Rights::NONE, Rights::NONE, false, Use::Stop(Part::Rfid), None),
    ] {
        let (screen, bench) = (Screen::new(), Bench { keeps, ..Bench::default() });
        let given_too: &[u8] = if matches!(work, Use::OneWire(_)) && refusal.is_none() { &[0] } else { &[] };
        // What it asks for is in the test, and a step stays for as long as the app.
        let bytes = {
            let mut bytes = [0; REQUEST];
            let length = self::write(&mut bytes, |to| put_use(to, work));
            bytes[..length].to_vec()
        };
        let asks: Step = Box::new(move |desk, _| {
            desk[..bytes.len()].copy_from_slice(&bytes);
            left(Call::Ask, bytes.len())
        });
        let steps = vec![offers(action), asks, went(refusal, given_too, says(Did::Stay, None))];
        let guest = Guest::new(script(steps), room.home(), Mute, Mute, &screen);
        let mut guest = guest.with_hardware(&bench, named, given);
        assert_eq!(room.run(guest.tell(Event::Look, NOW, |_| ())), Ok(()));
        assert_eq!(room.run(guest.tell(event, NOW, |_| ())), Ok(()));
        assert_eq!(bench.done.borrow().len(), usize::from(refusal.is_none()), "{work:?} {event:?} {named:?} {given:?}");
    }
}

/// More than one message has room for, and never more than the app said.
#[test]
fn a_long_signal_comes_whole_or_not_at_all() {
    static PULSES: [Pulse; 300] = [Pulse::high(9); 300];
    let room = Room::new();
    let begin = |count| uses(Use::Rfid(RfidUse::BePulses { count, lasts: Lasts::Once }));
    let piece = |count| asks(Request::Pulses(Many::new(&PULSES[..count])));
    let go_on = |then| went(None, &[], then);
    let ok = Event::Touch { touch: Touch::Release(Key::Ok), is_ok: true };
    let play = |steps: Vec<Step>| {
        let (screen, bench) = (Screen::new(), Bench::default());
        let steps = [offers(Action::press("Be").sends())].into_iter().chain(steps).collect();
        let guest = Guest::new(script(steps), room.home(), Mute, Mute, &screen);
        let mut guest = guest.with_hardware(&bench, CARDS, CARDS);
        assert_eq!(room.run(guest.tell(Event::Look, NOW, |_| ())), Ok(()));
        let end = room.run(guest.tell(ok, NOW, |_| ()));
        let has_begun = !bench.done.borrow().is_empty();
        (end, has_begun, bench.pulses.take())
    };
    let stay = || says(Did::Stay, None);
    let whole = vec![begin(300), go_on(piece(128)), go_on(piece(128)), go_on(piece(44)), go_on(stay())];
    assert_eq!(play(whole), (Ok(()), true, PULSES.to_vec()));
    assert_eq!(play(vec![begin(0), go_on(stay())]), (Ok(()), true, vec![]));
    let too_many = vec![begin(2049), went(Some(Refusal::NotPossible), &[], stay())];
    assert_eq!(play(too_many), (Ok(()), false, vec![]));
    for steps in [
        vec![begin(300), go_on(piece(128)), go_on(stay())],
        vec![begin(100), go_on(piece(128))],
        vec![begin(100), go_on(piece(0))],
        vec![piece(1)],
    ] {
        let (end, has_begun, _) = play(steps);
        assert_eq!((end, has_begun), (Err(End::Nonsense), false));
    }
}

#[test]
fn a_driver_gets_no_file_that_the_app_may_not_have() {
    let room = Room::new();
    let (screen, bench) = (Screen::new(), Bench::default());
    let field = Demodulation::Ask.field();
    let record = |file| uses(Use::Rfid(RfidUse::Record { file, field }));
    let key = |file| uses(Use::ContactKey(KeyUse::Be(KeyRole::File(file))));
    let refused = |trouble, then| went(Some(Refusal::File(trouble)), &[], then);
    let steps = vec![
        offers(Action::press("Be").sends()),
        record("/ext/lfrfid/card.ask.raw"),
        refused(Trouble::NotAllowed, record("../other/card.ask.raw")),
        refused(Trouble::BadName, key("/ext/apps_data/other/secret.txt")),
        refused(Trouble::NotAllowed, record("tags/card.ask.raw")),
        // What the person chose may be read.
        went(None, &[], key("/ext/nfc/Casa.nfc")),
        went(None, &[], says(Did::Stay, None)),
    ];
    let guest = Guest::new(script(steps), room.home(), Mute, Mute, &screen);
    let mut guest = guest.with_hardware(&bench, CARDS, CARDS);
    let ok = Event::Touch { touch: Touch::Release(Key::Ok), is_ok: true };
    for event in [Event::Look, ok] {
        assert_eq!(room.run(guest.tell(event, NOW, |_| ())), Ok(()));
    }
    let path = "apps_data/mine/tags/card.ask.raw";
    let done = [
        format!("{:?}", RfidUse::Record { file: path, field }),
        format!("{:?}", KeyUse::Be(KeyRole::File("nfc/Casa.nfc"))),
    ];
    assert_eq!(*bench.done.borrow(), done);
    assert!(room.device.card.names("apps_data/mine").contains(&"tags".to_owned()), "there is a place for it");
}

#[test]
fn an_app_hears_the_news_and_what_a_chip_answers() {
    let room = Room::new();
    let (screen, bench) = (Screen::new(), Bench::default());
    let talk = WireUse::Talk { how: WireTalk::default(), write: &[0xCC, 0xBE], read: 3 };
    let hears = |count: usize, mut then: Step| -> Step {
        Box::new(move |desk, length| {
            let called: Called<'_> = Reader::new(&desk[..length]).take().expect("the firmware wrote it");
            let Event::News(learned) = called.event else { panic!("{called:?}") };
            let Ok(Learned::Pulses(Part::Rfid, pulses)) = learned.open() else { panic!("{learned:?}") };
            assert_eq!(pulses.count(), count);
            then(desk, length)
        })
    };
    let steps = vec![
        hears(TRAIN, says(Did::Moved, None)),
        hears(2, uses(Use::OneWire(talk))),
        went(None, &[0, 7, 7, 7], says(Did::Progress, None)),
        says(Did::Stay, None),
    ];
    let guest = Guest::new(script(steps), room.home(), Mute, Mute, &screen);
    let mut guest = guest.with_hardware(&bench, CARDS, CARDS);
    let mut heard = 0;
    room.run(async {
        let pulses = [Pulse::low(5); TRAIN + 2];
        assert_eq!(guest.news(&News::Pulses(Part::Rfid, &pulses), NOW, |_| heard += 1).await, Ok(true));
        assert_eq!(guest.news(&News::Served(Part::ContactKey), NOW, |_| heard += 1).await, Ok(true));
        assert_eq!(guest.news(&News::Command("on"), NOW, |_| heard += 1).await, Ok(false), "this does not cross yet");
    });
    assert_eq!(heard, 3);
}
