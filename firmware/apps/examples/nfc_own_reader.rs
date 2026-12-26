// SPDX-License-Identifier: GPL-3.0-only

//! Its own reader for ST25TB, frame by frame: it waits for a card, reads it and keeps the file of it. It is for
//! `firmware/examples/app_nfc_test.rs`.

#![no_std]
#![no_main]

use core::fmt::Write as _;

use oxiflipper_design::{Action, Content, Icon, Line, Message, Picture, Touch, View};
use oxiflipper_firmware_apps::app;
use oxiflipper_kit::{
    About, App, Both, Change, Group, Language, News, Origin, Over, Part, Refusal, Right, Rights, Scene, Trouble, With,
    cards::st25tb::{Memory, Reader, Reading},
    nfc::file::save,
};

app!(OwnReader, stack: 6144);

#[expect(clippy::large_enum_variant, reason = "there is one of it, and no heap")]
enum Stage {
    Waits,
    Reads(Reader<Reading>),
    Kept(Memory),
    NotKept(Trouble),
    Refused(Refusal),
}

struct OwnReader {
    stage: Stage,
    now: u32,
}

fn reader() -> Stage {
    Stage::Reads(Reader::new(Reading::default()))
}

impl App for OwnReader {
    const ABOUT: About = About {
        id: "nfc_own_reader",
        name: Both { english: "Own reader", portuguese: "Leitor próprio" },
        purpose: Both { english: "Reads tickets by itself", portuguese: "Lê bilhetes por conta própria" },
        group: Group::Tools,
        folder: "nfc_own_reader",
        old_folder: None,
        origin: Origin::Behavior { source: "", authors: "" },
    };
    const RIGHTS: Rights = Rights::NONE.with(Right::Card);
    const SCENES: &'static [Scene] = &[];

    fn open(_: Option<&str>, with: &mut With<'_>) -> Self {
        Self { stage: Stage::Waits, now: with.now }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let mut body = Line::default();
        let heading = match &self.stage {
            Stage::Waits => "Waits",
            Stage::Reads(_) => "Reads",
            Stage::Kept(memory) => {
                memory.identity.uid.iter().for_each(|byte| _ = write!(body, "{byte:02X}"));
                "Kept"
            }
            Stage::NotKept(why) => {
                let _ = write!(body, "{why:?}");
                "Not kept"
            }
            Stage::Refused(why) => {
                let _ = write!(body, "{why:?}");
                "Refused"
            }
        };
        let message = Message { picture: Picture::Icon(Icon::Read), heading, body: body.as_str(), progress: None };
        let action = (!matches!(self.stage, Stage::Reads(_))).then_some(Action::press("Read").sends());
        show(&View { action, ..View::new(*Self::ABOUT.name.of(language), Content::Message(message)) });
    }

    fn touch(&mut self, _: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if !is_ok {
            return Change::Stay;
        }
        self.stage = with.hardware.nfc().be_reader().map_or_else(Stage::Refused, |()| reader());
        self.now = with.now;
        Change::Moved
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }

    fn wakes(&self) -> Option<u32> {
        matches!(self.stage, Stage::Reads(_)).then_some(self.now)
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        self.now = with.now;
        let Stage::Reads(own) = &mut self.stage else { return Change::Stay };
        match with.hardware.nfc().run(own) {
            Ok(false) => {}
            Err(why) => self.stage = Stage::Refused(why),
            Ok(true) => {
                let memory = own.dialog().memory().filter(|_| own.result() == Some(Ok(()))).cloned();
                // Without one it was no such card, or it left.
                self.stage = memory.map_or_else(reader, |memory| {
                    with.hardware.stop(Part::Nfc);
                    let kept = {
                        let mut writer = save(&memory);
                        with.files.save("Card.nfc", Over::Itself, &mut |piece| writer.fill(piece))
                    };
                    kept.map_or_else(Stage::NotKept, |()| Stage::Kept(memory))
                });
            }
        }
        Change::Progress
    }

    fn news(&mut self, news: News<'_>, _: &mut With<'_>) -> Change {
        match news {
            News::Ended(Part::Nfc, _) => self.stage = Stage::Waits,
            News::Lost(Part::Nfc, why) => self.stage = Stage::Refused(why),
            _ => return Change::Stay,
        }
        Change::Moved
    }
}
