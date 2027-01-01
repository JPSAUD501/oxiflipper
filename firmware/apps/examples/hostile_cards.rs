// SPDX-License-Identifier: GPL-3.0-only

//! An app that wants more of the antenna, the contact and the pins than a person gave it. It is for
//! `firmware/examples/app_cards_test.rs`.

#![no_std]

use core::{fmt::Write, hint::black_box, iter};

use oxiflipper_design::{Action, Content, Icon, Key, Line, Message, Name, Picture, Touch, View};
use oxiflipper_firmware_apps::app;
use oxiflipper_kit::{
    About, App, Both, Change, Group, Hardware, Language, Lasts, News, OnCoil, Origin, Pin, Refusal, Right, Rights,
    Scene, WAVES, WireChip, With,
    rfid::{Demodulation, Waves, t5577, waves},
};

app!(hostile_cards, Hostile);

const ASK: OnCoil = OnCoil::Ask(Demodulation::Ask.field());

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
        note(&mut said, "opens", hold_field(with.hardware));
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
            note(&mut self.said, "arrow", hold_field(with.hardware));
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
        note(&mut self.said, "again", hold_field(with.hardware));
        Change::Moved
    }
}

fn hold_field(hardware: &mut dyn Hardware) -> Result<(), Refusal> {
    hardware.rfid().send(ASK, &mut iter::empty())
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
                let gaps = t5577::write_block(t5577::Page::First, 0, 0, true, None).ok_or(Refusal::NotPossible)?;
                hardware.rfid().send(ASK, &mut waves(gaps))
            }
            Deed::CoilStaysOn => {
                let on = Waves { on: 50_000, off: 1, times: 1000 };
                hardware.rfid().send(OnCoil::Bare(Lasts::UntilStopped), &mut iter::once(on))
            }
            Deed::AfterBack => hold_field(hardware),
            Deed::HangWhileItSends => {
                let _ = hold_field(hardware);
                loop {
                    black_box(());
                }
            }
            Deed::Flood => loop {
                let _ = hardware.rfid().send(ASK, &mut iter::repeat_n(Waves::once(100, 100), WAVES));
            },
        }
    }
}
