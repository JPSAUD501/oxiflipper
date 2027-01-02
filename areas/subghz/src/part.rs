// SPDX-License-Identifier: GPL-3.0-only

//! The parts that the code of the area is in, one of which is loaded at a time. The area itself stays where it is, so the
//! next part goes on with all that the one before knew.
//!
//! A part is said by the [`Group`]s that it has, and one that two parts need is in both. What asks for a screen or a work
//! of a group is behind `has`, which is known when a part is built, so nothing of the other groups gets into it.

use core::{marker::PhantomData, mem::discriminant};

use oxiflipper_design::{Key, Line, Signal, Text, Touch, leap};
use oxiflipper_ports::Region;
use oxiflipper_protocol::oxi::{JobFound, Operation, ProblemCode, Request};
use oxiflipper_ui::{
    Answer, Around, At, Change, Door, End, Lead, Like, Nature, Returned, Says, Shown, Sight, Spot, Step, To, Told,
};

use crate::{
    About, DRAFT, ENDING, Found, GoesOn, HearsFrom, How, Kind, Log, Of, Options, Place, Problem, Radio, Samples,
    Screen, Sent, Sheet, Subghz, Waiting, Watching, Way, What, Which, Why, Work,
    asked::Asked,
    folder::Folder,
    gate,
    heard::{Row, Rows, bars},
    job::does,
    lessons::Needs,
    name::Offered,
    sheet::Few,
};

/// Screens that are only of use together, and what is done for them.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Group {
    Start,
    /// What is heard.
    List,
    /// Whether another one begins.
    NewList,
    /// One of them.
    Found,
    /// What is in a recording.
    Inside,
    Names,
    Details,
    Position,
    Counter,
    New,
    Lesson,
    Gate,
    Trouble,
    Record,
    Recorded,
    Saved,
    Finder,
    Repeater,
    Repeated,
    Options,
    Frequency,
    Radio,
    Lists,
    /// What a program asks for, by what it takes to do it.
    ToSend,
    ToRead,
    ToEdit,
    ToHear,
    ToKeep,
    ToRecord,
    ToDecode,
    /// To keep one that is in a recording.
    ToTake,
    ToSave,
    ToEncrypt,
    ToMake,
    ToTeach,
    /// The frequencies that the radio goes through.
    ToList,
    ToLook,

    /// These two go on under other screens.
    Listening,
    Recording,
    /// Brings the codes among what is heard to the card, while it listens.
    KeepsCodes,
    /// Brings the card to all of it.
    Settles,
    /// Takes one off the list, on the card too.
    Removes,
    Recalls,
    OpensHeard,
    OpensFile,
    SendsHeard,
    SendsFile,
    /// Finds the names that are free.
    LooksForNames,
    SavesHeard,
    SavesDraft,
    Decodes,
    Learns,
    LooksForCopies,
}

#[derive(Clone, Copy)]
pub(crate) struct Groups(u64);

impl Groups {
    const fn of(all: &[Group]) -> Self {
        let (mut groups, mut at) = (0, 0);
        while at < all.len() {
            groups |= 1 << all[at] as u64;
            at += 1;
        }
        Self(groups)
    }

    const fn has(self, group: Group) -> bool {
        self.0 & 1 << group as u64 != 0
    }

    const fn has_all(self, others: Self) -> bool {
        self.0 & others.0 == others.0
    }

    const fn and(self, group: Group) -> Self {
        Self(self.0 | 1 << group as u64)
    }
}

pub(crate) trait Cut {
    const NUMBER: u8;
    const HAS: Groups;
}

/// What a program asks for.
pub(crate) const ASKED: &[Group] = &[
    Group::ToSend,
    Group::ToRead,
    Group::ToEdit,
    Group::ToHear,
    Group::ToKeep,
    Group::ToRecord,
    Group::ToDecode,
    Group::ToTake,
    Group::ToSave,
    Group::ToEncrypt,
    Group::ToMake,
    Group::ToTeach,
    Group::ToList,
    Group::ToLook,
];

/// What was heard, on the air or in a recording.
pub(crate) const WAS_HEARD: &[Group] =
    &[Group::Start, Group::List, Group::NewList, Group::Found, Group::Inside, Group::Repeated];

const SENDS: &[Group] = &[Group::SendsHeard, Group::SendsFile, Group::ToSend];

/// What says where the device is.
const SKY: &[Group] = &[Group::Listening, Group::Radio, Group::Position, Group::ToLook, Group::ToHear, Group::ToKeep];

/// Whether this part has it.
pub(crate) const fn has<C: Cut>(group: Group) -> bool {
    C::HAS.has(group)
}

/// Whether this part has one of them.
pub(crate) const fn any<C: Cut>(groups: &[Group]) -> bool {
    C::HAS.0 & Groups::of(groups).0 != 0
}

/// Whether the work that goes on is the one that is wanted now. What the compiler makes for two works of any kind is two
/// kilobytes in each part, so each kind is only here for the parts that want it.
macro_rules! is_same {
    ($before:expr, $now:expr; $($work:pat => $what:expr, $($group:ident)|+;)+) => {
        match $now {
            $($work if const { any::<C>(&[$(Group::$group),+]) } => {
                let now = $what;
                matches!($before, $work if $what == now)
            })+
            _ => false,
        }
    };
}

fn is_same<C: Cut>(before: &Work, now: &Work) -> bool {
    if let Work::LookBack | Work::Recall | Work::StartOver | Work::ReadRegion | Work::ReadOwn | Work::ReadLists = now {
        return discriminant(before) == discriminant(now);
    }
    is_same! { before, now;
        Work::Listen(how) => how, Listening | ToHear;
        Work::Settle { saves_all } => saves_all, Settles;
        Work::Remove(at) => at, Removes;
        Work::Find(how) => how, Finder | ToLook;
        Work::Repeat(how) => how, Repeater | ToLook;
        Work::Watch(how) => how, Radio | Position | ToLook;
        Work::Record(how) => how, Recording;
        Work::RecordTo { how, path, seconds } => (how, path, seconds), ToRecord;
        Work::Decode { what, opens } => (what, opens), Decodes | ToDecode;
        Work::Open { what: What::Heard(at) } => at, OpensHeard;
        Work::Open { what: What::File(path) } => path, OpensFile | ToRead | ToTeach;
        Work::Open { what: What::Draft } => DRAFT, OpensFile | ToRead | ToTeach;
        Work::Send(how) => how, SendsHeard | SendsFile | ToSend;
        Work::Learn(how) => how, Learns;
        Work::Others { maker, path } => (maker, path), LooksForCopies;
        Work::Roll { model, typed } => (model, typed), New;
        Work::LookForNames { word, when } => (word, when), LooksForNames | SavesDraft | New;
        Work::Save { what: What::Heard(at), name } => (at, name), SavesHeard;
        Work::Save { what: What::Draft, name } => name, SavesDraft;
        Work::Save { what: What::New { model, numbers }, name } => (model, numbers, name), New;
        Work::Keep { path, from } => (path, from), ToKeep | ToTake;
        Work::Make { path, radio, code } => (path, radio, code), ToSave;
        Work::Create { path, model, given, is_numbered } => (path, model, given, is_numbered), ToMake;
        Work::LookForKeys(brand) => brand, ToTeach;
        Work::Encrypt { path, from, start, is_numbered } => (path, from, start, is_numbered), ToEncrypt;
        Work::Change { path, to } => (path, to), Counter | ToEdit;
        Work::List { folder } => folder, Saved;
        Work::ChangeLists(edit) => edit, Lists | ToList;
    }
}

/// The door of a part.
struct DoorTo<C>(PhantomData<C>);

impl Asked {
    const fn group(self) -> Group {
        match self {
            Self::Send { .. } | Self::Tell { .. } => Group::ToSend,
            Self::Facts => Group::ToRead,
            Self::Edit => Group::ToEdit,
            Self::Listen => Group::ToHear,
            // From the air. What is in a recording is `ToTake`.
            Self::Keep { .. } => Group::ToKeep,
            Self::Record { .. } => Group::ToRecord,
            Self::Decode { .. } => Group::ToDecode,
            Self::Save => Group::ToSave,
            Self::Encrypt { .. } => Group::ToEncrypt,
            Self::Create { .. } => Group::ToMake,
            Self::Kinds(_) | Self::Steps { .. } => Group::ToTeach,
            Self::Frequencies(_) => Group::ToList,
            Self::Find | Self::Repeat | Self::Status | Self::Region => Group::ToLook,
        }
    }
}

impl Screen {
    pub(crate) const fn group(self) -> Group {
        match self {
            Self::Signals => Group::Start,
            Self::Listen { .. } => Group::List,
            Self::NewList => Group::NewList,
            Self::Found | Self::Removed => Group::Found,
            Self::Decode { .. } => Group::Inside,
            Self::Names(_) | Self::TypeName(_) | Self::Saving(_) | Self::Saved => Group::Names,
            Self::Details(_) | Self::Edit(_) => Group::Details,
            Self::Position(_) | Self::Places(_) => Group::Position,
            Self::Counter | Self::Moves | Self::Move(_) | Self::TypeCounter | Self::FarAhead | Self::Changing(_) => {
                Group::Counter
            }
            Self::Makers | Self::Kinds(_) | Self::NoKeys | Self::Numbers | Self::TypeNumber(_) | Self::Made(_) => {
                Group::New
            }
            Self::Teaches(_)
            | Self::TeachWarning(_)
            | Self::Teach(_)
            | Self::Worked(_)
            | Self::Taught
            | Self::DidNotWork(_) => Group::Lesson,
            Self::Gate | Self::Buttons => Group::Gate,
            Self::Broken | Self::Fault | Self::Refused | Self::Problem => Group::Trouble,
            Self::Record | Self::RecordOptions => Group::Record,
            Self::Recorded | Self::More => Group::Recorded,
            Self::Folder => Group::Saved,
            Self::Analyzer { .. } | Self::Others | Self::FinderOptions => Group::Finder,
            Self::Repeater { .. } | Self::RepeaterOptions => Group::Repeater,
            Self::Repeated => Group::Repeated,
            Self::Options | Self::Ignore | Self::Reset => Group::Options,
            Self::Frequency(_) | Self::AllFrequencies(_) | Self::TypeFrequency(_) => Group::Frequency,
            Self::Radio | Self::Region | Self::Bands | Self::Allow { .. } => Group::Radio,
            Self::Lists
            | Self::Own(_)
            | Self::OwnFrequency(..)
            | Self::ChangingLists(_)
            | Self::RemovedFrequency(..) => Group::Lists,
            Self::Asked(asked) | Self::Done(asked) => asked.group(),
        }
    }
}

impl Subghz {
    /// The part that is there goes on for as long as it has what the screen needs. Else it is the first one that does.
    pub(crate) fn part_of_screen(&self) -> u8 {
        let needs = self.needs();
        let has = |part: &u8| PARTS.get(usize::from(*part)).is_some_and(|has| has.has_all(needs));
        let part = Some(self.on).filter(has).or_else(|| (0..COUNT).find(has));
        debug_assert!(part.is_some(), "no part has {:?}", self.way.top());
        part.unwrap_or(0)
    }

    fn needs(&self) -> Groups {
        let place = self.way.top();
        let needs = Groups::of(&[place.screen.group()]);
        if self.settles() {
            return needs.and(Group::Settles);
        }
        if let Screen::Asked(Asked::Keep { .. }) | Screen::Done(Asked::Keep { .. }) = place.screen
            && matches!(self.sheet, Sheet::Tape(_))
        {
            return Groups::of(&[Group::ToTake]);
        }
        // While it sends it does nothing else.
        if place.sent.is_going() {
            return needs.and(match place.screen.sends() {
                About::Heard => Group::SendsHeard,
                _ => Group::SendsFile,
            });
        }
        let needs = match place.screen {
            Screen::Listen { .. } if self.log.is_to_come() => needs.and(Group::Recalls),
            Screen::Listen { is_on: false } if self.rows.removed().is_some() => needs.and(Group::Removes),
            Screen::Listen { is_on: true } => needs.and(Group::KeepsCodes),
            Screen::Names(about) | Screen::TypeName(about) => needs.and(match about {
                About::New => Group::New,
                About::Heard => Group::LooksForNames,
                About::File | About::Draft => Group::SavesDraft,
            }),
            // Nothing is heard until the list or the screen under it is back.
            Screen::Saving(about) => {
                return needs.and(match about {
                    About::New => Group::New,
                    About::Heard => Group::SavesHeard,
                    About::File | About::Draft => Group::SavesDraft,
                });
            }
            Screen::Saved => return needs,
            Screen::Decode { is_on: true } => needs.and(Group::Decodes),
            // What it hears is for the remote that is open, so that comes first.
            Screen::Teach(stage) if !self.opens() => match stage.needs() {
                Needs::ToHear => return needs.and(Group::Learns),
                Needs::TheSaved => return needs.and(Group::LooksForCopies),
                // Nothing is loaded between the key and the air.
                Needs::ToSend => needs.and(Group::SendsFile),
                Needs::Nothing => needs,
            },
            Screen::Recorded if self.goes_on().is_none() => needs.and(Group::SendsFile),
            _ => needs,
        };
        let needs = match self.about() {
            Some(About::Heard) if self.opens() => needs.and(Group::OpensHeard),
            // Nothing is heard while a file is read.
            Some(_) if self.opens() => return needs.and(Group::OpensFile),
            _ => needs,
        };
        match self.goes_on() {
            Some(GoesOn::Recording) => needs.and(Group::Recording),
            Some(GoesOn::Listening) => needs.and(Group::Listening),
            None => needs,
        }
    }

    /// Whether the card gets now what it does not have of the list. On any screen with none of that nobody waits for it.
    pub(crate) fn settles(&self) -> bool {
        let is_time = match self.screen() {
            Screen::Listen { is_on } => !is_on || self.rests,
            Screen::Signals => true,
            _ => false,
        };
        is_time && self.is_due && (self.log == Log::Kept || self.radio.listening.saves_all)
    }

    /// Whether what the screen is about has to be read first.
    pub(crate) fn opens(&self) -> bool {
        // A lesson has no time for it, and shows nothing that a sending changes.
        let is_lesson = self.screen().group() == Group::Lesson;
        self.about().is_some() && (self.facts().is_none() || self.is_old && !is_lesson)
    }

    /// Back, before the part of this screen is there.
    pub(crate) fn go_back_without_it(&mut self) -> bool {
        let top = self.way.top_mut();
        if top.sent.is_going() {
            top.sent = Sent::Nothing;
            return true;
        }
        matches!(self.leave(), Step::Here(_))
    }
}

/// Each part with its number and what it has. Its works are in [`parts`](crate::job).
macro_rules! parts {
    ($($Part:ident $number:literal [$($group:ident)+])+) => {
        $(pub(crate) struct $Part;

        impl Cut for $Part {
            const NUMBER: u8 = $number;
            const HAS: Groups = Groups::of(&[$(Group::$group),+]);
        })+

        const PARTS: &[Groups] = &[$($Part::HAS),+];

        pub(crate) const fn door(part: u8) -> &'static dyn Door<Subghz> {
            match part {
                $($number => &DoorTo::<$Part>(PhantomData),)+
                _ => panic!("there is no such part"),
            }
        }
    };
}

// Where two have what a screen needs, the first one opens it.
parts! {
    Begins 0 [Start List NewList Recalls]
    Hears 1 [List Listening KeepsCodes Removes]
    Finds 2 [Found List Inside Repeated Listening OpensHeard SendsHeard]
    Names 3 [Names LooksForNames OpensHeard Listening]
    NamesRecording 4 [Names LooksForNames SavesDraft OpensFile Listening]
    Tells 5 [Details Position OpensHeard Listening]
    Sets 6 [Options Frequency Listening]
    Records 7 [Record Frequency Trouble Recording]
    LooksInside 8 [Inside Decodes Recorded OpensFile Listening]
    Opens 9 [Gate Saved OpensFile SendsFile]
    Counts 10 [Counter OpensFile]
    Makes 11 [New Names LooksForNames]
    Teaches 12 [Lesson OpensFile SendsFile]
    Learns 13 [Lesson Learns]
    Chooses 14 [Lesson LooksForCopies]
    Searches 15 [Finder Repeater Repeated]
    SendsForProgram 16 [ToSend]
    HearsForProgram 17 [ToHear]
    DecodesForProgram 18 [ToDecode ToTake]
    MakesForProgram 19 [ToMake]
    LooksForProgram 20 [ToLook]
    Settles 21 [Start List Settles Removes]
    Fails 22 [Trouble Listening]
    Drafts 23 [Recorded OpensFile SendsFile]
    Saves 24 [Names SavesHeard]
    TellsSaved 25 [Details Position OpensFile]
    Tunes 26 [Radio Lists Listening]
    ReadsForProgram 27 [ToRead ToEdit]
    RecordsForProgram 28 [ToRecord]
    WritesForProgram 29 [ToSave ToEncrypt ToList]
    TeachesForProgram 30 [ToTeach]
    KeepsForProgram 31 [ToKeep]
}

pub(crate) const COUNT: u8 = PARTS.len() as u8;

pub(crate) const LEADS: &[(Lead, u8)] = &[
    (Lead::Entry("listen"), Begins::NUMBER),
    (Lead::Entry("record"), Records::NUMBER),
    (Lead::Entry("analyzer"), Searches::NUMBER),
    (Lead::Entry("new.brand"), Makes::NUMBER),
    (Lead::Entry("saved"), Opens::NUMBER),
    (Lead::Entry("radio"), Tunes::NUMBER),
    (Lead::Entry("repeater"), Searches::NUMBER),
    (Lead::File(ENDING), Opens::NUMBER),
    (Lead::Operation(Operation::SignalSend), SendsForProgram::NUMBER),
    (Lead::Operation(Operation::SubghzSend), SendsForProgram::NUMBER),
    (Lead::Operation(Operation::SubghzFacts), ReadsForProgram::NUMBER),
    (Lead::Operation(Operation::SubghzEdit), ReadsForProgram::NUMBER),
    (Lead::Operation(Operation::SubghzListen), HearsForProgram::NUMBER),
    (Lead::Operation(Operation::SubghzKeep), KeepsForProgram::NUMBER),
    (Lead::FromFile(Operation::SubghzKeep), DecodesForProgram::NUMBER),
    (Lead::Operation(Operation::SubghzRecord), RecordsForProgram::NUMBER),
    (Lead::Operation(Operation::SubghzDecode), DecodesForProgram::NUMBER),
    (Lead::Operation(Operation::SubghzSave), WritesForProgram::NUMBER),
    (Lead::Operation(Operation::SubghzKinds), TeachesForProgram::NUMBER),
    (Lead::Operation(Operation::SubghzCreate), MakesForProgram::NUMBER),
    (Lead::Operation(Operation::SubghzSteps), TeachesForProgram::NUMBER),
    (Lead::Operation(Operation::SubghzEncrypt), WritesForProgram::NUMBER),
    (Lead::Operation(Operation::SubghzFrequencies), WritesForProgram::NUMBER),
    (Lead::Operation(Operation::SubghzFind), LooksForProgram::NUMBER),
    (Lead::Operation(Operation::SubghzRepeat), LooksForProgram::NUMBER),
    (Lead::Operation(Operation::SubghzStatus), LooksForProgram::NUMBER),
    (Lead::Operation(Operation::SubghzRegion), LooksForProgram::NUMBER),
];

impl<C: Cut> Door<Subghz> for DoorTo<C> {
    fn open(&self, area: &mut Subghz, to: To<'_>, around: &mut Around<'_, '_, Options>) -> Option<()> {
        area.on = C::NUMBER;
        if let (To::Screen(At { entry: "listen", .. }), Some(first)) = (&to, around.options.first()) {
            around.options.frequency = first;
        }
        area.radio = Radio::of(around.options);
        let mut at = None;
        let first = match to {
            To::Screen(At { entry: "", about: "", row }) if const { has::<C>(Group::Start) } => {
                at = row;
                Place::new(Screen::Signals)
            }
            To::Screen(At { entry: "listen", .. }) if const { has::<C>(Group::Recalls) } => {
                Place::new(Screen::Listen { is_on: true })
            }
            To::Screen(At { entry: "record", .. }) if const { has::<C>(Group::Record) } => Place::new(Screen::Record),
            To::Screen(At { entry: "analyzer", .. }) if const { has::<C>(Group::Finder) } => {
                Place::new(Screen::Analyzer { is_on: true })
            }
            To::Screen(At { entry: "new.brand", .. }) if const { has::<C>(Group::New) } => {
                Subghz::makers(around.options)
            }
            To::Screen(At { entry: "saved", .. }) if const { has::<C>(Group::Saved) } => Place::new(Screen::Folder),
            To::Screen(At { entry: "radio", row, .. }) if const { has::<C>(Group::Radio) } => {
                at = row;
                Place::new(Screen::Radio)
            }
            To::Screen(At { entry: "repeater", .. }) if const { has::<C>(Group::Repeater) } => {
                Place::new(Screen::Repeater { is_on: false })
            }
            To::File(path) | To::Screen(At { entry: "", about: path, .. }) => Place::new(area.file(path)?),
            To::Use(path) if const { has::<C>(Group::Gate) } => {
                let screen = area.file(path)?;
                area.closes_after = around.settings().files.closes_after.get() as u8;
                Place::new(screen).sending()
            }
            // Another part opens it.
            To::Screen(_) | To::Use(_) | To::Errand(_) => return None,
        };
        area.way = Way::new(first);
        if let Some(row) = at {
            area.way.top_mut().row = row.min(area.count::<C>() - 1) as u8;
        }
        Some(())
    }

    fn ask(
        &self,
        area: &mut Subghz,
        request: &Request<'_>,
        around: &mut Around<'_, '_, Options>,
    ) -> Result<(), ProblemCode> {
        area.on = C::NUMBER;
        if const { any::<C>(ASKED) } {
            area.begin_asked::<C>(request, around.options).map_err(|wrong| around.refuses(wrong))
        } else {
            Err(ProblemCode::Unsupported)
        }
    }

    fn nature(&self, area: &Subghz) -> Nature {
        let place = area.way.top();
        let is_empty = area.rows.count(Of::Air) == 0;
        let says = match (place.sent, place.screen) {
            _ if area.is_sending_recording() => Says::Signal(Signal::Sending),
            (Sent::Now(_) | Sent::ToItsEnd, _) => Says::SendingWhileHeld,
            (_, Screen::Listen { is_on: true }) => Says::Signal(area.listens()),
            (_, Screen::Decode { is_on: true } | Screen::Record | Screen::Analyzer { is_on: true }) => {
                Says::Signal(Signal::Working)
            }
            (Sent::Nothing, Screen::Teach(stage)) if const { has::<C>(Group::Lesson) } && stage.hears() => {
                Says::Signal(Signal::Working)
            }
            (Sent::Done, Screen::Teach(stage))
                if const { has::<C>(Group::Lesson) } && (stage.hears() || stage.waits().is_some()) =>
            {
                Says::Signal(Signal::Done)
            }
            // Also while it waits, because it sends without another key.
            (
                _,
                Screen::Repeater { is_on: true }
                | Screen::Asked(Asked::Send { .. } | Asked::Tell { .. } | Asked::Repeat),
            ) => Says::Signal(Signal::Sending),
            (_, Screen::Asked(_)) => Says::Signal(Signal::Working),
            (
                _,
                Screen::Found | Screen::Recorded | Screen::Saved | Screen::Made(_) | Screen::Taught | Screen::Done(_),
            ) => Says::Signal(Signal::Done),
            (_, Screen::Broken | Screen::Refused | Screen::Problem) => Says::Signal(Signal::Failed),
            _ => Says::Nothing,
        };
        let end = match (place.sent, place.screen) {
            (_, Screen::Teach(stage)) if const { has::<C>(Group::Lesson) } => area.end_of_stage(stage),
            (Sent::Nothing | Sent::Done, Screen::Gate) if const { has::<C>(Group::Gate) } && area.closes() => {
                Some(End::Screen(u32::from(area.closes_after) * 1000))
            }
            (Sent::Done, _) => Some(End::Mark(1000)),
            (_, Screen::Saved | Screen::Taught | Screen::Done(_)) => Some(End::Screen(1000)),
            (_, Screen::Removed | Screen::RemovedFrequency(..)) => Some(End::Screen(4000)),
            (Sent::Nothing, Screen::Listen { is_on: true }) if is_empty && !area.is_quiet => Some(End::Mark(20_000)),
            _ => None,
        };
        let is_awaited = matches!(
            place.screen,
            Screen::Asked(_) | Screen::Decode { is_on: true } | Screen::Repeater { is_on: true }
        ) || area.is_sending_recording()
            || matches!((place.sent, place.screen), (Sent::Nothing, Screen::Teach(stage)) if const { has::<C>(Group::Lesson) } && (stage.hears() || stage.waits().is_some()));
        let keeps = area.goes_on().map(|goes_on| match goes_on {
            GoesOn::Recording => Signal::Working,
            GoesOn::Listening => area.listens(),
        });
        let stays_open = keeps.is_some();
        // The GPS is on for these alone, and has no place yet.
        let looks_for_place = matches!(place.screen, Screen::Radio | Screen::Position(_) | Screen::Places(_))
            && area.radio.watching.gps.is_some()
            && !area.is_unwatched
            && area.here().is_none();
        let keeps = keeps.or(looks_for_place.then_some(Signal::Waiting));
        // How far it may send is for whoever answers for it.
        let is_only_for_person = match place.screen {
            Screen::Region => place.row > 0,
            Screen::Allow { .. } => true,
            _ => false,
        };
        // The two screens with a row for the lock.
        let listens_locked = match place.screen {
            Screen::Listen { is_on } => is_on,
            Screen::Options => area.is_listening(),
            _ => false,
        };
        Nature { says, end, is_awaited, is_only_for_person, stays_open, keeps, listens_locked, ..Nature::STILL }
    }

    fn show(&self, area: &Subghz, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        match area.screen().group() {
            Group::Start | Group::List | Group::NewList | Group::Found | Group::Inside => {
                if const { any::<C>(WAS_HEARD) } {
                    area.show_heard::<C>(to, sight);
                }
            }
            Group::Finder => {
                if const { has::<C>(Group::Finder) } {
                    area.show_finder(to, sight);
                }
            }
            Group::Repeater => {
                if const { has::<C>(Group::Repeater) } {
                    area.show_repeater(to, sight);
                }
            }
            Group::Repeated => {
                if const { has::<C>(Group::Repeated) } {
                    area.show_repeated(to, sight);
                }
            }
            Group::Names => {
                if const { has::<C>(Group::Names) } {
                    area.show_name::<C>(to, sight);
                }
            }
            Group::New => {
                if const { has::<C>(Group::New) } {
                    area.show_make(to, sight);
                }
            }
            Group::Lesson => {
                if const { has::<C>(Group::Lesson) } {
                    area.show_teach(to, sight);
                }
            }
            Group::Gate => {
                if const { has::<C>(Group::Gate) } {
                    area.show_gate(to, sight);
                }
            }
            Group::Details => {
                if const { has::<C>(Group::Details) } {
                    area.show_details(to, sight);
                }
            }
            Group::Position => {
                if const { has::<C>(Group::Position) } {
                    area.show_position(to, sight);
                }
            }
            Group::Counter => {
                if const { has::<C>(Group::Counter) } {
                    area.show_counter(to, sight);
                }
            }
            Group::Record | Group::Recorded => {
                if const { has::<C>(Group::Record) || has::<C>(Group::Recorded) } {
                    area.show_record(to, sight);
                }
            }
            Group::Saved => {
                if const { has::<C>(Group::Saved) } {
                    area.show_folder(to, sight);
                }
            }
            Group::Options | Group::Frequency | Group::Radio | Group::Lists => area.show_page::<C>(to, sight),
            Group::Trouble => {
                if const { has::<C>(Group::Trouble) } {
                    area.show_trouble(to, sight);
                }
            }
            _ => {
                if const { any::<C>(ASKED) } {
                    area.show_asked::<C>(to, sight);
                }
            }
        }
    }

    fn touch(&self, area: &mut Subghz, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        (area.on, area.clock.now) = (C::NUMBER, around.now);
        let is_typing = matches!(area.screen(), Screen::TypeName(_) | Screen::TypeCounter | Screen::TypeNumber(_));
        let step = match touch {
            _ if const { any::<C>(&[Group::LooksForNames, Group::Counter, Group::New]) } && is_typing => {
                area.type_on::<C>(touch, is_ok, around)
            }
            Touch::Letter(_) | Touch::Edit(_) => return Change::Stay.into(),
            Touch::Release(key) => {
                let is_it = matches!(area.way.top().sent, Sent::Now(sent) if gate::key_of(sent) == key);
                if !is_it {
                    return Change::Stay.into();
                }
                if let Screen::Teach(stage) = area.screen()
                    && const { has::<C>(Group::Lesson) }
                {
                    return area.let_go_of(stage);
                }
                if area.is_sending_recording() {
                    area.way.top_mut().sent = Sent::ToItsEnd;
                    return Change::Stay.into();
                }
                area.way.top_mut().sent = Sent::Done;
                area.is_old = true;
                Change::Moved.into()
            }
            _ if is_ok => area.press::<C>(touch, around),
            Touch::Press(Key::Back) => match area.screen() {
                Screen::Record if const { has::<C>(Group::Record) } => area.end_record(),
                Screen::Analyzer { is_on: true } if const { has::<C>(Group::Finder) } => area.end_search(),
                Screen::Repeater { is_on: true } if const { has::<C>(Group::Repeater) } => area.end_repeater(),
                Screen::Teach(stage) if const { has::<C>(Group::Lesson) } => area.step_back(stage),
                Screen::Worked(stage) if const { has::<C>(Group::Lesson) } => area.ask_later(stage),
                _ => area.leave(),
            },
            Touch::Hold(key) if const { has::<C>(Group::Gate) } && area.screen() == Screen::Buttons => {
                area.hold_button(key)
            }
            // Only Back ends it.
            Touch::Press(_) | Touch::Repeat(_) if area.is_sending_recording() => Change::Stay.into(),
            Touch::Press(key) | Touch::Repeat(key) => {
                if let Some(step) = area.arrow::<C>(key, touch, around) {
                    step
                } else {
                    let (count, row) = (area.count::<C>(), area.row());
                    let top = area.way.top_mut();
                    top.row = leap(row, count.max(1), touch) as u8;
                    top.sent = Sent::Nothing;
                    Change::Moved.into()
                }
            }
            Touch::Hold(_) => Change::Stay.into(),
        };
        // A program may have asked for others.
        if !matches!(area.screen(), Screen::Asked(_)) {
            area.set_radio(Radio::of(around.options));
        }
        step
    }

    fn end(&self, area: &mut Subghz, around: &mut Around<'_, '_, Options>) -> Step {
        (area.on, area.clock.now) = (C::NUMBER, around.now);
        let closes = area.closes();
        let place = area.way.top_mut();
        match (place.sent, place.screen) {
            (_, Screen::Teach(stage)) if const { has::<C>(Group::Lesson) } => return area.end_stage(stage),
            (Sent::Nothing | Sent::Done, Screen::Gate) if closes => return Step::Leave,
            (Sent::Done, _) => place.sent = Sent::Nothing,
            (_, Screen::Listen { is_on: true }) => area.is_quiet = true,
            (_, Screen::Saved) => return area.leave_thing(),
            (_, Screen::Taught) if const { has::<C>(Group::Lesson) } => return area.end_lesson(),
            (_, Screen::Removed | Screen::RemovedFrequency(..)) => return area.leave(),
            (_, Screen::Done(_)) => return Step::Leave,
            _ => return Change::Stay.into(),
        }
        Change::Moved.into()
    }

    fn stop(&self, area: &mut Subghz, around: &mut Around<'_, '_, Options>) -> Step {
        (area.on, area.clock.now) = (C::NUMBER, around.now);
        let is_top = matches!(area.screen(), Screen::Listen { .. } | Screen::Decode { .. });
        let was_sending = area.way.top().sent.is_going();
        match self.work(area) {
            _ if matches!(area.screen(), Screen::Asked(_)) => return Step::Leave,
            Some(Work::Learn(_) | Work::Others { .. })
                if const { has::<C>(Group::Lesson) }
                    && let Screen::Teach(stage) = area.screen() =>
            {
                return area.stop_stage(stage);
            }
            Some(Work::Record(_)) if const { has::<C>(Group::Recording) } => return area.end_record(),
            Some(Work::Find(_)) if const { has::<C>(Group::Finder) } => return area.end_search(),
            Some(Work::Repeat(_)) if const { has::<C>(Group::Repeater) } => return area.end_repeater(),
            Some(Work::Watch(_)) => {
                area.is_unwatched = true;
                return Change::Stay.into();
            }
            Some(Work::Send(_) | Work::Listen(_) | Work::Decode { .. }) => {
                area.quiet();
            }
            Some(Work::Settle { .. }) if const { has::<C>(Group::Settles) } => {
                // The rest of it is only here.
                (area.log, area.is_due, area.rests) = (Log::NotKept, false, false);
                return if area.quiet() { Change::Opened.into() } else { area.give_up() };
            }
            _ => {
                area.quiet();
                return area.give_up();
            }
        }
        if is_top && !was_sending {
            if area.count::<C>() == 0 {
                return area.leave();
            }
            return Change::Opened.into();
        }
        area.is_old |= was_sending;
        Change::Returned.into()
    }

    fn work(&self, area: &Subghz) -> Option<Work> {
        let place = area.way.top();
        let sending = match place.sent {
            Sent::Now(key) => Some((key, How::Held)),
            Sent::ToItsEnd => Some((oxiflipper_ports::codes::Key::Ok, How::Times(1))),
            Sent::Nothing | Sent::Done => None,
        };
        if let Some((key, how)) = sending {
            if const { has::<C>(Group::Lesson) }
                && let Screen::Teach(stage) = place.screen
            {
                return area.taught_by(stage);
            }
            let what = area.what(place.screen.sends())?;
            return Some(Work::Send(area.sending(what, Which::Key(key), how)));
        }
        let work = match place.screen {
            Screen::Asked(asked) => area.asked_work::<C>(asked),
            Screen::Saving(about) if const { any::<C>(&[Group::SavesHeard, Group::SavesDraft, Group::New]) } => {
                area.what(about).map(|what| Work::Save { what, name: Line::of(area.chosen_name()) })
            }
            Screen::Names(About::New) if const { has::<C>(Group::New) } && !area.has_numbers() => {
                area.making().map(|(model, _)| Work::Roll { model, typed: None })
            }
            Screen::TypeNumber(part) if const { has::<C>(Group::New) } => area.check_typed(part),
            _ if const { has::<C>(Group::Settles) } && area.settles() => {
                Some(Work::Settle { saves_all: area.radio.listening.saves_all })
            }
            Screen::Signals if const { has::<C>(Group::Start) } && !area.waiting.is_read => Some(Work::LookBack),
            Screen::Listen { .. } if const { has::<C>(Group::Recalls) } && area.log == Log::Unread => {
                Some(Work::Recall)
            }
            Screen::Listen { .. } if const { has::<C>(Group::Recalls) } && area.log == Log::Over => {
                Some(Work::StartOver)
            }
            Screen::Listen { .. }
                if const { has::<C>(Group::Removes) }
                    && let Some(at) = area.rows.removed() =>
            {
                Some(Work::Remove(at))
            }
            // Before the recording begins, which would be cut in two by it.
            Screen::Record | Screen::Options | Screen::RepeaterOptions if !area.has_own => Some(Work::ReadOwn),
            Screen::Analyzer { is_on: true } if const { has::<C>(Group::Finder) } => {
                Some(Work::Find(area.radio.finding))
            }
            Screen::Repeater { is_on: true } if const { has::<C>(Group::Repeater) } => {
                Some(Work::Repeat(area.radio.repeating()))
            }
            Screen::Teach(stage) if const { any::<C>(&[Group::Learns, Group::LooksForCopies]) } => {
                area.stage_work::<C>(stage)
            }
            Screen::Changing(to) if const { has::<C>(Group::Counter) } => {
                Some(Work::Change { path: area.path.clone(), to: to.into() })
            }
            Screen::ChangingLists(edit) if const { has::<C>(Group::Lists) } => Some(Work::ChangeLists(edit)),
            Screen::Decode { is_on: true } if const { has::<C>(Group::Decodes) } => {
                Some(Work::Decode { what: area.decoded(), opens: None })
            }
            Screen::Folder if const { has::<C>(Group::Saved) } && area.sheet.folder().is_none() => {
                Some(Work::List { folder: area.inside.clone() })
            }
            Screen::Names(about) if const { has::<C>(Group::LooksForNames) } => area.look_for_names::<C>(about),
            Screen::Region | Screen::Bands if area.sheet.region().is_none() => Some(Work::ReadRegion),
            Screen::Lists | Screen::Own(_) | Screen::Frequency(_) | Screen::AllFrequencies(_)
                if area.sheet.lists().is_none() =>
            {
                Some(Work::ReadLists)
            }
            _ => None,
        };
        let look = || {
            let about = area.about().filter(|_| area.opens())?;
            Some(Work::Open { what: area.what(about)? })
        };
        let goes_on = || match area.goes_on()? {
            GoesOn::Recording if const { has::<C>(Group::Recording) } => Some(Work::Record(area.recording())),
            GoesOn::Listening if const { has::<C>(Group::Listening) } => Some(Work::Listen(area.radio.listening)),
            _ => None,
        };
        let watch = || {
            let watching = match place.screen {
                Screen::Radio => area.radio.watching,
                Screen::Position(_) | Screen::Places(_) => Watching { looks_outside: false, ..area.radio.watching },
                _ => return None,
            };
            let has_any = watching.gps.is_some() || watching.looks_outside;
            (has_any && !area.is_unwatched).then_some(Work::Watch(watching))
        };
        let work = work.or_else(look).or_else(goes_on).or_else(watch);
        debug_assert!(work.as_ref().is_none_or(|work| does(C::NUMBER, work)), "{} does not do {work:?}", C::NUMBER);
        work
    }

    fn like(&self, before: &Work, now: &Work) -> Like {
        let like = match now {
            _ if is_same::<C>(before, now) => Like::Same,
            Work::Send(_) if const { any::<C>(SENDS) } && oxiflipper_ui::Work::becomes(before, now) => Like::Becomes,
            _ => Like::Other,
        };
        debug_assert_eq!(like, Like::of(before, now), "{} has no row for {now:?}", C::NUMBER);
        like
    }

    fn begins(&self, area: &mut Subghz, work: &Work) {
        area.on = C::NUMBER;
        area.why = None;
        match work {
            Work::Listen(_) => {
                (area.hears_from, area.goes_next, area.bars) = (HearsFrom::Inside, None, 0);
            }
            Work::Record(how) | Work::RecordTo { how, .. } if const { any::<C>(&[Group::Recording, Group::ToRecord]) } =>
            {
                if how.after.is_none() {
                    area.samples = Samples::default();
                    area.rows.forget_all(Of::Beside);
                }
                area.hears_from = HearsFrom::Inside;
            }
            Work::Recall if const { has::<C>(Group::Recalls) } => {
                area.rows = Rows::default();
                area.opened_of = area.opened_of.filter(|(about, _)| *about != About::Heard);
            }
            Work::StartOver if const { has::<C>(Group::Recalls) } => {
                area.rows.forget_all(Of::Air);
                area.rows.fill(false);
                area.has_older = false;
                area.opened_of = area.opened_of.filter(|(about, _)| *about != About::Heard);
            }
            Work::Learn(_) if const { has::<C>(Group::Learns) } => area.rows.forget_all(Of::Beside),
            Work::Find(_) if const { any::<C>(&[Group::Finder, Group::ToLook]) } => area.begin_search(),
            Work::Repeat(_) if const { any::<C>(&[Group::Repeater, Group::ToLook]) } => {
                area.rows.forget_all(Of::Repeated);
                (area.sent, area.repeats_now) = (0, false);
            }
            Work::Decode { .. } if const { any::<C>(&[Group::Decodes, Group::ToDecode]) } => {
                area.rows.forget_all(Of::Recording)
            }
            Work::List { .. } if const { has::<C>(Group::Saved) } => area.sheet = Sheet::Folder(Folder::default()),
            Work::Others { .. } if const { has::<C>(Group::LooksForCopies) } => {
                area.sheet = Sheet::Copies(Folder::default())
            }
            Work::Send(_) => area.sent = 0,
            Work::Change { .. } => area.is_old = true,
            Work::ReadOwn => area.own = Few::default(),
            _ => {}
        }
    }

    fn heard(&self, area: &mut Subghz, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, Options>) -> Step {
        (area.on, area.clock.now) = (C::NUMBER, around.now);
        let found = match told {
            Told::Found(found) => found,
            Told::Progress { done, total } => {
                area.samples.told(done, total);
                return Change::Progress.into();
            }
            Told::Over(ending) => return area.over::<C>(work, ending),
        };
        match found {
            Found::Heard(heard) if const { has::<C>(Group::Learns) } && matches!(work, Work::Learn(_)) => {
                area.heard_old(&heard)
            }
            Found::Seed(seed) if const { has::<C>(Group::Learns) } => area.heard_seed(seed),
            Found::Heard(heard) => {
                let of = match work {
                    Work::Recall if const { has::<C>(Group::Recalls) } => {
                        // It is no news.
                        area.rows.hear(&heard, Of::Air);
                        return Change::Stay.into();
                    }
                    Work::Record(_) if const { has::<C>(Group::Recording) } => {
                        area.samples.known = Some(heard.at);
                        Of::Beside
                    }
                    Work::RecordTo { .. } => Of::Beside,
                    Work::Decode { .. } => Of::Recording,
                    Work::Repeat(_) => Of::Repeated,
                    _ => Of::Air,
                };
                area.is_due |= const { !has::<C>(Group::KeepsCodes) } && matches!(work, Work::Listen(_));
                area.hear(&heard, of)
            }
            Found::Waiting { heard, has_recording } if const { has::<C>(Group::Start) } => {
                area.waiting = Waiting { heard, has_recording, is_read: true };
                let last = area.count::<C>() - 1;
                let top = area.way.top_mut();
                top.row = top.row.min(last as u8);
                Change::Moved.into()
            }
            Found::Near { strength, now } if const { any::<C>(&[Group::Finder, Group::ToLook]) } => {
                area.found_near(strength, now)
            }
            Found::Frequency(found) if const { any::<C>(&[Group::Finder, Group::ToLook]) } => {
                area.found_frequency(found, around.options)
            }
            Found::Repeats(is_on) if const { any::<C>(&[Group::Repeater, Group::ToLook]) } => {
                area.repeats_now = is_on;
                Change::Progress.into()
            }
            Found::Sky(sky)
                if const { any::<C>(SKY) } =>
            {
                area.look_up(sky)
            }
            Found::HasModule(has_module) if const { any::<C>(&[Group::Radio, Group::ToLook]) } => {
                area.has_module = Some(has_module);
                Change::Progress.into()
            }
            Found::Forgotten(at) => {
                area.forget(at);
                Change::Moved.into()
            }
            Found::NotKept if const { any::<C>(&[Group::KeepsCodes, Group::Settles, Group::Removes]) } => {
                area.log = Log::NotKept;
                Change::Moved.into()
            }
            Found::IsDue(is_due) if const { any::<C>(&[Group::KeepsCodes, Group::SendsHeard]) } => {
                area.is_due = is_due;
                Change::Stay.into()
            }
            Found::Rests if const { has::<C>(Group::KeepsCodes) } => {
                area.rests = true;
                Change::Moved.into()
            }
            Found::GoesNext(goes) if const { has::<C>(Group::Listening) } => {
                area.goes_next = goes;
                Change::Progress.into()
            }
            Found::Joined { into, gone, times } if const { has::<C>(Group::KeepsCodes) } => {
                area.rows.join(into, gone, times);
                if area.heard == gone {
                    area.heard = into;
                }
                area.forget(gone);
                area.opened_of = area.opened_of.filter(|of| *of != (About::Heard, into));
                Change::Moved.into()
            }
            Found::Made { at, name } if const { any::<C>(&[Group::KeepsCodes, Group::Settles]) } => {
                area.rows.make(at, name.as_str());
                Change::Progress.into()
            }
            Found::Named { at, name } if const { any::<C>(&[Group::KeepsCodes, Group::Settles]) } => {
                area.rows.save(at, name.as_str());
                Change::Progress.into()
            }
            Found::Full if const { any::<C>(&[Group::Listening]) } => {
                area.rows.fill(true);
                area.quiet();
                Change::Heard(Signal::Failed).into()
            }
            Found::IsOutside => {
                area.hears_from = HearsFrom::Outside;
                Change::Progress.into()
            }
            Found::IsInside => {
                area.hears_from = HearsFrom::InsideAgain;
                Change::Heard(Signal::Failed).into()
            }
            Found::Louder { strength, .. }
                if const { has::<C>(Group::Listening) } && matches!(work, Work::Listen(_)) =>
            {
                area.bars = bars(strength);
                // Only the list shows it.
                if matches!(area.screen(), Screen::Listen { .. }) { Change::Progress.into() } else { Change::Stay.into() }
            }
            Found::Louder { strength, tenths } if const { any::<C>(&[Group::Recording, Group::ToRecord]) } => {
                area.samples.add(strength, tenths);
                Change::Progress.into()
            }
            Found::Lost if const { any::<C>(&[Group::Recording, Group::ToRecord]) } => {
                area.samples.is_cut = true;
                Change::Progress.into()
            }
            Found::Opened(opened) => {
                let about = match work {
                    Work::Open { what: What::Heard(at) } => (About::Heard, *at),
                    Work::Open { what: What::File(_) } | Work::Change { .. } | Work::Create { .. } => (About::File, 0),
                    _ => (About::Draft, 0),
                };
                match &opened.kind {
                    Kind::Code { code, .. } => area.key = code.key().to_be_bytes(),
                    Kind::Report(report) => {
                        if let Some(data) = report.data() {
                            area.key = data.to_be_bytes();
                        }
                        // There is nothing to send, so what it says is all of it.
                        if area.screen() == Screen::Gate {
                            area.way.replace(Screen::Details(About::File));
                        }
                    }
                    _ => {}
                }
                (area.opened, area.opened_of, area.is_old) = (Some(opened), Some(about), false);
                Change::Moved.into()
            }
            Found::Rolled(numbers) if const { has::<C>(Group::New) } => area.rolled(numbers),
            Found::Names { made, taken } if const { has::<C>(Group::LooksForNames) } => {
                area.set_offered(Offered { made: Text::of(made.as_str()), taken });
                Change::Moved.into()
            }
            Found::NameTaken(name) if const { any::<C>(&[Group::Names, Group::ToMake, Group::ToEncrypt]) } => {
                around.is_free(name.as_str().rsplit('/').next().unwrap_or_default());
                match &mut area.sheet {
                    Sheet::New { free, .. } | Sheet::Plain { free, .. } => {
                        *free = Some(name);
                        Change::Stay.into()
                    }
                    _ => area.offer(&name),
                }
            }
            Found::File { name, is_folder } if const { any::<C>(&[Group::Saved, Group::LooksForCopies]) } => {
                if let Sheet::Folder(folder) | Sheet::Copies(folder) = &mut area.sheet {
                    folder.push(name.as_str(), is_folder);
                }
                Change::Stay.into()
            }
            Found::Sent(count) => {
                area.sent = count;
                if let Work::Repeat(_) = work { Change::Progress.into() } else { Change::Stay.into() }
            }
            Found::Barred(barred) => {
                area.why = Some(Why::Barred(barred));
                Change::Stay.into()
            }
            Found::NoModule => {
                area.why = Some(Why::NoModule);
                Change::Stay.into()
            }
            Found::NoRadio => {
                area.why = Some(Why::NoRadio);
                Change::Stay.into()
            }
            Found::BadModulation => {
                area.why = Some(Why::BadModulation);
                Change::Stay.into()
            }
            Found::NoModulation => {
                area.why = Some(Why::NoModulation);
                Change::Stay.into()
            }
            Found::Own(name) if const { any::<C>(&[Group::Options, Group::Record, Group::Repeater]) } => {
                area.own.add(name);
                Change::Moved.into()
            }
            Found::Fault(fault) => {
                area.why = Some(Why::Fault(fault));
                Change::Stay.into()
            }
            Found::Region(region) if const { any::<C>(&[Group::Radio, Group::ToLook]) } => {
                area.sheet = Sheet::Region { region, waits: [0; Region::BANDS] };
                Change::Moved.into()
            }
            Found::Waits(minutes) if const { any::<C>(&[Group::Radio, Group::ToLook]) } => {
                if let Sheet::Region { waits, .. } = &mut area.sheet {
                    *waits = minutes;
                }
                Change::Moved.into()
            }
            Found::Tables(tables) if const { any::<C>(&[Group::ToLook]) } => {
                area.tables = tables;
                Change::Stay.into()
            }
            Found::Known(known) => {
                if const { has::<C>(Group::ToTeach) } {
                    return area.found_known(work, known);
                }
                Change::Stay.into()
            }
            Found::Lists(lists) if const { any::<C>(&[Group::Lists, Group::Frequency, Group::ToList]) } => {
                area.sheet.set_lists(lists);
                Change::Moved.into()
            }
            Found::First(first) if const { any::<C>(&[Group::Recalls, Group::Lists, Group::Frequency]) } => {
                area.begins_with(first, around.options)
            }
            // Only the works of another part or of a command find these.
            Found::Seed(_)
            | Found::Near { .. }
            | Found::Frequency(_)
            | Found::NotKept
            | Found::IsDue(_)
            | Found::Rests
            | Found::GoesNext(_)
            | Found::Rolled(_)
            | Found::Joined { .. }
            | Found::File { .. }
            | Found::Waiting { .. }
            | Found::Repeats(_)
            | Found::Sky(_)
            | Found::HasModule(_)
            | Found::Made { .. }
            | Found::Named { .. }
            | Found::Full
            | Found::Louder { .. }
            | Found::Lost
            | Found::Names { .. }
            | Found::NameTaken(_)
            | Found::Own(_)
            | Found::Region(_)
            | Found::Waits(_)
            | Found::Tables(_)
            | Found::Lists(_)
            | Found::First(_)
            // Only a command asks for these.
            | Found::Pulses(_)
            | Found::Makers(_) => Change::Stay.into(),
        }
    }

    fn returned(&self, area: &mut Subghz, with: Returned<'_>, _: &mut Around<'_, '_, Options>) -> Step {
        area.on = C::NUMBER;
        match with {
            Returned::Answer(Answer::Path(path)) => {
                area.path = path.clone();
                area.opened_of = None;
                area.list_again();
                Change::Returned.into()
            }
            Returned::Answer(Answer::Deleted | Answer::Trashed(_)) => {
                area.opened_of = None;
                area.list_again();
                area.leave_thing()
            }
            Returned::Left | Returned::Answer(_) => {
                // Only a key begins these, so nobody does them any more.
                match area.screen() {
                    // It may be done or not, so the names are looked at again. What was typed stays.
                    Screen::Saving(_) => area.look_for_names_again(),
                    Screen::Changing(_) => area.is_old = true,
                    Screen::ChangingLists(_) => area.sheet = Sheet::Nothing,
                    _ => return Change::Returned.into(),
                }
                area.leave()
            }
            Returned::NotOpened(code) => area.fail(Problem::other(code)),
        }
    }

    fn fold(&self, area: &Subghz) -> Option<Spot> {
        let spot = Spot::new("subghz");
        // What was heard is nowhere else.
        let has_heard = area.rows.count(Of::Air) + area.rows.count(Of::Recording) > 0;
        if has_heard || area.has_record() {
            return None;
        }
        match area.way.back().last()? {
            Place { screen: Screen::Signals, row, .. } => Some(spot.on_row((*row).into())),
            Place { screen: Screen::Gate | Screen::Details(About::File), .. } => Some(spot.about(area.path.clone())),
            _ => None,
        }
    }

    fn is_unsaved(&self, area: &Subghz) -> bool {
        let is_typing = matches!(area.screen(), Screen::TypeName(_) | Screen::TypeCounter | Screen::TypeNumber(_));
        let has_draft = area.way.back().any(|place| matches!(place.screen, Screen::Record | Screen::Recorded));
        // What a program listened for, it has.
        let is_asked = matches!(area.screen(), Screen::Asked(_) | Screen::Done(_));
        let is_lesson = area.screen().group() == Group::Lesson && area.rows.count(Of::Beside) > 0;
        // The next time goes on with what the card has.
        let is_kept = area.log == Log::Kept && !area.is_due;
        let has_heard = !is_kept && !is_asked && area.rows.iter(Of::Air).any(Row::can_be_saved);
        is_typing || has_draft || is_lesson || has_heard
    }

    fn found<'a>(&self, area: &'a Subghz) -> JobFound<'a> {
        match area.screen() {
            _ if !const { any::<C>(ASKED) } => area.answer_of_failed(),
            // Nothing is there yet.
            Screen::Asked(Asked::Create { .. } | Asked::Encrypt { .. }) => area.answer_of_failed(),
            Screen::Asked(asked) | Screen::Done(asked) => area.answer::<C>(asked),
            _ => area.answer_of_failed(),
        }
    }
}
