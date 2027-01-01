// SPDX-License-Identifier: GPL-3.0-only

//! An app that does each thing with a card of 125 kHz when a person presses OK for it, and says what came of it. It is for `firmware/examples/app_cards_test.rs`.

#![no_std]

use oxiflipper_design::{Action, Content, Icon, Key, Line, Message, Name, Picture, Touch, View};
use oxiflipper_firmware_apps::app;
use oxiflipper_kit::{
    About, App, Both, Change, Group, Language, Lasts, News, OnCoil, Origin, Part, Refusal, Right, Rights, Scene, With,
    rfid::{Card, Demodulation},
};
use oxiflipper_kit_cards::{Recording, Seen, Tags, play};

app!(cards, Cards);

#[derive(Clone, Copy, PartialEq)]
enum Deed {
    ReadCard,
    WriteCard,
    BeCard,
    Record,
    Play,
    Hear,
}

impl Deed {
    const ALL: [Self; 6] = [Self::ReadCard, Self::WriteCard, Self::BeCard, Self::Record, Self::Play, Self::Hear];

    const fn name(self) -> &'static str {
        match self {
            Self::ReadCard => "Read card",
            Self::WriteCard => "Write card",
            Self::BeCard => "Be card",
            Self::Record => "Record",
            Self::Play => "Play",
            Self::Hear => "Hear",
        }
    }
}

/// How many pulses it hears before it has enough.
const ENOUGH: usize = 1000;
const FILE: &str = "heard.ask.raw";

struct Cards {
    at: usize,
    said: Line,
    card: Option<Card>,
    does: Does,
    tags: Tags,
    recording: Option<Recording>,
}

/// What takes what is heard.
enum Does {
    Nothing,
    Tags,
    Records,
    /// So many pulses by now.
    Counts(usize),
}

impl App for Cards {
    const ABOUT: About = About {
        id: "cards",
        name: Both { english: "Cards", portuguese: "Cartões" },
        purpose: Both { english: "Tries cards", portuguese: "Testa cartões" },
        group: Group::Tools,
        folder: "cards",
        old_folder: None,
        origin: Origin::Behavior { source: "", authors: "" },
    };
    const RIGHTS: Rights = Rights::NONE.with(Right::Card);
    const SCENES: &'static [Scene] = &[];
    const CLOSED: Option<Self> =
        Some(Self { at: 0, said: Line::EMPTY, card: None, does: Does::Nothing, tags: Tags::new(), recording: None });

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
        let seen = match &mut self.does {
            Does::Tags => {
                let seen = self.tags.news(with.hardware, &news, with.now);
                self.see_card(seen)
            }
            Does::Records => {
                let Some(recording) = &mut self.recording else { return Change::Stay };
                let result = recording.news(with.files, FILE, &news, with.now);
                self.fails(result)
            }
            Does::Counts(count) => {
                if let News::Pulses(_, pulses) = news {
                    *count += pulses.len();
                }
                if *count < ENOUGH {
                    Change::Stay
                } else {
                    with.hardware.stop(Part::Rfid);
                    self.does = Does::Nothing;
                    self.say(format_args!("enough"));
                    Change::Moved
                }
            }
            Does::Nothing => Change::Stay,
        };
        match news {
            News::Ended(_, ending) => self.say(format_args!("ended {ending:?}")),
            News::Lost(_, refusal) => self.say(format_args!("lost {refusal:?}")),
            _ => return seen,
        }
        Change::Moved
    }

    fn wakes(&self) -> Option<u32> {
        match self.does {
            Does::Tags => self.tags.wakes(),
            _ => None,
        }
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        match self.does {
            Does::Tags => match self.tags.wake(with.hardware, with.now) {
                Ok(seen) => self.see_card(seen),
                Err(refusal) => self.fails(Err(refusal)),
            },
            _ => Change::Stay,
        }
    }
}

impl Cards {
    fn say(&mut self, what: core::fmt::Arguments<'_>) {
        self.said = Line::from_format(what);
    }

    fn fails(&mut self, result: Result<(), Refusal>) -> Change {
        let Err(refusal) = result else { return Change::Stay };
        self.does = Does::Nothing;
        self.say(format_args!("refused {refusal:?}"));
        Change::Moved
    }

    fn see_card(&mut self, seen: Option<Seen<Card>>) -> Change {
        match seen {
            Some(Seen::There(card)) => {
                self.card = Some(card);
                self.say(format_args!("{} {:02X?}", card.protocol().name(), card.data()));
            }
            Some(Seen::Gone) => self.say(format_args!("gone")),
            Some(Seen::Written) => self.say(format_args!("written")),
            Some(Seen::Tried(how)) => self.say(format_args!("tried {how:?}")),
            None => return Change::Stay,
        }
        Change::Moved
    }

    fn act(&mut self, with: &mut With<'_>) -> Result<(), Refusal> {
        let (hardware, now) = (&mut *with.hardware, with.now);
        self.does = Does::Nothing;
        match Deed::ALL[self.at] {
            Deed::ReadCard => {
                self.tags.read(hardware, None, now)?;
                self.does = Does::Tags;
            }
            Deed::WriteCard => {
                if let Some(card) = &self.card {
                    self.tags.write(hardware, card, now)?;
                    self.does = Does::Tags;
                }
            }
            Deed::BeCard => {
                if let Some(card) = &self.card {
                    hardware.rfid().send(OnCoil::Load(Lasts::UntilStopped), &mut card.waves())?;
                }
            }
            Deed::Record => {
                if let Some(mut recording) = self.recording.take() {
                    hardware.stop(Part::Rfid);
                    recording.keep(with.files, FILE)?;
                    self.say(format_args!("stopped"));
                    return Ok(());
                }
                let field = Demodulation::Ask.field();
                self.recording = Some(Recording::begin(hardware.rfid(), with.files, FILE, field, now)?);
                self.does = Does::Records;
            }
            Deed::Play => _ = play(hardware, with.files, FILE, Lasts::Once)?,
            Deed::Hear => {
                hardware.rfid().listen(Demodulation::Ask.field())?;
                self.does = Does::Counts(0);
            }
        }
        self.say(format_args!("begins"));
        Ok(())
    }
}
