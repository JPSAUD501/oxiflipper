// SPDX-License-Identifier: GPL-3.0-only

//! Puts the parts of the firmware back. Most areas are files on the SD card, and a card that is new, was formatted or
//! comes from another version does not have them. Whoever wants to read a card then gets here, sees what happened, and
//! with one key the device installs the package of its own version again and brings them to where they wanted to go.
//!
//! These screens are such a file too, and say all that there is to know. What puts the parts back is [`bare`], which is
//! always in the flash and small: the updater does the work, after a restart, and here nothing is unpacked. It has screens
//! of its own for when not even this area is on the card.
//!
//! It is begun and not finished: nothing looks at a part yet.

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_design::{Icon, Key, Line, Scroll, Signal, Text, Touch};
use oxiflipper_packages::{Place, VERSION, Version, version};
use oxiflipper_ports::parts::{Part, State};
use oxiflipper_protocol::oxi::{JobFound, Operation, PartsListResult, ProblemCode, Request, UpdateProblem};
use oxiflipper_shortcuts as shortcuts;
use oxiflipper_ui::{
    Area, Around, At, Both, Card, CardProblem, CardTrouble, Change, Door, Ending, Entry, Lead, Nature, NoOptions,
    PackedCard, Says, SdCard, Shown, Sight, Stays, Step, Title, To, Told, Whole, Words,
};
use oxiflipper_update::{Reason, Step as Stage};
use oxiflipper_updating::Reader;

mod bare;
mod mend;
mod scenes;
mod show;
mod words;
mod work;

pub use mend::mend;
pub use work::{Found, Offer, Work, work};

use bare::{BARE, Bare};
use words::{ENDED, ON_IT, TITLE};

#[derive(Default, Stays)]
pub struct Parts {
    page: Page,
    /// The screen that the person was on their way to. Empty when it was none.
    wants: work::Screen,
    stands: Stands,
    /// Everything was there at the last look.
    is_whole: bool,
    /// Why not.
    why: Why,
    offer: Offer,
    /// What went wrong with the last repair, if there was one and anything did.
    after: Option<Option<Reason>>,
    lacks: Option<u64>,
    is_low: bool,
    /// The version of this firmware.
    here: Text<16>,
    /// These screens did not come from the card, so those that are always there do without them.
    is_bare: bool,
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
    // All from here on are in the part that is always there.
    /// As much of a look as that part has, and what it found.
    Seek {
        is_after: bool,
    },
    Lacks,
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
#[derive(Clone, Copy, PartialEq, Eq, Default, Stays)]
enum Why {
    #[default]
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

    /// None when nothing is wrong with a part.
    fn not_here(state: State, here: &str) -> Option<Self> {
        match state {
            State::Here => None,
            State::Missing => Some(Self::Missing),
            State::Damaged => Some(Self::Damaged),
            State::Other(other) => Some(Self::of(other, version(here))),
        }
    }
}

impl Stands {
    fn push(&mut self, part: Part, here: &str) {
        self.count += 1;
        let Some(why) = Why::not_here(part.state, here) else {
            self.here += 1;
            return;
        };
        self.missing += u8::from(why == Why::Missing);
        if let State::Other(other) = part.state
            && self.other.flatten().is_none()
        {
            self.other = Some(other);
        }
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
        self.to(if self.is_bare { Page::Seek { is_after: false } } else { Page::Look { is_after: false } })
    }

    /// What is wrong, once more.
    fn says(&self) -> Page {
        if self.is_bare { Page::Lacks } else { Page::Found }
    }

    /// From what is wrong to what can be done about it.
    fn goes_on(&mut self) -> Step {
        self.to(match &self.offer {
            Offer::Package { .. } => Page::Ask { selected: 0 },
            Offer::Nothing => Page::How { scroll: Scroll::default() },
            Offer::Broken(_) => return self.look(),
        })
    }

    /// Nothing is known any more of the card.
    fn forgets(&mut self) {
        (self.is_whole, self.offer) = (true, Offer::Nothing);
        (self.after, self.lacks, self.is_low) = (None, None, false);
    }

    fn knows(&mut self, found: Found) {
        match found {
            Found::After(wants, reason) => {
                if self.wants.as_str().is_empty() && wants.as_str() != Self::CARD.name {
                    self.wants = wants;
                }
                self.after = Some(reason);
            }
            Found::Offer(offer) => self.offer = offer,
            Found::BatteryIsLow => self.is_low = true,
            Found::Lacks(bytes) => self.lacks = Some(bytes),
            Found::Part(_) | Found::Restarting => {}
        }
    }

    fn ended(&mut self, ending: &Ending, around: &Around<'_, '_, NoOptions>) -> Step {
        match ending {
            Ending::Done => self.over(),
            Ending::Failed(code) => self.failed(*code, around),
            Ending::Stopped => Change::Stay.into(),
        }
    }

    /// Why no package can be used, for a program.
    fn problem(&self) -> Option<UpdateProblem<'static>> {
        let Offer::Broken(reason) = self.offer else { return None };
        (!self.is_whole).then(|| UpdateProblem {
            step: Stage::Package.name(),
            reason: reason.name(),
            file: "",
            code: "",
        })
    }

    /// The work did what it was there for, and what it found says where to go.
    fn over(&mut self) -> Step {
        let page = match self.after.take() {
            _ if self.is_whole => Page::AllHere { refused: None },
            _ if self.is_low => Page::Battery,
            Some(Some(Reason::NoRoom(kilobytes))) => {
                self.lacks = (kilobytes > 0).then(|| u64::from(kilobytes) * 1024);
                return self.waits(CardProblem::Full(self.lacks).into());
            }
            Some(reason) => Page::NotBack(reason),
            None => self.says(),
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
            (Page::PutBack { .. }, ProblemCode::Refused) => self.to(self.says()),
            (_, ProblemCode::Full) => self.waits(CardProblem::Full(self.lacks).into()),
            _ => {
                let wants = self.wants.as_str();
                let title = title_of(wants, around.area_of(wants)).map_or_else(|| TITLE.into(), Into::into);
                let trouble = CardTrouble::of(code).unwrap_or(CardProblem::Unusable.into());
                self.waits(trouble.titled(Title::Ours(title)).saying(ON_IT))
            }
        }
    }

    /// The shell says what is wrong with the card. When it is over, what was known of the card is of no use.
    fn waits(&mut self, trouble: CardTrouble) -> Step {
        if !matches!(self.page, Page::Look { .. } | Page::Seek { .. }) {
            self.look();
        }
        Step::Card(trouble)
    }
}

/// What the person calls the area of a screen. One that this device cannot open now still has its name.
fn title_of(screen: &str, area: Option<&PackedCard>) -> Option<Both> {
    let area = area.map(PackedCard::title);
    area.or_else(|| shortcuts::find(screen.split('.').next()?).map(|place| place.words))
}

impl Area for Parts {
    const CARD: Card = Card {
        name: "parts",
        title: TITLE.both(),
        icon: Icon::SdCard,
        is_in_menu: false,
        // The first start after a repair opens this one.
        entries: &[Entry { name: "done", words: ENDED.both() }],
        files: &[],
        operations: &[Operation::PartsList, Operation::PartsRepair],
        guests: &[],
    };
    const PARTS: u8 = 2;
    const RESIDENT: Option<u8> = Some(BARE);
    const LEADS: &'static [(Lead, u8)] = &[(Lead::Operation(Operation::PartsRepair), BARE)];
    type Options = NoOptions;
    type Work = Work;
    type Found = Found;
    type Held = ();

    fn part(&self) -> u8 {
        if matches!(self.page, Page::Look { .. } | Page::Found) { 0 } else { BARE }
    }

    fn code(part: u8) -> &'static dyn Door<Self> {
        if part == BARE { &Bare } else { &Whole }
    }

    /// What it is about is the name of the screen that the person wanted.
    fn open(&mut self, to: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<()> {
        let To::Screen(At { entry, about, .. }) = to else { return None };
        matches!(entry, "" | "done").then(|| self.begin(Page::Look { is_after: !entry.is_empty() }, about))
    }

    fn nature(&self) -> Nature {
        let is_awaited = matches!(self.page, Page::Look { .. });
        let says = if is_awaited { Says::Signal(Signal::Working) } else { Says::Nothing };
        Nature { says, is_awaited, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        self.draw(to, sight);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Around<'_, '_, NoOptions>) -> Step {
        match &self.page {
            _ if touch == Touch::Press(Key::Back) => Step::Leave,
            Page::Found if is_ok => self.goes_on(),
            _ => Change::Stay.into(),
        }
    }

    fn stop(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
        Step::Leave
    }

    fn work(&self) -> Option<Work> {
        let Page::Look { is_after } = self.page else { return None };
        Some(Work::Look { is_after })
    }

    /// What is known is of the card that is out now.
    fn sd_card(&mut self, card: SdCard, _: &mut Around<'_, '_, NoOptions>) -> Step {
        match self.page {
            Page::Found if card == SdCard::Missing => self.look(),
            _ => Change::Stay.into(),
        }
    }

    fn again(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
        self.look()
    }

    fn begins(&mut self, _: &Work) {
        (self.stands, self.said) = (Stands::default(), Line::default());
        self.forgets();
    }

    fn heard(&mut self, _: &Work, told: Told<Found>, around: &mut Around<'_, '_, NoOptions>) -> Step {
        match told {
            Told::Found(Found::Part(part)) => self.stands.push(part, self.here.as_str()),
            Told::Found(found) => {
                if let Found::Offer(Offer::Package { place, other: None, .. }) = &found {
                    self.said = Line::from_format(format_args!("/ext/{}", place.as_str()));
                }
                self.knows(found);
            }
            Told::Over(ending) => {
                (self.is_whole, self.why) = (self.stands.is_whole(), self.stands.why(self.here.as_str()));
                return self.ended(&ending, around);
            }
            Told::Progress { .. } => {}
        }
        Change::Stay.into()
    }

    /// Another card goes in here as a matter of course, and what the person wanted has to outlast that.
    fn is_unsaved(&self) -> bool {
        let is_busy = matches!(self.page, Page::Look { .. } | Page::Seek { .. } | Page::PutBack { .. });
        is_busy && !self.wants.as_str().is_empty()
    }

    fn ask(&mut self, request: &Request<'_>, _: &mut Around<'_, '_, NoOptions>) -> Result<(), ProblemCode> {
        let Request::PartsList = request else { return Err(ProblemCode::Unsupported) };
        self.begin(Page::Look { is_after: false }, "");
        self.asked = request.operation();
        Ok(())
    }

    fn found(&self) -> JobFound<'_> {
        if self.asked != Some(Operation::PartsList) {
            return JobFound::Unknown;
        }
        JobFound::PartsList(PartsListResult {
            version: self.here.as_str(),
            parts: self.stands.count.into(),
            here: self.stands.here.into(),
            not_here: self.stands.lines.as_str(),
            card_version: self.stands.number.as_str(),
            package: self.said.as_str(),
            problem: self.problem(),
        })
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        scenes::scenes(give);
    }
}
