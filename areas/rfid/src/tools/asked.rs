// SPDX-License-Identifier: GPL-3.0-only

//! What a paired program asks of this part, and what it gets: a recording, and the table of kinds.

use oxiflipper_design::Line;
use oxiflipper_protocol::oxi::{
    JobFound, Operation, ProblemCode, Request, RfidAnalyzeResult, RfidRecordResult, RfidSendResult, TagReadWay,
};
use oxiflipper_rfid::Card as Badge;
use oxiflipper_ui::Wrong;

use crate::{
    Done, Half, Recording, Rfid, Stem, Ways, Work, kinds,
    screen::{Hand, Screen},
};

impl Rfid {
    pub(super) fn ask_tools(&mut self, request: &Request<'_>) -> Result<(), Wrong> {
        match request {
            Request::RfidRecord(record) => {
                let stem = recording_stem(record.path)?.map_or(Stem::New(self.names), Stem::Given);
                let ways = match record.way {
                    TagReadWay::AnyWay => Ways::Both,
                    TagReadWay::Most => Ways::One(Half::First),
                    TagReadWay::Indala => Ways::One(Half::Second),
                };
                let work = Work::Record { stem, seconds: record.seconds.into(), ways };
                self.run(work);
            }
            Request::RfidSend(send) => {
                let (path, recording) = recording_file(send.path)?;
                let work = Work::Send { path, seconds: send.seconds.into() };
                self.hand = Hand::Recording(recording);
                self.run(work);
            }
            Request::RfidAnalyze(analyze) => {
                let (_, recording) = recording_file(analyze.path)?;
                let work = Work::Analyze { recording: recording.clone() };
                self.hand = Hand::Recording(recording);
                self.run(work);
            }
            Request::RfidKinds(kinds) => self.screen = Screen::Kinds { from: kinds.from, is_over: false },
            _ => return Err(ProblemCode::Unsupported.into()),
        }
        Ok(())
    }

    pub(super) fn gives_tools(&self) -> JobFound<'_> {
        match self.asked {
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

/// The stem of a recording that a program names, with its folder, or none for a new one. A file of another area
/// is UNSUPPORTED.
fn recording_stem(path: &str) -> Result<Option<Line>, Wrong> {
    if path.is_empty() {
        return Ok(None);
    }
    let recording = recording_file(path)?.1;
    Ok(Some(recording.path))
}

/// The file a program names and the recording of its half, which is the one that is there. A path that is not a
/// recording of this area is UNSUPPORTED.
fn recording_file(path: &str) -> Result<(Line, Recording), Wrong> {
    if !Half::ALL.iter().any(|half| path.ends_with(half.end())) {
        return Err(ProblemCode::Unsupported.into());
    }
    let file = Line::whole(path).ok_or(Wrong::too_long("path"))?;
    let mut recording = Recording::of(path).ok_or(Wrong::too_long("path"))?;
    for (index, half) in Half::ALL.into_iter().enumerate() {
        recording.has[index] = path.ends_with(half.end());
    }
    Ok((file, recording))
}
