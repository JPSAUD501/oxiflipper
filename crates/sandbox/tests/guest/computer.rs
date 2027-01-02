// SPDX-License-Identifier: GPL-3.0-only

//! What an app from the card may do with a computer. The app here says anything.

use oxiflipper_calls::{Computer, Request, Rest, UsbRoleBytes, put_computer_news};
use oxiflipper_kit::{
    Ban, Button, DiskIdentity, Endpoint, EndpointKind, Led, News, Refusal, Right, Rights, UsbClass, UsbInterface,
    UsbRole, Way, hid::UsbIdentity,
};

use super::{
    driver::{Asked, Driver, asked, play},
    *,
};

const GROUP: Request<'static> = Request::Computer(Rest::FOLLOWS);

fn ask(ask: Computer<'_>, answer: Result<(), Refusal>) -> Asked {
    asked(GROUP, ask, answer)
}

fn no(ban: Ban) -> Result<(), Refusal> {
    Err(Refusal::NotAllowed(ban))
}

#[test]
fn a_disk_has_a_file_that_the_app_may_have_and_a_key_puts_it_in() {
    let all = Rights::NONE.with(Right::Accessory);
    let identity = DiskIdentity::default();
    let disk = |file| UsbRole::Disk { file, is_read_only: false, identity: &identity };
    let be = |role: &UsbRole<'_>, answer| ask(Computer::Be(UsbRoleBytes::Given(role)), answer);
    let endpoint = |number| Endpoint::new(number, Way::ToComputer, EndpointKind::Bulk);
    let (twice, once) = ([endpoint(1), endpoint(1)], [endpoint(1)]);
    let class = |interfaces| UsbClass { version: 1, ..UsbClass::new(UsbIdentity::default(), interfaces) };
    let is_wrong = [UsbInterface::new([0xFF, 0, 0], &[], &twice)];
    let types = [UsbInterface::new([3, 0, 0], &[], &once)];
    let reports = [UsbInterface { report: &[5, 1, 9, 6], ..UsbInterface::new([0xFF, 0, 0], &[], &once) }];
    // An interface among the descriptors of another one.
    let hides = [UsbInterface::new([0xFF, 0, 0], &[9, 4, 1, 0, 1, 3, 1, 1, 0], &once)];
    let send = || Computer::Send { channel: 0, bytes: b"oi" };
    let done = play(
        &Room::new(),
        all,
        all,
        Action::press("Go").sends(),
        vec![
            (Event::Wake, vec![be(&disk("disk.img"), no(Ban::Key))]),
            (
                Event::Touch { touch: Touch::Press(Key::Ok), is_ok: true },
                vec![
                    be(&disk("/ext/apps_data/other/disk.img"), Err(Refusal::File(Trouble::NotAllowed))),
                    be(&UsbRole::Class(&class(&is_wrong)), Err(Refusal::NotPossible)),
                    // It could type, whatever else it says that it is.
                    be(&UsbRole::Class(&class(&types)), no(Ban::Right(Right::Keyboard))),
                    be(&UsbRole::Class(&class(&reports)), no(Ban::Right(Right::Keyboard))),
                    be(&UsbRole::Class(&class(&hides)), Err(Refusal::NotPossible)),
                    ask(send(), no(Ban::Key)),
                    be(&disk("disk.img"), Ok(())),
                ],
            ),
            (Event::Wake, vec![ask(send(), Ok(())), ask(Computer::OpenSession, no(Ban::Right(Right::Remote)))]),
        ],
    );
    assert_eq!(done.len(), 2, "{done:?}");
    assert!(done[0].contains("\"apps_data/mine/disk.img\""), "{done:?}");
}

/// The person let the program press the keys of this app, so what it presses sends, and nothing else that it says.
#[test]
fn the_program_that_leads_an_app_presses_for_the_person() {
    let all = Rights::NONE.with(Right::Remote);
    let (screen, done) = (Screen::new(), RefCell::new(Vec::new()));
    let opens = |answer| -> [Step; 2] {
        let (bytes, _) = ask(Computer::OpenSession, answer);
        let asks = move |desk: &mut [u8], _| {
            desk[..bytes.len()].copy_from_slice(&bytes);
            left(Call::Ask, bytes.len())
        };
        [Box::new(asks), driver::expects(Some(answer), says(Did::Stay, None))]
    };
    let room = Room::new();
    let steps = [opens(no(Ban::Key)), opens(Ok(()))].into_iter().flatten().collect();
    let window = &Window::new(all, all);
    let mut guest = Guest::new(script(steps), room.home(), &room.served, Mute, Mute, &screen, window);
    for led in [Led::Bytes(b"oi"), Led::Press(Button::Named("Power"))] {
        let tells = comes(&mut guest, async { window.tell(&News::Led(led), put_computer_news) });
        assert_eq!(room.run(with(window, Driver(&done), tells)), (Ok(Some(())), true));
    }
    assert_eq!(done.take(), ["OpenSession"]);
}
