// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Content, Icon, Key, Message, Picture, Touch, Turn, View};
use oxiflipper_kit::{
    About, App, Both, Card, Change, Fact, Group, Language, Origin, Pin, Right, Rights, Scene, SerialPort, With,
};
use oxiflipper_stage::{Slot, Stage};

use crate::Crossed;

/// Shows what the device says of itself, and whether there is a card.
struct Curious(String);

impl Curious {
    fn look(&mut self, with: &mut With<'_>) -> Change {
        let device = &mut *with.device;
        let facts = [Fact::Firmware, Fact::Version, Fact::Chip].map(|fact| device.fact(fact));
        self.0 = format!("{facts:?} {:?} {:?}", device.battery_details(), device.modules());
        Change::Progress
    }
}

impl App for Curious {
    const ABOUT: About = About {
        id: "curious",
        name: Both { english: "Curious", portuguese: "Curioso" },
        purpose: Both { english: "", portuguese: "" },
        group: Group::Tools,
        folder: "curious",
        old_folder: None,
        origin: Origin::Behavior { source: "", authors: "" },
    };
    const RIGHTS: Rights = Rights::NONE.with(Right::Identity);
    const SCENES: &'static [Scene] = &[];

    fn open(_: Option<&str>, with: &mut With<'_>) -> Self {
        let mut new = Self(String::new());
        new.look(with);
        new
    }

    fn show(&self, _: Language, show: &mut dyn FnMut(&View<'_>)) {
        let message = Message { picture: Picture::Icon(Icon::Info), heading: "", body: &self.0, progress: None };
        show(&View::new("Curious", Content::Message(message)));
    }

    fn touch(&mut self, _: Touch, _: bool, with: &mut With<'_>) -> Change {
        self.look(with)
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }

    fn card_changed(&mut self, with: &mut With<'_>) -> Change {
        self.0 = format!("{:?}", with.files.size("a.txt"));
        Change::Opened
    }
}

/// What the app shows, whichever side of the wall it is on.
fn words<A: App + 'static>(stage: &Stage<A>) -> String {
    let mut words = String::new();
    stage.app().show(Language::English, &mut |view| {
        let Content::Message(message) = &view.content else { panic!("it is a message") };
        words = message.body.to_owned();
    });
    words
}

#[test]
fn what_the_device_says_of_itself_crosses_as_it_is() {
    fn play<A: App + 'static>() -> [String; 3] {
        let mut stage = Stage::<A>::new(Slot::new(Card::Out), Language::English, Turn::Landscape);
        let all = words(&stage);
        stage.allow(Rights::NONE);
        stage.change_body(|body| {
            body.details = None;
            (body.modules.wifi, body.modules.nrf24) = (SerialPort::Second, Pin::C3);
        });
        stage.press(Key::Up);
        let less = words(&stage);
        stage.put_card(Slot::new(Card::In(&[("a.txt", "one")])));
        [all, less, words(&stage)]
    }
    let here = play::<Curious>();
    assert_eq!(here, play::<Crossed<Curious>>());
    assert!(here[0] != here[1] && here[2] == "Ok(3)", "{here:?}");
}
