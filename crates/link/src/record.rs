// SPDX-License-Identifier: GPL-3.0-only

//! What goes on, what changed and what was done: all that is only told to programs. Whom the person stopped is here too, as
//! each program hears it in its own way.

use oxiflipper_protocol::{
    Detail, KeptDetail, REFUSED_FOR, Write, Writer,
    oxi::{
        self, ActorWay, Effect, Event, EventNoticeChanged, EventSettingChanged, EventStopped, HistoryReadResult,
        HistoryReadResultEntry as Row, JobState, LARGEST_FOUND, Problem, ProblemCode,
    },
};

use crate::{Actor, MOST_PAIRINGS, SessionId, WAYS, Who, Words, problem};

/// How many jobs are kept, with those that run. An agent asks for the result after the job ended.
pub(crate) const MOST_JOBS: usize = 4;
/// How many can run at once for programs. The person can start one more, so that programs that listen never keep them from
/// it.
const MOST_OF_PROGRAMS: u8 = 2;
/// How many deeds are in memory. The device can take each one to the card before it is gone.
pub(crate) const MOST_ENTRIES: usize = 12;
/// How many go in one answer. `HistoryReadResult.entries` says the same.
const PAGE: u32 = 6;
const PLACES: usize = MOST_PAIRINGS + WAYS;

/// How a job ended, as who did the work says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Done,
    /// It was told to, by [`Todo::Stop`](crate::Todo::Stop).
    Stopped,
    Failed(ProblemCode),
}

/// Work that goes on after its answer. One that sends or changes something runs alone, but for those that only listen or
/// read: they leave room for others, and whoever does the work knows whether two need the same part of the device. What the
/// person starts with the keys is here too, so that a number means the same job everywhere.
pub(crate) struct Job {
    /// 0 where there is none.
    pub number: u32,
    /// The number of its last event.
    pub event: u32,
    pub changed_at: u64,
    /// When it has run for as long as it may, or 0. The person sees theirs, and knows how long it may take.
    pub ends_at: u64,
    done: u32,
    total: u32,
    /// How many kilobytes more it takes, when the card is full.
    pub missing_kb: u32,
    /// Where it is in the record.
    pub entry: u32,
    pub effect: Effect,
    pub state: JobState,
    /// Why it stopped or failed.
    pub code: ProblemCode,
    /// The hardware was told to stop.
    pub is_told: bool,
    /// With no session it is the person, with the keys.
    pub by: Actor,
    /// As `Operation::name` has it.
    operation: Words<32>,
    pub detail: KeptDetail,
    pub found_length: usize,
    pub found: [u8; LARGEST_FOUND],
}

impl Job {
    const EMPTY: Self = Self {
        number: 0,
        event: 0,
        changed_at: 0,
        ends_at: 0,
        done: 0,
        total: 0,
        missing_kb: 0,
        entry: 0,
        effect: Effect::Open,
        state: JobState::Running,
        code: ProblemCode::None,
        is_told: false,
        by: Actor::NOBODY,
        operation: Words::EMPTY,
        detail: KeptDetail::NONE,
        found_length: 0,
        found: [0; LARGEST_FOUND],
    };

    pub fn runs(&self) -> bool {
        self.number != 0 && matches!(self.state, JobState::Running | JobState::Stopping)
    }

    /// Whether it can still be told to stop. The device or what was saved would be broken after a critical one.
    fn can_stop(&self) -> bool {
        self.number != 0 && self.state == JobState::Running && self.effect != Effect::Critical
    }

    pub fn is_of_program(&self) -> bool {
        self.runs() && self.by.session != SessionId::NONE
    }
}

/// The last change of something. An older one says nothing that is still true, so nothing fills up, and a program that is
/// slow gets fewer events, and not old ones.
#[derive(Clone, Copy)]
struct Change {
    /// 0 for never.
    number: u32,
    at: u64,
    /// What fields 1 to 3 of its message say, where no text does.
    values: [u32; 3],
}

/// What can change, in the order of [`FIELDS`].
#[derive(Clone, Copy)]
pub(crate) enum Thing {
    Screen,
    Lock,
    Card,
    /// The last one that changed, with its value.
    Setting,
    /// When the one that rings was set to ring.
    Alarms,
    /// The last one that came or went.
    Notice,
    Battery,
    Favorites,
    Menu,
    Arrows,
    Dolphin,
}

const THINGS: usize = 11;
/// The number of each in `Event.what`.
const FIELDS: [u16; THINGS] = {
    const WHAT: [u32; THINGS] = [
        Event::SCREEN,
        Event::LOCK,
        Event::CARD,
        Event::SETTING,
        Event::ALARMS,
        Event::NOTICE,
        Event::BATTERY,
        Event::HOME,
        Event::HOME,
        Event::HOME,
        Event::DOLPHIN,
    ];
    let mut fields = [0; THINGS];
    let mut at = 0;
    while at < THINGS {
        fields[at] = WHAT[at] as u16;
        at += 1;
    }
    fields
};

/// Something that was done from outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// It only goes up, until the device starts again.
    pub number: u32,
    /// Goes up over all entries, when one is new, is done once more or went wrong.
    pub change: u32,
    /// When it was done last.
    pub at: u64,
    /// How often it was done in a row.
    pub times: u32,
    pub problem: ProblemCode,
    pub who: Who,
    name: Option<&'static str>,
    /// The end of what it acted on.
    pub target: Words<48>,
}

impl Entry {
    const EMPTY: Self = Self {
        number: 0,
        change: 0,
        at: 0,
        times: 0,
        problem: ProblemCode::None,
        who: Who::NOBODY,
        name: None,
        target: Words::EMPTY,
    };

    /// The name of the operation, such as "storage.write".
    pub fn operation(&self) -> &'static str {
        self.name.unwrap_or_default()
    }
}

/// Whom the person stopped with Back. It is no lock: what protects the person is that a program hears that this was their
/// decision, so each one is told, however late it comes.
#[derive(Clone, Copy)]
struct Stop {
    /// Until when it can do no more than read. 0 where nobody was stopped.
    until: u64,
    /// It tried, and the display says so until then.
    tried: u64,
    /// The number of its event.
    event: u32,
    /// The only session that it is about, as far as that is known.
    only: SessionId,
    /// It was refused since, so it knows.
    is_heard: bool,
}

impl Stop {
    const NONE: Self = Self { until: 0, tried: 0, event: 0, only: SessionId::NONE, is_heard: false };
}

/// A program as the person can stop it: a pairing, whichever way it comes by, or all that nobody paired and that come the
/// same way, as nothing tells those apart.
pub(crate) fn place_of(way: ActorWay, paired: u8) -> usize {
    if paired == 0 { MOST_PAIRINGS + way as usize } else { usize::from(paired) - 1 }
}

pub(crate) struct Record {
    pub now: u64,
    pub last_event: u32,
    /// The last event of something that is no longer kept.
    lost: u32,
    last_job: u32,
    last_entry: u32,
    last_change: u32,
    changes: [Change; THINGS],
    notice: Words<32>,
    setting: Words<48>,
    value: Words<96>,
    stops: [Stop; PLACES],
    pub jobs: [Job; MOST_JOBS],
    /// The oldest one is the first to go.
    entries: [Entry; MOST_ENTRIES],
}

impl Record {
    pub const EMPTY: Self = Self {
        now: 0,
        last_event: 0,
        lost: 0,
        last_job: 0,
        last_entry: 0,
        last_change: 0,
        changes: [Change { number: 0, at: 0, values: [0; 3] }; THINGS],
        notice: Words::EMPTY,
        setting: Words::EMPTY,
        value: Words::EMPTY,
        stops: [Stop::NONE; PLACES],
        jobs: [const { Job::EMPTY }; MOST_JOBS],
        entries: [Entry::EMPTY; MOST_ENTRIES],
    };

    pub fn changed(&mut self, thing: Thing, values: [u32; 3]) {
        self.last_event += 1;
        self.changes[thing as usize] = Change { number: self.last_event, at: self.now, values };
    }

    /// Another notice that nobody heard of yet is still true, and there is no place for it.
    pub fn notice_changed(&mut self, name: &str, is_there: bool) {
        let name = Words::end_of(name);
        if self.notice != name {
            self.lose(self.changes[Thing::Notice as usize].number);
        }
        self.notice = name;
        self.changed(Thing::Notice, [0, u32::from(is_there), 0]);
    }

    pub fn setting_changed(&mut self, key: &str, value: &str) {
        if self.setting.as_str() != key {
            self.lose(self.changes[Thing::Setting as usize].number);
        }
        (self.setting, self.value) = (Words::end_of(key), Words::end_of(value));
        self.changed(Thing::Setting, [0; 3]);
    }

    /// The number of the last time that the device was locked or unlocked.
    pub const fn locked_at(&self) -> u32 {
        self.changes[Thing::Lock as usize].number
    }

    fn lose(&mut self, number: u32) {
        self.lost = self.lost.max(number);
    }

    pub fn job(&self, number: u32) -> Option<&Job> {
        self.jobs.iter().find(|job| job.number == number && number != 0)
    }

    /// One that is not over.
    pub fn running(&mut self, number: u32) -> Option<&mut Job> {
        self.jobs.iter_mut().find(|job| job.number == number && job.runs())
    }

    /// The one that does most, for who asks what goes on.
    pub fn first_job(&self) -> Option<&Job> {
        let mut first: Option<&Job> = None;
        for job in self.jobs.iter().filter(|job| job.runs()) {
            let is_before = |first: &Job| (first.effect, job.number) < (job.effect, first.number);
            if first.is_none_or(is_before) {
                first = Some(job);
            }
        }
        first
    }

    /// The one that has to end before another with this effect can start.
    pub fn in_the_way(&self, effect: Effect, is_of_person: bool) -> Option<&Job> {
        let mut count = 0;
        for job in self.jobs.iter().filter(|job| job.runs()) {
            if job.effect > Effect::Listens && effect > Effect::Listens {
                return Some(job);
            }
            count += 1;
        }
        if count >= MOST_OF_PROGRAMS + u8::from(is_of_person) { self.first_job() } else { None }
    }

    /// Starts one, when none is [in the way](Self::in_the_way). It takes the place of the oldest that is kept and over.
    pub fn start_job(&mut self, operation: &str, effect: Effect, by: &Actor, entry: u32, longest_ms: u32) -> u32 {
        let mut at = 0;
        for other in 1..MOST_JOBS {
            let order = |job: &Job| (job.runs(), job.number);
            if order(&self.jobs[other]) < order(&self.jobs[at]) {
                at = other;
            }
        }
        self.lose(self.jobs[at].event);
        self.last_job += 1;
        self.last_event += 1;
        let ends_at = if longest_ms == 0 { 0 } else { self.now + u64::from(longest_ms) };
        let job = &mut self.jobs[at];
        (job.number, job.event, job.changed_at, job.ends_at) = (self.last_job, self.last_event, self.now, ends_at);
        (job.done, job.total, job.missing_kb, job.entry) = (0, 0, 0, entry);
        (job.effect, job.state, job.code, job.is_told) = (effect, JobState::Running, ProblemCode::None, false);
        (job.by, job.operation, job.detail, job.found_length) = (*by, Words::end_of(operation), KeptDetail::NONE, 0);
        self.last_job
    }

    pub fn progress(&mut self, number: u32, done: u32, total: u32) {
        if let Some(job) = self.running(number)
            && (job.done, job.total) != (done, total)
        {
            (job.done, job.total) = (done, total);
            self.job_changed(number);
        }
    }

    pub fn job_changed(&mut self, number: u32) {
        self.last_event += 1;
        for job in self.jobs.iter_mut().filter(|job| job.number == number) {
            (job.event, job.changed_at) = (self.last_event, self.now);
        }
    }

    /// Tells this one to stop. The first reason is the one that counts.
    pub fn stop_job(&mut self, at: usize, code: ProblemCode) {
        let job = &mut self.jobs[at];
        if job.can_stop() {
            (job.state, job.code) = (JobState::Stopping, code);
            let number = job.number;
            self.job_changed(number);
        }
    }

    /// The job that has to stop and does not know it yet.
    pub fn next_to_stop(&mut self) -> Option<(u32, ProblemCode)> {
        for at in 0..MOST_JOBS {
            let ends_at = self.jobs[at].ends_at;
            if ends_at != 0 && self.now >= ends_at {
                self.stop_job(at, ProblemCode::TooLong);
            }
        }
        let job = self.jobs.iter_mut().find(|job| job.state == JobState::Stopping && !job.is_told)?;
        job.is_told = true;
        Some((job.number, job.code))
    }

    pub fn jobs_end_at(&self) -> u64 {
        let times = self.jobs.iter().filter(|job| job.can_stop() && job.ends_at != 0).map(|job| job.ends_at);
        times.fold(u64::MAX, u64::min)
    }

    /// Writes down what is about to be done, and gives its number.
    pub fn add(&mut self, who: &Who, operation: &'static str, target: &str) -> u32 {
        let target = Words::end_of(target);
        self.last_change += 1;
        let (now, change, last) = (self.now, self.last_change, self.last_entry);
        let entry = &mut self.entries[last as usize % MOST_ENTRIES];
        let is_same = entry.who == *who && entry.name == Some(operation) && entry.target == target;
        if is_same && entry.problem == ProblemCode::None {
            entry.times += 1;
            (entry.at, entry.change) = (now, change);
            return last;
        }
        let number = last + 1;
        self.last_entry = number;
        self.entries[number as usize % MOST_ENTRIES] = Entry {
            number,
            change,
            at: now,
            times: 1,
            problem: ProblemCode::None,
            who: *who,
            name: Some(operation),
            target,
        };
        number
    }

    pub fn went_wrong(&mut self, number: u32, problem: ProblemCode) {
        let entry = &mut self.entries[number as usize % MOST_ENTRIES];
        if number != 0 && entry.number == number && entry.problem != problem {
            self.last_change += 1;
            (entry.problem, entry.change) = (problem, self.last_change);
        }
    }

    /// The first one that changed after a change.
    pub fn entry_after(&self, change: u32) -> Option<&Entry> {
        let mut next: Option<&Entry> = None;
        for entry in self.entries.iter().filter(|entry| entry.change > change) {
            if next.is_none_or(|next| entry.change < next.change) {
                next = Some(entry);
            }
        }
        next
    }

    /// The ones before a number, the last one first. 0 is for all of them.
    pub fn write_page(&self, to: &mut Writer<'_>, before: u32) {
        let mut number = if before == 0 { self.last_entry } else { self.last_entry.min(before - 1) };
        let mut count = 0;
        loop {
            let entry = &self.entries[number as usize % MOST_ENTRIES];
            if number == 0 || entry.number != number {
                return;
            }
            if count == PAGE {
                to.uint32(HistoryReadResult::HAS_MORE, 1);
                return;
            }
            let part = to.open(HistoryReadResult::ENTRIES);
            to.uint32(Row::NUMBER, entry.number).uint32(Row::AGO_MS, self.ago(entry.at));
            write_who(to, Row::BY, &entry.who);
            to.text(Row::OPERATION, entry.operation(), 48).text(Row::TARGET, entry.target.as_str(), 48);
            to.uint32(Row::TIMES, entry.times).uint32(Row::PROBLEM, entry.problem as u32);
            to.close(part);
            (number, count) = (number - 1, count + 1);
        }
    }

    fn ago(&self, at: u64) -> u32 {
        u32::try_from(self.now.saturating_sub(at)).unwrap_or(u32::MAX)
    }

    /// Without what it found, as an event has it, or with it. Why it ended can be about its program alone, so the reader
    /// counts.
    pub fn write_job(&self, to: &mut Writer<'_>, job: &Job, reader: usize, has_found: bool) {
        to.uint32(oxi::Job::JOB, job.number).text(oxi::Job::OPERATION, job.operation.as_str(), 32);
        let is_of_program = job.by.session != SessionId::NONE;
        if is_of_program {
            write_who(to, oxi::Job::BY, &job.by.who);
        }
        to.uint32(oxi::Job::STATE, job.state as u32)
            .uint32(oxi::Job::DONE, job.done)
            .uint32(oxi::Job::TOTAL, job.total);
        if job.code != ProblemCode::None {
            let why = match job.code {
                code if is_of_program && job.by.place() == reader => self.explain(code, reader),
                ProblemCode::StoppedByPerson => problem(ProblemCode::OtherStopped),
                ProblemCode::NotPaired => problem(ProblemCode::OtherNotPaired),
                code => problem(code),
            };
            write_problem(to, oxi::Job::PROBLEM, &Problem { missing_kb: job.missing_kb, ..why }.with(job.detail.get()));
        }
        if has_found {
            to.bytes(oxi::Job::FOUND, &job.found[..job.found_length]);
        }
    }

    /// The number of the first event after this one, for the program at a place, or 0.
    pub fn next_event(&self, after: u32, place: usize) -> u32 {
        let mut next = 0;
        let mut see = |number: u32| {
            if number > after && (next == 0 || number < next) {
                next = number;
            }
        };
        for change in &self.changes {
            see(change.number);
        }
        for job in &self.jobs {
            see(job.event);
        }
        // That Back stopped it is for no other one.
        if self.is_stopped(place) {
            see(self.stops[place].event);
        }
        next
    }

    pub fn write_event(&self, to: &mut Writer<'_>, number: u32, after: u32, place: usize) {
        to.uint32(Event::NUMBER, number);
        let begin = |to: &mut Writer<'_>, at: u64, field: u32| {
            to.uint32(Event::AGO_MS, self.ago(at)).uint32(Event::IS_AFTER_LOSS, u32::from(self.lost > after));
            to.open(field)
        };
        if let Some((at, change)) = self.changes.iter().enumerate().find(|(_, change)| change.number == number) {
            let part = begin(to, change.at, FIELDS[at].into());
            if at == Thing::Notice as usize {
                to.text(EventNoticeChanged::NAME, self.notice.as_str(), 32);
            } else if at == Thing::Setting as usize {
                to.text(EventSettingChanged::KEY, self.setting.as_str(), 48);
                to.text(EventSettingChanged::VALUE, self.value.as_str(), 96);
            }
            for (field, value) in (1..).zip(change.values) {
                to.uint32(field, value);
            }
            to.close(part);
            return;
        }
        if let Some(job) = self.jobs.iter().find(|job| job.event == number) {
            let part = begin(to, job.changed_at, Event::JOB);
            self.write_job(to, job, place, false);
            to.close(part);
            return;
        }
        let stop = &self.stops[place];
        let part = begin(to, stop.until.saturating_sub(REFUSED_FOR.into()), Event::STOPPED);
        to.uint32(EventStopped::AGAIN_AFTER_MS, self.left(place));
        to.close(part);
    }

    /// For how much longer a program is refused.
    fn left(&self, place: usize) -> u32 {
        self.stops[place].until.saturating_sub(self.now) as u32
    }

    /// What a program hears about a code.
    pub fn explain(&self, code: ProblemCode, place: usize) -> Problem<'static> {
        let again_after_ms = if code == ProblemCode::StoppedByPerson { self.left(place) } else { 0 };
        Problem { again_after_ms, ..problem(code) }
    }

    /// Whether the person stopped the one at a place, and that is not over: its time runs, or its program does not know.
    pub fn is_stopped(&self, place: usize) -> bool {
        self.refuses(place, true)
    }

    /// Whether a program may do no more than read. One that `understands` why is refused once also when the time is over.
    /// For one that does not, that would only be something that fails.
    pub fn refuses(&self, place: usize, understands: bool) -> bool {
        let stop = &self.stops[place];
        stop.until != 0 && (understands && !stop.is_heard || stop.until > self.now)
    }

    /// The person pressed Back on what a session does.
    pub fn stop(&mut self, place: usize, session: SessionId) {
        self.last_event += 1;
        let until = self.now + u64::from(REFUSED_FOR);
        self.add_stop(place, Stop { until, tried: 0, event: self.last_event, only: session, is_heard: false });
    }

    /// Back once more on one that was stopped before.
    pub fn stop_again(&mut self, place: usize) {
        self.last_event += 1;
        let stop = &mut self.stops[place];
        if stop.until != 0 {
            (stop.until, stop.tried) = (self.now + u64::from(REFUSED_FOR), 0);
            (stop.event, stop.is_heard) = (self.last_event, false);
        }
    }

    /// Of two that share a place the later one counts, and both programs hear of it.
    fn add_stop(&mut self, place: usize, mut stop: Stop) {
        if self.is_stopped(place) {
            let own = &self.stops[place];
            if stop.only != own.only {
                stop.only = SessionId::NONE;
            }
            stop.is_heard &= own.is_heard;
            if own.until > stop.until {
                (stop.until, stop.event) = (own.until, own.event);
            }
        }
        self.stops[place] = stop;
    }

    /// A program tried, and was refused.
    pub fn refused(&mut self, place: usize, understands: bool) {
        let stop = &mut self.stops[place];
        if stop.until != 0 {
            stop.is_heard |= understands;
            stop.tried = self.now + crate::SEEN_FOR;
        }
    }

    pub fn tried_lately(&self, place: usize) -> bool {
        self.now < self.stops[place].tried
    }

    /// A session has another place from now on. True when it was stopped, and then it still is.
    pub fn carry(&mut self, session: SessionId, from: usize, to: usize) -> bool {
        let is_stopped = self.is_stopped(from);
        if is_stopped {
            self.add_stop(to, Stop { only: session, ..self.stops[from] });
        }
        is_stopped
    }

    /// The session is not there any more. When the stop was only about that, all others are free.
    pub fn leave(&mut self, session: SessionId, place: usize) {
        if self.stops[place].only == session {
            self.clear(place);
        }
    }

    pub fn clear(&mut self, place: usize) {
        self.stops[place] = Stop::NONE;
    }

    pub fn explain_job(&mut self, number: u32, detail: Detail<'_>) {
        if let Some(job) = self.running(number) {
            job.detail = KeptDetail::new(detail);
        }
    }
}

/// All that can be stopped.
pub(crate) fn places() -> core::ops::Range<usize> {
    0..PLACES
}

fn write_who(to: &mut Writer<'_>, field: u32, who: &Who) {
    let part = to.open(field);
    to.uint32(oxi::Actor::WAY, who.way as u32).text(oxi::Actor::PROGRAM, who.program.as_str(), 32);
    to.close(part);
}

pub(crate) fn write_problem(to: &mut Writer<'_>, field: u32, problem: &Problem<'_>) {
    let part = to.open(field);
    problem.write(to);
    to.close(part);
}
