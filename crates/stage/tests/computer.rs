// SPDX-License-Identifier: GPL-3.0-only

//! What the device is to a computer or a phone, and the terminal.

mod common;
#[path = "common/plain.rs"]
mod plain;

use oxiflipper_design::{HOLD, Key};
use oxiflipper_kit::{
    AppIdentity, Ban, BluetoothProfile, BluetoothRole, BluetoothService, DiskIdentity, Ending, Endpoint, EndpointKind,
    Missing, News, Part, Refusal, Request, Right, Rights, Trouble, UsbClass, UsbInterface, UsbRole, Way, With,
    bluetooth::{Characteristic, Name, Properties, Security, Size, Uuid},
    hid::{self, Keyboard, Report, Slots, UsbIdentity},
};
use oxiflipper_stage::Act;
use plain::{Does, stage};

/// A key that is down.
fn down() -> Report {
    let mut keys = Slots::default();
    keys.press(hid::Key::A);
    Report::Keyboard(Keyboard { keys, ..Keyboard::default() })
}

fn controller(class: u8, use_it: impl FnOnce(&UsbClass<'_>) -> Result<(), Refusal>) -> Result<(), Refusal> {
    let identity =
        UsbIdentity { vendor: 0x1209, product: 1, manufacturer: Name::new("Nobody"), name: Name::new("Pad") };
    let endpoints = [Endpoint::new(1, Way::ToComputer, EndpointKind::Interrupt { every: 4 })];
    use_it(&UsbClass::new(identity, &[UsbInterface::new([class, 0, 0], &[], &endpoints)]))
}

/// OK is a keyboard, Left a game controller of its own and Right a serial port that says all of it back.
struct Device {
    said: Vec<Result<(), Refusal>>,
    ended: Vec<Ending>,
}

impl Does for Device {
    const RIGHTS: Rights = Rights::NONE.with(Right::Keyboard).with(Right::Accessory);

    fn open(_with: &mut With<'_>) -> Self {
        Self { said: Vec::new(), ended: Vec::new() }
    }

    fn key(&mut self, key: Key, with: &mut With<'_>) {
        let usb = with.hardware.usb();
        let said = match key {
            Key::Ok => usb.be(UsbRole::Controls(None)),
            Key::Left => controller(0xFF, |class| usb.be(UsbRole::Class(class))),
            Key::Right => usb.be(UsbRole::Serial),
            _ => usb.press(down()),
        };
        self.said.push(said);
    }

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) {
        let usb = with.hardware.usb();
        match news {
            News::Bytes(Part::Usb, port, bytes) => assert_eq!(usb.send(port, bytes), Ok(bytes.len())),
            News::Request(Request { request: 1, .. }, _) => assert_eq!(usb.answer(Some(&[7])), Ok(())),
            News::Request(..) => assert_eq!(usb.answer(None), Ok(())),
            News::Ended(Part::Usb, ending) => self.ended.push(ending),
            _ => {}
        }
    }
}

#[test]
fn a_keyboard_needs_a_computer_and_ends_with_back() {
    let mut stage = stage::<Device>();
    stage.press(Key::Ok);
    stage.press(Key::Up);
    assert_eq!(stage.app().0.said, [Ok(()), Err(Refusal::Missing(Missing::Computer))]);
    assert!(stage.news(News::Connected(Part::Usb, true)));
    stage.press(Key::Up);
    assert_eq!(stage.done().last().map(|done| &done.act), Some(&Act::Presses(Part::Usb, down())));
    stage.press(Key::Back);
    assert_eq!(stage.app().0.ended, [Ending::Stopped]);
    assert!(!stage.has_left());
}

#[test]
fn a_serial_port_goes_on_under_the_panel_and_ends_with_the_lock() {
    let mut stage = stage::<Device>();
    stage.press(Key::Right);
    assert!(stage.news(News::Connected(Part::Usb, true)));
    stage.hold(Key::Back, HOLD + 100);
    assert!(stage.news(News::Bytes(Part::Usb, 0, b"echo")));
    assert_eq!(stage.done().last().map(|done| &done.act), Some(&Act::Sends(Part::Usb, 0, b"echo".to_vec())));
    stage.lock();
    stage.wait(100);
    assert_eq!(stage.app().0.ended, [Ending::Stopped]);
    assert!(!stage.uses(Part::Usb));
}

#[test]
fn a_class_of_its_own_answers_the_computer() {
    let mut stage = stage::<Device>();
    stage.press(Key::Left);
    let request = |request| Request { kind: 0xC0, request, value: 0, index: 0, length: 1 };
    assert!(stage.news(News::Request(request(1), &[])) && stage.news(News::Request(request(2), &[])));
    let answers: Vec<_> = stage.done().iter().filter(|done| matches!(done.act, Act::AnswersRequest(_))).collect();
    assert_eq!([&answers[0].act, &answers[1].act], [&Act::AnswersRequest(Some(vec![7])), &Act::AnswersRequest(None)]);
}

/// A disk that the app makes, with a file as large as the disk is.
#[derive(Default)]
struct Disk {
    moved: (u64, u64),
    is_ejected: bool,
}

impl Does for Disk {
    const RIGHTS: Rights = Rights::NONE.with(Right::Accessory);

    fn open(with: &mut With<'_>) -> Self {
        assert_eq!(with.files.make("Stick.img", 4096), Ok(()));
        assert_eq!(with.files.write("Stick.img", 510, &[0x55, 0xAA]), Ok(2));
        assert_eq!(with.files.make("Stick.img", 512), Err(Trouble::Taken));
        Self::default()
    }

    fn key(&mut self, _key: Key, with: &mut With<'_>) {
        let identity = DiskIdentity { model: Name::new("Stick"), ..DiskIdentity::default() };
        let disk = UsbRole::Disk { file: "Stick.img", is_read_only: false, identity: &identity };
        assert_eq!(with.hardware.usb().be(disk), Ok(()));
    }

    fn news(&mut self, news: News<'_>, _with: &mut With<'_>) {
        match news {
            News::Disk { read, written } => self.moved = (read, written),
            News::Ended(Part::Usb, Ending::Whole) => self.is_ejected = true,
            _ => {}
        }
    }
}

#[test]
fn a_disk_is_a_file_that_has_its_size_at_once() {
    let mut stage = stage::<Disk>();
    stage.press(Key::Ok);
    assert!(stage.news(News::Disk { read: 512, written: 1024 }));
    assert!(stage.news(News::Ended(Part::Usb, Ending::Whole)));
    assert!(stage.app().0.is_ejected && stage.app().0.moved == (512, 1024));
    assert!(!stage.uses(Part::Usb));
}

/// A sensor for a phone, with a service of its own. It also answers in the terminal, and tries to be what it may not.
struct Sensor {
    told: Vec<u8>,
    refused: Option<Refusal>,
}

impl Does for Sensor {
    const RIGHTS: Rights = Rights::NONE.with(Right::Accessory).with(Right::Terminal);

    fn open(with: &mut With<'_>) -> Self {
        assert!(with.hardware.terminal().open("log").is_err(), "the firmware has it");
        assert_eq!(with.hardware.terminal().open("sensor"), Ok(()));
        Self { told: Vec::new(), refused: None }
    }

    fn key(&mut self, key: Key, with: &mut With<'_>) {
        if key != Key::Ok {
            self.refused = controller(3, |class| with.hardware.usb().be(UsbRole::Class(class))).err();
            return;
        }
        let part = |uuid, properties| Characteristic {
            uuid: Uuid::Short(uuid),
            properties,
            security: Security::Encrypted,
            size: Size::UpTo(20),
            report: None,
        };
        let parts = [part(0xFF01, Properties::READ.and(Properties::NOTIFY)), part(0xFF02, Properties::WRITE)];
        let services = [BluetoothService { uuid: Uuid::Short(0xFF00), parts: &parts }];
        let profile = BluetoothProfile {
            who: AppIdentity { name: Name::new("Sensor"), ..AppIdentity::default() },
            service: Uuid::Short(0xFF00),
            appearance: 0x0540,
            services: &services,
        };
        let bluetooth = with.hardware.bluetooth();
        assert_eq!(bluetooth.be(BluetoothRole::Profile(&profile)), Ok(()));
        assert_eq!(bluetooth.send(0, &[21]), Ok(1), "it has a value before anybody asks");
    }

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) {
        match news {
            News::Bytes(Part::Bluetooth, 1, bytes) => self.told.extend(bytes),
            News::Command(line) => {
                let terminal = with.hardware.terminal();
                assert_eq!(terminal.print(if line == "read" { "21" } else { "?" }), Ok(()));
                assert_eq!(terminal.done(), Ok(()));
            }
            _ => {}
        }
    }
}

#[test]
fn a_phone_reads_and_writes_a_service_of_the_app() {
    let mut stage = stage::<Sensor>();
    stage.press(Key::Ok);
    assert!(stage.news(News::Connected(Part::Bluetooth, true)));
    assert!(stage.news(News::Bytes(Part::Bluetooth, 1, &[1, 2])));
    assert_eq!(stage.app().0.told, [1, 2]);
}

#[test]
fn what_could_type_takes_the_right_to_type() {
    let mut stage = stage::<Sensor>();
    stage.press(Key::Left);
    assert_eq!(stage.app().0.refused, Some(Refusal::NotAllowed(Ban::Right(Right::Keyboard))));
}

#[test]
fn a_command_in_the_terminal_is_answered() {
    let mut stage = stage::<Sensor>();
    assert!(stage.news(News::Command("read")));
    assert_eq!(stage.done().last().map(|done| &done.act), Some(&Act::Prints("21".to_owned())));
}
