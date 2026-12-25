// SPDX-License-Identifier: GPL-3.0-only

//! What an app may say and ask, with a made-up app that says anything, and files on a card in memory.

use std::{cell::RefCell, collections::VecDeque, future::Future, future::pending};

use embassy_futures::select::select;
use oxiflipper_calls::{Call, Crosses, DESK, Did, Event, REQUEST, Reader, Request, Writer, entries, read_reply};
use oxiflipper_design::{Signal, Turn};
use oxiflipper_kit::{Language, Over, Trouble};
use oxiflipper_ports::{Desk, Files, Slot, serve};
use oxiflipper_pretend::{Device, Tasks};
use oxiflipper_sandbox::{Cage, End, Fault, Guest, Home, Left, Now, Screen};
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
        [None::<u8>; 4].into_iter().for_each(|part| to.put(part));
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

const NOW: Now = Now { time: 5000, language: Language::English, turn: Turn::Landscape };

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
                let mut storage = Storage::new(self.device.card.clone());
                serve(&mut storage, &[&self.desks[0], &self.desks[1]], &self.device.clock).await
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
        Home::new(Files::new(&self.desks[0]), "mine", Some("/nfc/Casa.nfc")).expect("the names are short")
    }

    /// The end of the app after these steps, or that it goes on.
    fn play(&self, steps: Vec<Step>) -> Result<(), End> {
        let screen = Screen::new();
        self.run(Guest::new(script(steps), self.home(), &screen).tell(Event::Wake, NOW, |_| ()))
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
    let home = Home::new(Files::new(&room.desks[0]), "new", None).expect("the name is short");
    let end = room.run(Guest::new(script(steps), home, &screen).tell(Event::Wake, NOW, |_| ()));
    assert_eq!(end, Ok(()));
    assert_eq!(room.device.card.names("apps_data/new"), ["b.txt"]);
    assert_eq!(room.device.card.file("apps_data/new/b.txt"), Some(b"mine".to_vec()));
}

#[test]
fn the_file_that_the_person_chose_can_only_be_read() {
    let room = Room::new();
    let name = "/nfc/Casa.nfc";
    let steps = vec![
        asks(Request::Read { name, from: 1, most: 16 }),
        Box::new(move |desk: &mut [u8], length| {
            assert_eq!(&desk[..length], b"\0ard");
            asks(Request::Save { name, over: Over::Itself })(desk, length)
        }),
        hears("save", Err(Trouble::BadName), asks(Request::Delete { name })),
        hears("delete", Err(Trouble::BadName), says(Did::Stay, None)),
    ];
    assert_eq!(room.play(steps), Ok(()));
    assert_eq!(room.device.card.file("nfc/Casa.nfc"), Some(b"card".to_vec()));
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
    let mut guest = Guest::new(script(steps.collect()), room.home(), &screen);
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
        let end = room.run(Guest::new(script(steps), room.home(), &screen).tell(Event::Wake, NOW, |_| ()));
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
    let mut guest = Guest::new(Restless(script(steps)), room.home(), &screen);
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
    let mut guest = Guest::new(script(vec![says(Did::Stay, None), says(Did::Closed, None)]), room.home(), &screen);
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
    let mut guest = Guest::new(Forever([0; DESK]), room.home(), &screen);
    room.run(select(guest.tell(Event::Wake, NOW, |_| ()), async {}));
    assert_eq!(room.run(guest.tell(Event::Wake, NOW, |_| ())), Err(End::Stopped));
}

#[test]
fn an_app_does_not_say_that_something_is_sent() {
    let room = Room::new();
    let screen = Screen::new();
    let mut guest = Guest::new(script(vec![says(Did::Says(Signal::Sending), None)]), room.home(), &screen);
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
        let mut guest = Guest::new(script(vec![says(Did::Progress, Some(wakes))]), room.home(), &screen);
        assert_eq!(room.run(guest.tell(Event::Wake, Now { time, ..NOW }, |_| ())), Ok(()));
        assert_eq!(screen.wakes(), Some(then), "{time}, {wakes}");
    }
}
