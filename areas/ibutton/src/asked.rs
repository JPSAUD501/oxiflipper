// SPDX-License-Identifier: GPL-3.0-only

//! What a program asks for, and what it gets.

use oxiflipper_design::{Line, Text};
use oxiflipper_ibutton::{Key, Protocol, Rom};
use oxiflipper_protocol::oxi::{
    IbuttonKindsResult, IbuttonKindsResultKind, IbuttonSearchResult, JobFound, Operation, ProblemCode, Request,
    TagContentsResult, TagCopyPart, TagCopyResult, TagCopyResultEnd, TagFactsResult, TagReadResult, TagReadTechnology,
    TagUseResult,
};
use oxiflipper_ui::Area as _;

use crate::{
    Began, By, Edit, End, Filling, Ibutton, Keep, LINE, New, Piece, Screen, Subject, Then, WINDOW, Which,
    subject::{DRAFT, kind_of, make, rom_of},
    words::{blank_name, digits, memory_of},
};

/// The keys that were on the pins at once, in the order in which they were found.
pub(crate) struct Devices {
    roms: [[u8; 8]; Self::MOST],
    count: usize,
    /// One bit for each.
    here: u16,
}

impl Devices {
    const MOST: usize = 16;
    pub(crate) const NONE: Self = Self { roms: [[0; 8]; Self::MOST], count: 0, here: 0 };

    pub(crate) const fn count(&self) -> usize {
        self.count
    }

    /// The number of this one, and whether it is there now.
    pub(crate) fn get(&self, at: usize) -> Option<(Rom, bool)> {
        self.roms[..self.count].get(at).map(|rom| (Rom(*rom), self.here >> at & 1 == 1))
    }

    /// Where this key is in the list.
    pub(crate) fn chosen(&self, key: Option<Key>) -> usize {
        let Some(Key::Dallas(key)) = key else { return 0 };
        self.place(key.rom).unwrap_or(0)
    }

    fn place(&self, rom: Rom) -> Option<usize> {
        self.roms[..self.count].iter().position(|other| *other == rom.0)
    }

    pub(crate) fn see(&mut self, rom: Rom, is_there: bool) {
        let at = self.place(rom).unwrap_or(self.count);
        // More than that have no room on the pins either.
        let Some(place) = self.roms.get_mut(at) else { return };
        *place = rom.0;
        self.count = self.count.max(at + 1);
        self.here = self.here & !(1 << at) | u16::from(is_there) << at;
    }

    pub(crate) const fn nobody_is_there(&mut self) {
        self.here = 0;
    }

    fn wrong(&self) -> u32 {
        let roms = self.roms[..self.count].iter().enumerate();
        roms.fold(0, |all, (at, rom)| all | u32::from(!Rom(*rom).is_right()) << at)
    }
}

/// What became of the key that is written, or was last.
#[derive(Clone, Copy)]
pub(crate) struct Copied {
    /// The one that was named. Any other stays as it is.
    pub(crate) over: Option<Rom>,
    /// What it said before.
    pub(crate) had: Option<Rom>,
    pub(crate) end: Option<End>,
    /// Bytes of its memory.
    pub(crate) written: u32,
    pub(crate) total: u32,
}

impl Copied {
    pub(crate) const fn over(over: Option<Rom>) -> Self {
        Self { over, had: None, end: None, written: 0, total: 0 }
    }
}

/// All kinds of keys, as a program gets them.
static KINDS: [IbuttonKindsResultKind<'static>; Protocol::ALL.len()] = {
    let nothing = IbuttonKindsResultKind { name: "", family: 0, number: 0, memory: 0, can_be_copied: false };
    let mut kinds = [nothing; Protocol::ALL.len()];
    let mut at = 0;
    while at < kinds.len() {
        let kind = Protocol::ALL[at];
        let family = match kind {
            Protocol::Dallas(model) => model.family(),
            Protocol::Cyfral | Protocol::Metakom => None,
        };
        kinds[at] = IbuttonKindsResultKind {
            name: kind.name(),
            family: match family {
                Some(family) => family as u32,
                None => 0,
            },
            number: kind.size() as u32,
            memory: memory_of(kind) as u32,
            can_be_copied: matches!(kind, Protocol::Dallas(_)),
        };
        at += 1;
    }
    kinds
};

/// The key that a program says, by its kind and its number.
fn said(kind: &str, number: &[u8], as_typed: bool) -> Result<Key, ProblemCode> {
    let kind = kind_of(kind, number).ok_or(ProblemCode::Unsupported)?;
    make(kind, number, as_typed).ok_or(ProblemCode::Invalid)
}

/// The one that nobody saved is in a file of its own, and an empty path means that one.
fn path_or_draft(at: &str) -> Result<Line, ProblemCode> {
    if at.is_empty() { Ok(Line::of(DRAFT)) } else { path(at) }
}

fn path(path: &str) -> Result<Line, ProblemCode> {
    let path = Line::whole(path).ok_or(ProblemCode::TooLong)?;
    // What it is a file of says another area.
    if Ibutton::CARD.opens(path.as_str()) { Ok(path) } else { Err(ProblemCode::Unsupported) }
}

/// A saved key by its path, or one that is nowhere by what it is.
fn subject(at: &str, kind: &str, number: &[u8]) -> Result<Subject, ProblemCode> {
    match at {
        // Whoever sends it or writes it somewhere has what they said.
        "" => said(kind, number, true).map(|key| Subject::New(New::Bare(key))),
        _ => path(at).map(Subject::saved),
    }
}

impl Ibutton {
    pub(crate) fn asked(request: &Request<'_>) -> Result<Self, ProblemCode> {
        let of = |subject, screen| Self { subject: Some(subject), ..Self::new(Began::File, screen) };
        let area = match request {
            Request::TagRead(request) if request.technology == TagReadTechnology::Ibutton => {
                Self::new(Began::Read, Self::read(Which::Any))
            }
            Request::TagFacts(request) => {
                of(Subject::saved(path_or_draft(request.path)?), Screen::Opening { then: Then::Details })
            }
            Request::TagSave(request) => {
                let subject = match (request.kind, request.uid) {
                    ("", []) => Subject::saved(Line::of(DRAFT)),
                    (kind, number) => Subject::New(New::Bare(said(kind, number, request.as_typed)?)),
                };
                let by = By::Program { is_numbered: request.is_numbered };
                let keep = Keep::New { path: path(request.path)?, by };
                of(subject, Self::keeping(keep))
            }
            Request::TagEdit(request) => {
                let edit = match (request.uid, request.contents) {
                    ([], []) => return Err(ProblemCode::Invalid),
                    ([], contents) => {
                        Edit::Memory { at: request.from, piece: Piece::new(contents).ok_or(ProblemCode::Invalid)? }
                    }
                    (number, []) => {
                        let bytes = Piece::new(number).ok_or(ProblemCode::Invalid)?;
                        Edit::Number { bytes, as_typed: request.as_typed }
                    }
                    _ => return Err(ProblemCode::Invalid),
                };
                let subject = Subject::Saved { path: path(request.path)?, key: None, revision: request.revision };
                of(subject, Self::keeping(Keep::Edit { edit, line: None }))
            }
            Request::TagContents(request) => {
                let line = request.from as usize / LINE * LINE;
                let screen = Screen::Data { line, window: None, from: Some(request.from) };
                of(Subject::saved(path_or_draft(request.path)?), screen)
            }
            Request::TagUse(request) => {
                let screen = Screen::Using { seconds: request.seconds, is_all: true };
                of(subject(request.path, request.kind, request.uid)?, screen)
            }
            Request::TagCopy(request) => {
                let over = match request.over {
                    [] => None,
                    over => Some(rom_of(over).ok_or(ProblemCode::Invalid)?),
                };
                let subject = subject(request.path, request.kind, request.uid)?;
                let screen = match (request.part, subject.key()) {
                    (TagCopyPart::Number, Some(Key::Cyfral(_) | Key::Metakom(_))) => {
                        return Err(ProblemCode::Unsupported);
                    }
                    (TagCopyPart::Number, _) => Screen::Copying,
                    // Nobody said what is in it.
                    (TagCopyPart::Memory, Some(_)) => return Err(ProblemCode::Invalid),
                    (TagCopyPart::Memory, None) => Screen::Filling { done: 0, total: 0, is: Filling::Going },
                };
                Self { copied: Copied::over(over), ..of(subject, screen) }
            }
            Request::IbuttonKinds => Self::new(Began::Add, Screen::Types { selected: 0, is_asked: true }),
            Request::IbuttonSearch(request) => {
                Self::new(Began::Pins, Screen::Search { selected: 0, going: Some(Some(request.seconds)) })
            }
            _ => return Err(ProblemCode::Unsupported),
        };
        Ok(Self { asked: request.operation(), ..area })
    }

    /// What was read or typed here is in the file of the last one as soon as that is written.
    pub(crate) fn goes_on_with(&mut self, request: &Request<'_>) -> Option<Result<(), ProblemCode>> {
        let is_about_it = match request {
            Request::TagFacts(request) => request.path.is_empty(),
            Request::TagContents(request) => request.path.is_empty(),
            Request::TagSave(request) => request.kind.is_empty() && request.uid.is_empty(),
            _ => false,
        };
        let is_new = match &self.subject {
            Some(Subject::New(New::Read(_))) => true,
            Some(Subject::New(New::Bare(_))) => self.is_ours(),
            Some(subject) => subject.is_draft(),
            None => false,
        };
        if !is_about_it || !is_new {
            return None;
        }
        let is_typing = matches!(self.screen, Screen::Naming { .. } | Screen::Bytes { .. });
        let is_kept = self.is_kept == Some(true) || matches!(self.subject, Some(Subject::Saved { .. }));
        // Without its file it is only here, and stays.
        if is_typing || !is_kept {
            return Some(Err(ProblemCode::Busy));
        }
        Some(Self::asked(request).map(|area| *self = area))
    }

    pub(crate) fn gives(&self) -> JobFound<'_> {
        match self.asked {
            Some(Operation::TagRead) => self.key_ref().map_or(JobFound::Unknown, |key| {
                let memory = memory_of(key.protocol()) as u32;
                JobFound::TagRead(TagReadResult {
                    technology: TagReadTechnology::Ibutton,
                    kind: key.protocol().name(),
                    id: self.id.as_str(),
                    read: memory / PAGE,
                    total: memory / PAGE,
                    missing: &[],
                    is_wrong: !key.is_right(),
                    count: self.place.1.into(),
                })
            }),
            Some(Operation::TagFacts) => self.facts().map_or(JobFound::Unknown, JobFound::TagFacts),
            Some(Operation::TagSave) => self.facts().map_or(JobFound::Unknown, JobFound::TagSave),
            Some(Operation::TagEdit) => self.facts().map_or(JobFound::Unknown, JobFound::TagEdit),
            Some(Operation::TagContents) => {
                let Screen::Data { window: Some(window), .. } = &self.screen else { return JobFound::Unknown };
                let count = self.memory().saturating_sub(window.from).min(WINDOW);
                JobFound::TagContents(TagContentsResult {
                    from: window.from as u32,
                    contents: window.bytes.get(..count).unwrap_or_default(),
                    total: self.memory() as u32,
                    parts: "",
                    next: if window.from + count < self.memory() { (window.from + count) as u32 } else { 0 },
                })
            }
            Some(Operation::TagUse) => JobFound::TagUse(TagUseResult { asked: self.served }),
            Some(Operation::TagCopy) => {
                let Copied { had, end, written, total, .. } = &self.copied;
                let blank = if let Some(End::Copied(blank)) = end { blank_name(*blank) } else { "" };
                let had = had.as_ref().map_or(&[][..], |rom| &rom.0);
                let end = match end {
                    None => TagCopyResultEnd::None,
                    Some(End::Copied(_) | End::MemoryCopied) => TagCopyResultEnd::Copied,
                    Some(End::Same) => TagCopyResultEnd::Same,
                    Some(End::NoKey) => TagCopyResultEnd::NoCardThere,
                    Some(End::Other) => TagCopyResultEnd::OtherCard,
                    Some(End::OtherKind) => TagCopyResultEnd::OtherKind,
                    Some(End::NoChange) => TagCopyResultEnd::NoChange,
                };
                JobFound::TagCopy(TagCopyResult {
                    end,
                    had,
                    blank,
                    written: *written,
                    total: *total,
                    ..TagCopyResult::default()
                })
            }
            Some(Operation::IbuttonKinds) => JobFound::IbuttonKinds(IbuttonKindsResult { kinds: &KINDS }),
            Some(Operation::IbuttonSearch) => {
                let numbers = self.devices.roms[..self.devices.count].as_flattened();
                JobFound::IbuttonSearch(IbuttonSearchResult { numbers, wrong: self.devices.wrong() })
            }
            _ => JobFound::Unknown,
        }
    }

    fn key_ref(&self) -> Option<&Key> {
        match self.subject.as_ref()? {
            Subject::Saved { key, .. } => key.as_ref(),
            Subject::New(New::Read(key) | New::Bare(key)) => Some(key),
        }
    }

    fn facts(&self) -> Option<TagFactsResult<'_>> {
        let (Some(Subject::Saved { path, revision, .. }), Some(key)) = (&self.subject, self.key_ref()) else {
            return None;
        };
        let (check, right_check) = match key {
            Key::Dallas(key) => (key.rom.check().into(), key.rom.right_check().into()),
            Key::Cyfral(_) | Key::Metakom(_) => (0, 0),
        };
        Some(TagFactsResult {
            name: "",
            facts: "",
            next: 0,
            missing_lists: "",
            path: path.as_str(),
            technology: TagReadTechnology::Ibutton,
            kind: key.protocol().name(),
            maker: key.protocol().manufacturer(),
            uid: key.bytes(),
            is_wrong: !key.is_right(),
            check,
            right_check,
            memory: memory_of(key.protocol()) as u32,
            revision: *revision,
        })
    }
}

/// How the number of a key goes to a program that reads one.
pub(crate) fn id_of(key: &Key) -> Text<16> {
    Text::of(digits(key.bytes()).as_str())
}

/// The memory of a key is read in pages of this many bytes.
const PAGE: u32 = 32;
