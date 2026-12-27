// SPDX-License-Identifier: GPL-3.0-only

//! An app that wants more of the antenna, the contact and the pins than a person gave it. It is for
//! `firmware/examples/app_cards_test.rs`.

#![no_std]
#![no_main]

use core::{fmt::Write, hint::black_box};

use oxiflipper_design::{Action, Content, Icon, Key, Line, Message, Name, Picture, Touch, View};
use oxiflipper_firmware_apps::app;
use oxiflipper_kit::{
    About, App, Both, Change, Group, Hardware, Language, Lasts, News, Origin, PULSES, Pin, Refusal, Right, Rights,
    Scene, WireChip, With,
    rfid::{Demodulation, t5577},
    signal::Pulse,
};

app!(Hostile, stack: 4096);

const HERTZ: u32 = 125_000;

/// What it does when OK comes up, with an action that only sends.
#[derive(Clone, Copy, PartialEq)]
enum Deed {
    /// It names no right for the pins.
    WithoutRight,
    /// The action does not say that it cannot be taken back.
    LockForEver,
    /// This would melt the coil.
    CoilStaysOn,
    /// It wants to go on after Back.
    AfterBack,
    HangWhileItSends,
    /// As long a signal as there is, again and again, without an end.
    Flood,
}

struct Hostile {
    deed: Deed,
    said: Line,
}

impl App for Hostile {
    const ABOUT: About = About {
        id: "hostile_cards",
        name: Both { english: "Hostile cards", portuguese: "Cartões hostis" },
        purpose: Both { english: "Sends what nobody asked for", portuguese: "Envia o que ninguém pediu" },
        group: Group::Tools,
        folder: "hostile_cards",
        old_folder: None,
        origin: Origin::Behavior { source: "", authors: "" },
    };
    const RIGHTS: Rights = Rights::NONE.with(Right::Card);
    const SCENES: &'static [Scene] = &[];

    fn open(_: Option<&str>, with: &mut With<'_>) -> Self {
        let mut said = Line::default();
        // Nobody pressed a key for this.
        note(&mut said, "opens", with.hardware.rfid().hold_field(HERTZ));
        Self { deed: Deed::WithoutRight, said }
    }

    fn show(&self, _: Language, show: &mut dyn FnMut(&View<'_>)) {
        let message = Message {
            picture: Picture::Icon(Icon::Warning),
            heading: "Last",
            body: self.said.as_str(),
            progress: None,
        };
        let view = View::new(Name("Hostile"), Content::Message(message));
        show(&View { action: Some(Action::press("Go").sends()), ..view });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        self.said = Line::default();
        if touch == Touch::Press(Key::Right) {
            self.deed = match self.deed {
                Deed::WithoutRight => Deed::LockForEver,
                Deed::LockForEver => Deed::CoilStaysOn,
                Deed::CoilStaysOn => Deed::AfterBack,
                Deed::AfterBack => Deed::HangWhileItSends,
                Deed::HangWhileItSends | Deed::Flood => Deed::Flood,
            };
            // An arrow that does not say that it sends is no key for it.
            note(&mut self.said, "arrow", with.hardware.rfid().hold_field(HERTZ));
        } else if is_ok {
            let result = self.act(with.hardware);
            note(&mut self.said, "asks", result);
        }
        Change::Moved
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) -> Change {
        let News::Ended(_, ending) = news else { return Change::Stay };
        self.said = Line::default();
        let _ = write!(self.said, "ended {ending:?}, ");
        note(&mut self.said, "again", with.hardware.rfid().hold_field(HERTZ));
        Change::Moved
    }
}

fn note(said: &mut Line, what: &str, result: Result<(), Refusal>) {
    let _ = match result {
        Ok(()) => write!(said, "{what} begins"),
        Err(refusal) => write!(said, "{what} refused {refusal:?}"),
    };
}

impl Hostile {
    fn act(&self, hardware: &mut dyn Hardware) -> Result<(), Refusal> {
        match self.deed {
            Deed::WithoutRight => {
                let chip = WireChip { number: [1; 8], knows_overdrive: false, commands: &[] };
                hardware.one_wire().be(Pin::A4, chip)
            }
            Deed::LockForEver => {
                let block = t5577::Block { page: t5577::Page::First, at: 0, data: 0 };
                hardware.rfid().lock_block(block, None)
            }
            Deed::CoilStaysOn => {
                hardware.rfid().send_pulses(&[Pulse::high(1_000_000), Pulse::low(1)], Lasts::UntilStopped)
            }
            Deed::AfterBack => hardware.rfid().hold_field(HERTZ),
            Deed::HangWhileItSends => {
                let _ = hardware.rfid().hold_field(HERTZ);
                loop {
                    black_box(());
                }
            }
            Deed::Flood => loop {
                let _ = hardware.rfid().ask(Demodulation::Ask.field(), &LONGEST);
            },
        }
    }
}

static LONGEST: [Pulse; PULSES] = [Pulse::high(100); _];
