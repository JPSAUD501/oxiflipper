// SPDX-License-Identifier: GPL-3.0-only

//! Puts the parts of the firmware back. Most areas are files on the SD card, and a card that is new, was formatted or
//! comes from another version does not have them. Whoever wants to read a card then gets here, sees what happened, and
//! with one key the device installs the package of its own version again and brings them to where they wanted to go.
//!
//! It is always in the flash, so it is small: the updater does the work, after a restart, and here nothing is unpacked.
//!
//! It is begun and not finished: nothing loads a part yet, and no entry leads here.

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_design::{Icon, Key, Line, Scroll, Signal, Text, Touch, step};
use oxiflipper_packages::{Place, VERSION, Version, version};
use oxiflipper_ports::parts::{Part, State};
use oxiflipper_protocol::oxi::{
    JobFound, Operation, PartsListResult, PartsRepairResult, ProblemCode, Request, UpdateProblem,
};
use oxiflipper_shortcuts as shortcuts;
use oxiflipper_ui::{
    Area, Around, At, Both, Card, CardProblem, CardTrouble, Change, Ending, Entry, Nature, NoOptions, Returned, Route,
    Says, SdCard, Shown, Sight, Stays, Step, Title, To, Told, Words, words::common,
};
use oxiflipper_update::{Reason, Step as Stage};
use oxiflipper_updating::Reader;

mod scenes;
mod show;
mod words;
mod work;

pub use work::{Found, Offer, Work, work};

#[derive(Default, Stays)]
pub struct Parts {
    page: Page,
    /// The screen that the person was on their way to. Empty when it was none.
    wants: work::Screen,
    stands: Stands,
    offer: Offer,
    /// What went wrong with the last repair, if there was one and anything did.
    after: Option<Option<Reason>>,
    lacks: Option<u64>,
    is_low: bool,
    /// The version of this firmware.
    here: Text<16>,
    /// What a program asked for, for the answer.
    asked: Option<Operation>,
    /// The package of this version, as a program says it.
    said: Line,
}

#[derive(Stays)]
enum Page {
    Look {
        is_after: bool,
    },
    /// What is wrong with the card, and the one thing to do about it.
    Found,
    How {
        scroll: Scroll,
    },
    Ask {
        selected: usize,
    },
    PutBack {
        /// The one that the person said yes to. A program says yes to the one of this version.
        place: Option<Place>,
        may_be_unsigned: bool,
        /// The updater cannot ask again, so what began keeps it.
        reader: Reader,
        restarts: bool,
    },
    Battery,
    InUse,
    AllHere {
        /// Why the screen that the person wanted did not open.
        refused: Option<Words>,
    },
    NotBack(Option<Reason>),
    NotRestarted,
}

impl Default for Page {
    fn default() -> Self {
        Self::Look { is_after: false }
    }
}

/// How the parts are, all together.
#[derive(Default, Stays)]
struct Stands {
    count: u8,
    here: u8,
    missing: u8,
    /// The first of those that are not here, and the last one that was told.
    first: Text<16>,
    last: Option<(Text<16>, Why)>,
    /// There is one of another version, and its number when somebody knows it.
    other: Option<Option<Version>>,
    /// For a program.
    lines: Text<480>,
    number: Text<16>,
}

/// Why the parts cannot be used. A card of another version says more than what is missing on it, and what is missing
/// more than what is damaged.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Why {
    Missing,
    Damaged,
    Older,
    Newer,
    Other,
}

impl Why {
    const fn name(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Damaged => "damaged",
            Self::Older => "older",
            Self::Newer => "newer",
            Self::Other => "other",
        }
    }

    fn of(other: Option<Version>, here: Option<Version>) -> Self {
        match (other, here) {
            (Some(other), Some(here)) if other < here => Self::Older,
            (Some(other), Some(here)) if other > here => Self::Newer,
            _ => Self::Other,
        }
    }
}

impl Stands {
    fn push(&mut self, part: Part, here: &str) {
        self.count += 1;
        let why = match part.state {
            State::Here => {
                self.here += 1;
                return;
            }
            State::Missing => {
                self.missing += 1;
                Why::Missing
            }
            State::Damaged => Why::Damaged,
            State::Other(other) => {
                if self.other.flatten().is_none() {
                    self.other = Some(other);
                }
                Why::of(other, version(here))
            }
        };
        if self.last.is_none() {
            self.first = part.area.clone();
        }
        if let Some([major, minor, patch]) = self.other.flatten() {
            self.number = Text::from_format(format_args!("{major}.{minor}.{patch}"));
        }
        // An area can have several parts, and a program needs to know of the area.
        let now = (part.area, why);
        if self.last.as_ref() != Some(&now) {
            for letter in [now.0.as_str(), "\t", why.name(), "\n"].into_iter().flat_map(str::chars) {
                self.lines.push(letter);
            }
            self.last = Some(now);
        }
    }

    fn why(&self, here: &str) -> Why {
        match self.other {
            Some(other) => Why::of(other, version(here)),
            None if self.missing > 0 => Why::Missing,
            None => Why::Damaged,
        }
    }

    const fn is_whole(&self) -> bool {
        self.here == self.count
    }
}

impl Parts {
    fn begin(&mut self, page: Page, wants: &str) {
        (self.page, self.wants, self.here) = (page, Text::of(wants), Text::of(VERSION));
    }

    fn to(&mut self, page: Page) -> Step {
        self.page = page;
        Change::Opened.into()
    }

    fn look(&mut self) -> Step {
        self.to(Page::Look { is_after: false })
    }

    /// Where the person wanted to go. A screen that nobody here has a name for is not lost: its area opens.
    fn goes(&self, around: &Around<'_, '_, NoOptions>) -> Option<&'static str> {
        let wants = self.wants.as_str();
        let place = shortcuts::find(wants).map(|place| place.screen);
        place.or_else(|| around.area_of(wants).map(|card| card.name))
    }

    fn ok(&mut self, around: &Around<'_, '_, NoOptions>) -> Step {
        match (&self.page, &self.offer) {
            (Page::Found, Offer::Package { .. }) => self.to(Page::Ask { selected: 0 }),
            (Page::Found, Offer::Nothing) => self.to(Page::How { scroll: Scroll::default() }),
            (Page::Ask { selected: 0 }, _) => self.back(),
            (Page::Ask { .. } | Page::Battery, Offer::Package { place, .. }) => {
                let place = Some(place.clone());
                self.to(Page::PutBack {
                    place,
                    may_be_unsigned: true,
                    reader: Reader::of(around.settings()),
                    restarts: false,
                })
            }
            (Page::AllHere { .. }, _) => self.goes(around).map_or(Step::Leave, |screen| Step::Go(Route::to(screen))),
            (Page::Look { .. } | Page::PutBack { .. }, _) => Change::Stay.into(),
            _ => self.look(),
        }
    }

    fn back(&mut self) -> Step {
        match self.page {
            Page::How { .. } | Page::Ask { .. } | Page::Battery | Page::NotRestarted => {
                self.page = Page::Found;
                Change::Returned.into()
            }
            _ => Step::Leave,
        }
    }

    /// The work did what it was there for, and what it found says where to go.
    fn over(&mut self) -> Step {
        let page = match self.after.take() {
            _ if self.stands.is_whole() => Page::AllHere { refused: None },
            _ if self.is_low => Page::Battery,
            Some(Some(Reason::NoRoom(kilobytes))) => {
                self.lacks = (kilobytes > 0).then(|| u64::from(kilobytes) * 1024);
                return self.waits(CardProblem::Full(self.lacks).into());
            }
            Some(reason) => Page::NotBack(reason),
            None => Page::Found,
        };
        self.to(page)
    }

    fn failed(&mut self, code: ProblemCode, around: &Around<'_, '_, NoOptions>) -> Step {
        match (&self.page, code) {
            (Page::PutBack { restarts: true, .. }, _) => self.to(Page::NotRestarted),
            (_, ProblemCode::Busy) => self.to(Page::InUse),
            // The package that the person said yes to is not there any more, or nothing is.
            (Page::PutBack { .. }, ProblemCode::NotFound | ProblemCode::NoCard | ProblemCode::CardUnreadable) => {
                self.look()
            }
            (Page::PutBack { .. }, ProblemCode::Refused) => self.to(Page::Found),
            (_, ProblemCode::Full) => self.waits(CardProblem::Full(self.lacks).into()),
            _ => {
                let wants = self.wants.as_str();
                let title = title_of(wants, around.area_of(wants)).unwrap_or(words::TITLE);
                let trouble = CardTrouble::of(code).unwrap_or(CardProblem::Unusable.into());
                self.waits(trouble.titled(Title::Ours(title.into())).saying(words::ON_IT))
            }
        }
    }

    /// The shell says what is wrong with the card. When it is over, what was known of the card is of no use.
    fn waits(&mut self, trouble: CardTrouble) -> Step {
        if !matches!(self.page, Page::Look { .. }) {
            self.page = Page::Look { is_after: false };
        }
        Step::Card(trouble)
    }
}

/// What the person calls the area of a screen. One that this device cannot open now still has its name.
fn title_of(screen: &str, area: Option<&Card>) -> Option<Both> {
    let area = area.map(|card| card.title);
    area.or_else(|| shortcuts::find(screen.split('.').next()?).map(|place| place.words))
}

impl Area for Parts {
    const CARD: Card = Card {
        name: "parts",
        title: words::TITLE,
        icon: Icon::SdCard,
        is_in_menu: false,
        // The first start after a repair opens this one.
        entries: &[Entry { name: "done", words: words::ENDED }],
        files: &[],
        operations: &[Operation::PartsList, Operation::PartsRepair],
        guests: &[],
    };
    type Options = NoOptions;
    type Work = Work;
    type Found = Found;
    type Held = ();

    /// What it is about is the name of the screen that the person wanted.
    fn open(&mut self, to: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<()> {
        let To::Screen(At { entry, about, .. }) = to else { return None };
        matches!(entry, "" | "done").then(|| self.begin(Page::Look { is_after: !entry.is_empty() }, about))
    }

    fn nature(&self) -> Nature {
        let (says, is_awaited) = match &self.page {
            Page::Look { .. } | Page::PutBack { restarts: false, .. } => (Says::Signal(Signal::Working), true),
            Page::PutBack { .. } => (Says::Critical, true),
            Page::AllHere { .. } => (Says::Signal(Signal::Done), false),
            Page::Battery | Page::InUse | Page::NotBack(_) | Page::NotRestarted => {
                (Says::Signal(Signal::Failed), false)
            }
            _ => (Says::Nothing, false),
        };
        Nature { says, is_awaited, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        self.draw(to, sight);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        if touch == Touch::Press(Key::Back) {
            return self.back();
        }
        if is_ok {
            return self.ok(around);
        }
        match &mut self.page {
            Page::Ask { selected } => {
                *selected = step(*selected, 2, touch);
                Change::Moved.into()
            }
            Page::How { scroll } => {
                scroll.touch(touch);
                Change::Stay.into()
            }
            _ => Change::Stay.into(),
        }
    }

    fn stop(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
        match self.page {
            Page::PutBack { restarts: true, .. } => self.to(Page::NotRestarted),
            Page::PutBack { .. } => self.to(Page::Found),
            _ => Step::Leave,
        }
    }

    fn work(&self) -> Option<Work> {
        match &self.page {
            Page::Look { is_after } => Some(Work::Look { is_after: *is_after }),
            Page::PutBack { place, may_be_unsigned, reader, .. } => Some(Work::PutBack {
                place: place.clone(),
                wants: self.wants.clone(),
                may_be_unsigned: *may_be_unsigned,
                reader: *reader,
            }),
            _ => None,
        }
    }

    /// What is known is of the card that is out now. The steps stay to be read while it is in the computer, and once it is
    /// back this goes on by itself.
    fn sd_card(&mut self, card: SdCard, _: &mut Around<'_, '_, NoOptions>) -> Step {
        match self.page {
            Page::Look { .. } | Page::PutBack { .. } => Change::Stay.into(),
            Page::How { .. } if matches!(card, SdCard::Ready { .. }) => self.look(),
            Page::How { .. } => Change::Stay.into(),
            _ if card == SdCard::Missing => self.look(),
            _ => Change::Stay.into(),
        }
    }

    fn again(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
        self.look()
    }

    fn returned(&mut self, with: Returned<'_>, _: &mut Around<'_, '_, NoOptions>) -> Step {
        match with {
            // They were where they wanted to go, and this is not on the way back from there.
            Returned::Left | Returned::Answer(_) if matches!(self.page, Page::AllHere { .. }) => Step::Leave,
            Returned::NotOpened(code) => {
                let is_full = code == ProblemCode::TooManyOpen;
                self.to(Page::AllHere { refused: Some(if is_full { common::TOO_MANY } else { common::FAILED }.into()) })
            }
            _ => Change::Returned.into(),
        }
    }

    fn begins(&mut self, _: &Work) {
        (self.stands, self.offer, self.said) = (Stands::default(), Offer::Nothing, Line::default());
        (self.after, self.lacks, self.is_low) = (None, None, false);
    }

    fn heard(&mut self, _: &Work, told: Told<Found>, around: &mut Around<'_, '_, NoOptions>) -> Step {
        match told {
            Told::Found(Found::After(wants, reason)) => {
                if self.wants.as_str().is_empty() && wants.as_str() != Self::CARD.name {
                    self.wants = wants;
                }
                self.after = Some(reason);
            }
            Told::Found(Found::Part(part)) => self.stands.push(part, self.here.as_str()),
            Told::Found(Found::Offer(offer)) => {
                self.said = match &offer {
                    Offer::Package { place, other: None, .. } => {
                        Line::from_format(format_args!("/ext/{}", place.as_str()))
                    }
                    _ => Line::default(),
                };
                self.offer = offer;
            }
            Told::Found(Found::BatteryIsLow) => self.is_low = true,
            Told::Found(Found::Lacks(bytes)) => self.lacks = Some(bytes),
            // It is the same work, and nothing stops it from here on.
            Told::Found(Found::Restarting) => {
                if let Page::PutBack { restarts, .. } = &mut self.page {
                    *restarts = true;
                }
                return Change::Opened.into();
            }
            Told::Over(Ending::Done) => return self.over(),
            Told::Over(Ending::Failed(code)) => return self.failed(code, around),
            Told::Progress { .. } | Told::Over(Ending::Stopped) => {}
        }
        Change::Stay.into()
    }

    /// Another card goes in here as a matter of course, and what the person wanted has to outlast that.
    fn is_unsaved(&self) -> bool {
        !self.wants.as_str().is_empty() && matches!(self.page, Page::Look { .. } | Page::PutBack { .. })
    }

    fn ask(&mut self, request: &Request<'_>, around: &mut Around<'_, '_, NoOptions>) -> Result<(), ProblemCode> {
        let page = match request {
            Request::PartsList => Page::Look { is_after: false },
            Request::PartsRepair(asked) => {
                let may_be_unsigned = asked.may_be_unsigned;
                Page::PutBack { place: None, may_be_unsigned, reader: Reader::of(around.settings()), restarts: false }
            }
            _ => return Err(ProblemCode::Unsupported),
        };
        self.begin(page, "");
        self.asked = request.operation();
        Ok(())
    }

    fn found(&self) -> JobFound<'_> {
        let problem = match &self.offer {
            Offer::Broken(reason) if !self.stands.is_whole() => {
                Some(UpdateProblem { step: Stage::Package.name(), reason: reason.name(), file: "", code: "" })
            }
            _ => None,
        };
        match self.asked {
            Some(Operation::PartsList) => JobFound::PartsList(PartsListResult {
                version: self.here.as_str(),
                parts: self.stands.count.into(),
                here: self.stands.here.into(),
                not_here: self.stands.lines.as_str(),
                card_version: self.stands.number.as_str(),
                package: self.said.as_str(),
                problem,
            }),
            Some(Operation::PartsRepair) => JobFound::PartsRepair(PartsRepairResult {
                is_all_here: self.stands.is_whole(),
                is_battery_low: self.is_low,
                problem,
            }),
            _ => JobFound::Unknown,
        }
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        scenes::scenes(give);
    }
}
