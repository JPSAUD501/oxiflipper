// SPDX-License-Identifier: GPL-3.0-only

//! Reads each card that comes, keeps it in a file, and then is that card. Five apps are this one, each with
//! its own families.

use core::fmt::Write as _;

use oxiflipper_design::{Action, Content, Icon, Line, Message, Picture, Touch, View};
use oxiflipper_kit::{
    About, App, Both, Change, Group, Language, News, Origin, Part, Refusal, Right, Rights, Scene, With,
};
use oxiflipper_kit_nfc::{Cards, NfcCard, Seen};

use super::{FAMILIES, ID};

const FILE: &str = "Card.nfc";
/// How long after a look the next one is.
const PAUSE: u32 = 50;

enum Stage {
    Looks,
    Whole,
    InPart,
    Kept,
    Acts,
    Refused(Refusal),
}

pub struct Reads {
    stage: Stage,
    card: Option<NfcCard>,
    cards: Cards<FAMILIES>,
    now: u32,
}

impl Reads {
    fn start(&mut self, with: &mut With<'_>) {
        self.now = with.now;
        self.cards.forget();
        self.stage = with.hardware.nfc().look().map_or_else(Stage::Refused, |()| Stage::Looks);
    }

    fn act(&mut self, with: &mut With<'_>) -> Result<(), Refusal> {
        self.cards.load(with.files, FILE)?;
        self.cards.act(with.hardware.nfc())
    }
}

impl App for Reads {
    const ABOUT: About = About {
        id: ID,
        name: Both { english: "Reads", portuguese: "Lê" },
        purpose: Both { english: "Reads each card that comes", portuguese: "Lê cada cartão que chega" },
        group: Group::Tools,
        folder: ID,
        old_folder: None,
        origin: Origin::Behavior { source: "", authors: "" },
    };
    const RIGHTS: Rights = Rights::NONE.with(Right::Card);
    const SCENES: &'static [Scene] = &[];

    const CLOSED: Option<Self> = Some(Self { stage: Stage::Looks, card: None, cards: Cards::new(), now: 0 });

    fn begin(&mut self, _: Option<&str>, with: &mut With<'_>) {
        self.start(with);
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let heading = match self.stage {
            Stage::Looks => "Looks",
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
        let message = Message { picture: Picture::Icon(Icon::Read), heading, body: body.as_str(), progress: None };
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
        let next = match self.stage {
            Stage::Whole | Stage::InPart => self.cards.save(with.files, FILE).map(|()| Stage::Kept),
            Stage::Kept => self.act(with).map(|()| Stage::Acts),
            _ => return Change::Stay,
        };
        self.stage = next.unwrap_or_else(Stage::Refused);
        Change::Moved
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }

    fn wakes(&self) -> Option<u32> {
        (!matches!(self.stage, Stage::Acts | Stage::Refused(_))).then(|| self.now.wrapping_add(PAUSE))
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        self.now = with.now;
        match self.cards.look(with.hardware.nfc(), &mut |_| {}) {
            Ok(None) => return Change::Stay,
            Ok(Some(Seen::Gone)) => self.card = None,
            Ok(Some(Seen::Card { card, is_whole, .. })) => {
                (self.stage, self.card) = (if is_whole { Stage::Whole } else { Stage::InPart }, Some(card));
            }
            Err(why) => self.stage = Stage::Refused(why),
        }
        Change::Progress
    }

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) -> Change {
        if let News::Ended(Part::Nfc, _) = news {
            self.start(with);
            return Change::Progress;
        }
        let done = self.cards.news(&news, with.hardware.nfc());
        match (news, done) {
            (News::Lost(Part::Nfc, why), _) | (_, Err(why)) => self.stage = Stage::Refused(why),
            _ => return Change::Stay,
        }
        Change::Progress
    }
}
