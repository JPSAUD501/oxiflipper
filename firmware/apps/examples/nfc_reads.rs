// SPDX-License-Identifier: GPL-3.0-only

//! Reads each card that comes, keeps it in a file, and then is that card. It is for `firmware/examples/app_nfc_test.rs`.

#![no_std]
#![no_main]

use core::fmt::Write as _;

use oxiflipper_design::{Action, Content, Icon, Line, Message, Picture, Progress, Touch, View};
use oxiflipper_firmware_apps::app;
use oxiflipper_kit::{
    About, App, Both, Change, Group, Language, News, NfcCard, Origin, Part, Refusal, Right, Rights, Role, Scene, With,
};

app!(Reads, stack: 4096);

const FILE: &str = "Card.nfc";

#[derive(Clone, Copy)]
enum Stage {
    Looks,
    Reads(u8),
    Whole,
    InPart,
    Kept,
    Acts,
    Refused(Refusal),
}

struct Reads {
    stage: Stage,
    card: Option<NfcCard>,
}

impl Reads {
    fn begin(&mut self, with: &mut With<'_>) {
        self.stage = with.hardware.nfc().read(&[]).map_or_else(Stage::Refused, |()| Stage::Looks);
    }
}

impl App for Reads {
    const ABOUT: About = About {
        id: "nfc_reads",
        name: Both { english: "Reads", portuguese: "Lê" },
        purpose: Both { english: "Reads each card that comes", portuguese: "Lê cada cartão que chega" },
        group: Group::Tools,
        folder: "nfc_reads",
        old_folder: None,
        origin: Origin::Behavior { source: "", authors: "" },
    };
    const RIGHTS: Rights = Rights::NONE.with(Right::Card);
    const SCENES: &'static [Scene] = &[];

    fn open(_: Option<&str>, with: &mut With<'_>) -> Self {
        let mut app = Self { stage: Stage::Looks, card: None };
        app.begin(with);
        app
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let heading = match self.stage {
            Stage::Looks => "Looks",
            Stage::Reads(_) => "Reads",
            Stage::Whole => "Whole",
            Stage::InPart => "In part",
            Stage::Kept => "Kept",
            Stage::Acts => "Is the card",
            Stage::Refused(_) => "Refused",
        };
        let mut body = Line::default();
        if let Stage::Refused(why) = self.stage {
            let _ = write!(body, "{why:?}");
        } else if let Some(card) = self.card {
            let _ = write!(body, "{:?} ", card.family);
            card.id.as_slice().iter().for_each(|byte| _ = write!(body, "{byte:02X}"));
        }
        let progress = if let Stage::Reads(percent) = self.stage { Some(Progress::Known(percent)) } else { None };
        let message = Message { picture: Picture::Icon(Icon::Read), heading, body: body.as_str(), progress };
        let action = match self.stage {
            Stage::Whole | Stage::InPart => Some(Action::press("Keep")),
            Stage::Kept => Some(Action::press("Be it").sends()),
            _ => None,
        };
        show(&View { action, ..View::new(*Self::ABOUT.name.of(language), Content::Message(message)) });
    }

    fn touch(&mut self, _: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if !is_ok {
            return Change::Stay;
        }
        let nfc = with.hardware.nfc();
        let (done, next) = match self.stage {
            Stage::Whole | Stage::InPart => (nfc.save(FILE), Stage::Kept),
            Stage::Kept => (nfc.be(Role::File(FILE)), Stage::Acts),
            _ => return Change::Stay,
        };
        self.stage = done.map_or_else(Stage::Refused, |()| next);
        Change::Moved
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) -> Change {
        match news {
            News::Progress(Part::Nfc, percent) => self.stage = Stage::Reads(percent),
            News::Card(card) => (self.stage, self.card) = (Stage::Whole, Some(card)),
            News::ReadInPart(card, _) => (self.stage, self.card) = (Stage::InPart, Some(card)),
            News::Gone(Part::Nfc) => self.card = None,
            News::Ended(Part::Nfc, _) => self.begin(with),
            News::Lost(Part::Nfc, why) => self.stage = Stage::Refused(why),
            _ => return Change::Stay,
        }
        Change::Progress
    }
}
