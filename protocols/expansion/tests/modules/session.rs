// SPDX-License-Identifier: GPL-3.0-only

//! Modules that use the messages of the cable, against our host and the real sessions of `crates/link`. The Video Game Module
//! is here step by step, as `app/uart.c` of its firmware does them.

use oxiflipper_client::pb::{CommandStatus as Status, Main, main::Content};
use oxiflipper_client::pb_gui::{
    ScreenFrame, SendInputEventRequest, StartScreenStreamRequest, StartVirtualDisplayRequest, StopVirtualDisplayRequest,
};
use oxiflipper_client::pb_storage::ReadRequest;
use oxiflipper_expansion::{Control, Data, End, FIRST_SPEED, Frame, Reader, Status as Answer};
use oxiflipper_link::{
    Area, Areas, MOST_PAIRINGS, Manners, NotSaid, SessionId, Ticket,
    typed::{Asked, Link, Order},
};
use oxiflipper_protocol::oxi::ActorWay;
use oxiflipper_protocol::pb::{CommandStatus, HeardMainContent, SaidMainContent};
use oxiflipper_protocol::{gui, storage};
use proptest::prelude::*;
use prost::Message as _;

use crate::bench::Bench;
use crate::flipper::{Did, Flipper, Sessions};

const PICTURE: usize = 128 * 64 / 8;
/// A file on the card, which is said in this many parts of this many bytes.
const PARTS: u8 = 8;
const PART: usize = 512;

/// The session of a module is one like any other, except for the way it came.
struct Linked {
    link: Link<'static, 2>,
    id: Option<SessionId>,
    manners: Manners,
    has_display: bool,
    /// What the device is asked for and did not do yet, and how many parts of a file are left to say.
    does: Option<(Ticket, u8)>,
    /// The card is slow, so for now nothing is done.
    is_busy: bool,
}

impl Linked {
    fn new() -> Self {
        let areas = [Area::Device, Area::Keys, Area::Mirror, Area::Display, Area::Storage]
            .into_iter()
            .fold(Areas::NONE, Areas::with);
        Self {
            link: Link::new(Box::leak(Box::default()), areas, [None; MOST_PAIRINGS], 7),
            id: None,
            // Whether a module is asked for is for the person to choose, and the host does not know of it.
            manners: Manners { asks: false, works_locked: false },
            has_display: false,
            does: None,
            is_busy: false,
        }
    }

    /// The device does what it is asked for.
    fn settle(&mut self) {
        loop {
            self.go_on();
            let Some(order) = self.link.next(1_000) else { break };
            match order {
                Order::Do { ticket, asked, .. } => {
                    let mut parts = 0;
                    match asked {
                        Asked::Old(HeardMainContent::GuiStartVirtualDisplayRequest(asked)) => {
                            assert_eq!(asked.first_frame.map(|picture| picture.data.len()), Some(PICTURE));
                            self.has_display = true;
                        }
                        Asked::Old(HeardMainContent::StorageReadRequest(_)) => parts = PARTS,
                        _ => {}
                    }
                    self.does = Some((ticket, parts));
                }
                Order::EndDisplay => self.has_display = false,
                Order::Release(_) | Order::Abandon(_) | Order::Close(_) => {}
                other => panic!("{other:?}"),
            }
        }
    }

    /// Says as much of the answer as there is room for.
    fn go_on(&mut self) {
        while let Some((ticket, parts)) = self.does.filter(|_| !self.is_busy) {
            let file = storage::File { data: &[parts; PART], ..Default::default() };
            let answer = match parts {
                0 => SaidMainContent::Empty,
                _ => SaidMainContent::StorageReadResponse(storage::ReadResponse { file: Some(file) }),
            };
            match self.link.say(ticket, CommandStatus::Ok, answer, parts > 1) {
                Ok(()) => self.does = (parts > 1).then(|| (ticket, parts - 1)),
                Err(NotSaid::Full) => break,
                // Its module was pulled out.
                Err(NotSaid::Gone) => self.does = None,
                Err(NotSaid::TooLong) => panic!("no part is too long"),
            }
        }
    }

    fn key(&mut self, kind: gui::InputType) {
        assert_eq!(self.link.key(gui::InputKey::Ok, kind), Ok(true));
        self.settle();
    }

    fn shows(&mut self, light: u8) {
        self.link.drawn();
        assert!(self.link.wants_picture());
        self.link.show_picture(gui::ScreenFrame { data: &[light; PICTURE], ..Default::default() });
        self.settle();
    }
}

impl Sessions for Linked {
    fn open(&mut self) -> bool {
        self.id = self.link.open(ActorWay::Header, self.manners);
        self.id.is_some()
    }

    fn close(&mut self) {
        self.link.close(self.id.take().expect("it is open"));
        self.settle();
    }

    fn take(&mut self, bytes: &[u8]) -> usize {
        let Some(id) = self.id else { return 0 };
        let taken = self.link.feed(id, bytes);
        self.settle();
        taken
    }

    fn give(&mut self, room: &mut [u8]) -> usize {
        let given = self.id.map_or(0, |id| self.link.take(id, room));
        // Now there is room for more.
        self.settle();
        given
    }
}

struct VideoGameModule {
    flipper: Flipper<Linked>,
    /// The frame that it reads a message from, and how much of it was read.
    data: Vec<u8>,
    read: usize,
    commands: u32,
}

impl VideoGameModule {
    fn new() -> Self {
        Self { flipper: Flipper::new(Linked::new()), data: Vec::new(), read: 0, commands: 0 }
    }

    /// The first frame that it has not seen, in at most 200 ms.
    fn receive(&mut self) -> Option<Frame> {
        let flipper = &mut self.flipper;
        for _ in 0..200 {
            while let Some((_, did)) = flipper.did.get(flipper.seen) {
                flipper.seen += 1;
                if let Did::Sent(packet) = did {
                    let mut reader = Reader::new();
                    let frames: Vec<Frame> =
                        packet.iter().filter_map(|&byte| reader.read(byte).expect("no fault")).collect();
                    let [frame] = frames[..] else { panic!("{frames:?}") };
                    return Some(frame);
                }
            }
            flipper.wait(flipper.now + 1);
        }
        None
    }

    fn send(&mut self, frame: Frame) {
        self.flipper.hears(&frame.packet());
    }

    /// Sends, and waits for the status, as it does for all but the heartbeat.
    fn send_and_confirm(&mut self, frame: Frame) {
        self.send(frame);
        assert_eq!(self.receive(), Some(Frame::Status(Answer::Done)));
    }

    fn connect(&mut self) {
        self.flipper.called();
        assert_eq!(self.receive(), Some(Frame::Heartbeat));
        self.send_and_confirm(Frame::Speed(1_843_200));
        self.flipper.wait(self.flipper.now + 25);
        self.send_and_confirm(Frame::Control(Control::OpenSession));
    }

    /// nanopb writes a message in many small pieces, and each of them is a frame.
    fn say(&mut self, content: Content) -> u32 {
        self.commands += 1;
        let main = Main { command_id: self.commands, content: Some(content), ..Default::default() };
        let bytes = main.encode_length_delimited_to_vec();
        let (head, rest) = bytes.split_at(bytes.len().min(6));
        for piece in head.chunks(2).chain(rest.chunks(64)) {
            self.send_and_confirm(Frame::Data(Data::first_of(piece)));
        }
        self.commands
    }

    fn read(&mut self) -> u8 {
        if self.read == self.data.len() {
            let mut waits = false;
            let data = loop {
                match self.receive() {
                    None => {
                        assert!(!waits, "it is gone");
                        waits = true;
                        self.send(Frame::Heartbeat);
                    }
                    Some(Frame::Heartbeat) => waits = false,
                    Some(Frame::Data(data)) => break data,
                    Some(other) => panic!("{other:?}"),
                }
            };
            self.data = data.to_vec();
            self.read = 0;
        }
        self.read += 1;
        if self.read == self.data.len() {
            self.send(Frame::Status(Answer::Done));
        }
        self.data[self.read - 1]
    }

    fn hear(&mut self) -> Main {
        let mut bytes = Vec::new();
        while bytes.last().is_none_or(|byte| byte & 0x80 != 0) {
            bytes.push(self.read());
        }
        let length = prost::decode_length_delimiter(&bytes[..]).expect("a length");
        let message: Vec<u8> = (0..length).map(|_| self.read()).collect();
        // Whatever comes after a message in its frame is forgotten, and the frame is never confirmed.
        assert_eq!(self.read, self.data.len(), "a message ends in the middle of a frame");
        Main::decode(&message[..]).expect("a message")
    }

    fn hears_yes_to(&mut self, command: u32) {
        let main = self.hear();
        assert_eq!(
            (main.command_id, main.command_status(), main.content),
            (command, Status::Ok, Some(Content::Empty(Default::default())))
        );
    }
}

#[test]
fn the_video_game_module_shows_its_splash_and_then_the_screen() {
    let mut module = VideoGameModule::new();
    module.connect();

    let picture = ScreenFrame { data: vec![0x55; PICTURE], ..Default::default() };
    let splash = StartVirtualDisplayRequest { first_frame: Some(picture), send_input: true };
    let command = module.say(Content::GuiStartVirtualDisplayRequest(splash));
    module.hears_yes_to(command);
    assert!(module.flipper.sessions.has_display);

    // It waits as long as the person takes, and then a key is three messages at once.
    module.flipper.wait(module.flipper.now + 100);
    for kind in [gui::InputType::Press, gui::InputType::Short, gui::InputType::Release] {
        module.flipper.sessions.key(kind);
    }
    module.flipper.settle();
    for kind in [0, 2, 1] {
        let main = module.hear();
        let Some(Content::GuiSendInputEventRequest(event)) = main.content else { panic!("{main:?}") };
        assert_eq!((main.command_id, event.r#type), (0, kind));
    }
    let command = module.say(Content::GuiStopVirtualDisplayRequest(StopVirtualDisplayRequest {}));
    module.hears_yes_to(command);
    assert!(!module.flipper.sessions.has_display);

    let command = module.say(Content::GuiStartScreenStreamRequest(StartScreenStreamRequest {}));
    module.hears_yes_to(command);
    for light in 0..5 {
        module.flipper.sessions.shows(light);
        module.flipper.settle();
        let main = module.hear();
        let Some(Content::GuiScreenFrame(picture)) = main.content else { panic!("{main:?}") };
        assert_eq!(picture.data, vec![light; PICTURE]);
        // The screen stays as it is for a while.
        for _ in 0..3 {
            assert_eq!(module.receive(), None);
            module.send(Frame::Heartbeat);
            assert_eq!(module.receive(), Some(Frame::Heartbeat));
        }
    }

    // Someone pulls it out, and puts it back.
    module.flipper.wait(module.flipper.now + 1_000);
    let ending: Vec<Did> = module.flipper.did[module.flipper.seen..].iter().map(|(_, did)| did.clone()).collect();
    assert_eq!(ending, [Did::Closed, Did::Gone(End::Silent), Did::Listens]);
    module.connect();
    assert!(module.flipper.sessions.id.is_some());
}

#[test]
fn a_module_that_finds_no_place_is_told_and_asks_again() {
    let mut module = VideoGameModule::new();
    // Two programs on the cable have both places.
    let others = [ActorWay::Usb, ActorWay::Usb].map(|way| {
        let manners = module.flipper.sessions.manners;
        module.flipper.sessions.link.open(way, manners).expect("a free place")
    });
    module.flipper.called();
    assert_eq!(module.receive(), Some(Frame::Heartbeat));
    module.send_and_confirm(Frame::Speed(FIRST_SPEED));
    module.send(Frame::Control(Control::OpenSession));
    assert_eq!(module.receive(), Some(Frame::Status(Answer::Failed)));

    module.flipper.sessions.link.close(others[0]);
    module.flipper.sessions.settle();
    module.send_and_confirm(Frame::Control(Control::OpenSession));
}

/// A module that sends and hears at the same time, as nothing in the protocol keeps it from.
impl Bench<Linked> {
    fn connected_at(speeds: &'static [u32]) -> Self {
        let mut bench = Self::new(Linked::new(), speeds);
        bench.wait(1_000);
        assert!(bench.is_open);
        bench
    }

    fn asks(&mut self, command: u32, content: Content) {
        let main = Main { command_id: command, content: Some(content), ..Default::default() };
        self.says.extend(main.encode_length_delimited_to_vec());
        self.settle();
    }

    /// A press of a key is three messages at once.
    fn presses(&mut self, command: &mut u32) {
        for kind in [0, 2, 1] {
            *command += 1;
            self.asks(*command, Content::GuiSendInputEventRequest(SendInputEventRequest { key: 4, r#type: kind }));
        }
    }

    /// What it heard in this session: the commands that were answered, the light of each picture, and the parts of files.
    fn hears(&self) -> (Vec<u32>, Vec<u8>, usize) {
        let (mut answers, mut pictures, mut parts) = (Vec::new(), Vec::new(), 0);
        let mut heard = &self.heard[..];
        while !heard.is_empty() {
            let main = Main::decode_length_delimited(&mut heard).expect("a whole message");
            assert_eq!(main.command_status(), Status::Ok);
            match main.content {
                Some(Content::GuiScreenFrame(picture)) => {
                    assert_eq!(picture.data, vec![picture.data[0]; PICTURE]);
                    pictures.push(picture.data[0]);
                    continue;
                }
                Some(Content::StorageReadResponse(part)) => {
                    assert_eq!(part.file.expect("a part").data, vec![PARTS - (parts % usize::from(PARTS)) as u8; PART]);
                    parts += 1;
                }
                other => assert_eq!(other, Some(Content::Empty(Default::default()))),
            }
            if !main.has_next {
                answers.push(main.command_id);
            }
        }
        (answers, pictures, parts)
    }

    fn ends(&self) -> Vec<&Did> {
        self.did().filter(|did| matches!(did, Did::Gone(_))).collect()
    }
}

const SPEEDS: &[&[u32]] = &[&[9_600], &[115_200], &[921_600], &[1_843_200], &[4_000_000]];

#[derive(Clone, Copy, Debug)]
enum Moment {
    Picture,
    Keys(usize),
    Read,
}

fn moment() -> impl Strategy<Value = (u64, Moment)> {
    let what = prop_oneof![Just(Moment::Picture), (1..6usize).prop_map(Moment::Keys), Just(Moment::Read)];
    (0..60u64, what)
}

proptest! {
    #[test]
    fn what_goes_out_never_stops_what_comes_in(
        speeds in prop::sample::select(SPEEDS),
        moments in prop::collection::vec(moment(), 1..30),
    ) {
        let mut bench = Bench::connected_at(speeds);
        bench.asks(1, Content::GuiStartScreenStreamRequest(StartScreenStreamRequest {}));
        bench.wait(100);
        let (mut commands, mut pictures, mut reads) = (1, Vec::new(), 0);
        for (pause, moment) in moments {
            bench.wait(pause);
            match moment {
                Moment::Picture => {
                    bench.flipper.sessions.link.drawn();
                    if bench.flipper.sessions.link.wants_picture() {
                        pictures.push(pictures.len() as u8);
                        bench.flipper.sessions.shows(pictures.len() as u8 - 1);
                        bench.settle();
                    }
                }
                Moment::Keys(presses) => (0..presses).for_each(|_| bench.presses(&mut commands)),
                Moment::Read => {
                    commands += 1;
                    reads += usize::from(PARTS);
                    bench.asks(commands, Content::StorageReadRequest(ReadRequest { path: "/ext/a".into() }));
                }
            }
        }
        // At 9600 baud a file takes five seconds.
        bench.wait(200_000);
        prop_assert!(bench.ends().is_empty(), "{:?}", bench.ends());
        prop_assert_eq!(bench.hears(), ((1..=commands).collect(), pictures, reads));
    }
}

#[test]
fn a_session_that_is_busy_keeps_what_a_person_presses() {
    let mut bench = Bench::connected_at(&[1_843_200]);
    let mut commands = 0;
    bench.flipper.sessions.is_busy = true;
    for _ in 0..6 {
        bench.presses(&mut commands);
        bench.wait(100);
    }
    bench.wait(2_000);
    assert!(bench.heard.is_empty());
    bench.flipper.sessions.is_busy = false;
    bench.flipper.sessions.settle();
    bench.settle();
    bench.wait(100);
    assert_eq!(bench.hears().0, (1..=commands).collect::<Vec<_>>());
    assert!(bench.ends().is_empty());
}

#[test]
fn a_session_that_is_busy_for_too_long_and_with_too_much_is_said_to_be_stuck() {
    let mut bench = Bench::connected_at(&[1_843_200]);
    let mut commands = 0;
    bench.flipper.sessions.is_busy = true;
    for _ in 0..12 {
        bench.presses(&mut commands);
    }
    bench.wait(500);
    assert_eq!(bench.ends(), [&Did::Gone(End::SessionStuck)]);
    bench.flipper.sessions.is_busy = false;
    bench.wait(1_000);
    assert!(bench.is_open);
    // Nothing is left of the last session.
    bench.asks(1, Content::StorageReadRequest(ReadRequest { path: "/ext/a".into() }));
    bench.wait(100);
    assert_eq!(bench.hears(), (vec![1], vec![], usize::from(PARTS)));
}
