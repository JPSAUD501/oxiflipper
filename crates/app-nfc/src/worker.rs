// SPDX-License-Identifier: GPL-3.0-only

use core::{
    convert::Infallible,
    future::{pending, poll_fn},
};

use embassy_futures::select::{Either, select};
use oxiflipper_design::Line;
use oxiflipper_kit::{Missing, News, Part, Refusal, nfc::Technology};
use oxiflipper_ports::{Card, Clock, Field as _, Files, NearFault, Random, Reach};
use oxiflipper_sandbox::apart;

use crate::{
    Desk, Held,
    act::{self, Acts, End},
    desk::{Does, Job, Listens, Mail, Outcome},
    dump::identity,
    file,
    read::Reads,
    talk,
    write::{self, Writes},
};

/// Of the field that every reader has.
const HERTZ: u32 = 13_560_000;

/// Has the files, and the radio whenever somebody lends it one. It is for one app, as its [`Desk`] is, and nobody drops it
/// before the desk [rests](Desk::rests): what a reader wrote may still be on its way to the file.
pub struct Worker<'a> {
    desk: &'a Desk,
    held: &'a mut Held,
    files: Files<'a>,
    clock: &'a dyn Clock,
    random: &'a dyn Random,
}

/// The chip does not do it any more.
fn lost(_: NearFault) -> Outcome {
    Outcome::Lost(Refusal::Broken)
}

impl<'a> Worker<'a> {
    /// The card is a desk that nobody else has.
    pub fn new(
        desk: &'a Desk,
        held: &'a mut Held,
        card: &'a dyn Card,
        clock: &'a dyn Clock,
        random: &'a dyn Random,
    ) -> Self {
        // Nobody hears of the card that another app read.
        *held = Held::new();
        Self { desk, held, files: Files::new(card), clock, random }
    }

    /// Until the app wants something of the radio. What needs only the files it does meanwhile.
    pub async fn rest(&mut self) {
        loop {
            poll_fn(|cx| self.desk.poll_job(cx)).await;
            if self.desk.needs_radio() == Some(true) {
                return;
            }
            if let Some((_, Job::Save(name))) = self.desk.job() {
                self.save(&name).await;
            }
        }
    }

    /// Until the app wants nothing more of the radio, which is off then.
    pub async fn work(&mut self, near: &mut impl Reach) {
        while let Some((number, job)) = self.desk.job() {
            if let Job::Save(name) = &job {
                self.save(name).await;
                continue;
            }
            let desk = self.desk;
            // What is not to be done any more does nothing more, so it is asked last.
            let outcome = match select(desk.changed(number), self.go_on(near, job)).await {
                Either::First(()) => None,
                Either::Second(outcome) => Some(outcome),
            };
            let kept = self.keep().await;
            if let Some(outcome) = outcome {
                desk.finish(number, outcome);
            }
            desk.kept(kept);
        }
    }

    async fn save(&mut self, name: &Line) {
        let saved = match self.held.card {
            Some(_) => file::replace(&mut self.files, name.as_str(), &mut self.held.dump).await,
            None => Err(Refusal::Missing(Missing::Card)),
        };
        self.desk.reply(Mail::Done(saved));
    }

    /// Puts what a reader changed beside the file that the device was the card of.
    async fn keep(&mut self) -> Result<(), Refusal> {
        let Some((name, before)) = self.held.file.take() else { return Ok(()) };
        if file::sum(&mut self.held.dump) == before {
            return Ok(());
        }
        file::write(&mut self.files, name.as_str(), &mut self.held.dump).await
    }

    async fn go_on(&mut self, near: &mut impl Reach, job: Job) -> Outcome {
        match job {
            // It needs no radio, and is over before.
            Job::Save(_) => pending().await,
            Job::Listen(Listens::Cards(families), is_fresh) => {
                if is_fresh {
                    self.held.there = None;
                }
                let (shared, clock) = (&self.desk.shared, self.clock);
                let mut reads = Reads { near, shared, clock, held: &mut *self.held, families };
                over(apart(|| reads.run()).await)
            }
            Job::Listen(Listens::Field, _) => {
                let shared = &self.desk.shared;
                let hear = &mut |is_there: bool| {
                    shared.tell(News::Field(Part::Nfc, is_there.then_some(HERTZ)));
                };
                lost(near.watch(hear).await)
            }
            Job::Do(does) => apart(|| self.begin(near, does)).await,
        }
    }

    async fn begin(&mut self, near: &mut impl Reach, does: Does) -> Outcome {
        let (shared, clock) = (&self.desk.shared, self.clock);
        match does {
            Does::Talks(technology) => over(apart(|| talk::talk(self.desk, near, clock, technology)).await),
            Does::Reads => over(apart(|| talk::steps(self.desk, near)).await),
            Does::Holds => {
                let mut field = near.field();
                match field.on(Technology::A).await {
                    Ok(()) => pending().await,
                    Err(fault) => lost(fault),
                }
            }
            Does::Writes(name) => {
                self.held.card = None;
                if let Err(refusal) = file::load(&mut self.files, name.as_str(), &mut self.held.dump).await {
                    return Outcome::Refused(refusal);
                }
                if !write::can_write(&self.held.dump) {
                    return Outcome::Refused(Refusal::NotPossible);
                }
                self.desk.ready();
                let mut writes = Writes { near, shared, clock };
                let written = apart(|| writes.write(&mut self.held.dump)).await;
                written.map_or_else(lost, Outcome::Ended)
            }
            Does::IsFile(name) => {
                self.held.card = None;
                let Some(changes) = file::changes_of(name.as_str()) else {
                    return Outcome::Refused(Refusal::NotPossible);
                };
                if let Err(refusal) = file::load(&mut self.files, name.as_str(), &mut self.held.dump).await {
                    return Outcome::Refused(refusal);
                }
                if !act::can_be(&self.held.dump) {
                    return Outcome::Refused(Refusal::NotPossible);
                }
                let sum = file::sum(&mut self.held.dump);
                self.held.file = Some((changes, sum));
                self.be(near).await
            }
            Does::IsNtag => {
                self.held.card = None;
                let made = act::make_ntag(shared, &mut self.held.dump);
                self.be_made(near, made).await
            }
            Does::IsNumber(card) => {
                self.held.card = None;
                let made = self.held.dump.make_number(&card);
                self.be_made(near, made).await
            }
            Does::IsProgram { card, history } => {
                let Some(identity) = identity(&card) else { return Outcome::Refused(Refusal::NotPossible) };
                if !identity.has_blocks() {
                    return Outcome::Refused(Refusal::NotPossible);
                }
                self.desk.ready();
                lost(Acts { near, shared, clock }.be_program(identity, &history).await)
            }
            Does::IsFrames(front) => lost(Acts { near, shared, clock }.be_frames(&front).await),
        }
    }

    async fn be_made(&mut self, near: &mut impl Reach, made: Option<()>) -> Outcome {
        if made.is_some() { self.be(near).await } else { Outcome::Refused(Refusal::NotPossible) }
    }

    /// The device is the card in the memory, and keeps what a reader changes whenever that is quiet.
    async fn be(&mut self, near: &mut impl Reach) -> Outcome {
        let mut acts = Acts { near, shared: &self.desk.shared, clock: self.clock };
        self.desk.ready();
        loop {
            let mut seed = self.clock.now().to_le_bytes();
            // Without any left it is the time, which is another one each time too.
            let _ = self.random.fill(&mut seed);
            let seed = u64::from_le_bytes(seed);
            if let End::Fault(fault) = acts.be(&mut self.held.dump, seed).await {
                return lost(fault);
            }
            let Some((name, before)) = &mut self.held.file else { continue };
            let now = file::sum(&mut self.held.dump);
            if now != *before {
                if let Err(refusal) = file::write(&mut self.files, name.as_str(), &mut self.held.dump).await {
                    return Outcome::Ended(oxiflipper_kit::Ending::Refused(refusal));
                }
                *before = now;
            }
        }
    }
}

fn over(result: Result<Infallible, NearFault>) -> Outcome {
    match result {
        Err(fault) => lost(fault),
    }
}
