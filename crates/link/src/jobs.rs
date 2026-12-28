// SPDX-License-Identifier: GPL-3.0-only

//! Work that goes on after its answer. One runs at a time, as the radios and the memory have one owner. What the person
//! starts with the keys is here too, so that a number means the same job everywhere.

use core::mem::MaybeUninit;

use oxiflipper_protocol::{
    Detail, Kept, KeptDetail, Writer,
    oxi::{Effect, Job as Message, JobFound, JobState, LARGEST_FOUND, Operation, Problem, ProblemCode},
};

use crate::{
    Actor, SessionId,
    history::actor,
    pairings::Paired,
    problem,
    room::fill,
    stops::{Place, Stops},
    words::Words,
};

/// How many are kept, with the one that runs. An agent asks for the result after the job ended.
pub(crate) const MOST: usize = 4;

/// How a job ended, as who did the work says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Done,
    /// It was told to, by [`Order::Stop`](crate::Order::Stop).
    Stopped,
    Failed(ProblemCode),
}

pub(crate) struct Job {
    pub number: u32,
    /// As [`Operation::name`] has it.
    operation: Words<32>,
    /// None is the person, with the keys.
    pub by: Option<Actor>,
    effect: Effect,
    pub state: JobState,
    /// Why it stopped or failed.
    pub code: ProblemCode,
    done: u32,
    total: u32,
    /// When it has run for as long as it may. The person sees theirs, and knows how long it may take.
    ends_at: Option<u64>,
    /// How many kilobytes more it takes, when the card is full.
    missing_kb: u32,
    detail: KeptDetail,
    /// The hardware was told to stop.
    is_told: bool,
    /// Where it is in the record.
    pub entry: u32,
    /// The number of its last event.
    pub event: u32,
    pub changed_at: u64,
    found: [u8; LARGEST_FOUND],
    found_length: usize,
}

impl Job {
    fn new(operation: &str, effect: Effect, now: u64) -> Self {
        Self {
            number: 0,
            operation: Words::end_of(operation),
            by: None,
            effect,
            state: JobState::Running,
            code: ProblemCode::None,
            done: 0,
            total: 0,
            ends_at: None,
            missing_kb: 0,
            detail: KeptDetail::default(),
            is_told: false,
            entry: 0,
            event: 0,
            changed_at: now,
            found: [0; LARGEST_FOUND],
            found_length: 0,
        }
    }

    pub fn is_by(&self, session: SessionId) -> bool {
        self.by.as_ref().is_some_and(|by| by.session == session)
    }

    pub fn runs(&self) -> bool {
        matches!(self.state, JobState::Running | JobState::Stopping)
    }

    /// Whether it can still be told to stop. The device or what was saved would be broken after a critical one.
    fn can_stop(&self) -> bool {
        self.state == JobState::Running && self.effect != Effect::Critical
    }

    /// Without what it found, as an event has it. Why it ended can be about its program alone, so the reader counts.
    pub fn as_event(&self, reader: Place, stops: &Stops<'_>, now: u64) -> Message<'_> {
        let is_own = self.by.as_ref().is_some_and(|by| by.place() == reader);
        let why = match self.code {
            code if is_own => stops.explain(code, reader, now),
            ProblemCode::StoppedByPerson => problem(ProblemCode::OtherStopped),
            ProblemCode::NotPaired => problem(ProblemCode::OtherNotPaired),
            code => problem(code),
        };
        Message {
            job: self.number,
            operation: self.operation.as_str(),
            by: self.by.as_ref().map(|by| actor(&by.who)),
            state: self.state,
            done: self.done,
            total: self.total,
            problem: (self.code != ProblemCode::None)
                .then(|| Problem { missing_kb: self.missing_kb, ..why }.with(self.detail.get())),
            found: Kept::default(),
        }
    }

    pub fn as_message(&self, reader: Place, stops: &Stops<'_>, now: u64) -> Message<'_> {
        Message { found: Kept(&self.found[..self.found_length]), ..self.as_event(reader, stops, now) }
    }
}

pub(crate) struct Jobs<'a> {
    kept: [&'a mut Option<Job>; MOST],
    last: u32,
}

impl<'a> Jobs<'a> {
    pub fn new(places: &'a mut [MaybeUninit<Option<Job>>; MOST]) -> Self {
        Self { kept: fill(places, || None), last: 0 }
    }

    pub fn get(&self, number: u32) -> Option<&Job> {
        self.iter().find(|job| job.number == number)
    }

    pub fn get_mut(&mut self, number: u32) -> Option<&mut Job> {
        self.iter_mut().find(|job| job.number == number)
    }

    fn iter_mut(&mut self) -> impl Iterator<Item = &mut Job> {
        self.kept.iter_mut().filter_map(|job| job.as_mut())
    }

    pub fn iter(&self) -> impl Iterator<Item = &Job> {
        self.kept.iter().filter_map(|job| job.as_ref())
    }

    pub fn running(&self) -> Option<&Job> {
        self.iter().find(|job| job.runs())
    }

    /// The programs that they are of.
    pub fn owners(&mut self) -> impl Iterator<Item = &mut Actor> {
        self.iter_mut().filter_map(|job| job.by.as_mut())
    }

    /// Starts one for a program, when none runs. It takes the place of the oldest that is kept, whose last event is given
    /// back.
    pub fn start(
        &mut self,
        operation: Operation,
        by: Actor,
        entry: u32,
        longest_ms: Option<u32>,
        now: u64,
    ) -> (u32, u32) {
        self.put(Job {
            by: Some(by),
            ends_at: longest_ms.map(|longest| now + u64::from(longest)),
            entry,
            ..Job::new(operation.name(), operation.effect(), now)
        })
    }

    /// The same, for the person.
    pub fn start_for_person(&mut self, operation: &str, effect: Effect, now: u64) -> (u32, u32) {
        self.put(Job::new(operation, effect, now))
    }

    fn put(&mut self, job: Job) -> (u32, u32) {
        self.last += 1;
        let place = &mut self.kept[self.last as usize % MOST];
        let lost = place.as_ref().map_or(0, |job| job.event);
        **place = Some(Job { number: self.last, ..job });
        (self.last, lost)
    }

    /// A pairing is gone, and its place is free for another.
    pub fn forget(&mut self, paired: Paired) {
        for by in self.owners() {
            by.paired.take_if(|own| *own == paired);
        }
    }

    /// Tells the one that runs to stop, and gives its number. The first reason is the one that counts.
    pub fn stop(&mut self, code: ProblemCode) -> Option<u32> {
        let job = self.iter_mut().find(|job| job.can_stop())?;
        job.state = JobState::Stopping;
        job.code = code;
        Some(job.number)
    }

    /// The job that has to stop and does not know it yet, and why.
    pub fn next_to_tell(&mut self) -> Option<(u32, ProblemCode)> {
        let job = self.iter_mut().find(|job| job.state == JobState::Stopping && !job.is_told)?;
        job.is_told = true;
        Some((job.number, job.code))
    }

    pub fn stop_when_too_long(&mut self, now: u64) -> Option<u32> {
        let ends_at = self.ends_at()?;
        if now < ends_at { None } else { self.stop(ProblemCode::TooLong) }
    }

    pub fn ends_at(&self) -> Option<u64> {
        self.iter().find(|job| job.can_stop())?.ends_at
    }

    /// Whether it sends for a program that has to be there. What reads may finish and waits for the program to come back,
    /// and what writes a tag must not leave half of it.
    pub fn sends(&self, session: SessionId) -> bool {
        self.running().is_some_and(|job| job.is_by(session) && job.effect == Effect::Sends)
    }

    pub fn progress(&mut self, number: u32, done: u32, total: u32) -> bool {
        let Some(job) = self.get_mut(number).filter(|job| job.runs()) else { return false };
        let is_new = (job.done, job.total) != (done, total);
        (job.done, job.total) = (done, total);
        is_new
    }

    pub fn lacks(&mut self, number: u32, kilobytes: u32) {
        if let Some(job) = self.get_mut(number).filter(|job| job.runs()) {
            job.missing_kb = kilobytes;
        }
    }

    pub fn explain(&mut self, number: u32, detail: Detail<'_>) {
        if let Some(job) = self.get_mut(number).filter(|job| job.runs()) {
            job.detail = KeptDetail::new(detail);
        }
    }

    /// Ends the one that runs, with what it found until then.
    pub fn end(&mut self, number: u32, end: End, found: JobFound<'_>) -> bool {
        let Some(job) = self.get_mut(number).filter(|job| job.runs()) else { return false };
        (job.state, job.code) = match end {
            End::Done => (JobState::Done, ProblemCode::None),
            End::Stopped if job.code == ProblemCode::None => (JobState::Stopped, ProblemCode::Stopped),
            End::Stopped => (JobState::Stopped, job.code),
            End::Failed(code) => (JobState::Failed, code),
        };
        if !matches!(end, End::Failed(_)) {
            job.detail = KeptDetail::default();
        }
        // What is longer than the definition allows is cut when it is written, so all of it fits.
        let mut writer = Writer::new(&mut job.found);
        oxiflipper_protocol::Write::write(&found, &mut writer);
        job.found_length = writer.finish().unwrap_or(0);
        true
    }
}
