// SPDX-License-Identifier: GPL-3.0-only

//! What a paired program asks for, and what it gets. A write, a send or a read with no screen of the person's own runs
//! on [`Screen::Running`], which shows that the device is acting; `ask` opens the area in the state that shows the one
//! operation, so `work` begins it at once, and `gives` reads the result off that state once the work is over.

use oxiflipper_design::{Line, Text};
use oxiflipper_protocol::oxi::{
    JobFound, Operation, ProblemCode, Request, RfidAnalyzeResult, RfidKindsResult, RfidRecordResult, RfidSendResult,
    RfidUnlockResult, TagCopyPart, TagCopyResult, TagCopyResultEnd, TagCopyResultWhy, TagFactsResult, TagReadResult,
    TagReadTechnology, TagReadWay, TagUseResult,
};
use oxiflipper_rfid::{Card as Badge, Demodulation, Protocol};
use oxiflipper_tags::Hearing;
use oxiflipper_ui::Area as _;

use crate::{
    Done, First, Hand, InHand, Listen, Raw, Recording, Rfid, Saved, Ways, What, Work, Written,
    card::{kinds_page, wrong},
    job::revision,
    screen::{Place, Screen, Then},
};

impl Rfid {
    /// Builds the area in the state that shows the one operation, so [`work`](oxiflipper_ui::Area::work) begins it.
    pub(crate) fn asked(request: &Request<'_>) -> Result<Self, ProblemCode> {
        let mut area = Self::for_request(request)?;
        area.asked = request.operation();
        Ok(area)
    }

    /// Goes on with the card that was read, which is in no file yet.
    pub(crate) fn goes_on_with(&mut self, request: &Request<'_>) -> Option<Result<(), ProblemCode>> {
        let is_read = matches!(self.asked, None | Some(Operation::TagRead | Operation::TagFacts | Operation::TagSave));
        let hand = self.hand.card().filter(|hand| hand.path.is_none() && is_read)?;
        let work = match request {
            Request::TagFacts(facts) if facts.path.is_empty() => Work::Tell,
            Request::TagSave(save) if save.kind.is_empty() && save.uid.is_empty() => {
                let name = match stem_of(save.path) {
                    Ok(name) => name,
                    Err(code) => return Some(Err(code)),
                };
                let by = Saved::Program { numbered: save.is_numbered };
                Work::Save { name, card: hand.card, password: hand.password, by }
            }
            _ => return None,
        };
        if matches!(
            self.screen,
            Screen::Naming { .. }
                | Screen::Password { .. }
                | Screen::Dial { .. }
                | Screen::Bytes { .. }
                | Screen::Numbers { .. }
        ) {
            return Some(Err(ProblemCode::Busy));
        }
        self.way.cut(Place::is_of_thing);
        self.way.push(Place::Found(0));
        (self.asked, self.screen) = (request.operation(), Screen::Running { work, done: false });
        Some(Ok(()))
    }

    fn for_request(request: &Request<'_>) -> Result<Self, ProblemCode> {
        match request {
            // Another technology, or whichever is there, is for another area to answer.
            Request::TagRead(read) if read.technology == TagReadTechnology::Rfid => {
                let listen = match read.way {
                    TagReadWay::AnyWay => Listen::Turns,
                    TagReadWay::Most => Listen::Only(Demodulation::Ask),
                    TagReadWay::Indala => Listen::Only(Demodulation::Psk),
                };
                Ok(Self { listen, ..Self::new(Hand::Nothing, Screen::Read { hearing: Hearing::Nothing }) })
            }
            Request::TagFacts(facts) => Ok(Self::opening(card_path(facts.path)?, Then::Open)),
            Request::TagUse(use_it) => {
                let (hand, what) = subject(use_it.path, use_it.kind, use_it.uid)?;
                let work = Work::Use { what, seconds: use_it.seconds.into() };
                Ok(Self { hand, ..Self::running(work) })
            }
            // It means the last one that was read, and none is here.
            Request::TagSave(save) if save.kind.is_empty() && save.uid.is_empty() => {
                stem_of(save.path)?;
                Err(ProblemCode::NotFound)
            }
            Request::TagSave(save) => {
                let card = card_of(save.kind, save.uid)?;
                if !save.as_typed && wrong(&card).is_some() {
                    return Err(ProblemCode::Invalid);
                }
                let name = stem_of(save.path)?;
                let by = Saved::Program { numbered: save.is_numbered };
                let work = Work::Save { name, card, password: None, by };
                Ok(Self { hand: Hand::Card(InHand::new(card)), ..Self::running(work) })
            }
            Request::TagEdit(edit) => {
                let path = card_path(edit.path)?;
                // The number is the card's bytes. The memory of a 125 kHz card is its number, so there is no other part.
                if !edit.contents.is_empty() || edit.uid.is_empty() {
                    return Err(ProblemCode::Invalid);
                }
                let number = Raw::new(edit.uid).ok_or(ProblemCode::Invalid)?;
                let work = Work::Edit { path: path.clone(), revision: edit.revision, number, as_typed: edit.as_typed };
                Ok(Self { hand: Hand::File(path), ..Self::running(work) })
            }
            Request::TagCopy(copy) => {
                // A 125 kHz card is its number, so there is no memory to copy on its own.
                if copy.part == TagCopyPart::Memory {
                    return Err(ProblemCode::Unsupported);
                }
                let (old, new) = (password_bytes(copy.password)?, password_bytes(copy.lock)?);
                let (hand, card, from) = match copy.path {
                    "" => {
                        let card = card_of(copy.kind, copy.uid)?;
                        (Hand::Card(InHand::new(card)), card, None)
                    }
                    path => {
                        let path = card_path(path)?;
                        (Hand::File(path.clone()), card_of("EM4100", &[0; 5])?, Some(path))
                    }
                };
                // The guard only works when the number is in the card's own kind; a saved one is read later.
                let there = match (copy.over, &from) {
                    ([], _) | (_, Some(_)) => None,
                    (over, None) => Some(Badge::new(card.protocol(), over).ok_or(ProblemCode::Invalid)?),
                };
                let path = from.clone();
                let work = Work::Copy { card, there, old, new, path, from };
                Ok(Self { hand, ..Self::running(work) })
            }
            Request::RfidUnlock(unlock) => {
                if unlock.passwords.len() % 4 != 0 {
                    return Err(ProblemCode::Invalid);
                }
                let first =
                    First::of(unlock.passwords.as_chunks::<4>().0.iter().map(|bytes| u32::from_be_bytes(*bytes)));
                // An unlocked T5577 reads as an EM4100, so the number it will say is read as one.
                let there = match unlock.over {
                    [] => None,
                    over => Some(Badge::new(Protocol::Em4100, over).ok_or(ProblemCode::Invalid)?),
                };
                let work = Work::Unlock { there, first, and_known: unlock.and_known };
                Ok(Self::running(work))
            }
            Request::RfidRecord(record) => {
                let stem = recording_stem(record.path)?;
                let ways = match record.way {
                    TagReadWay::AnyWay => Ways::Both,
                    TagReadWay::Most => Ways::One(crate::Half::First),
                    TagReadWay::Indala => Ways::One(crate::Half::Second),
                };
                let work = Work::Record { stem, seconds: record.seconds.into(), ways };
                Ok(Self::running(work))
            }
            Request::RfidSend(send) => {
                let (path, recording) = recording_file(send.path)?;
                let work = Work::Send { path, seconds: send.seconds.into() };
                Ok(Self { hand: Hand::Recording(recording), ..Self::running(work) })
            }
            Request::RfidAnalyze(analyze) => {
                let (_, recording) = recording_file(analyze.path)?;
                let work = Work::Analyze { recording: recording.clone() };
                Ok(Self { hand: Hand::Recording(recording), ..Self::running(work) })
            }
            Request::RfidKinds(kinds) => {
                let mut area = Self::new(Hand::Nothing, Screen::Kinds(kinds_page(kinds.from)));
                area.asked = Some(Operation::RfidKinds);
                Ok(area)
            }
            _ => Err(ProblemCode::Unsupported),
        }
    }

    /// The area on the screen that shows a write, a send or a read that a program asked for.
    fn running(work: Work) -> Self {
        Self::new(Hand::Nothing, Screen::Running { work, done: false })
    }

    /// What the last work gave, by the operation that was asked for.
    pub(crate) fn gives(&self) -> JobFound<'_> {
        match self.asked {
            Some(Operation::TagRead) => self.read_result().map_or(JobFound::Unknown, JobFound::TagRead),
            Some(Operation::TagFacts) => self.facts_result().map_or(JobFound::Unknown, JobFound::TagFacts),
            Some(Operation::TagSave) => self.saved_facts().map_or(JobFound::Unknown, JobFound::TagSave),
            Some(Operation::TagEdit) => self.facts_result().map_or(JobFound::Unknown, JobFound::TagEdit),
            Some(Operation::TagUse) => {
                let felt = if let Done::Used { felt } = self.done { felt } else { 0 };
                JobFound::TagUse(TagUseResult { asked: felt })
            }
            Some(Operation::TagCopy) => JobFound::TagCopy(self.copy_result()),
            Some(Operation::RfidUnlock) => JobFound::RfidUnlock(self.unlock_result()),
            Some(Operation::RfidRecord) => JobFound::RfidRecord(self.record_result()),
            Some(Operation::RfidSend) => {
                let (played, holes) =
                    if let Done::Sent { played, holes } = self.done { (played, holes) } else { (0, 0) };
                JobFound::RfidSend(RfidSendResult { played, holes })
            }
            Some(Operation::RfidAnalyze) => JobFound::RfidAnalyze(self.analyze_result()),
            Some(Operation::RfidKinds) => match &self.screen {
                Screen::Kinds(page) => JobFound::RfidKinds(RfidKindsResult {
                    from: page.from,
                    kinds: page.kinds(),
                    total: page.total,
                    numbers: page.numbers(),
                }),
                _ => JobFound::Unknown,
            },
            _ => JobFound::Unknown,
        }
    }

    fn read_result(&self) -> Option<TagReadResult<'_>> {
        let card = &self.hand.card()?.card;
        Some(TagReadResult {
            technology: TagReadTechnology::Rfid,
            kind: card.protocol().name(),
            id: self.id.as_str(),
            read: 1,
            total: 1,
            missing: &[],
            is_wrong: wrong(card).is_some(),
            count: 1,
        })
    }

    /// The facts of a saved card, only once it is truly saved, so a save that was refused gives nothing.
    fn saved_facts(&self) -> Option<TagFactsResult<'_>> {
        self.hand.card().filter(|hand| hand.path.is_some())?;
        self.facts_result()
    }

    fn facts_result(&self) -> Option<TagFactsResult<'_>> {
        let hand = self.hand.card()?;
        let card = &hand.card;
        let (check, right_check) = match card.checks().checksum {
            Some(sum) => (u32::from(sum.found), u32::from(sum.right)),
            None => (0, 0),
        };
        Some(TagFactsResult {
            path: hand.path.as_ref().map_or("", Line::as_str),
            technology: TagReadTechnology::Rfid,
            kind: card.protocol().name(),
            maker: card.protocol().manufacturer().unwrap_or(""),
            uid: card.data(),
            is_wrong: wrong(card).is_some(),
            check,
            right_check,
            memory: 0,
            revision: revision(card),
            ..TagFactsResult::default()
        })
    }

    fn copy_result(&self) -> TagCopyResult<'_> {
        let written = if let Done::Written(w) = &self.done { Some(w) } else { None };
        let end = written.map_or(TagCopyResultEnd::None, |w| w.end);
        let had = written.and_then(|w| w.had.as_ref()).map_or(&[][..], Badge::data);
        let total = match &self.screen {
            Screen::Running { work: Work::Copy { card, .. }, .. } => card.data().len() as u32,
            _ => had.len() as u32,
        };
        let is_full = matches!(end, TagCopyResultEnd::Copied | TagCopyResultEnd::Same);
        TagCopyResult {
            end,
            had,
            blank: written.map_or("", |w| w.blank),
            written: if is_full { total } else { 0 },
            total,
            is_locked: written.is_some_and(|w| w.password.is_some()),
            why: written.map_or(TagCopyResultWhy::NotSaid, |w| w.why),
        }
    }

    fn unlock_result(&self) -> RfidUnlockResult<'_> {
        let written = if let Done::Written(w) = self.done { w } else { Written::default() };
        RfidUnlockResult {
            end: written.end,
            password: self.opened.as_ref().map_or(&[][..], <[u8; 4]>::as_slice),
            kept_number: written.kept_number,
            skipped: written.skipped,
        }
    }

    fn record_result(&self) -> RfidRecordResult<'_> {
        let pulses = if let Done::Recorded { pulses } = self.done { pulses } else { 0 };
        let path = self.hand.recording().map_or("", |recording| recording.path.as_str());
        RfidRecordResult { path, pulses }
    }

    fn analyze_result(&self) -> RfidAnalyzeResult<'_> {
        let looked = if let Done::Looked(looked) = &self.done { Some(looked) } else { None };
        let card = looked.and_then(|looked| looked.card.as_ref());
        RfidAnalyzeResult {
            frequency: looked.map_or(0, |looked| looked.frequency),
            duty: looked.map_or(0, |looked| looked.duty),
            warnings: looked.map_or(0, |looked| looked.warnings),
            high_sum: looked.map_or(0, |looked| looked.high_sum),
            period_sum: looked.map_or(0, |looked| looked.period_sum),
            kind: card.map_or("", |card| card.protocol().name()),
            number: card.map_or(&[][..], Badge::data),
            at: looked.map_or(0, |looked| looked.at),
            waves: looked.map_or(0, |looked| looked.waves),
            is_cut: looked.is_some_and(|looked| looked.is_cut),
        }
    }

    /// Keeps the number of a card that was read, so an agent that asked `tag.read` gets its id.
    pub(crate) fn remember_id(&mut self, card: &Badge) {
        self.id = hex(card.data());
    }
}

/// Four bytes make a password, nothing makes none, and anything else is wrong. Zero is a password like any other.
fn password_bytes(bytes: &[u8]) -> Result<Option<u32>, ProblemCode> {
    match bytes {
        [] => Ok(None),
        [a, b, c, d] => Ok(Some(u32::from_be_bytes([*a, *b, *c, *d]))),
        _ => Err(ProblemCode::Invalid),
    }
}

/// The card of a kind and its bytes, or why it is not one.
fn card_of(kind: &str, number: &[u8]) -> Result<Badge, ProblemCode> {
    let protocol = Protocol::named(kind).ok_or(ProblemCode::Unsupported)?;
    Badge::new(protocol, number).ok_or(ProblemCode::Invalid)
}

/// What the device is to be for a reader: a saved file, or a card that was said by its kind and bytes.
fn subject(path: &str, kind: &str, number: &[u8]) -> Result<(Hand, What), ProblemCode> {
    if path.is_empty() {
        let card = card_of(kind, number)?;
        return Ok((Hand::Card(InHand::new(card)), What::Card(card)));
    }
    let path = card_path(path)?;
    Ok((Hand::File(path.clone()), What::File(path)))
}

/// A path that this area opens. A file of another area is UNSUPPORTED, so the shell asks the next area; only a path that
/// is of this area and wrong is INVALID.
fn card_path(path: &str) -> Result<Line, ProblemCode> {
    if !Rfid::CARD.opens(path) {
        return Err(ProblemCode::Unsupported);
    }
    Line::whole(path).ok_or(ProblemCode::TooLong)
}

/// Where a program saves a card, without the ending.
fn stem_of(path: &str) -> Result<Line, ProblemCode> {
    let stem = path.strip_suffix(".rfid").ok_or(ProblemCode::Unsupported)?;
    if !stem.starts_with("/ext/") {
        return Err(ProblemCode::Invalid);
    }
    Line::whole(path).ok_or(ProblemCode::TooLong)?;
    Ok(Line::of(stem))
}

/// The stem of a recording that a program names, with its folder, or none for a new "Record N". A file of another area
/// is UNSUPPORTED.
fn recording_stem(path: &str) -> Result<Option<Line>, ProblemCode> {
    if path.is_empty() {
        return Ok(None);
    }
    let recording = recording_file(path)?.1;
    Ok(Some(recording.path))
}

/// The file a program names and the recording of its half, which is the one that is there. A path that is not a
/// recording of this area is UNSUPPORTED.
fn recording_file(path: &str) -> Result<(Line, Recording), ProblemCode> {
    if !crate::Half::ALL.iter().any(|half| path.ends_with(half.end())) {
        return Err(ProblemCode::Unsupported);
    }
    let file = Line::whole(path).ok_or(ProblemCode::TooLong)?;
    let mut recording = Recording::of(path).ok_or(ProblemCode::TooLong)?;
    for (index, half) in crate::Half::ALL.into_iter().enumerate() {
        recording.has[index] = path.ends_with(half.end());
    }
    Ok((file, recording))
}

/// "04A1B2C3" of some bytes.
fn hex(bytes: &[u8]) -> Text<24> {
    use core::fmt::Write as _;
    let mut text = Text::default();
    for byte in bytes {
        let _ = write!(text, "{byte:02X}");
    }
    text
}
