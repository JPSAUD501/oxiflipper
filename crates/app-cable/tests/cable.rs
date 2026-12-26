// SPDX-License-Identifier: GPL-3.0-only

//! An app at a cable that is not there: the roles, the console and who comes first are the real ones, and the computer is
//! the one of the tests of `oxiflipper-usb`.

#![allow(clippy::unwrap_used, reason = "a test that cannot go on has failed")]

use std::{
    cell::{Cell, RefCell},
    fmt::Write,
    future::poll_fn,
    pin::pin,
    rc::Rc,
    task::{Context, Poll},
};

use embassy_futures::{
    poll_once,
    select::{Either, select, select3},
};
use embassy_time::{Duration, Timer};
use oxiflipper_app_cable::{Allowed, AppCable, Role};
use oxiflipper_ccid::{Atr, Status};
use oxiflipper_design::Line;
use oxiflipper_hid::{DiskIdentity, Key, Keyboard as Keys, Report, UsbIdentity};
use oxiflipper_kit::{
    Ban, By, Ending, Endpoint, EndpointKind, Leaves, Missing, News, Part, Refusal, Request, Right, Rights, SmartCard,
    Trouble, Usb, UsbClass, UsbInterface, UsbRole, Way,
};
use oxiflipper_ports::{
    Folder, Path,
    disk::{self, Disk as _, Image, Passed},
};
use oxiflipper_usb::{
    By as For, CardReader, CardRooms, Cards, Claim, Commands, Desk, Device, GAP, Keyboard, LAST_WORDS, Own, OwnRoom,
    READER, Room, Serial, Shape, State, User, Users, Who,
};

#[expect(dead_code, reason = "the tests of the roles use the rest of it")]
#[path = "../../usb/tests/computer/mod.rs"]
mod computer;

use computer::{Cable as Wires, Driver, Refused, run};

const CONSOLE: &str = "Hello from the console";
const GOODBYE: &[u8] = b"Bye";
/// As the computer reads it.
const ENTER: u8 = 0x28;

#[derive(Clone, Copy)]
enum Kind {
    Controls,
    Ports { is_two: bool },
    Own,
    Card,
}

/// The device, with the usual role and a program on it.
struct Flipper {
    users: Users<Kind>,
    wires: Wires,
    desk: RefCell<Rc<Desk>>,
    shape: RefCell<Rc<Shape>>,
    cards: Cards,
    /// How many times a program was told to go.
    told: Cell<u32>,
}

impl Flipper {
    fn new() -> Self {
        let users = Users::new();
        users.plugged(true);
        Self {
            users,
            wires: Wires::default(),
            desk: RefCell::default(),
            shape: RefCell::new(Rc::new(Shape::new())),
            cards: Cards::new(Commands::Short, Box::leak(Box::<CardRooms>::default())),
            told: Cell::new(0),
        }
    }

    fn driver(&self) -> Driver {
        Driver(self.wires.clone())
    }

    /// As in the firmware.
    async fn owner(&self) -> ! {
        loop {
            Timer::after(GAP).await;
            let part = self.users.next().await;
            let desk = self.desk.borrow().clone();
            match part.role {
                None => {
                    let mut room = Room::default();
                    let (mut device, [port]) = Serial::start(self.driver(), &mut room, None);
                    self.during(&mut device, self.console(port)).await;
                }
                Some(Kind::Ports { is_two: false }) => {
                    let mut room = Room::default();
                    let (mut device, [first, second]) = Serial::start(self.driver(), &mut room, None);
                    let role = async { select(self.console(first), desk.serve_ports(&mut [second])).await };
                    self.during(&mut device, role).await;
                }
                Some(Kind::Ports { is_two: true }) => {
                    let mut room = Room::default();
                    let (mut device, mut ports) = Serial::start::<2>(self.driver(), &mut room, None);
                    self.during(&mut device, select(desk.serve_ports(&mut ports), self.users.recalled())).await;
                }
                Some(Kind::Controls) => {
                    let mut room = Room::default();
                    let (mut device, mut keys) = Keyboard::start(self.driver(), &mut room, &READER);
                    let role = async {
                        select(self.users.recalled(), desk.serve_keyboard(&mut keys)).await;
                        select(keys.let_go(), Timer::after(LAST_WORDS)).await;
                    };
                    self.during(&mut device, role).await;
                }
                Some(Kind::Own) => {
                    let (mut room, shape) = (OwnRoom::default(), self.shape.borrow().clone());
                    let (mut device, mut own) = Own::start(self.driver(), &mut room, &shape, &desk);
                    self.during(&mut device, select(own.serve(), self.users.recalled())).await;
                }
                Some(Kind::Card) => {
                    let mut room = Room::default();
                    let (mut device, mut reader) = CardReader::start(self.driver(), &mut room, &READER, &self.cards);
                    self.during(&mut device, select(reader.serve(), self.users.recalled())).await;
                }
            }
        }
    }

    async fn during<'d>(
        &self,
        device: &mut Device<'d, impl oxiflipper_usb::Driver<'d>>,
        role: impl Future<Output: Sized>,
    ) {
        let line = device.line();
        let look = async {
            loop {
                line.here().await;
                self.users.seen(true);
                line.gone().await;
                self.users.seen(false);
            }
        };
        select3(device.run(), look, role).await;
        self.users.seen(false);
    }

    /// One session, of a program that says something and then waits.
    async fn console(&self, mut port: Serial<'_, Driver>) {
        let session = async |port: &mut Serial<'_, Driver>| {
            let guest = self.users.guest();
            port.writer.write(CONSOLE.as_bytes()).await.unwrap();
            guest.recalled().await;
            self.told.set(self.told.get() + 1);
            port.writer.write(GOODBYE).await.unwrap();
        };
        select(port.serve(session), self.users.dismissed()).await;
        _ = select(port.writer.settle(), Timer::after(LAST_WORDS)).await;
    }
}

/// The side of the app, as the firmware has it too.
struct Cable<'f> {
    flipper: &'f Flipper,
    claim: Option<Claim<'f, Kind>>,
    desk: Option<Rc<Desk>>,
    disk: oxiflipper_pretend::Disk,
}

impl oxiflipper_app_cable::Cable for Cable<'_> {
    fn image<'n>(&self, name: &str, _: bool, whole: &'n mut Line) -> Result<Path<'n>, Trouble> {
        if name.starts_with("/ext/apps_data") {
            return Err(Trouble::NotAllowed);
        }
        whole.write_str(name.strip_prefix("/ext/").unwrap()).unwrap();
        Folder::CARD.path(whole.as_str()).map_err(|_| Trouble::BadName)
    }

    fn begin(&mut self, role: Role<'_>, takes_over: bool) -> Result<(), Refusal> {
        let by = if takes_over { For::Person } else { For::Program };
        let kind = match role {
            Role::Controls(_) => Kind::Controls,
            Role::Ports { is_two } => Kind::Ports { is_two },
            Role::Own(class) => {
                let mut shape = Shape::new();
                shape.take(class).ok_or(Refusal::NotPossible)?;
                *self.flipper.shape.borrow_mut() = Rc::new(shape);
                Kind::Own
            }
            Role::Card(..) => Kind::Card,
        };
        let claim = self.flipper.users.claim("App", by, kind).map_err(|_| Refusal::InUse(By::Other))?;
        let desk = Rc::new(Desk::new());
        *self.flipper.desk.borrow_mut() = desk.clone();
        (self.claim, self.desk) = (Some(claim), Some(desk));
        Ok(())
    }

    fn lend(&mut self, image: &Image<'_>, takes_over: bool) -> Result<(), Refusal> {
        self.disk.begin(image, takes_over).map_err(|_| Refusal::InUse(By::Other))
    }

    fn end(&mut self) {
        self.disk.rest();
        (self.claim, self.desk) = (None, None);
    }

    fn user(&self) -> Option<User> {
        self.flipper.users.look().user
    }

    fn state(&self) -> State {
        self.claim.as_ref().map_or(State::Lost, Claim::state)
    }

    fn poll_state(&mut self, cx: &mut Context<'_>, known: State) -> Poll<State> {
        match &self.claim {
            Some(claim) => claim.poll_state(cx, Some(known)),
            None => Poll::Pending,
        }
    }

    fn desk(&self) -> Option<&Desk> {
        self.desk.as_deref()
    }

    fn poll_disk(&mut self, cx: &mut Context<'_>, known: Option<disk::State>) -> Poll<disk::State> {
        self.disk.poll_state(cx, known)
    }

    fn cards(&self) -> &Cards {
        &self.flipper.cards
    }
}

type App<'f> = AppCable<Cable<'f>>;

/// It hears of a key that sends.
fn app<'f>(flipper: &'f Flipper, mut allowed: Allowed) -> App<'f> {
    allowed.set_key(true);
    let disk = oxiflipper_pretend::Device::new().disk;
    AppCable::new(Cable { flipper, claim: None, desk: None, disk }, allowed)
}

fn allowed() -> Allowed {
    let rights = Rights::NONE.with(Right::Accessory).with(Right::Keyboard);
    Allowed::new(rights, rights)
}

async fn hears(app: &mut App<'_>, wanted: News<'_>) {
    poll_fn(|cx| app.poll_news(cx).map(|news| assert_eq!(news, wanted))).await;
}

fn hears_nothing(app: &mut App<'_>) {
    assert!(poll_once(poll_fn(|cx| app.poll_news(cx).map(drop))).is_pending());
}

/// The device goes on for as long as the rest takes.
fn with(work: impl AsyncFnOnce(&Flipper)) {
    let flipper = &Flipper::new();
    run(async {
        let Either::Second(()) = select(flipper.owner(), work(flipper)).await;
    });
}

/// A program at the computer opens the first port, which is the console's.
async fn a_program_comes(wires: &Wires) {
    wires.set_up().await;
    wires.tell(0x21, 0x22, 3, 0, &[]).await.unwrap();
    assert_eq!(wires.read(0x82).await, CONSOLE.as_bytes());
}

const THERE: News<'static> = News::Connected(Part::Usb, true);
const LOST: News<'static> = News::Ended(Part::Usb, Ending::Refused(Refusal::InUse(By::Other)));

fn key(key: Key) -> Report {
    let mut keys = Keys::default();
    keys.keys.press(key);
    Report::Keyboard(keys)
}

#[test]
fn nothing_gets_to_the_cable_that_the_person_did_not_allow() {
    with(async |flipper| {
        let not = |ban| Err(Refusal::NotAllowed(ban));
        let mut stranger = app(flipper, Allowed::new(Rights::NONE.with(Right::Accessory), Rights::NONE));
        assert_eq!(stranger.be(UsbRole::Serial), not(Ban::Right(Right::Accessory)));
        let named = Rights::NONE.with(Right::Keyboard);
        let mut unasked = app(flipper, Allowed::new(named, Rights::NONE));
        assert_eq!(unasked.be(UsbRole::Controls(None)), not(Ban::Right(Right::Keyboard)));

        let mut app = app(flipper, allowed());
        app.set_key(false);
        for role in [UsbRole::Controls(None), UsbRole::Serial] {
            assert_eq!(app.be(role), not(Ban::Key), "it starts by itself");
        }
        app.set_key(true);
        app.set_locked(true);
        assert_eq!(app.be(UsbRole::Controls(None)), not(Ban::Locked));
        app.set_locked(false);
        assert_eq!(app.press(key(Key::ENTER)), not(Ban::Key), "it is no keyboard yet");
        assert_eq!(app.be(UsbRole::Class(&UsbClass::new(UsbIdentity::default(), &[]))), Err(Refusal::NotPossible));
        assert_eq!(flipper.users.look().user, None);
        assert_eq!(app.be(UsbRole::Controls(None)), Ok(()));
        assert_eq!(app.press(key(Key::ENTER)), Err(Refusal::Missing(Missing::Computer)));
    });
}

#[test]
fn a_program_at_work_is_told_before_the_app_gets_the_cable_and_comes_back_after_it() {
    with(async |flipper| {
        let wires = &flipper.wires;
        a_program_comes(wires).await;
        let mut app = app(flipper, allowed());
        assert_eq!(app.be(UsbRole::Serial), Err(Refusal::InUse(By::Other)));
        assert_eq!(app.in_the_way(), Some(User::Program(Who::EMPTY)));
        Timer::after(Duration::from_secs(1)).await;
        assert_eq!(flipper.told.get(), 0, "it goes on until the person says otherwise");

        app.take_over();
        assert_eq!(app.be(UsbRole::Serial), Ok(()));
        assert_eq!(wires.read(0x82).await, GOODBYE);
        wires.attached(false).await;
        // The console is on the first of the two, and the app hears nothing of it.
        a_program_comes(wires).await;
        hears(&mut app, THERE).await;
        wires.write(1, b"secret").await;
        wires.write(4, b"for the app").await;
        hears(&mut app, News::Bytes(Part::Usb, 0, b"for the app")).await;
        assert_eq!(app.send(0, b"hello"), Ok(5));
        assert_eq!(wires.read(0x85).await, b"hello");
        assert_eq!(app.send(1, b"hello"), Err(Refusal::NotPossible), "that one is not its own");
        hears_nothing(&mut app);

        // What the app does ends with the app.
        drop(app);
        assert_eq!(wires.read(0x82).await, GOODBYE);
        wires.attached(false).await;
        a_program_comes(wires).await;
        assert_eq!(flipper.told.get(), 2);
    });
}

#[test]
fn back_lets_go_of_the_keys_and_the_app_hears_of_it() {
    with(async |flipper| {
        let mut app = app(flipper, allowed());
        app.be(UsbRole::Controls(None)).unwrap();
        assert!(app.is_sending());
        flipper.wires.attached(false).await;
        flipper.wires.set_up().await;
        hears(&mut app, THERE).await;
        app.press(key(Key::ENTER)).unwrap();
        let pressed = flipper.wires.read(0x81).await;
        assert!(pressed.contains(&ENTER));
        app.leave(Leaves::Back);
        loop {
            let report = flipper.wires.read(0x81).await;
            if report[0] == pressed[0] {
                assert!(!report.contains(&ENTER));
                break;
            }
        }
        hears(&mut app, News::Ended(Part::Usb, Ending::Stopped)).await;
        hears_nothing(&mut app);
        assert_eq!(app.press(key(Key::ENTER)), Err(Refusal::NotAllowed(Ban::Key)));
        // It is as it was before.
        flipper.wires.attached(false).await;
        a_program_comes(&flipper.wires).await;
    });
}

#[test]
fn a_device_of_the_app_answers_the_computer_until_somebody_else_gets_the_cable() {
    let endpoints = [Endpoint::new(1, Way::ToComputer, EndpointKind::Bulk)];
    let parts = [UsbInterface::new([0xFF, 0, 0], &[], &endpoints)];
    with(async |flipper| {
        let mut app = app(flipper, allowed());
        app.be(UsbRole::Class(&UsbClass::new(UsbIdentity::default(), &parts))).unwrap();
        flipper.wires.attached(false).await;
        flipper.wires.set_up().await;
        hears(&mut app, THERE).await;
        for (answer, wanted) in [(Some(&[7; 4][..]), Ok(vec![7; 4])), (None, Err(Refused))] {
            let mut asking = pin!(flipper.wires.ask(0xC1, 9, 2, 0, 4));
            let request = Request { kind: 0xC1, request: 9, value: 2, index: 0, length: 4 };
            let asked = select(asking.as_mut(), hears(&mut app, News::Request(request, &[]))).await;
            assert!(matches!(asked, Either::Second(())));
            app.answer(answer).unwrap();
            assert_eq!(asking.await, wanted);
        }
        let _keyboard = flipper.users.claim("Keyboard", For::Person, Kind::Controls).unwrap();
        hears(&mut app, LOST).await;
        assert_eq!(app.send(1, &[1]), Err(Refusal::NotAllowed(Ban::Key)));
    });
}

#[test]
fn the_lock_ends_what_serves_and_a_key_does_not() {
    with(async |flipper| {
        let mut app = app(flipper, allowed());
        app.be(UsbRole::TwoSerials).unwrap();
        app.leave(Leaves::Back);
        hears_nothing(&mut app);
        app.set_locked(true);
        hears(&mut app, News::Ended(Part::Usb, Ending::Stopped)).await;
        assert_eq!(flipper.users.look().user, None);
    });
}

#[test]
fn a_disk_says_how_far_it_is_and_why_it_ended() {
    with(async |flipper| {
        let mut app = app(flipper, allowed());
        let disk = app.cable().disk.clone();
        let identity = DiskIdentity::default();
        let role = |file| UsbRole::Disk { file, is_read_only: true, identity: &identity };
        assert_eq!(
            app.be(role("/ext/apps_data/another/disk.img")),
            Err(Refusal::NotAllowed(Ban::Right(Right::AllFiles)))
        );
        disk.set_cable(false);
        app.be(role("/ext/disk.img")).unwrap();
        assert_eq!(disk.lent(), Some(("disk.img".to_owned(), true)));
        hears_nothing(&mut app);
        disk.set_cable(true);
        hears(&mut app, THERE).await;
        hears(&mut app, News::Disk { read: 0, written: 0 }).await;
        disk.set_passed(Passed { read: 512, written: 0 });
        hears_nothing(&mut app);
        hears(&mut app, News::Disk { read: 512, written: 0 }).await;
        disk.end(disk::End::Ejected);
        hears(&mut app, News::Ended(Part::Usb, Ending::Whole)).await;
        assert_eq!(disk.lent(), None);
    });
}

#[test]
fn a_card_of_the_app_answers_each_command_once() {
    with(async |flipper| {
        let mut app = app(flipper, allowed());
        app.be(UsbRole::SmartCard(&SmartCard { reader: None, hello: Atr::SHORTEST })).unwrap();
        let wires = &flipper.wires;
        wires.attached(false).await;
        wires.set_up().await;
        hears(&mut app, THERE).await;
        assert_eq!(wires.read(0x83).await, [0x50, 3], "a card is in");
        assert_eq!(app.answer_card(&[1], Status::DONE), Err(Refusal::NotPossible), "nobody asked");
        wires.write(1, &[0x62, 0, 0, 0, 0, 0, 1, 0, 0, 0]).await;
        assert_eq!(wires.read(0x82).await[10..], *Atr::SHORTEST.bytes());
        hears(&mut app, News::CardOn).await;
        wires.write(1, &[0x6F, 7, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0xA4, 4, 0, 2, 8, 9]).await;
        poll_fn(|cx| {
            app.poll_news(cx).map(|news| {
                let News::CardAsked(command) = news else { panic!("{news:?}") };
                assert_eq!((command.instruction, command.data), (0xA4, &[8, 9][..]));
            })
        })
        .await;
        app.answer_card(&[1, 2], Status::DONE).unwrap();
        assert_eq!(wires.read(0x82).await[10..], [0x61, 2], "it fetches them, which the app does not hear of");
        wires.write(1, &[0x6F, 5, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0xC0, 0, 0, 2]).await;
        assert_eq!(wires.read(0x82).await[10..], [1, 2, 0x90, 0]);
        assert_eq!(app.answer_card(&[1], Status::DONE), Err(Refusal::NotPossible));
        app.put_card(false).unwrap();
        assert_eq!(wires.read(0x83).await, [0x50, 2]);
        app.put_card(true).unwrap();
        assert_eq!(wires.read(0x83).await, [0x50, 3]);
    });
}
