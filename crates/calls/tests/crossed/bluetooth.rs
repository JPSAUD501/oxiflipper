// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Action, Content, Icon, Key, Message, Picture, Touch, Turn, View};
use oxiflipper_kit::{
    About, App, AppIdentity, BluetoothProfile, BluetoothRole, BluetoothService, Both, Card, Change, Ending, Group,
    Language, News, Origin, Part, Refusal, Right, Rights, Scene, With,
    bluetooth::{
        Address, AddressKind, Beacon, Characteristic, Name, Pace, Pairing, Power, Properties, ReportReference,
        Security, Size, Uuid,
    },
    hid::{self, AppAddress, Keyboard, Lamps, Media, Modifiers, Mouse, Report, Slots},
};
use oxiflipper_stage::{Slot, Stage};

use crate::Crossed;

/// Is each thing that an app can be by Bluetooth, one after the other, and writes down what came of it.
struct Talker {
    turn: usize,
}

impl Talker {
    fn note(what: impl std::fmt::Debug, with: &mut With<'_>) {
        with.files.add("log.txt", format!("{what:?}\n").as_bytes()).expect("there is room");
    }

    fn next(&mut self, with: &mut With<'_>) {
        let who = AppIdentity {
            name: Name::new("Relógio"),
            address: AppAddress::Numbered(0x0102),
            pairing: Pairing::ShowCode,
            remembers: false,
        };
        let part = |uuid, properties| Characteristic {
            uuid,
            properties,
            security: Security::Authenticated,
            size: Size::UpTo(512),
            report: Some(ReportReference::Output(3)),
        };
        let first = [part(Uuid::Long(u128::MAX - 1), Properties::READ.and(Properties::INDICATE)); 15];
        let second = [Characteristic {
            security: Security::Encrypted,
            size: Size::Always(2),
            report: None,
            ..part(Uuid::Short(0xFF02), Properties::WRITE)
        }];
        let services = [
            BluetoothService { uuid: Uuid::Long(7), parts: &first },
            BluetoothService { uuid: Uuid::Short(0xFF00), parts: &second },
            BluetoothService { uuid: Uuid::Short(0xFF01), parts: &[] },
        ];
        let profile =
            BluetoothProfile { who, service: Uuid::Long(7), appearance: 0x0540, services: &services[..self.turn % 4] };
        let role = match self.turn {
            0 => return Self::note(with.hardware.bluetooth().forget(), with),
            1..=3 => BluetoothRole::Profile(&profile),
            4 => BluetoothRole::Serial(AppIdentity { address: AppAddress::Chosen(Address([1; 6])), ..who }),
            5 => BluetoothRole::Serial(AppIdentity { pairing: Pairing::Open, ..who }),
            _ => BluetoothRole::Controls(AppIdentity::default()),
        };
        let bluetooth = with.hardware.bluetooth();
        let done = bluetooth.be(role);
        let pace = if self.turn == 2 { Pace { least: 1, most: 1 } } else { Pace::between(20, 30) };
        let beacon = Beacon::new(Address([0xC1; 6]), AddressKind::RandomStatic, pace, Power::up_to_dbm(4), &[1; 31]);
        let sent = bluetooth.beacon(&beacon.expect("it fits"));
        let value = bluetooth.send(0, b"value");
        Self::note((done, sent, value), with);
        if self.turn == 3 {
            with.hardware.stop(Part::Beacon);
        }
    }
}

impl App for Talker {
    const ABOUT: About = About {
        id: "talker",
        name: Both { english: "Talker", portuguese: "Falador" },
        purpose: Both { english: "Talks", portuguese: "Fala" },
        group: Group::Tools,
        folder: "talker",
        old_folder: None,
        origin: Origin::Behavior { source: "", authors: "" },
    };
    const RIGHTS: Rights = Rights::NONE.with(Right::Keyboard).with(Right::Accessory);
    const SCENES: &'static [Scene] = &[];

    fn open(_: Option<&str>, _: &mut With<'_>) -> Self {
        Self { turn: 0 }
    }

    fn show(&self, _: Language, show: &mut dyn FnMut(&View<'_>)) {
        let picture = Picture::Icon(Icon::Info);
        let content = Content::Message(Message { picture, heading: "Bluetooth", body: "", progress: None });
        show(&View {
            action: Some(Action::press("Next").sends()),
            ..View::new(oxiflipper_design::Name("Talker"), content)
        });
    }

    fn touch(&mut self, _: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if is_ok {
            self.next(with);
            self.turn += 1;
        }
        Change::Progress
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) -> Change {
        Self::note(news, with);
        let bluetooth = with.hardware.bluetooth();
        let mut keys = Slots::default();
        assert!(keys.press(hid::Key::A) && keys.press(hid::Key::ENTER) && keys.release(hid::Key::A));
        let mut media = Slots::default();
        assert!(media.press(Media::MUTE));
        let reports = [
            Report::Keyboard(Keyboard { modifiers: Modifiers::LEFT_GUI, keys }),
            Report::Mouse(Mouse { buttons: hid::Buttons::RIGHT, x: -128, y: 5, wheel: -1 }),
            Report::Media(media),
        ];
        let pressed = reports.map(|report| bluetooth.press(report));
        let sent = match news {
            News::Bytes(_, channel, bytes) => bluetooth.send(channel, bytes),
            _ => Ok(0),
        };
        Self::note((pressed, sent), with);
        Change::Progress
    }
}

#[test]
fn bluetooth_crosses_as_it_is() {
    fn play<A: App + 'static>() -> Stage<A> {
        let mut stage = Stage::<A>::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
        for _ in 0..7 {
            stage.press(Key::Ok);
            let part = Part::Bluetooth;
            for news in [
                News::Connected(part, true),
                News::Lamps(Lamps { caps_lock: true, ..Lamps::default() }),
                News::Bytes(part, 1, &[0xA5; 512]),
                News::Broken(part, 1),
                News::Ended(Part::Beacon, Ending::Refused(Refusal::NotPossible)),
                News::Connected(part, false),
            ] {
                stage.news(news);
            }
        }
        stage.news(News::Lost(Part::Bluetooth, Refusal::NotPossible));
        stage
    }
    let (here, crossed) = (play::<Talker>(), play::<Crossed<Talker>>());
    assert_eq!(here.done(), crossed.done());
    let said = here.slot().text("log.txt").expect("it wrote something down");
    assert_eq!(Some(said), crossed.slot().text("log.txt"));
    // Each thing was tried, and one of each could not be.
    assert!(said.contains("Lamps") && said.contains("Bytes") && said.matches("NotPossible").count() > 2, "{said}");
}
