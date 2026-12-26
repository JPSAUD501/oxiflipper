// SPDX-License-Identifier: GPL-3.0-only

//! What a paired program asks of this part, and what it gets: a copy, an unlock, a recording, and the table of kinds.

use oxiflipper_design::Line;
use oxiflipper_protocol::oxi::{
    JobFound, Operation, ProblemCode, Request, RfidAnalyzeResult, RfidRecordResult, RfidSendResult, RfidUnlockResult,
    TagCopyPart, TagCopyResult, TagCopyResultEnd, TagReadWay,
};
use oxiflipper_rfid::{Card as Badge, Protocol};
use oxiflipper_tags::Chip;

use crate::{
    Done, First, Half, InHand, Recording, Rfid, Ways, Work, Written,
    asked::{card_of, card_path},
    kinds,
    screen::{Hand, Screen},
};

/// Builds the area in the state that shows the one operation, as [`Rfid::asked`] does.
pub(super) fn asked(request: &Request<'_>) -> Result<Rfid, ProblemCode> {
    Ok(Rfid { asked: request.operation(), ..for_request(request)? })
}

fn for_request(request: &Request<'_>) -> Result<Rfid, ProblemCode> {
    match request {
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
            Ok(Rfid { hand, ..Rfid::running(work) })
        }
        Request::RfidUnlock(unlock) => {
            if unlock.passwords.len() % 4 != 0 {
                return Err(ProblemCode::Invalid);
            }
            let first = First::of(unlock.passwords.as_chunks::<4>().0.iter().map(|bytes| u32::from_be_bytes(*bytes)));
            // An unlocked T5577 reads as an EM4100, so the number it will say is read as one.
            let there = match unlock.over {
                [] => None,
                over => Some(Badge::new(Protocol::Em4100, over).ok_or(ProblemCode::Invalid)?),
            };
            let work = Work::Unlock { there, first, and_known: unlock.and_known };
            Ok(Rfid::running(work))
        }
        Request::RfidRecord(record) => {
            let stem = recording_stem(record.path)?;
            let ways = match record.way {
                TagReadWay::AnyWay => Ways::Both,
                TagReadWay::Most => Ways::One(Half::First),
                TagReadWay::Indala => Ways::One(Half::Second),
            };
            let work = Work::Record { stem, seconds: record.seconds.into(), ways };
            Ok(Rfid::running(work))
        }
        Request::RfidSend(send) => {
            let (path, recording) = recording_file(send.path)?;
            let work = Work::Send { path, seconds: send.seconds.into() };
            Ok(Rfid { hand: Hand::Recording(recording), ..Rfid::running(work) })
        }
        Request::RfidAnalyze(analyze) => {
            let (_, recording) = recording_file(analyze.path)?;
            let work = Work::Analyze { recording: recording.clone() };
            Ok(Rfid { hand: Hand::Recording(recording), ..Rfid::running(work) })
        }
        Request::RfidKinds(kinds) => Ok(Rfid::new(Hand::Nothing, Screen::Kinds { from: kinds.from, is_over: false })),
        _ => Err(ProblemCode::Unsupported),
    }
}

impl Rfid {
    pub(super) fn gives_writing(&self) -> JobFound<'_> {
        match self.asked {
            Some(Operation::TagCopy) => JobFound::TagCopy(self.copy_result()),
            Some(Operation::RfidUnlock) => JobFound::RfidUnlock(self.unlock_result()),
            Some(Operation::RfidRecord) => JobFound::RfidRecord(self.record_result()),
            Some(Operation::RfidSend) => {
                let (played, holes) =
                    if let Done::Sent { played, holes } = self.done { (played, holes) } else { (0, 0) };
                JobFound::RfidSend(RfidSendResult { played, holes })
            }
            Some(Operation::RfidAnalyze) => JobFound::RfidAnalyze(self.analyze_result()),
            Some(Operation::RfidKinds) => match self.screen {
                Screen::Kinds { from, .. } => JobFound::RfidKinds(kinds::page(from)),
                _ => JobFound::Unknown,
            },
            _ => JobFound::Unknown,
        }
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
            blank: written.and_then(|w| w.blank).map_or("", Chip::name),
            written: if is_full { total } else { 0 },
            total,
            is_locked: written.is_some_and(|w| w.password.is_some()),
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
}

/// Four bytes make a password, nothing makes none, and anything else is wrong. Zero is a password like any other.
fn password_bytes(bytes: &[u8]) -> Result<Option<u32>, ProblemCode> {
    match bytes {
        [] => Ok(None),
        [a, b, c, d] => Ok(Some(u32::from_be_bytes([*a, *b, *c, *d]))),
        _ => Err(ProblemCode::Invalid),
    }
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
    if !Half::ALL.iter().any(|half| path.ends_with(half.end())) {
        return Err(ProblemCode::Unsupported);
    }
    let file = Line::whole(path).ok_or(ProblemCode::TooLong)?;
    let mut recording = Recording::of(path).ok_or(ProblemCode::TooLong)?;
    for (index, half) in Half::ALL.into_iter().enumerate() {
        recording.has[index] = path.ends_with(half.end());
    }
    Ok((file, recording))
}
