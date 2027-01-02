// SPDX-License-Identifier: GPL-3.0-only

//! An app that asks for hardware, and a driver that does all that gets to it.

use oxiflipper_calls::{Computer, Crosses, KeyUse, NfcRequest, OnAir, Request, RfidUse, WireUse, read_answer};
use oxiflipper_kit::{Part, Refusal, Rights};
use oxiflipper_sandbox::Drivers;

use super::*;

/// Does all of it, and writes down what that was.
pub struct Driver<'d>(pub &'d RefCell<Vec<String>>);

impl Driver<'_> {
    fn note(&self, ask: impl std::fmt::Debug) -> Result<(), Refusal> {
        self.0.borrow_mut().push(format!("{ask:?}"));
        Ok(())
    }
}

impl Drivers for Driver<'_> {
    async fn keep_sending(&mut self, part: Part) -> Result<(), Refusal> {
        self.note(part)
    }

    async fn air(&mut self, ask: OnAir<'_>, to: &mut Writer<'_>) -> Result<(), Refusal> {
        if let OnAir::MaySend { .. } = ask {
            // More than an answer has room for.
            to.raw(&[0; REQUEST]);
        }
        self.note(ask)
    }

    async fn computer(&mut self, ask: Computer<'_>, _: &mut Writer<'_>) -> Result<(), Refusal> {
        self.note(ask)
    }

    async fn nfc(&mut self, ask: NfcRequest<'_>) -> Result<(), Refusal> {
        self.note(ask)
    }

    async fn rfid(&mut self, ask: RfidUse<'_>) -> Result<(), Refusal> {
        self.note(ask)
    }

    async fn contact_key(&mut self, ask: KeyUse<'_>, _: &mut Writer<'_>) -> Result<(), Refusal> {
        self.note(ask)
    }

    async fn one_wire(&mut self, ask: WireUse<'_>, _: &mut Writer<'_>) -> Result<(), Refusal> {
        self.note(ask)
    }
}

/// What the app asks for, as bytes, and the answer that it gets.
pub type Asked = (Vec<u8>, Result<(), Refusal>);

pub fn asked<'a>(group: Request<'_>, ask: impl Crosses<'a>, answer: Result<(), Refusal>) -> Asked {
    let mut bytes = [0; REQUEST];
    let length = write(&mut bytes, |to| {
        to.put(group);
        to.put(ask);
    });
    (bytes[..length].to_vec(), answer)
}

/// Asks for all of this with each event, on a picture where OK does this, and gives what got to the driver. `named` are the
/// rights of the package, and `given` those that the person gave.
pub fn play(
    room: &Room,
    named: Rights,
    given: Rights,
    action: Action<'static>,
    events: Vec<(Event<'static>, Vec<Asked>)>,
) -> Vec<String> {
    let (screen, done) = (Screen::new(), RefCell::new(Vec::new()));
    let mut steps = vec![offers(action)];
    let mut told = vec![Event::Look];
    for (event, all) in events {
        told.push(event);
        let mut before = None;
        for (bytes, answer) in all {
            let step: Step = Box::new(move |desk, _| {
                desk[..bytes.len()].copy_from_slice(&bytes);
                left(Call::Ask, bytes.len())
            });
            steps.push(expects(before, step));
            before = Some(answer);
        }
        steps.push(expects(before, offers(action)));
    }
    let window = &Window::new(named, given);
    let mut guest = Guest::new(script(steps), room.home(), &room.served, Mute, Mute, &screen, window);
    for event in told {
        assert_eq!(room.run(with(window, Driver(&done), tell(&mut guest, event, NOW, |_| ()))), Ok(()));
    }
    done.take()
}

pub fn expects(answer: Option<Result<(), Refusal>>, mut then: Step) -> Step {
    Box::new(move |desk, length| {
        if let Some(answer) = answer {
            assert_eq!(read_answer(&mut Reader::new(&desk[..length])), Ok(answer));
        }
        then(desk, length)
    })
}
