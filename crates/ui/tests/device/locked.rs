// SPDX-License-Identifier: GPL-3.0-only

//! What a program does behind the lock, with the switch of the person on and off.

use oxiflipper_design::Key;
use oxiflipper_protocol::oxi::{
    CardFormat, Effect, PinsPower, PinsPowerRail, ProblemCode, Request, SignalSend, TagRead, TagReadTechnology,
    TagReadWay,
};
use oxiflipper_ui::{By, Ending, Lets, SdCard, Told};

use super::stand_in::{Device, FORMAT, Found, script};

/// It runs a script on its screen, which may want to send.
const RUN: Request<'_> = Request::PinsPower(PinsPower { is_on: true, rail: PinsPowerRail::FiveVolts });
const SEND: Request<'_> =
    Request::SignalSend(SignalSend { path: "/ext/subghz/Gate.sub", button: "", times: 0, is_held: false });
const LOOK: Request<'_> = Request::TagRead(TagRead { technology: TagReadTechnology::Nfc, way: TagReadWay::AnyWay });
const FORMATS: Request<'_> = Request::CardFormat(CardFormat { serial: 1 });

fn device(is_let: bool) -> Device {
    let mut device = Device::new();
    device.shell.sd_card(SdCard::Ready { serial: 1, has_trash: false });
    device.shell.settings.lock.usb = is_let;
    device
}

fn begins(device: &mut Device, number: u32, request: &Request<'_>) -> Result<(), ProblemCode> {
    let order = device.shell.ask(number, request, None)?;
    assert_eq!(order.by, By::Agent);
    assert!(device.shell.whole(order).is_some(), "whoever does it can have it");
    Ok(())
}

#[test]
fn a_job_goes_on_behind_the_lock_where_the_person_lets_it() {
    for is_let in [false, true] {
        let mut beside = device(is_let);
        begins(&mut beside, 1, &LOOK).expect("it needs no screen");
        beside.shell.lock();
        assert_eq!(beside.shell.wants(1), is_let);

        let mut device = device(is_let);
        begins(&mut device, 1, &SEND).expect("nothing is in the way");
        device.wait(100);
        assert!(device.shell.may_send() && device.shell.wants(1));
        device.shell.lock();
        assert_eq!((device.shell.may_send(), device.shell.wants(1)), (is_let, is_let));
        // The screen under it is not for a program to see.
        assert_eq!(device.sees().0, "lock");
        if !is_let {
            continue;
        }
        device.wait(60_000);
        assert!(device.shell.wants(1) && !device.shell.is_lit(), "a pocket stays dark");
        device.shell.started();
        assert!(device.shell.tell(1, Told::Over(Ending::Done)));
        assert!(!device.shell.may_send() && device.shell.started().is_none(), "nothing vibrates in a pocket");
        assert!(begins(&mut device, 3, &SEND).is_ok(), "the next one begins there");
    }
}

#[test]
fn a_program_begins_behind_the_lock_and_never_opens_it() {
    for request in [SEND, LOOK] {
        begins_and_never_opens(&request);
    }
}

fn begins_and_never_opens(request: &Request<'_>) {
    let mut device = device(false);
    device.shell.lock();
    assert_eq!(begins(&mut device, 1, request), Err(ProblemCode::Locked));
    device.shell.settings.lock.usb = true;
    assert_eq!(begins(&mut device, 1, request), Ok(()));
    for key in Key::ALL {
        assert_eq!(device.shell.press_key(0, key, false), Err(ProblemCode::Locked));
        assert_eq!(device.shell.press_key(0, key, true), Err(ProblemCode::Locked));
    }
    assert_eq!(device.shell.choose(0, 1), Err(ProblemCode::Locked));
    assert_eq!(device.shell.open("radio", None), Err(ProblemCode::Locked));
    // Nobody is there to say yes.
    assert_eq!(
        device.shell.come_for(oxiflipper_protocol::oxi::Operation::CardFormat, "claude", ""),
        Err(ProblemCode::Locked)
    );
    assert_eq!(begins(&mut device, 3, &FORMATS), Err(ProblemCode::Locked));
    // Back stops a program wherever it is.
    device.press(Key::Back);
    assert!(!device.shell.wants(1));
    assert_eq!(begins(&mut device, 4, request), Err(ProblemCode::StoppedByPerson));
}

/// A yes that came just before the lock is not for a device that nobody holds.
#[test]
fn a_yes_does_not_outlive_the_lock() {
    let mut device = device(true);
    let number = device.come(&FORMAT);
    device.wait(1000);
    device.press(Key::Down);
    device.press(Key::Ok);
    let Some((_, oxiflipper_ui::Reply::Yes(yes))) = device.shell.reply(|own| own == number) else {
        panic!("the person said yes")
    };
    device.shell.lock();
    assert_eq!(device.shell.ask(1, &FORMATS, Some(yes)).err(), Some(ProblemCode::Locked));
}

#[test]
fn what_a_job_asks_of_the_person_waits_behind_the_lock() {
    let mut device = device(true);
    begins(&mut device, 1, &RUN).expect("nothing is in the way");
    device.shell.lock();
    device.wait(60_000);
    assert_eq!(device.shell.lets(1, Effect::Sends), Lets::NotYet);
    device.shell.tell(1, Told::Found(Found::Script(script::Script::Asks { selected: 0 })));
    device.wait(20);
    assert!(device.shell.wants(1) && device.shell.is_lit(), "it calls the person");
    // An answer that waits is not for a program to give, and what it asks next waits with it.
    assert_eq!(begins(&mut device, 2, &SEND), Err(ProblemCode::Locked));
}
