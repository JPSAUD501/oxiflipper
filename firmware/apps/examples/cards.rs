// SPDX-License-Identifier: GPL-3.0-only

//! An app that does each thing with a card of 125 kHz, a contact key and a chip on 1-Wire when a person presses OK for it,
//! and says what came of it. It is for `firmware/examples/app_cards_test.rs`.

#![no_std]
#![no_main]

use oxiflipper_design::{Action, Content, Icon, Key, Line, Message, Name, Picture, Touch, View};
use oxiflipper_firmware_apps::app;
use oxiflipper_kit::{
    About, App, Both, Change, ContactKey, Group, KeyRole, Language, Lasts, News, Origin, Part, Pin, Refusal, Right,
    Rights, Scene, WireChip, With,
    ibutton::{Command, Rom},
    rfid::{Card, Demodulation},
};

app!(Cards, stack: 4096);

#[derive(Clone, Copy, PartialEq)]
enum Deed {
    ReadCard,
    WriteCard,
    BeCard,
    Record,
    Play,
    Hear,
    ReadKey,
    WriteKey,
    BeKey,
    AskChip,
    BeChip,
    BeChipOnContact,
}

impl Deed {
    const ALL: [Self; 12] = [
        Self::ReadCard,
        Self::WriteCard,
        Self::BeCard,
        Self::Record,
        Self::Play,
        Self::Hear,
        Self::ReadKey,
        Self::WriteKey,
        Self::BeKey,
        Self::AskChip,
        Self::BeChip,
        Self::BeChipOnContact,
    ];

    const fn name(self) -> &'static str {
        match self {
            Self::ReadCard => "Read card",
            Self::WriteCard => "Write card",
            Self::BeCard => "Be card",
            Self::Record => "Record",
            Self::Play => "Play",
            Self::Hear => "Hear",
            Self::ReadKey => "Read key",
            Self::WriteKey => "Write key",
            Self::BeKey => "Be key",
            Self::AskChip => "Ask chip",
            Self::BeChip => "Be chip",
            Self::BeChipOnContact => "Be chip on 17",
        }
    }
}

/// How many pulses it hears before it has enough.
const ENOUGH: usize = 1000;
const FILE: &str = "heard.ask.raw";
/// The two commands of a thermometer that a master needs for what it remembers.
const WRITE: u8 = 0x4e;
const READ: u8 = 0xbe;

struct Cards {
    at: usize,
    said: Line,
    card: Option<Card>,
    key: Option<ContactKey>,
    pulses: usize,
    records: bool,
}

impl App for Cards {
    const ABOUT: About = About {
        id: "cards",
        name: Both { english: "Cards", portuguese: "Cartões" },
        purpose: Both { english: "Tries cards and keys", portuguese: "Testa cartões e chaves" },
        group: Group::Tools,
        folder: "cards",
        old_folder: None,
        origin: Origin::Behavior { source: "", authors: "" },
    };
    const RIGHTS: Rights = Rights::NONE.with(Right::Card).with(Right::Pins);
    const SCENES: &'static [Scene] = &[];

    fn open(_: Option<&str>, _: &mut With<'_>) -> Self {
        Self { at: 0, said: Line::default(), card: None, key: None, pulses: 0, records: false }
    }

    fn show(&self, _: Language, show: &mut dyn FnMut(&View<'_>)) {
        let message =
            Message { picture: Picture::Icon(Icon::Info), heading: "Last", body: self.said.as_str(), progress: None };
        let title = Name(Deed::ALL[self.at].name());
        show(&View { action: Some(Action::press("Go").sends()), ..View::new(title, Content::Message(message)) });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if touch == Touch::Press(Key::Right) {
            self.at = (self.at + 1) % Deed::ALL.len();
            return Change::Moved;
        }
        if !is_ok {
            return Change::Stay;
        }
        self.said = Line::default();
        if let Err(refusal) = self.act(with) {
            self.say(format_args!("refused {refusal:?}"));
        }
        Change::Moved
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) -> Change {
        match news {
            News::Tag(card) => {
                self.card = Some(*card);
                self.say(format_args!("{} {:02X?}", card.protocol().name(), card.data()));
            }
            News::ContactKey(key) => {
                // The first one goes on the blank that comes after it.
                self.key.get_or_insert(key);
                self.say(format_args!("{key:02X?}"));
            }
            News::Pulses(_, pulses) => {
                self.pulses += pulses.len();
                if self.pulses < ENOUGH {
                    return Change::Stay;
                }
                with.hardware.stop(Part::Rfid);
                self.say(format_args!("enough"));
            }
            News::Told(code, bytes) => {
                if code == WRITE {
                    // It remembers what it is told, as the real one does.
                    let _ = with.hardware.one_wire().answer(READ, bytes);
                }
                self.say(format_args!("told {code:02X} {bytes:02X?}"));
            }
            News::Tried(_, how) => self.say(format_args!("tried {how:?}")),
            News::Served(_) => self.say(format_args!("served")),
            News::Gone(_) => self.say(format_args!("gone")),
            News::Broken(..) => self.say(format_args!("broken")),
            News::Ended(_, ending) => self.say(format_args!("ended {ending:?}")),
            News::Lost(_, refusal) => self.say(format_args!("lost {refusal:?}")),
            _ => return Change::Stay,
        }
        Change::Moved
    }
}

impl Cards {
    fn say(&mut self, what: core::fmt::Arguments<'_>) {
        self.said = Line::from_format(what);
    }

    fn act(&mut self, with: &mut With<'_>) -> Result<(), Refusal> {
        let hardware = &mut *with.hardware;
        match Deed::ALL[self.at] {
            Deed::ReadCard => hardware.rfid().read()?,
            Deed::WriteCard => {
                if let Some(card) = &self.card {
                    hardware.rfid().write(card)?;
                }
            }
            Deed::BeCard => {
                if let Some(card) = &self.card {
                    hardware.rfid().be(card)?;
                }
            }
            Deed::Record if self.records => {
                hardware.stop(Part::Rfid);
                self.records = false;
                self.say(format_args!("stopped"));
                return Ok(());
            }
            Deed::Record => {
                hardware.rfid().record(FILE, Demodulation::Ask.field())?;
                self.records = true;
            }
            Deed::Play => hardware.rfid().play(FILE, Lasts::Once)?,
            Deed::Hear => {
                self.pulses = 0;
                hardware.rfid().listen(Demodulation::Ask.field())?;
            }
            Deed::ReadKey => hardware.contact_keys().read()?,
            Deed::WriteKey => {
                if let Some(key) = self.key {
                    hardware.contact_keys().write(KeyRole::Key(key))?;
                }
            }
            Deed::BeKey => {
                if let Some(key) = self.key {
                    hardware.contact_keys().be(KeyRole::Key(key))?;
                }
            }
            Deed::AskChip => {
                let wire = hardware.one_wire();
                wire.open(Pin::A4)?;
                let number = wire.next(None)?;
                let mut memory = [0; 8];
                // Skip its number, and read from the start on.
                wire.exchange(&[0xcc, 0xf0, 0, 0], &mut memory)?;
                self.say(format_args!("{:02X?} {memory:02X?}", number.unwrap_or_default()));
                return Ok(());
            }
            Deed::BeChip => hardware.one_wire().be(Pin::A4, thermometer())?,
            Deed::BeChipOnContact => hardware.one_wire().be(Pin::W1, thermometer())?,
        }
        self.say(format_args!("begins"));
        Ok(())
    }
}

fn thermometer() -> WireChip<'static> {
    const COMMANDS: &[Command<'static>] = &[
        Command { code: WRITE, takes: 3, says: &[], is_addressed: false },
        Command { code: READ, takes: 0, says: &[0x50, 0x05, 0x4b], is_addressed: false },
    ];
    let number = Rom([0x28, 1, 2, 3, 4, 5, 6, 0]).corrected();
    WireChip { number: number.0, knows_overdrive: true, commands: COMMANDS }
}
