// SPDX-License-Identifier: GPL-3.0-only

//! What a program asks for, and what it gets.

use core::fmt::Write as _;

use oxiflipper_design::{Line, Scroll, Text};
use oxiflipper_protocol::oxi::{
    JobFound, NfcKindsResult, NfcKindsResultKind, Operation, ProblemCode, Request, TagContentsResult, TagCopyPart,
    TagCopyResult, TagCopyResultEnd, TagFactsResult, TagReadResult, TagReadTechnology, TagUseResult,
};
use oxiflipper_tags::{Hearing, Reader};
use oxiflipper_ui::{Area as _, Language};

use crate::{
    Copied, Data, Edit, Facts, Hand, InHand, New, Nfc, Source, Style, There, Uid, Where, Window,
    card::stem,
    screen::{Place, Screen, Undoing},
    view,
};

/// The operation, with what the screens do not keep of it.
pub(crate) struct Asked {
    operation: Operation,
    /// A card that is in no file, by what it is.
    pub new: Option<(New, Uid)>,
    /// The tag that a copy may go to. Any other stays as it is.
    pub over: Option<Uid>,
    /// The first byte, or the first fact, that is wanted.
    from: u32,
    /// What the card says of itself.
    pub told: Facts,
    /// Whether it was told what it only wanted to know.
    pub is_told: bool,
    kind: Text<24>,
    /// In hexadecimal.
    id: Text<20>,
}

impl Asked {
    pub fn is_list(&self) -> bool {
        self.operation == Operation::NfcKinds
    }

    /// From where on the facts of the card are wanted, when they are.
    pub fn facts_from(&self) -> Option<u32> {
        (self.operation == Operation::TagFacts).then_some(self.from)
    }

    /// The card is what the program said itself, so it still has it.
    pub fn is_its_own(&self) -> bool {
        self.new.is_some() || self.operation == Operation::TagSave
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

/// A saved card by its path, or one that is nowhere by what it is.
fn subject(path: &str, kind: &str, number: &[u8]) -> Result<(Hand, Option<(New, Uid)>), ProblemCode> {
    match path {
        "" => Ok((Hand::Nothing, Some(new(kind, number)?))),
        path => Ok((Hand::File(file(path)?), None)),
    }
}

impl Nfc {
    pub(crate) fn asked(request: &Request<'_>, style: Style) -> Result<Self, ProblemCode> {
        let operation = request.operation().ok_or(ProblemCode::Unsupported)?;
        let mut asked = Asked {
            operation,
            new: None,
            over: None,
            from: 0,
            told: Facts::default(),
            is_told: false,
            kind: Text::default(),
            id: Text::default(),
        };
        let (hand, screen) = match request {
            Request::TagRead(request) if request.technology == TagReadTechnology::Nfc => {
                (Hand::Nothing, Screen::Read { hearing: Hearing::Nothing })
            }
            Request::TagFacts(request) => {
                asked.from = request.from;
                (Hand::File(file(request.path)?), Screen::Opening)
            }
            Request::TagSave(request) => {
                let (new, uid) = new(request.kind, request.uid)?;
                let is_numbered = request.is_numbered;
                (Hand::Nothing, Screen::Storing { path: file(request.path)?, new, uid, is_numbered })
            }
            Request::TagEdit(request) => {
                let edit = match (request.uid, request.contents) {
                    (number @ [_, ..], []) => Edit::Number(uid(number)?),
                    ([], contents @ [_, ..]) => Edit::memory(request.from, contents).ok_or(ProblemCode::Invalid)?,
                    _ => return Err(ProblemCode::Invalid),
                };
                (Hand::File(file(request.path)?), Screen::Editing { edit, revision: request.revision })
            }
            Request::TagContents(request) => {
                asked.from = request.from;
                let scroll = Scroll::at(request.from as usize);
                let screen = Screen::Data { data: Data::Whole, window: None, scroll, is_text: false };
                (Hand::File(file(request.path)?), screen)
            }
            Request::TagUse(request) => {
                let (hand, new) = subject(request.path, request.kind, request.uid)?;
                asked.new = new;
                let (reader, log) = (Reader::Unknown, view::no_log());
                let seconds = request.seconds;
                (hand, Screen::Use { reader, wrote: false, log, shown: None, ends_after: 0, seconds })
            }
            // A tag gets what is in the memory, and keeps the number that its maker gave it.
            Request::TagCopy(request) if request.part == TagCopyPart::Memory => {
                let (hand, new) = subject(request.path, request.kind, request.uid)?;
                asked.new = new;
                asked.over = if request.over.is_empty() { None } else { Some(uid(request.over)?) };
                let to = There { uid: Uid::default(), fits: true };
                let place = Where::Here;
                (hand, Screen::Copying { to, place, done: 0, total: 0, over: None, is_asked: true })
            }
            Request::NfcUndo(request) => {
                (Hand::File(file(request.path)?), Screen::Undoing(Undoing::Going(request.revision)))
            }
            Request::NfcKinds => (Hand::Nothing, Screen::At(Place::Add(0))),
            _ => return Err(ProblemCode::Unsupported),
        };
        Ok(Self { asked: Some(asked), ..Self::new(hand, screen, style) })
    }

    /// The card that a work is about, for a work that has to find it first.
    pub(crate) fn source(&self) -> Source {
        match (self.asked.as_ref().and_then(|asked| asked.new), self.hand.path()) {
            (_, Some(path)) => Source::File(path.clone()),
            (Some((new, uid)), None) => Source::New(new, uid),
            (None, None) => Source::Hand,
        }
    }

    /// Keeps what the answer says of the card in hand in other words than the screens.
    pub(crate) fn learn(&mut self) {
        if let (Some(asked), Some(hand)) = (&mut self.asked, self.hand.card()) {
            (asked.kind, asked.id) = (hand.kind.name(Language::English), Text::default());
            for byte in hand.uid.bytes() {
                // It has room for the longest.
                let _ = write!(asked.id, "{byte:02X}");
            }
        }
    }

    pub(crate) fn gives(&self) -> JobFound<'_> {
        let Some(asked) = &self.asked else { return JobFound::Unknown };
        self.gives_of(asked).unwrap_or(JobFound::Unknown)
    }

    fn gives_of<'a>(&'a self, asked: &'a Asked) -> Option<JobFound<'a>> {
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
                    missing: &[],
                    is_wrong: false,
                    count: 1,
                })
            }
            Operation::TagFacts => JobFound::TagFacts(facts(hand?, asked)?),
            Operation::TagSave => JobFound::TagSave(facts(hand?, asked)?),
            Operation::TagEdit => JobFound::TagEdit(facts(hand?, asked)?),
            Operation::NfcUndo => JobFound::NfcUndo(facts(hand?, asked)?),
            Operation::TagContents => {
                let Screen::Data { window: Some(window), .. } = &self.screen else { return None };
                let from = asked.from as usize;
                // It ends before the first byte that nobody read, because a zero would say that it is one.
                let count = (from..).take_while(|at| window.get(*at).is_some()).count();
                let start = from.saturating_sub(window.from as usize).min(Window::ROOM - count);
                JobFound::TagContents(TagContentsResult {
                    from: asked.from,
                    contents: window.bytes.get(start..start + count)?,
                    total: window.total,
                })
            }
            // The chip answers who it is by itself. Only what a reader says after that is heard.
            Operation::TagUse => JobFound::TagUse(TagUseResult { asked: self.frames.min(1) }),
            Operation::TagCopy => {
                let Screen::Copying { to, done, total, over, .. } = &self.screen else { return None };
                let memory = hand.map_or(0, |hand| hand.memory);
                let so_far = (u64::from(memory) * u64::from(*done) / u64::from((*total).max(1))) as u32;
                let (end, written) = match over {
                    None => (TagCopyResultEnd::None, so_far),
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
                    Some(Copied::Password | Copied::Locked | Copied::NotTaken) => (TagCopyResultEnd::NoChange, 0),
                };
                JobFound::TagCopy(TagCopyResult { end, had: to.uid.bytes(), blank: "", written, total: memory })
            }
            Operation::NfcKinds => JobFound::NfcKinds(NfcKindsResult { kinds: &KINDS }),
            _ => return None,
        })
    }
}

/// None for a card that is in no file.
fn facts<'a>(hand: &'a InHand, asked: &'a Asked) -> Option<TagFactsResult<'a>> {
    Some(TagFactsResult {
        path: hand.path.as_ref()?.as_str(),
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
    })
}

/// How a file is called on the screens.
pub(crate) fn name_of(path: &Line) -> Line {
    Line::of(stem(path.as_str()))
}
