// SPDX-License-Identifier: GPL-3.0-only

//! An app that does each thing with a contact key and a chip on 1-Wire when a person presses OK for it,
//! and says what came of it. It is for `firmware/examples/app_cards_test.rs`.

#![no_std]

use oxiflipper_design::{Action, Content, Icon, Key, Line, Message, Name, Picture, Touch, View};
use oxiflipper_firmware_apps::app;
use oxiflipper_kit::{
    About, App, Both, Change, Group, Language, News, Origin, Pin, Refusal, Right, Rights, Scene, WireChip, With,
    ibutton::{Command, Dallas, Key as ContactKey, Rom},
};
use oxiflipper_kit_cards::{Keys, Seen};

app!(contacts, Contacts);

#[derive(Clone, Copy, PartialEq)]
enum Deed {
    ReadKey,
    WriteKey,
    BeKey,
    AskChip,
    BeChip,
    BeChipOnContact,
}

impl Deed {
    const ALL: [Self; 6] =
        [Self::ReadKey, Self::WriteKey, Self::BeKey, Self::AskChip, Self::BeChip, Self::BeChipOnContact];

    const fn name(self) -> &'static str {
        match self {
            Self::ReadKey => "Read key",
            Self::WriteKey => "Write key",
            Self::BeKey => "Be key",
            Self::AskChip => "Ask chip",
            Self::BeChip => "Be chip",
            Self::BeChipOnContact => "Be chip on 17",
        }
    }
}

/// The two commands of a thermometer that a master needs for what it remembers.
const WRITE: u8 = 0x4e;
const READ: u8 = 0xbe;

struct Contacts {
    at: usize,
    said: Line,
    key: Option<Dallas>,
    keys: Keys,
}

impl App for Contacts {
    const ABOUT: About = About {
        id: "contacts",
        name: Both { english: "Contacts", portuguese: "Contatos" },
        purpose: Both { english: "Tries keys and chips", portuguese: "Testa chaves e chips" },
        group: Group::Tools,
        folder: "contacts",
        old_folder: None,
        origin: Origin::Behavior { source: "", authors: "" },
    };
    const RIGHTS: Rights = Rights::NONE.with(Right::Card).with(Right::Pins);
    const SCENES: &'static [Scene] = &[];
    const CLOSED: Option<Self> = Some(Self { at: 0, said: Line::EMPTY, key: None, keys: Keys::NEW });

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
        self.keys.news(&news);
        match news {
            News::Told(code, bytes) => {
                if code == WRITE {
                    // It remembers what it is told, as the real one does.
                    let _ = with.hardware.one_wire().answer(READ, bytes);
                }
                self.say(format_args!("told {code:02X} {bytes:02X?}"));
            }
            News::Served(_) => self.say(format_args!("served")),
            News::Ended(_, ending) => self.say(format_args!("ended {ending:?}")),
            News::Lost(_, refusal) => self.say(format_args!("lost {refusal:?}")),
            _ => return Change::Stay,
        }
        Change::Moved
    }

    fn wakes(&self) -> Option<u32> {
        self.keys.wakes()
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        match self.keys.wake(with.hardware, with.now) {
            Ok(seen) => self.see(seen, with),
            Err(refusal) => self.fails(refusal),
        }
    }
}

impl Contacts {
    fn say(&mut self, what: core::fmt::Arguments<'_>) {
        self.said = Line::from_format(what);
    }

    fn fails(&mut self, refusal: Refusal) -> Change {
        self.say(format_args!("refused {refusal:?}"));
        Change::Moved
    }

    fn see(&mut self, seen: Option<Seen<ContactKey>>, with: &mut With<'_>) -> Change {
        match seen {
            Some(Seen::There(ContactKey::Dallas(key))) => {
                // The first one goes on the blank that comes after it.
                self.key.get_or_insert(key);
                self.say(format_args!("Dallas {:02X?}", key.rom.0));
            }
            Some(Seen::Gone) => self.say(format_args!("gone")),
            Some(Seen::Written) => {
                self.say(format_args!("written"));
                if let Err(refusal) = self.keys.read(with.hardware.contact_keys(), with.now) {
                    self.fails(refusal);
                }
            }
            Some(Seen::There(_) | Seen::Tried(_)) | None => return Change::Stay,
        }
        Change::Moved
    }

    fn act(&mut self, with: &mut With<'_>) -> Result<(), Refusal> {
        let (hardware, now) = (&mut *with.hardware, with.now);
        match Deed::ALL[self.at] {
            Deed::ReadKey => self.keys.read(hardware.contact_keys(), now)?,
            Deed::WriteKey => {
                if let Some(key) = self.key {
                    self.keys.put(ContactKey::Dallas(key));
                    self.keys.write(hardware, now)?;
                }
            }
            Deed::BeKey => {
                if let Some(key) = self.key {
                    self.keys.put(ContactKey::Dallas(key));
                    self.keys.act(hardware.contact_keys())?;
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
