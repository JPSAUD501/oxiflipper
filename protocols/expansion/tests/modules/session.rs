// SPDX-License-Identifier: GPL-3.0-only

//! The Video Game Module, step by step as `app/uart.c` of its firmware does them, against our host and the real sessions of
//! `crates/link`.

use oxiflipper_client::pb::{CommandStatus as Status, Main, main::Content};
use oxiflipper_client::pb_gui::{
    ScreenFrame, StartScreenStreamRequest, StartVirtualDisplayRequest, StopVirtualDisplayRequest,
};
use oxiflipper_expansion::{Control, Data, End, FIRST_SPEED, Frame, Reader, Status as Answer};
use oxiflipper_link::{Area, Areas, Asked, Link, MOST_PAIRINGS, Manners, Order, SessionId};
use oxiflipper_protocol::gui;
use oxiflipper_protocol::oxi::ActorWay;
use oxiflipper_protocol::pb::{CommandStatus, HeardMainContent, SaidMainContent};
use prost::Message as _;

use crate::flipper::{Did, Flipper, Sessions};

const PICTURE: usize = 128 * 64 / 8;

/// The session of a module is one like any other, except for the way it came.
struct Linked {
    link: Link<2>,
    id: Option<SessionId>,
    manners: Manners,
    has_display: bool,
}

impl Linked {
    fn new() -> Self {
        let areas = Areas::NONE.with(Area::Device).with(Area::Keys).with(Area::Mirror).with(Area::Display);
        Self {
            link: Link::new(areas, [None; MOST_PAIRINGS], 7),
            id: None,
            // Whether a module is asked for is for the person to choose, and the host does not know of it.
            manners: Manners { asks: false, works_locked: false },
            has_display: false,
        }
    }

    /// The device does what it is asked for.
    fn settle(&mut self) {
        while let Some(order) = self.link.next(1_000) {
            match order {
                Order::Do { ticket, asked, .. } => {
                    if let Asked::Old(HeardMainContent::GuiStartVirtualDisplayRequest(asked)) = asked {
                        assert_eq!(asked.first_frame.map(|picture| picture.data.len()), Some(PICTURE));
                        self.has_display = true;
                    }
                    self.link.say(ticket, CommandStatus::Ok, SaidMainContent::Empty, false).expect("there is room");
                }
                Order::EndDisplay => self.has_display = false,
                Order::Release(_) | Order::Abandon(_) | Order::Close(_) => {}
                other => panic!("{other:?}"),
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
        self.id.map_or(0, |id| self.link.take(id, room))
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
        self.send_and_confirm(Frame::Speed(921_600));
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
