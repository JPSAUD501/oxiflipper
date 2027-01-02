// SPDX-License-Identifier: GPL-3.0-only

//! The parts that the code of the area is in, one of which is loaded at a time. The area itself stays where it is, so the
//! next part goes on with all that the one before knew.
//!
//! A part is said by the [`Group`]s that it has and by the [`Family`]s of cards that it knows. What asks for another one is
//! behind `has` or `takes`, which are known when a part is built, so nothing of the others gets into it.

use core::marker::PhantomData;

use oxiflipper_design::Touch;
use oxiflipper_protocol::oxi::{JobFound, Operation, ProblemCode, Reply, Request, TagReadTechnology};
use oxiflipper_ui::{
    Around, Door, Lead, Nature, NoOptions, Returned, SdCard, Shown, Sight, Spot, Stays, Step, To, Told,
};

use crate::{
    As, Found, Kind, Method, Nfc, Opening, Speaks, Wants, Work,
    held::{Dump, Held},
    job::does,
    screen::{Place, Purpose, Screen},
};

/// Screens that are only of use together, and what is done for them.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Group {
    Home,
    Read,
    /// The card in hand: what was found, and its menus.
    Card,
    Details,
    Inside,
    Names,
    Numbers,
    New,
    Use,
    Log,
    Copy,
    Password,
    Unlock,
    Listen,
    /// What only a program asks for.
    Program,
    Trouble,

    /// Takes what a program asks for.
    Begins,
    Opens,
    Reads,
    /// Knows what the cards of its families are to people.
    Knows,
    /// Tells more of that, on the screens about their inside.
    Tells,
    /// Tells all of it to a program.
    Facts,
    /// Shows what is in their memory.
    Shows,
    /// Forgets a card that nobody wants to keep.
    Throws,
    /// Keeps the card in hand until it has a name.
    Drafts,
    Saves,
    Changes,
    Acts,
    Copies,
    Unlocks,
    Scans,
    Talks,
}

/// Cards that are kept alike in the memory.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Family {
    /// Only what the chip answers to anybody, of either standard.
    Plain,
    Ultralight,
    Type4,
    V,
    Bank,
    /// Cards of transport that say little more than that they are one, with those of Calypso and of T-money.
    Blocks,
    Desfire,
    Felica,
    St25tb,
}

#[derive(Clone, Copy)]
pub(crate) struct Groups(u32);

impl Groups {
    const fn of(all: &[Group]) -> Self {
        let (mut groups, mut at) = (0, 0);
        while at < all.len() {
            groups |= 1 << all[at] as u32;
            at += 1;
        }
        Self(groups)
    }

    const fn has(self, group: Group) -> bool {
        self.0 & 1 << group as u32 != 0
    }

    const fn has_all(self, others: Self) -> bool {
        self.0 & others.0 == others.0
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Families(u16);

impl Families {
    const ALL: Self = Self(u16::MAX);

    const fn of(all: &[Family]) -> Self {
        let (mut families, mut at) = (0, 0);
        while at < all.len() {
            families |= 1 << all[at] as u16;
            at += 1;
        }
        Self(families)
    }

    pub(crate) const fn has(self, family: Family) -> bool {
        self.0 & 1 << family as u16 != 0
    }
}

/// The cards that something knows.
pub(crate) trait Cards {
    const CARDS: Families;
    /// Of which it hears whether one is there. Whoever reads any card says which other part reads this one.
    const LOOKS: Families = Self::CARDS;
}

pub(crate) trait Cut: Cards {
    const NUMBER: u8;
    const HAS: Groups;
}

/// Every card, for whoever has all of the code.
pub(crate) struct Every;

impl Cards for Every {
    const CARDS: Families = Families::ALL;
}

impl Cut for Every {
    /// Nobody goes by it: this one has whatever a screen needs.
    const NUMBER: u8 = 0;
    const HAS: Groups = Groups(u32::MAX);
}

/// For what knows the pages of a card, and no other one.
pub(crate) struct Pages;

impl Cards for Pages {
    const CARDS: Families = Families::of(&[Family::Ultralight]);
}

/// Whether this part has it.
pub(crate) const fn has<C: Cut>(group: Group) -> bool {
    C::HAS.has(group)
}

/// Whether this part has one of them.
pub(crate) const fn any<C: Cut>(groups: &[Group]) -> bool {
    C::HAS.0 & Groups::of(groups).0 != 0
}

/// Whether it knows such cards.
pub(crate) const fn takes<C: Cards>(family: Family) -> bool {
    C::CARDS.has(family)
}

/// What is done for cards of one family, and None in a part that does not know them. A condition around an `await` would
/// not do: the compiler keeps the code of all that an `async` function waits for. The function in here is a plain one, so
/// what it does not reach does not get into the part.
macro_rules! only {
    ($is_here:expr, $work:expr) => {{
        let mut work = core::pin::pin!($work);
        core::future::poll_fn(|cx| {
            if const { $is_here } { work.as_mut().poll(cx).map(Some) } else { core::task::Poll::Ready(None) }
        })
        .await
    }};
}

pub(crate) use only;

impl As {
    /// Where to look for such a card first. For the best of any it is where the most common ones are.
    pub(crate) const fn family(self) -> Family {
        match self {
            Self::Best | Self::A => Family::Plain,
            Self::Ultralight => Family::Ultralight,
            Self::Bank => Family::Bank,
            Self::Desfire => Family::Desfire,
            Self::Ntag4xx | Self::Type4 => Family::Type4,
            Self::Plus | Self::BlocksA | Self::B | Self::BlocksB => Family::Blocks,
            Self::Felica => Family::Felica,
            Self::St25tb => Family::St25tb,
            Self::Slix | Self::V => Family::V,
        }
    }
}

impl Dump {
    /// None when there is no card.
    const fn family(&self) -> Option<Family> {
        Some(match self {
            Self::Nothing => return None,
            Self::A(_) | Self::B(_) => Family::Plain,
            Self::Blocks(_) | Self::TMoney { .. } | Self::BlocksB(_) | Self::Calypso { .. } => Family::Blocks,
            Self::Ultralight(_) => Family::Ultralight,
            Self::Type4 { .. } => Family::Type4,
            Self::Desfire { .. } => Family::Desfire,
            Self::Bank { .. } => Family::Bank,
            Self::St25tb(_) => Family::St25tb,
            Self::Felica(_) => Family::Felica,
            Self::V { .. } => Family::V,
        })
    }

    pub(crate) fn is_of<C: Cards>(&self) -> bool {
        self.family().is_none_or(|family| C::CARDS.has(family))
    }
}

impl Kind {
    const fn family(self) -> Family {
        match self {
            Self::A { has_blocks: false } | Self::B { has_blocks: false } | Self::Classic(_) => Family::Plain,
            Self::A { has_blocks: true } | Self::B { has_blocks: true } | Self::Plus(_) => Family::Blocks,
            Self::Ultralight { .. } => Family::Ultralight,
            Self::Type4 | Self::Ntag4xx(_) => Family::Type4,
            Self::Desfire { .. } => Family::Desfire,
            Self::Bank => Family::Bank,
            Self::St25tb(_) => Family::St25tb,
            Self::Felica(_) => Family::Felica,
            Self::V | Self::Slix(_) => Family::V,
        }
    }
}

/// What the screen that is on wants done, without what it is done with. Each is a [`Work`](crate::Work).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Deed {
    /// A program asked for something, and another part does it.
    Begin,
    Open,
    Know,
    Facts,
    Contents,
    Tell,
    Uses,
    Show,
    List,
    Bytes,
    Read,
    Sum,
    Names,
    Save,
    Store,
    Keep,
    Draft,
    Throw,
    Make,
    Change,
    TakeAny,
    Edit,
    Undo,
    Use,
    Log,
    SaveLog,
    Look,
    Copy,
    CopyTo,
    Prepare,
    Unlock,
    OpenIt,
    Listen,
    Scan,
    Talk,
    Page,
}

impl Group {
    /// Whether what is done depends on the card, so that each part of it knows some of them.
    const fn is_by_card(self) -> bool {
        matches!(
            self,
            Self::Reads
                | Self::Knows
                | Self::Tells
                | Self::Facts
                | Self::Shows
                | Self::Drafts
                | Self::Saves
                | Self::Changes
                | Self::Acts
                | Self::Unlocks
                | Self::Scans
        )
    }
}

impl Deed {
    pub(crate) const fn group(self) -> Group {
        match self {
            Self::Begin => Group::Begins,
            Self::Open => Group::Opens,
            Self::Know => Group::Knows,
            Self::Tell | Self::Uses => Group::Tells,
            Self::Facts => Group::Facts,
            Self::Show | Self::List | Self::Bytes | Self::Contents => Group::Shows,
            Self::Read | Self::Sum => Group::Reads,
            Self::Throw => Group::Throws,
            Self::Draft => Group::Drafts,
            Self::Names | Self::Save | Self::Store | Self::Keep => Group::Saves,
            Self::Make | Self::Change | Self::TakeAny | Self::Edit | Self::Undo => Group::Changes,
            Self::Use | Self::Listen => Group::Acts,
            Self::Log | Self::SaveLog => Group::Log,
            Self::Look | Self::Copy | Self::CopyTo => Group::Copies,
            Self::Prepare | Self::Unlock | Self::OpenIt => Group::Unlocks,
            Self::Scan => Group::Scans,
            Self::Talk | Self::Page => Group::Talks,
        }
    }

    /// Whether nothing of the screen that is on is needed for it. It is over soon, and says where to go on.
    const fn is_alone(self) -> bool {
        matches!(self, Self::Begin | Self::Open | Self::Know | Self::Throw)
    }
}

impl Work {
    pub(crate) const fn group(&self) -> Group {
        match self {
            Self::Begin => Group::Begins,
            Self::Open { .. } => Group::Opens,
            Self::Know { .. } => Group::Knows,
            Self::Tell { .. } | Self::Uses { .. } => Group::Tells,
            Self::Facts { .. } => Group::Facts,
            Self::Show { .. } | Self::List { .. } | Self::Bytes { .. } | Self::Contents { .. } => Group::Shows,
            Self::Read { .. } | Self::Sum => Group::Reads,
            Self::Throw => Group::Throws,
            Self::Draft => Group::Drafts,
            Self::Names { .. } | Self::Save { .. } | Self::Store { .. } | Self::Keep { .. } => Group::Saves,
            Self::Make { .. } | Self::Change { .. } | Self::TakeAny { .. } | Self::Edit { .. } | Self::Undo { .. } => {
                Group::Changes
            }
            Self::Use { .. } | Self::Listen { .. } => Group::Acts,
            Self::Log { .. } | Self::SaveLog { .. } => Group::Log,
            Self::Look | Self::Copy { .. } | Self::CopyTo { .. } => Group::Copies,
            Self::Prepare { .. } | Self::Unlock { .. } | Self::OpenIt { .. } => Group::Unlocks,
            Self::Scan { .. } => Group::Scans,
            Self::Talk(_) | Self::Page { .. } | Self::Field | Self::Chip | Self::Room { .. } | Self::Maker { .. } => {
                Group::Talks
            }
        }
    }
}

impl Screen {
    pub(crate) const fn group(&self) -> Group {
        match self {
            Self::At(place) => match place {
                Place::Home(_) | Place::Losing(..) | Place::Kinds { .. } => Group::Home,
                Place::Found(_) | Place::More(_) | Place::Edit(_) | Place::Ready => Group::Card,
                Place::Details => Group::Details,
                Place::Read => Group::Read,
                Place::Naming => Group::Names,
                Place::Inside(_) | Place::Part(_) | Place::Contents(..) | Place::Data(_) => Group::Inside,
                Place::Log => Group::Log,
                Place::Undo(_) | Place::Numbers(_) => Group::Numbers,
                Place::Add(_) => Group::New,
                Place::CopyReady | Place::Prepare(..) => Group::Copy,
                Place::Unlocks(_) | Place::Open(_) | Place::OpenReady => Group::Unlock,
            },
            Self::Read { .. } | Self::Reading { .. } => Group::Read,
            Self::Details { .. } => Group::Details,
            Self::Inside { .. } | Self::Part { .. } | Self::Contents(_) | Self::Data { .. } | Self::Finding { .. } => {
                Group::Inside
            }
            Self::Naming { .. } | Self::Saved { .. } | Self::Keeping | Self::Storing { .. } => Group::Names,
            Self::Undoing(_) | Self::Numbers { .. } | Self::Bytes { .. } | Self::Editing { .. } => Group::Numbers,
            Self::Making(_) => Group::New,
            Self::Use { .. } => Group::Use,
            Self::Log { .. } | Self::SaveLog(_) => Group::Log,
            Self::CopyReady { .. } | Self::Copying { .. } => Group::Copy,
            Self::Password { purpose: Purpose::Copy | Purpose::Open, .. } => Group::Password,
            Self::OpenReady { .. } | Self::Unlocking { .. } | Self::Unlocked(_) => Group::Unlock,
            Self::Listening { .. } => Group::Listen,
            Self::Speaks { .. } | Self::NoTag | Self::Talking { .. } | Self::Page { .. } => Group::Program,
            Self::Opening | Self::NotYet | Self::Failed { .. } | Self::Broken { .. } => Group::Trouble,
        }
    }
}

impl Nfc {
    /// The part that is there goes on for as long as it has what the screen needs. Else it is the first one that does.
    pub(crate) fn part_of_screen(&self) -> u8 {
        let deed = self.deed();
        let family = self.family(deed);
        let needs = match deed {
            // A program wants a tag opened that nobody read yet, and whoever reads it has that screen too.
            Some(Deed::Read) if matches!(self.screen, Screen::Unlocking { .. }) => Groups::of(&[Group::Reads]),
            Some(deed) if deed.is_alone() => Groups::of(&[deed.group()]),
            Some(deed) => Groups::of(&[self.screen.group(), deed.group()]),
            None => Groups::of(&[self.screen.group()]),
        };
        let is_by_card = deed.is_some_and(|deed| deed.group().is_by_card());
        let has = |part: &u8| {
            let part = PARTS.get(usize::from(*part));
            part.is_some_and(|(has, cards)| has.has_all(needs) && (!is_by_card || cards.has(family)))
        };
        let part = Some(self.on).filter(has).or_else(|| (0..COUNT).find(has));
        debug_assert!(part.is_some(), "no part has {deed:?} on this screen");
        part.unwrap_or(0)
    }

    /// Of which family the card is that this is about.
    fn family(&self, deed: Option<Deed>) -> Family {
        let group = deed.map(Deed::group);
        match (&self.screen, self.wants) {
            _ if group == Some(Group::Reads) => self.reads,
            (Screen::Read { scanned, .. }, _) if group == Some(Group::Scans) => family_of_scan(scanned.as_ref()),
            (Screen::Unlocking { with: Opening::Asked { method: Method::Toniebox, .. }, .. }, _)
                if self.hand.card().is_none() =>
            {
                Family::V
            }
            (_, Wants::Ntag) if group == Some(Group::Unlocks) => Family::Ultralight,
            (_, Wants::SlixL) if group == Some(Group::Unlocks) => Family::V,
            _ => self.hand.card().map_or(Family::Plain, |hand| hand.kind.family()),
        }
    }

    /// Back, before the part of this screen is there.
    pub(crate) fn go_back_without_it(&mut self) -> bool {
        (self.asked, self.came) = (None, None);
        !matches!(self.back(), Step::Leave)
    }
}

pub(crate) const WHOLE: &dyn Door<Nfc> = &DoorTo::<Every>(PhantomData);

/// The door of a part.
pub(crate) struct DoorTo<C>(PhantomData<C>);

/// Each part with its number, what it has and the cards that it knows. Its works are in [`parts`](crate::job).
macro_rules! parts {
    ($($Part:ident $number:literal [$($group:ident)+] [$($family:ident)*])+) => {
        $(pub(crate) struct $Part;

        impl Cards for $Part {
            const CARDS: Families = Families::of(&[$(Family::$family),*]);
            const LOOKS: Families =
                if any::<Self>(&[Group::Reads, Group::Scans]) { Families::ALL } else { Self::CARDS };
        }

        impl Cut for $Part {
            const NUMBER: u8 = $number;
            const HAS: Groups = Groups::of(&[Group::Trouble, $(Group::$group),+]);
        })+

        const PARTS: &[(Groups, Families)] = &[$(($Part::HAS, $Part::CARDS)),+];

        pub(crate) const fn door(part: u8) -> &'static dyn Door<Nfc> {
            match part {
                $($number => &DoorTo::<$Part>(PhantomData),)+
                _ => panic!("there is no such part"),
            }
        }
    };
}

parts! {
    ReadsTags 0 [Home Read Throws Reads] [Plain Ultralight V]
    ReadsBlocks 1 [Read Reads] [Plain Type4 Bank Blocks Desfire]
    ReadsOthers 2 [Read Reads] [Felica St25tb]
    Begins 3 [Begins] []
    Opens 4 [Opens] [Plain Ultralight Type4 V Bank Blocks Desfire Felica St25tb]
    KnowsTags 5 [Card Details Knows] [Plain Ultralight Type4 V]
    KnowsTickets 6 [Card Details Knows] [Bank Blocks St25tb]
    KnowsDesfire 7 [Card Details Knows] [Desfire]
    KnowsFelica 8 [Card Details Knows] [Felica]
    TellsTags 9 [Inside Tells] [Plain Ultralight Type4 V]
    TellsTickets 10 [Inside Tells] [Bank Blocks St25tb]
    TellsDesfire 11 [Inside Tells] [Desfire]
    TellsFelica 12 [Inside Tells] [Felica]
    FactsOfTags 13 [Details Facts] [Plain Ultralight Type4 V]
    FactsOfTickets 14 [Details Facts] [Bank Blocks St25tb]
    FactsOfDesfire 15 [Details Facts] [Desfire]
    FactsOfFelica 16 [Details Facts] [Felica]
    ShowsTags 17 [Inside Shows] [Plain Ultralight Type4 V]
    ShowsOthers 18 [Inside Shows] [Bank Blocks St25tb Desfire Felica]
    DraftsTags 19 [Home Card Details Drafts] [Plain Ultralight Type4 V]
    DraftsOthers 20 [Home Card Details Drafts] [Bank Blocks Desfire Felica St25tb]
    SavesTags 21 [Names Saves] [Plain Ultralight Type4 V Blocks St25tb]
    SavesOthers 22 [Names Saves] [Bank Desfire Felica]
    ChangesTags 23 [Inside Numbers New Changes] [Plain Ultralight Type4 V]
    ChangesOthers 24 [Numbers Changes] [Bank Blocks Desfire Felica St25tb]
    ActsAsTag 25 [Use Listen Acts] [Plain Ultralight]
    ActsAsV 26 [Use Acts] [V]
    ActsAsNumber 27 [Use Acts] [Bank Blocks Desfire St25tb]
    Copies 28 [Copy Password Copies] [Ultralight Type4]
    UnlocksTags 29 [Unlock Password Unlocks] [Plain Ultralight]
    UnlocksSlix 30 [Unlock Password Unlocks] [V]
    UnlocksFelica 31 [Unlock Password Unlocks] [Felica]
    Scans 32 [Read Program Scans] [Plain Ultralight V Felica St25tb]
    Talks 33 [Program Talks] []
    ActsAsFelica 34 [Use Acts] [Felica]
    ActsAsType4 35 [Use Acts] [Type4]
    Logs 36 [Log] []
    ScansBlocks 37 [Read Program Scans] [Type4 Bank Blocks Desfire]
}

/// Whose part goes on with a scan. What finds out who is there also knows the cards without commands, and the others need
/// it no more once one is there.
const fn family_of_scan(scanned: Option<&Speaks>) -> Family {
    if scanned.is_some() { Family::Blocks } else { Family::Ultralight }
}

/// Whether this part does such a work with the card in hand, or with the one that the work says.
pub(crate) fn does_with<C: Cut>(work: &Work, held: &Held) -> bool {
    let group = work.group();
    let family = match work {
        Work::Read { family, .. } => Some(*family),
        Work::Scan { scanned, .. } => Some(family_of_scan(scanned.as_ref())),
        _ => held.dump.family(),
    };
    C::HAS.has(group) && (!group.is_by_card() || C::CARDS.has(family.unwrap_or(Family::Plain)))
}

pub(crate) const COUNT: u8 = PARTS.len() as u8;

pub(crate) const LEADS: &[(Lead, u8)] = &[
    (Lead::Entry("read"), ReadsTags::NUMBER),
    (Lead::Entry("kind"), ReadsTags::NUMBER),
    (Lead::Entry("add"), ChangesTags::NUMBER),
    (Lead::Entry("unlock.list"), UnlocksTags::NUMBER),
    (Lead::Entry("open"), UnlocksTags::NUMBER),
    (Lead::Entry("open.ready"), UnlocksTags::NUMBER),
    (Lead::File(".nfc"), Opens::NUMBER),
    (Lead::File(".shd"), Opens::NUMBER),
    (Lead::Tag(TagReadTechnology::Nfc), Begins::NUMBER),
    (Lead::Operation(Operation::TagRead), Begins::NUMBER),
    (Lead::Operation(Operation::TagFacts), Begins::NUMBER),
    (Lead::Operation(Operation::TagSave), Begins::NUMBER),
    (Lead::Operation(Operation::TagEdit), Begins::NUMBER),
    (Lead::Operation(Operation::TagContents), Begins::NUMBER),
    (Lead::Operation(Operation::TagUse), Begins::NUMBER),
    (Lead::Operation(Operation::TagCopy), Begins::NUMBER),
    (Lead::Operation(Operation::NfcUndo), Begins::NUMBER),
    (Lead::Operation(Operation::NfcKinds), Begins::NUMBER),
    (Lead::Operation(Operation::NfcEdit), Begins::NUMBER),
    (Lead::Operation(Operation::NfcLog), Begins::NUMBER),
    (Lead::Operation(Operation::NfcOpen), Begins::NUMBER),
    (Lead::Operation(Operation::NfcListen), Begins::NUMBER),
    (Lead::Operation(Operation::NfcScan), Begins::NUMBER),
    (Lead::Operation(Operation::NfcSend), Begins::NUMBER),
    (Lead::Operation(Operation::PageRead), Begins::NUMBER),
    (Lead::Operation(Operation::PageWrite), Begins::NUMBER),
];

impl<C: Cut> Door<Nfc> for DoorTo<C> {
    fn open(&self, area: &mut Nfc, to: To<'_>, around: &mut Around<'_, '_, NoOptions>) -> Option<()> {
        area.on = C::NUMBER;
        area.open_in::<C>(to, around)
    }

    fn ask(
        &self,
        area: &mut Nfc,
        request: &Request<'_>,
        around: &mut Around<'_, '_, NoOptions>,
    ) -> Result<(), ProblemCode> {
        area.on = C::NUMBER;
        area.ask_in::<C>(request, around)
    }

    fn nature(&self, area: &Nfc) -> Nature {
        area.nature_in()
    }

    fn show(&self, area: &Nfc, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        area.show_in::<C>(to, sight);
    }

    fn touch(&self, area: &mut Nfc, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        area.on = C::NUMBER;
        area.touch_in::<C>(touch, is_ok, around)
    }

    fn end(&self, area: &mut Nfc, _: &mut Around<'_, '_, NoOptions>) -> Step {
        area.on = C::NUMBER;
        area.end_in::<C>()
    }

    fn stop(&self, area: &mut Nfc, _: &mut Around<'_, '_, NoOptions>) -> Step {
        area.on = C::NUMBER;
        area.stop_in::<C>()
    }

    fn work(&self, area: &Nfc) -> Option<Work> {
        let work = area.work_in::<C>();
        debug_assert!(work.as_ref().is_none_or(|work| does(C::NUMBER, work)), "{} does not do this", C::NUMBER);
        work
    }

    fn begins(&self, area: &mut Nfc, work: &Work) {
        area.on = C::NUMBER;
        area.begins_in(work);
    }

    fn heard(&self, area: &mut Nfc, work: &Work, told: Told<Found>, _: &mut Around<'_, '_, NoOptions>) -> Step {
        area.on = C::NUMBER;
        area.heard_in::<C>(work, told)
    }

    fn stopped(&self, area: &mut Nfc, work: &Work, done: u32, _: &mut Around<'_, '_, NoOptions>) -> Step {
        area.on = C::NUMBER;
        area.stopped_in(work, done)
    }

    fn sd_card(&self, area: &mut Nfc, card: SdCard, _: &mut Around<'_, '_, NoOptions>) -> Step {
        area.on = C::NUMBER;
        area.sd_card_in(card)
    }

    fn again(&self, area: &mut Nfc, _: &mut Around<'_, '_, NoOptions>) -> Step {
        area.on = C::NUMBER;
        area.again_in()
    }

    fn returned(&self, area: &mut Nfc, with: Returned<'_>, _: &mut Around<'_, '_, NoOptions>) -> Step {
        area.on = C::NUMBER;
        area.returned_in(with)
    }

    fn fold(&self, area: &Nfc) -> Option<Spot> {
        area.fold_in()
    }

    fn is_unsaved(&self, area: &Nfc) -> bool {
        area.has_unsaved()
    }

    fn found<'a>(&self, area: &'a Nfc) -> JobFound<'a> {
        area.gives::<C>()
    }

    fn answer(&self, area: &Nfc, request: &Request<'_>, _: u32, give: &mut dyn FnMut(Reply<'_>)) -> bool {
        area.answer_in(request, give)
    }
}
