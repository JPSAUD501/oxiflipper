// SPDX-License-Identifier: GPL-3.0-only

//! Between a key and the screen that it opens, while the code of that screen comes from the card: the state "opening",
//! what a person sees of it, and what is said when it does not come.

use oxiflipper_design::{Action, Content, Icon, Picture, Signal, View};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_stays::Stays;

use crate::{
    app::{Nature, Says},
    area::{Answer, Returned, Route},
    memory::PartId,
    sdcard::{READING, SdCard},
    shown::{Notice, Shown},
    words::{Both, Language, card, common},
};

/// For how long nothing says so, in milliseconds. Most parts are there by then, and a picture that only flashes makes a
/// device look slow.
const SILENT: u32 = 150;

const PUT_ONE_IN: Both = Both("Put one in to open this", "Coloque um para abrir isto");
const PART_MISSING: Both = Both("Part missing", "Falta uma parte");
const NOT_ON_IT: Both = Both("It is not on the SD card", "Não está no cartão SD");
const PART_DAMAGED: Both = Both("Part damaged", "Parte com defeito");
const OTHER_VERSION: Both = Both("Another version", "Outra versão");
const OF_OTHER_VERSION: Both = Both("Update with this card in it", "Atualize com este cartão nele");
const FILE_IS_ON_IT: Both = Both("Its file is on the SD card", "O arquivo está no cartão SD");
const DOES_NOT_OPEN: Both = Both("It does not open", "Não abre");
const HAD_PROBLEM: Both = Both("It had a problem", "Teve um problema");

/// What waits for code that is on its way, and what stands in its place when that does not come.
///
/// - Nothing goes on meanwhile, and no key does anything but Back, which ends it at once. The last picture stays for a
///   moment, and then one says that something opens.
/// - What the key allowed is kept by the shell, with the time at which it did.
#[derive(Stays)]
pub struct Loading {
    pub part: PartId,
    /// Why it did not come. Its screen says so, over whoever asked, and waits for the person.
    pub failed: Option<ProblemCode>,
    pub(crate) what: What,
    /// When the person began to wait, whatever had to come since.
    pub(crate) since: u32,
}

#[derive(Stays)]
#[allow(clippy::large_enum_variant, reason = "there is one of it, and no heap to put the route in")]
pub(crate) enum What {
    /// It opens over the area that is on.
    Opens { route: Route },
    /// The area that was under the last one had made room, and opens again. It hears then what came of the last one.
    ComesBack { came: Came },
    /// The area that is on goes on with other code: its next screen is in another part, or it was under another area that
    /// needed the memory, and hears what came of that. `is_back` is whether Back was pressed meanwhile. It goes to the
    /// screen once that is there, because only the screen knows what is before it.
    GoesOn { came: Option<Came>, is_back: bool },
    /// The code of the screen that is on did not come yet, and Back was pressed. The part that led there comes again,
    /// because it knows the way back. `has_failed` is whether that of the screen does not come at all.
    GoesBack { has_failed: bool },
    /// A program asked for it. Once it is there the program asks again, because nobody keeps a request.
    Asked,
}

impl What {
    /// What it was to use at once only opens.
    pub fn waits_for_a_key(&mut self) {
        if let Self::Opens { route } = self
            && let Route::Use(path) = route
        {
            *route = Route::File(path.clone());
        }
    }
}

/// A [`Returned`] that is kept: the one place where an [`Answer`] waits for whoever asked.
#[derive(Clone, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is one of it, and no heap to put the path in")]
pub(crate) enum Came {
    Left,
    Answer(Answer),
    NotOpened(ProblemCode),
}

impl Came {
    pub fn of(returned: Returned<'_>) -> Self {
        match returned {
            Returned::Left => Self::Left,
            Returned::Answer(answer) => Self::Answer(answer.clone()),
            Returned::NotOpened(code) => Self::NotOpened(code),
        }
    }

    pub const fn returned(&self) -> Returned<'_> {
        match self {
            Self::Left => Returned::Left,
            Self::Answer(answer) => Returned::Answer(answer),
            Self::NotOpened(code) => Returned::NotOpened(*code),
        }
    }
}

/// Why it does not come, as a person understands it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Trouble {
    NoCard,
    /// The card just went in, and it is tried again once somebody knows how that one is.
    Reading,
    NotRead,
    Missing,
    /// The card has the parts of another firmware, as after an update that did not get to its end.
    OtherVersion,
    Damaged,
    /// Something that is open has to go there first, and does not fit.
    Full,
    Other,
}

/// What a program hears when the code for what it asked for does not come. To it, something that is not found is what it
/// named, and this is a part of the firmware.
pub(crate) const fn without_code(why: ProblemCode) -> ProblemCode {
    match why {
        ProblemCode::NotFound | ProblemCode::Unsupported => ProblemCode::PartMissing,
        why => why,
    }
}

fn opening(to: &mut Shown<'_>, title: &str, language: Language) {
    to.view("", &View::new(title, Content::Loading(common::OPENING.of(language))));
}

/// What OK does about it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lead {
    Again,
    /// To the area where parts are repaired.
    Repair,
}

impl Loading {
    /// Whether it is still on its way.
    pub(crate) const fn waits(&self) -> bool {
        self.failed.is_none()
    }

    pub(crate) const fn is_asked(&self) -> bool {
        matches!(self.what, What::Asked)
    }

    /// How long the last picture is still there, in milliseconds. None once this has one of its own.
    pub(crate) const fn silent_for(&self, now: u32) -> Option<u32> {
        let age = now.wrapping_sub(self.since);
        if self.waits() && age < SILENT { Some(SILENT - age) } else { None }
    }

    /// Whether it is about the card itself, so that it goes on by itself with one that can be read.
    pub(crate) const fn is_about_card(&self) -> bool {
        matches!(self.failed, Some(ProblemCode::NoCard | ProblemCode::CardUnreadable))
    }

    fn trouble(&self, card: Option<SdCard>) -> Option<Trouble> {
        Some(match (self.failed?, card) {
            (ProblemCode::NoCard | ProblemCode::CardUnreadable, Some(SdCard::Reading)) => Trouble::Reading,
            (ProblemCode::NoCard | ProblemCode::CardUnreadable, Some(SdCard::Missing))
            | (ProblemCode::NoCard, None) => Trouble::NoCard,
            (ProblemCode::NoCard | ProblemCode::CardUnreadable, _) => Trouble::NotRead,
            (ProblemCode::NotFound, _) => Trouble::Missing,
            (ProblemCode::Unsupported, _) => Trouble::OtherVersion,
            (ProblemCode::Damaged | ProblemCode::Changed, _) => Trouble::Damaged,
            (ProblemCode::Full, _) => Trouble::Full,
            _ => Trouble::Other,
        })
    }

    /// `can_repair` is whether this device can put a part back, and is not on its way to that.
    pub(crate) fn lead(&self, card: Option<SdCard>, can_repair: bool) -> Option<Lead> {
        match self.trouble(card)? {
            Trouble::Reading => None,
            // It goes on by itself as soon as there is one, when somebody says how the card is.
            Trouble::NoCard => card.is_none().then_some(Lead::Again),
            Trouble::Missing | Trouble::OtherVersion | Trouble::Damaged if can_repair => Some(Lead::Repair),
            _ => Some(Lead::Again),
        }
    }

    /// What is on its way is awaited, however long it takes.
    pub(crate) fn nature(&self, card: Option<SdCard>) -> Nature {
        let says = match self.trouble(card) {
            None | Some(Trouble::NoCard | Trouble::Reading) => Says::Nothing,
            Some(_) => Says::Signal(Signal::Failed),
        };
        Nature { says, is_awaited: self.waits(), ..Nature::STILL }
    }

    /// `title` is that of the area whose code it is, and `can_leave` is whether Back does without what was there before, and
    /// not only without what was to open.
    #[inline(never)]
    pub(crate) fn show(
        &self,
        to: &mut Shown<'_>,
        title: Both,
        card: Option<SdCard>,
        can_repair: bool,
        can_leave: bool,
        language: Language,
    ) {
        let say = |words: Both| words.of(language);
        let (to, title) = (&mut to.of("opening"), say(title));
        let Some(trouble) = self.trouble(card) else { return opening(to, title, language) };
        let (name, icon, heading, body) = match trouble {
            Trouble::Reading => return to.view("reading", &View::new(title, Content::Loading(say(READING)))),
            Trouble::NoCard => ("no-card", Icon::SdCard, card::MISSING, PUT_ONE_IN),
            Trouble::NotRead => ("not-read", Icon::SdCard, card::NOT_READ, card::TRY_ANOTHER),
            Trouble::Missing => ("missing", Icon::SdCard, PART_MISSING, NOT_ON_IT),
            Trouble::OtherVersion => ("other-version", Icon::SdCard, OTHER_VERSION, OF_OTHER_VERSION),
            Trouble::Damaged => ("damaged", Icon::SdCard, PART_DAMAGED, FILE_IS_ON_IT),
            Trouble::Full => ("full", Icon::SdCard, card::FULL, card::DELETE_FIRST),
            Trouble::Other => ("failed", Icon::Warning, DOES_NOT_OPEN, HAD_PROBLEM),
        };
        let action = self.lead(card, can_repair).map(|lead| match lead {
            Lead::Again => Action::press(say(common::TRY_AGAIN)),
            Lead::Repair => Action::press(say(common::PUT_BACK)),
        });
        let back = can_leave.then_some(say(card::LEAVE));
        let notice = Notice::new(title, Picture::Icon(icon), say(heading), say(body));
        to.notice(name, &Notice { action, back, ..notice });
    }

    /// What is there until a mod that opens has a picture of its own.
    pub(crate) fn show_opening(to: &mut Shown<'_>, title: Both, language: Language) {
        opening(&mut to.of("opening"), title.of(language), language);
    }

    /// Each of these screens, for an area that is opened by this name, with the card as it is then.
    pub(crate) fn scenes(part: PartId, area: &str, give: &mut dyn FnMut(SdCard, Self)) {
        const READY: SdCard = SdCard::Ready { serial: 1, has_trash: true };
        for (failed, card) in [
            (None, READY),
            (Some(ProblemCode::NoCard), SdCard::Missing),
            (Some(ProblemCode::NoCard), SdCard::Reading),
            (Some(ProblemCode::CardUnreadable), READY),
            (Some(ProblemCode::NotFound), READY),
            (Some(ProblemCode::Unsupported), READY),
            (Some(ProblemCode::Damaged), READY),
            (Some(ProblemCode::Full), READY),
            (Some(ProblemCode::Failed), READY),
        ] {
            give(card, Self { part, failed, what: What::Opens { route: Route::to(area) }, since: 0 });
        }
    }
}
