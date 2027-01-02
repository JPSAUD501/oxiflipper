// SPDX-License-Identifier: GPL-3.0-only

//! What a program asks for, and what it gets.

use core::fmt::Write as _;

use oxiflipper_design::{Line, Scroll, Text};
use oxiflipper_protocol::oxi::{
    JobFound, NfcEditAnyPassword, NfcKindsResult, NfcKindsResultKind, NfcListenResult, NfcOpenMethod, NfcOpenResult,
    NfcOpenResultEnd, NfcScanResult, NfcScanResultEnd, NfcSend, NfcSendHow, NfcSendResult, NfcSendResultStop,
    Operation, PageResult, PageResultEnd, PageResultWhy, ProblemCode, Request, TagContentsResult, TagCopyPart,
    TagCopyResult, TagCopyResultEnd, TagCopyResultWhy, TagFactsResult, TagReadResult, TagReadResultMissing,
    TagReadResultMissingWhy, TagReadTechnology, TagUseResult,
};
use oxiflipper_tags::{Hearing, Reader};
use oxiflipper_ui::{Area as _, Language, Of, Stays};
use oxiflipper_ultralight::Outcome;

use crate::{
    Commands, Copied, DRAFT, Edit, Exchange, Facts, Hand, How, InHand, Kept, Kind, Method, New, Nfc, Opening, Paged,
    Risk, Secret, Source, Talked, There, Uid, Unlocked, Unread, Where, Window, Written,
    card::stem,
    job::line::WITHIN,
    part::{Cut, Group, has},
    screen::{Place, Screen, Undoing},
    view,
};

/// The operation, with what the screens do not keep of it.
#[derive(Stays)]
pub(crate) struct Asked {
    operation: Operation,
    /// The part that takes what programs ask for did that, and another one goes on with it.
    pub has_begun: bool,
    /// A card that is in no file, by what it is.
    pub new: Option<(New, Uid)>,
    /// The tag that a copy may go to. Any other stays as it is.
    pub over: Option<Uid>,
    /// The first byte, or the first fact, that is wanted. For a scan, how many seconds it may take.
    from: u32,
    /// It is about the last card that was read, and not about a file.
    is_of_hand: bool,
    /// What the card says of itself.
    pub told: Facts,
    /// Whether it was told what it only wanted to know.
    pub is_told: bool,
    /// How many places there are where it looked for them.
    pub total: u32,
    missing: [TagReadResultMissing; Unread::MOST],
    missing_count: usize,
    /// What a tag is opened with, and what a wrong one does to it.
    pub prepared: Option<(Secret, Risk)>,
    kind: Text<24>,
    /// In hexadecimal.
    id: Text<20>,
}

impl Asked {
    /// From where on the facts of the card are wanted, until they were told.
    pub fn wants_facts(&self) -> Option<u32> {
        (self.operation == Operation::TagFacts && !self.is_told).then_some(self.from)
    }

    /// For how many seconds to look for every way in which a card answers, when that is wanted.
    pub fn scans_for(&self) -> Option<u32> {
        (self.operation == Operation::NfcScan).then_some(self.from)
    }

    /// The card is what the program said itself, so it still has it.
    pub fn is_its_own(&self) -> bool {
        self.new.is_some()
    }
}

/// Those that can be made, as a program gets them.
static KINDS: [NfcKindsResultKind<'static>; New::ALL.len() - 1] = {
    let nothing = NfcKindsResultKind { name: "", number: 0, memory: 0, can_be_copied: false };
    let mut kinds = [nothing; New::ALL.len() - 1];
    let mut at = 0;
    // The last two are one kind, with a number of either length.
    while at < kinds.len() {
        let new = New::ALL[at];
        let (number, memory) = match new {
            New::Ultralight(model, _) => (7, model.pages() as u32 * 4),
            New::A { .. } => (0, 0),
        };
        kinds[at] = NfcKindsResultKind { name: new.label(), number, memory, can_be_copied: memory > 0 };
        at += 1;
    }
    kinds
};

/// A path of ours. Another area may know what to do with any other.
fn file(path: &str) -> Result<Line, ProblemCode> {
    let path = Line::whole(path).ok_or(ProblemCode::TooLong)?;
    if Nfc::CARD.opens(path.as_str()) { Ok(path) } else { Err(ProblemCode::Unsupported) }
}

/// The last one that was read is in the draft when it is not in hand.
fn file_or_draft(path: &str) -> Result<Line, ProblemCode> {
    if path.is_empty() { Ok(Line::of(DRAFT)) } else { file(path) }
}

fn new(kind: &str, number: &[u8]) -> Result<(New, Uid), ProblemCode> {
    let is_long = number.len() == 7;
    let is_it = |new: &New| match new {
        New::A { is_long: other } if *other != is_long => false,
        new => new.label().eq_ignore_ascii_case(kind),
    };
    let new = New::ALL.into_iter().find(is_it).ok_or(ProblemCode::Unsupported)?;
    let is_right = is_long || matches!(new, New::A { .. }) && number.len() == 4;
    if is_right { Ok((new, Uid::new(number))) } else { Err(ProblemCode::Invalid) }
}

/// The number of a tag, as long as one can be.
fn uid(number: &[u8]) -> Result<Uid, ProblemCode> {
    if matches!(number.len(), 4 | 7 | 8 | 10) { Ok(Uid::new(number)) } else { Err(ProblemCode::Invalid) }
}

/// Four bytes, or none.
fn password(bytes: &[u8]) -> Result<Option<[u8; 4]>, ProblemCode> {
    match bytes {
        [] => Ok(None),
        bytes => bytes.try_into().map(Some).map_err(|_| ProblemCode::Invalid),
    }
}

/// The only tag that it may be, when one is named.
fn over(number: &[u8]) -> Result<Option<Uid>, ProblemCode> {
    if number.is_empty() { Ok(None) } else { uid(number).map(Some) }
}

fn exchange(request: &NfcSend<'_>) -> Option<Exchange> {
    /// A frame holds this much, with the checksum after it.
    const FRAME: usize = 254;
    let how = match request.how {
        NfcSendHow::Commands => None,
        NfcSendHow::CommandsA => Some(How::BlocksA),
        NfcSendHow::CommandsB => Some(How::BlocksB),
        NfcSendHow::FramesA => Some(How::FramesA),
        NfcSendHow::FramesB => Some(How::FramesB),
        NfcSendHow::FramesV => Some(How::FramesV),
        NfcSendHow::FramesF => Some(How::FramesF),
    };
    let commands = Commands::new(request.commands)?;
    let is_whole = how.is_none_or(|how| how.checksum().is_none());
    let is_short = (0..commands.count).all(|at| commands.get(at.into()).is_some_and(|it| it.len() <= FRAME));
    let within = match request.wait_ms {
        0 => WITHIN,
        wait @ 1..=1000 => wait as u16,
        _ => return None,
    };
    (is_whole || is_short).then_some(Exchange { how, commands, within, has_checksum: !request.has_no_checksum })
}

/// A saved card by its path, or one that is nowhere by what it is.
fn subject(path: &str, kind: &str, number: &[u8]) -> Result<(Hand, Option<(New, Uid)>), ProblemCode> {
    match path {
        "" => Ok((Hand::Nothing, Some(new(kind, number)?))),
        path => Ok((Hand::File(file(path)?), None)),
    }
}

/// Whether it means the last card that was read, because it names none.
fn is_of_hand(request: &Request<'_>) -> bool {
    match request {
        Request::TagFacts(request) => request.path.is_empty(),
        Request::TagContents(request) => request.path.is_empty(),
        Request::TagSave(request) => request.kind.is_empty() && request.uid.is_empty(),
        _ => false,
    }
}

impl Nfc {
    /// Whether a program means the card in hand. One that somebody saved since then is still the last one that was read.
    pub(crate) fn is_about_hand(&self, request: &Request<'_>) -> bool {
        let is_known = self.asked.as_ref().is_some_and(|asked| asked.is_of_hand);
        let is_there = self.is_waiting() || is_known && !matches!(request, Request::TagSave(_));
        is_of_hand(request) && is_there && self.hand.card().is_some()
    }

    /// Whether a program asks once more to save the last card that was read.
    pub(crate) fn is_saved_already(&self, request: &Request<'_>) -> bool {
        let is_known = self.asked.as_ref().is_some_and(|asked| asked.is_of_hand);
        let is_saved = self.hand.card().is_some_and(|card| !card.is_unsaved());
        is_known && is_saved && is_of_hand(request) && matches!(request, Request::TagSave(_))
    }

    pub(crate) fn asked<C: Cut>(&mut self, request: &Request<'_>) -> Result<(), ProblemCode> {
        if const { !has::<C>(Group::Begins) } {
            return Err(ProblemCode::Unsupported);
        }
        let is_here = self.is_about_hand(request);
        if !is_here && self.is_saved_already(request) {
            return Err(ProblemCode::NotFound);
        }
        if is_here && self.is_typing() {
            return Err(ProblemCode::Busy);
        }
        let is_saved = self.hand.path().is_some();
        let hand = self.begin(request, is_here)?;
        if is_here {
            self.way.cut(Place::is_of_thing);
            self.way.push(if is_saved { Place::Ready } else { Place::Found(0) });
            self.learn();
        } else {
            self.hand = hand;
        }
        Ok(())
    }

    /// Keeps the screen and the question, and gives the card. The last card that was read is the one in hand, or else the
    /// one that is in the draft.
    fn begin(&mut self, request: &Request<'_>, is_here: bool) -> Result<Hand, ProblemCode> {
        let operation = request.operation_for::<Of<Self>>().ok_or(ProblemCode::Unsupported)?;
        let mut asked = Asked {
            operation,
            has_begun: false,
            new: None,
            over: None,
            from: 0,
            told: Facts::default(),
            is_told: false,
            is_of_hand: is_of_hand(request) || matches!(request, Request::TagRead(_)),
            total: 0,
            missing: [const { TagReadResultMissing { part: 0, why: TagReadResultMissingWhy::Unknown } }; _],
            missing_count: 0,
            prepared: None,
            kind: Text::default(),
            id: Text::default(),
        };
        let hand = self.start(request, is_here, &mut asked)?;
        self.asked = Some(asked);
        Ok(hand)
    }

    /// A screen is a kilobyte, so each goes straight to its place, and only once nothing can be wrong any more.
    #[inline(never)]
    fn start(&mut self, request: &Request<'_>, is_here: bool, asked: &mut Asked) -> Result<Hand, ProblemCode> {
        Ok(match request {
            Request::TagRead(request) if request.technology == TagReadTechnology::Nfc => {
                self.screen = Screen::Read { hearing: Hearing::Nothing, scanned: None };
                Hand::Nothing
            }
            Request::TagFacts(request) => {
                asked.from = request.from;
                if is_here {
                    self.screen = Screen::Details { scroll: Scroll::default() };
                    Hand::Nothing
                } else {
                    let path = file_or_draft(request.path)?;
                    self.screen = Screen::Opening;
                    Hand::File(path)
                }
            }
            Request::TagSave(request) => {
                let new = if asked.is_of_hand { None } else { Some(new(request.kind, request.uid)?) };
                asked.new = new;
                // The last one that was read, from before the area was closed.
                let hand = if asked.is_of_hand && !is_here { Hand::File(Line::of(DRAFT)) } else { Hand::Nothing };
                let path = file(request.path)?;
                self.screen = Screen::Storing { path, new, is_numbered: request.is_numbered };
                hand
            }
            Request::TagEdit(request) => {
                let edit = match (request.uid, request.contents) {
                    (number @ [_, ..], []) => Edit::Number(uid(number)?),
                    ([], contents @ [_, ..]) => Edit::memory(request.from, contents).ok_or(ProblemCode::Invalid)?,
                    _ => return Err(ProblemCode::Invalid),
                };
                let path = file(request.path)?;
                self.screen = Screen::Editing { edit, revision: request.revision };
                Hand::File(path)
            }
            Request::TagContents(request) => {
                asked.from = request.from;
                let hand = if is_here { Hand::Nothing } else { Hand::File(file_or_draft(request.path)?) };
                self.screen = Screen::Finding { part: Text::of(request.part), from: request.from };
                hand
            }
            Request::TagUse(request) => {
                let (hand, new) = subject(request.path, request.kind, request.uid)?;
                asked.new = new;
                let (reader, log) = (Reader::Unknown, view::no_log());
                let seconds = request.seconds;
                self.screen = Screen::Use { reader, wrote: false, log, shown: None, ends_after: 0, seconds };
                hand
            }
            // A tag gets what is in the memory, and keeps the number that its maker gave it.
            Request::TagCopy(request) if request.part == TagCopyPart::Memory => {
                let (hand, new) = subject(request.path, request.kind, request.uid)?;
                asked.new = new;
                asked.over = over(request.over)?;
                self.password = password(request.password)?;
                let to = There { uid: Uid::default(), fits: true };
                let place = Where::Here;
                self.screen =
                    Screen::Copying { to, place, done: 0, total: 0, over: None, prepares: false, is_asked: true };
                hand
            }
            Request::NfcUndo(request) => {
                let path = file(request.path)?;
                self.screen = Screen::Undoing(Undoing::Going(request.revision));
                Hand::File(path)
            }
            Request::NfcKinds => {
                self.screen = Screen::At(Place::Add(0));
                Hand::Nothing
            }
            Request::NfcEdit(request) => {
                let answers = match request.answers {
                    [] => None,
                    &[high, low, sak] => Some(([high, low], sak)),
                    _ => return Err(ProblemCode::Invalid),
                };
                let takes_any = match request.any_password {
                    NfcEditAnyPassword::Stays => None,
                    NfcEditAnyPassword::Yes => Some(true),
                    NfcEditAnyPassword::No => Some(false),
                };
                if answers.is_none() && takes_any.is_none() {
                    return Err(ProblemCode::Invalid);
                }
                let edit = Edit::Own { answers, takes_any };
                let path = file(request.path)?;
                self.screen = Screen::Editing { edit, revision: request.revision };
                Hand::File(path)
            }
            Request::NfcOpen(request) => {
                if request.method != NfcOpenMethod::Password && !request.password.is_empty() {
                    return Err(ProblemCode::Invalid);
                }
                let method = match request.method {
                    NfcOpenMethod::Amiibo => Method::Amiibo,
                    NfcOpenMethod::Xiaomi => Method::Xiaomi,
                    NfcOpenMethod::Toniebox => Method::Toniebox,
                    NfcOpenMethod::Password => Method::Typed(match request.password.try_into() {
                        Ok(key) => Secret::Key(key),
                        Err(_) => Secret::Password(password(request.password)?.ok_or(ProblemCode::Invalid)?),
                    }),
                };
                let hand = if request.path.is_empty() { Hand::Nothing } else { Hand::File(file(request.path)?) };
                let with = Opening::Asked { method, may_lock: request.may_lock };
                self.screen = Screen::Unlocking { with, is_here: false };
                hand
            }
            Request::NfcListen(request) => {
                let path = file(request.path)?;
                self.screen = Screen::Listening { says_nothing: false, seconds: request.seconds };
                Hand::File(path)
            }
            Request::NfcScan(request) => {
                asked.from = request.seconds;
                self.screen = Screen::Read { hearing: Hearing::Nothing, scanned: None };
                Hand::Nothing
            }
            Request::NfcSend(request) => {
                let exchange = exchange(request).ok_or(ProblemCode::Invalid)?;
                self.screen = Screen::Talking { exchange, over: None };
                Hand::Nothing
            }
            Request::PageRead(request) => {
                let page = u16::try_from(request.page).map_err(|_| ProblemCode::Invalid)?;
                self.screen = Screen::Page { page, write: None, over: None };
                Hand::Nothing
            }
            Request::PageWrite(request) => {
                let page = u16::try_from(request.page).map_err(|_| ProblemCode::Invalid)?;
                let write = Written {
                    bytes: password(request.contents)?.ok_or(ProblemCode::Invalid)?,
                    password: password(request.password)?,
                    for_good: request.for_good,
                    over: over(request.over)?,
                };
                self.screen = Screen::Page { page, write: Some(write), over: None };
                Hand::Nothing
            }
            _ => return Err(ProblemCode::Unsupported),
        })
    }

    /// The card that a work is about, for a work that has to find it first.
    pub(crate) fn source(&self) -> Source {
        match (self.asked.as_ref().and_then(|asked| asked.new), self.hand.path()) {
            (_, Some(path)) => Source::File(path.clone()),
            (Some((new, uid)), None) => Source::New(new, uid),
            (None, None) => Source::Hand,
        }
    }

    /// The file with the card in hand, which may be the draft.
    fn file(&self) -> Option<&str> {
        self.hand.path().map(Line::as_str).or((self.kept == Kept::There).then_some(DRAFT))
    }

    /// Keeps what the answer says of the card in hand in other words than the screens.
    pub(crate) fn learn(&mut self) {
        if let (Some(asked), Some(hand)) = (&mut self.asked, self.hand.card()) {
            (asked.kind, asked.id) = (hand.kind.name(Language::English), Text::default());
            for byte in hand.uid.bytes() {
                // It has room for the longest.
                let _ = write!(asked.id, "{byte:02X}");
            }
            let why = match hand.kind {
                _ if hand.was_stopped => TagReadResultMissingWhy::TagGone,
                _ if hand.has.is_locked => TagReadResultMissingWhy::NoKey,
                Kind::V => TagReadResultMissingWhy::Protected,
                _ => TagReadResultMissingWhy::Unknown,
            };
            asked.missing_count = 0;
            for (place, part) in asked.missing.iter_mut().zip(hand.unread.iter()) {
                *place = TagReadResultMissing { part: part.into(), why };
                asked.missing_count += 1;
            }
        }
    }

    pub(crate) fn gives<C: Cut>(&self) -> JobFound<'_> {
        let Some(asked) = &self.asked else { return JobFound::Unknown };
        self.gives_of::<C>(asked).unwrap_or(JobFound::Unknown)
    }

    fn gives_of<'a, C: Cut>(&'a self, asked: &'a Asked) -> Option<JobFound<'a>> {
        if matches!(self.screen, Screen::Failed { .. } | Screen::Broken { .. }) {
            return None;
        }
        let hand = self.hand.card();
        Some(match asked.operation {
            Operation::TagRead => {
                let hand = hand?;
                JobFound::TagRead(TagReadResult {
                    technology: TagReadTechnology::Nfc,
                    kind: asked.kind.as_str(),
                    id: asked.id.as_str(),
                    read: hand.read.into(),
                    total: hand.total.into(),
                    missing: &asked.missing[..asked.missing_count],
                    is_wrong: false,
                    count: 1,
                })
            }
            Operation::TagFacts => JobFound::TagFacts(facts(hand?, self.file(), asked)),
            Operation::TagSave => JobFound::TagSave(facts(hand?, Some(self.file()?), asked)),
            Operation::TagEdit => JobFound::TagEdit(facts(hand?, Some(self.file()?), asked)),
            Operation::NfcEdit => JobFound::NfcEdit(facts(hand?, Some(self.file()?), asked)),
            Operation::NfcUndo => JobFound::NfcUndo(facts(hand?, Some(self.file()?), asked)),
            Operation::TagContents if const { has::<C>(Group::Inside) } => {
                let window = match &self.screen {
                    Screen::Data { window: Some(window), .. } => window,
                    Screen::Contents(_) => {
                        return Some(JobFound::TagContents(TagContentsResult {
                            from: asked.from,
                            contents: &[],
                            total: asked.total,
                            parts: asked.told.facts.as_str(),
                            next: asked.told.next,
                        }));
                    }
                    _ => return None,
                };
                let from = asked.from as usize;
                // It ends before the first byte that nobody read, because a zero would say that it is one.
                let count = (from..).take_while(|at| window.get(*at).is_some()).count();
                let start = from.saturating_sub(window.from as usize).min(Window::ROOM - count);
                let end = (window.from + Window::ROOM as u32).min(window.total) as usize;
                let next = (from + count..end).find(|at| window.get(*at).is_some()).unwrap_or(end);
                JobFound::TagContents(TagContentsResult {
                    from: asked.from,
                    contents: window.bytes.get(start..start + count)?,
                    total: window.total,
                    parts: "",
                    next: if next < window.total as usize { next as u32 } else { 0 },
                })
            }
            // The chip answers who it is by itself. Only what a reader says after that is heard.
            Operation::TagUse => JobFound::TagUse(TagUseResult { is_crowded: false, asked: self.frames.min(1) }),
            Operation::TagCopy if const { has::<C>(Group::Copy) } => {
                let Screen::Copying { to, done, total, over, .. } = &self.screen else { return None };
                let memory = hand.map_or(0, |hand| hand.memory);
                let so_far = (u64::from(memory) * u64::from(*done) / u64::from((*total).max(1))) as u32;
                let (end, written) = match over {
                    None | Some(Copied::Cut(_)) => (TagCopyResultEnd::None, so_far),
                    Some(Copied::Done) => (TagCopyResultEnd::Copied, memory),
                    Some(Copied::Partly(pages)) => {
                        (TagCopyResultEnd::Copied, memory.saturating_sub(u32::from(*pages) * 4))
                    }
                    Some(Copied::Same) => (TagCopyResultEnd::Same, 0),
                    Some(Copied::Nobody) => (TagCopyResultEnd::NoCardThere, 0),
                    Some(Copied::Another) if asked.over.is_some_and(|over| over != to.uid) => {
                        (TagCopyResultEnd::OtherCard, 0)
                    }
                    Some(Copied::Another) => (TagCopyResultEnd::OtherKind, 0),
                    // The question about its place is on the device.
                    Some(Copied::Password | Copied::Locked | Copied::NotTaken | Copied::NoPlace) => {
                        (TagCopyResultEnd::NoChange, 0)
                    }
                };
                let why = match over {
                    Some(Copied::Password) => TagCopyResultWhy::Password,
                    Some(Copied::Locked | Copied::Partly(_)) => TagCopyResultWhy::Locked,
                    Some(Copied::NotTaken) => TagCopyResultWhy::NotTaken,
                    _ => TagCopyResultWhy::NotSaid,
                };
                JobFound::TagCopy(TagCopyResult {
                    end,
                    had: to.uid.bytes(),
                    blank: "",
                    written,
                    total: memory,
                    is_locked: false,
                    why,
                })
            }
            Operation::NfcKinds if const { has::<C>(Group::New) } => {
                JobFound::NfcKinds(NfcKindsResult { kinds: &KINDS })
            }
            Operation::NfcOpen if const { has::<C>(Group::Unlock) } => {
                let end = match &self.screen {
                    Screen::Unlocked(unlocked) => match unlocked {
                        Unlocked::All { .. } | Unlocked::Some { .. } | Unlocked::Shown(_) => NfcOpenResultEnd::Opened,
                        Unlocked::Already => NfcOpenResultEnd::Same,
                        Unlocked::Wrong => NfcOpenResultEnd::NoChange,
                        Unlocked::NoPassword => NfcOpenResultEnd::OtherKind,
                        Unlocked::Another => NfcOpenResultEnd::OtherCard,
                        Unlocked::Nobody => NfcOpenResultEnd::NoCardThere,
                        Unlocked::Risky => NfcOpenResultEnd::Risky,
                    },
                    _ => NfcOpenResultEnd::None,
                };
                JobFound::NfcOpen(NfcOpenResult {
                    end,
                    uid: hand.map_or(&[], |hand| hand.uid.bytes()),
                    read: hand.map_or(0, |hand| hand.read.into()),
                    total: hand.map_or(0, |hand| hand.total.into()),
                    password: asked.prepared.as_ref().map_or(&[], |(secret, _)| secret.bytes()),
                    tries: match asked.prepared {
                        Some((_, Risk::LocksAfter(tries))) => tries.into(),
                        _ => 0,
                    },
                })
            }
            Operation::NfcListen => JobFound::NfcListen(NfcListenResult {
                password: if let Method::Reader(password) = &self.method { password } else { &[] },
            }),
            Operation::NfcScan if const { has::<C>(Group::Program) } => JobFound::NfcScan(NfcScanResult {
                speaks: asked.told.facts.as_str(),
                end: match self.screen {
                    Screen::Speaks { .. } => NfcScanResultEnd::Answered,
                    Screen::NoTag => NfcScanResultEnd::NoCardThere,
                    _ => NfcScanResultEnd::None,
                },
            }),
            Operation::NfcSend if const { has::<C>(Group::Program) } => {
                let Screen::Talking { exchange, over: Some((uid, answers, talked)) } = &self.screen else {
                    return None;
                };
                JobFound::NfcSend(NfcSendResult {
                    stop: match talked {
                        Talked::All => NfcSendResultStop::None,
                        Talked::Nobody => NfcSendResultStop::NoCardThere,
                        Talked::OtherKind => NfcSendResultStop::OtherKind,
                        Talked::Silence => NfcSendResultStop::Silence,
                        Talked::Damaged => NfcSendResultStop::Damaged,
                        Talked::TooLong => NfcSendResultStop::TooLong,
                    },
                    uid: uid.bytes(),
                    answers: answers.text.as_str(),
                    answered: answers.count.into(),
                    total: exchange.commands.count.into(),
                })
            }
            Operation::PageRead if const { has::<C>(Group::Program) } => JobFound::PageRead(self.page()?),
            Operation::PageWrite if const { has::<C>(Group::Program) } => JobFound::PageWrite(self.page()?),
            _ => return None,
        })
    }

    fn page(&self) -> Option<PageResult<'_>> {
        use {PageResultEnd as End, PageResultWhy as Why};
        let Screen::Page { write, over: Some((uid, paged)), .. } = &self.screen else { return None };
        let (end, why, contents): (_, _, &[u8]) = match paged {
            Paged::Over(outcome) => match outcome {
                Outcome::Read(page) => (End::Done, Why::NotSaid, page),
                Outcome::Written(page) => (End::Done, Why::NotSaid, page.as_ref().map_or(&[], |page| page)),
                Outcome::Same => (End::Same, Why::NotSaid, write.as_ref().map_or(&[], |write| &write.bytes)),
                Outcome::NotTaken(page) => (End::NoChange, Why::NotTaken, page),
                Outcome::Password => (End::NoChange, Why::Password, &[]),
                Outcome::Locked => (End::NoChange, Why::Locked, &[]),
                Outcome::NoSuchPage => (End::NoChange, Why::NoSuchPage, &[]),
                Outcome::Hidden => (End::NoChange, Why::Hidden, &[]),
                Outcome::ForGood => (End::NoChange, Why::ForGood, &[]),
            },
            Paged::Another => (End::OtherCard, Why::NotSaid, &[]),
            Paged::OtherKind => (End::OtherKind, Why::NotSaid, &[]),
            Paged::Nobody => (End::NoCardThere, Why::NotSaid, &[]),
            Paged::Unclear => (End::None, Why::NotSaid, &[]),
        };
        Some(PageResult { end, why, uid: uid.bytes(), contents })
    }
}

/// Without a path it is a card that is in no file.
fn facts<'a>(hand: &'a InHand, path: Option<&'a str>, asked: &'a Asked) -> TagFactsResult<'a> {
    TagFactsResult {
        path: path.unwrap_or_default(),
        technology: TagReadTechnology::Nfc,
        kind: asked.kind.as_str(),
        maker: hand.maker().unwrap_or_default(),
        uid: hand.uid.bytes(),
        is_wrong: false,
        check: 0,
        right_check: 0,
        memory: hand.memory,
        revision: hand.revision,
        name: asked.told.name.as_str(),
        facts: asked.told.facts.as_str(),
        next: asked.told.next,
        missing_lists: asked.told.missing.as_str(),
    }
}

/// How a file is called on the screens.
pub(crate) fn name_of(path: &Line) -> Line {
    Line::of(stem(path.as_str()))
}
