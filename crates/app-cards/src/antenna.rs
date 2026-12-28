// SPDX-License-Identifier: GPL-3.0-only

//! What is done with the antenna of 125 kHz.

pub(crate) mod tape;

use core::{convert::Infallible, future::pending, iter::from_fn, pin::pin};

use embassy_futures::{
    select::{Either, select},
    yield_now,
};
use oxiflipper_kit::{
    Ending, Lasts, Part, Refusal, Try,
    rfid::{Card, Demodulation},
    signal::{Carrier, Pulse},
};
use oxiflipper_ports::{Blanking, Clock, Coil, Heard, Late, Loading, Reading, Watching};
use oxiflipper_rfid::{Progress, Reader, Writing};

use crate::{
    AppCards, Began, Host,
    news::Item,
    state::{Hears, Job, Thing, Work},
};

/// How many pulses a job takes from a driver at a time.
const PIECE: usize = 64;
/// How often something that has an end is begun again when its pulses came too late.
pub(crate) const TRIES: usize = 3;
/// How long the last pulses that a driver took may still go out, in milliseconds.
const TAIL: u64 = 50;

impl<H: Host> AppCards<'_, H> {
    pub(crate) async fn at_the_antenna(&self, coil: &mut dyn Coil) {
        while let Some((turn, job)) = self.job(Part::Rfid) {
            match job {
                // It ends by itself, because what was heard goes to the file first.
                Job::Hears(Hears::Record(file, field)) => self.record(coil, turn, &file, field).await,
                Job::Hears(hears) => {
                    select(self.changed(turn), self.hear(coil, hears)).await;
                }
                Job::Begun(work, lasts) => self.run(turn, pin!(self.do_with(coil, work, lasts))).await,
            }
        }
    }

    async fn hear(&self, coil: &mut dyn Coil, hears: Hears) -> Infallible {
        match hears {
            Hears::Cards(only) => self.hear_cards(coil, only).await,
            Hears::Field => self.feel_the_field(coil).await,
            Hears::Raw(field) => self.hear_all(coil, field).await,
            Hears::Record(..) | Hears::Keys => pending().await,
        }
    }

    /// The two ways take turns, and one that hears a card keeps its turn for as long as that is there.
    async fn hear_cards(&self, coil: &mut dyn Coil, only: Option<Demodulation>) -> Infallible {
        let clock = self.host.clock();
        self.state.borrow_mut().looks_again(clock.now());
        loop {
            for way in [Demodulation::Ask, Demodulation::Psk] {
                if only.is_none_or(|only| only == way) {
                    self.hear_one_way(coil, clock, way).await;
                    clock.sleep(Reader::PAUSE.into()).await;
                }
            }
        }
    }

    async fn hear_one_way(&self, coil: &mut dyn Coil, clock: &dyn Clock, way: Demodulation) {
        let patience = u64::from(Reader::PATIENCE);
        let settled = clock.now() + u64::from(Reader::SETTLE);
        let mut end = settled + patience;
        let mut reading = Reading::new(coil, way.field());
        let mut reader = Reader::new(way);
        // The first sign of a card gives it the time to be heard whole, but only once: noise can look like one.
        let mut has_begun = false;
        let mut pulses = [Pulse::low(0); PIECE];
        while let now = clock.now()
            && now < end
        {
            let heard = clock.within(end - now, || reading.hear(&mut pulses)).await;
            let now = clock.now();
            let card = match heard {
                Some(Heard::Pulses(count)) => pulses[..count].iter().filter_map(|pulse| reader.feed(*pulse)).last(),
                Some(Heard::Silence | Heard::Lost) => {
                    reader = Reader::new(way);
                    None
                }
                None => None,
            };
            if let Some(card) = card.filter(|_| now >= settled) {
                self.state.borrow_mut().sees(Thing::Card(card), now);
                self.app.wake();
                end = now + patience;
            } else {
                self.misses(patience, now);
            }
            if reader.hint().is_some() && !has_begun {
                has_begun = true;
                end = end.max(now + patience);
            }
            yield_now().await;
        }
    }

    pub(crate) fn misses(&self, patience: u64, now: u64) {
        self.state.borrow_mut().misses(patience, now);
        self.app.wake();
    }

    async fn feel_the_field(&self, coil: &mut dyn Coil) -> Infallible {
        /// How often to look at the frequency of a reader that stays, in milliseconds.
        const LOOKS: u64 = 100;
        /// In hertz. By less than this two measures of the same reader can differ.
        const OTHER: u32 = 1_000;

        let clock = self.host.clock();
        let mut watching = Watching::new(coil);
        loop {
            let known = self.state.borrow().field;
            clock.within(LOOKS, || watching.reader(known.is_some())).await;
            let now = watching.frequency();
            let is_other = match (known, now) {
                (Some(known), Some(now)) => known.abs_diff(now) > OTHER,
                (known, now) => known != now,
            };
            if is_other {
                self.with(|state| {
                    state.field = now;
                    state.news.push(Item::Field(now));
                });
            }
        }
    }

    async fn hear_all(&self, coil: &mut dyn Coil, field: Carrier) -> Infallible {
        let mut reading = Reading::new(coil, field);
        let mut pulses = [Pulse::low(0); PIECE];
        loop {
            let heard = reading.hear(&mut pulses).await;
            self.give(heard, &pulses).await;
        }
    }

    async fn do_with(&self, coil: &mut dyn Coil, work: Work, lasts: Lasts) -> Ending {
        let clock = self.host.clock();
        match work {
            Work::Card(card) => be(coil, &mut card.encoder()).await,
            Work::Load(count) => self.load(coil, count, lasts).await,
            Work::Play(file) => self.play(coil, &file, lasts).await,
            Work::Write(card) => self.write(coil, &card).await,
            Work::WriteT5577(gaps) => write_once(coil, clock, gaps).await,
            Work::WriteEm4305(image) => write_once(coil, clock, image.write(None)).await,
            Work::HoldField(frequency) => {
                let _field = Blanking::new(coil, &Began, Carrier { frequency, duty: HALF });
                pending().await
            }
            Work::Bare(count) => self.turn_the_coil(coil, count, lasts).await,
            Work::Ask(field, count) => self.ask(coil, field, count).await,
            Work::Key(_) | Work::WriteKey(_) => Ending::Refused(Refusal::NotPossible),
        }
    }

    async fn load(&self, coil: &mut dyn Coil, count: usize, lasts: Lasts) -> Ending {
        let place = self.place.lock().await;
        let rounds = Rounds::new(place.pulses(count), lasts);
        if rounds.left.is_none() {
            return be(coil, &mut { rounds }).await;
        }
        let mut loading = Loading::new(coil, &Began);
        loop {
            // The pulses count the waves of a reader, so before one is there they do not begin.
            loading.reader(false).await;
            if loading.load(&mut rounds.clone()).await.is_ok() {
                self.host.clock().sleep(TAIL).await;
                return Ending::Whole;
            }
            yield_now().await;
        }
    }

    async fn turn_the_coil(&self, coil: &mut dyn Coil, count: usize, lasts: Lasts) -> Ending {
        let place = self.place.lock().await;
        let rounds = Rounds::new(place.pulses(count), lasts);
        for _ in 0..TRIES {
            let Some(mut bare) = Blanking::bare(coil, &Began) else { break };
            if bare.write(&mut rounds.clone()).await.is_ok() {
                return Ending::Whole;
            }
        }
        Ending::Refused(Refusal::NotPossible)
    }

    async fn ask(&self, coil: &mut dyn Coil, field: Carrier, count: usize) -> Ending {
        let mut blanking = Blanking::new(coil, &Began, field);
        let place = self.place.lock().await;
        let was_late = blanking.write(&mut place.pulses(count)).await.is_err();
        drop(place);
        if was_late {
            self.give(Heard::Lost, &[]).await;
        }
        let mut pulses = [Pulse::low(0); PIECE];
        loop {
            let heard = blanking.hear(&mut pulses).await;
            self.give(heard, &pulses).await;
        }
    }

    /// Nobody knows which chip a blank has, so each try is for the other one.
    async fn write(&self, coil: &mut dyn Coil, card: &Card) -> Ending {
        let clock = self.host.clock();
        let Some(mut writing) = Writing::new(card) else { return Ending::Refused(Refusal::NotPossible) };
        let way = card.protocol().demodulation();
        let start = clock.now();
        loop {
            for is_t5577 in [true, false] {
                let heard = if is_t5577 {
                    let Some(gaps) = card.t5577().and_then(|image| image.write(None, None)) else { continue };
                    write_and_read(coil, clock, gaps, way).await
                } else {
                    let Some(image) = card.em4305() else { continue };
                    write_and_read(coil, clock, image.write(None), way).await
                };
                let how = match writing.judge(heard, (clock.now() - start) as u32) {
                    Progress::Written => return Ending::Whole,
                    Progress::Again if heard.is_some() => Try::Other,
                    Progress::Again => Try::Nothing,
                    Progress::Refused => Try::Refused,
                    Progress::Slow => Try::Slow,
                };
                self.say(Item::Tried(Part::Rfid, how));
                clock.sleep(Writing::PAUSE.into()).await;
            }
        }
    }
}

/// Of a carrier, in millionths.
const HALF: u32 = 500_000;

/// Is a card without an end.
async fn be(coil: &mut dyn Coil, pulses: &mut impl Iterator<Item = Pulse>) -> Ending {
    let mut loading = Loading::new(coil, &Began);
    // A reader reads a card again and again, so what came too late is only one time that it did not.
    while loading.load(pulses).await == Err(Late) {
        yield_now().await;
    }
    Ending::Whole
}

/// Writes a blank and does not look what came of it.
async fn write_once(coil: &mut dyn Coil, clock: &dyn Clock, gaps: impl Iterator<Item = Pulse> + Clone) -> Ending {
    for _ in 0..TRIES {
        let mut blanking = Blanking::new(coil, &Began, Demodulation::Ask.field());
        clock.sleep(Writing::HALT.into()).await;
        if blanking.write(&mut gaps.clone()).await.is_ok() {
            return Ending::Whole;
        }
        drop(blanking);
        clock.sleep(Writing::PAUSE.into()).await;
    }
    Ending::Refused(Refusal::NotPossible)
}

/// A blank is written at 125 kHz, whatever card it becomes. One that then turns the phase is heard in the other field, so
/// this one goes off in between.
async fn write_and_read(
    coil: &mut dyn Coil,
    clock: &dyn Clock,
    mut gaps: impl Iterator<Item = Pulse>,
    way: Demodulation,
) -> Option<Card> {
    {
        let mut blanking = Blanking::new(coil, &Began, Demodulation::Ask.field());
        clock.sleep(Writing::HALT.into()).await;
        // One that lost its place is not written whole, and that shows when it is read.
        let _ = blanking.write(&mut gaps).await;
        if way == Demodulation::Ask {
            return believe(async |into| blanking.hear(into).await, clock, way, 0).await;
        }
    }
    let mut reading = Reading::new(coil, way.field());
    believe(async |into| reading.hear(into).await, clock, way, Reader::SETTLE.into()).await
}

/// The card that is heard, once the field was on for so many milliseconds.
async fn believe(
    mut hear: impl AsyncFnMut(&mut [Pulse]) -> Heard,
    clock: &dyn Clock,
    way: Demodulation,
    settle: u64,
) -> Option<Card> {
    let from = clock.now() + settle;
    let end = from + u64::from(Writing::READ_BACK);
    let mut reader = Reader::new(way);
    let mut pulses = [Pulse::low(0); PIECE];
    while let now = clock.now()
        && now < end
    {
        let heard = clock.within(end - now, || hear(&mut pulses)).await?;
        if let Heard::Pulses(count) = heard
            && clock.now() >= from
            && let Some(card) = pulses[..count].iter().find_map(|pulse| reader.feed(*pulse))
        {
            return Some(card);
        }
        yield_now().await;
    }
    None
}

/// The pulses of an app, as often as it wants them.
#[derive(Clone)]
struct Rounds<I> {
    all: I,
    now: I,
    /// How often they come after this time. None is without an end.
    left: Option<u16>,
}

impl<I: Iterator<Item = Pulse> + Clone> Rounds<I> {
    fn new(all: I, lasts: Lasts) -> Self {
        Self { now: all.clone(), all, left: times(lasts).map(|times| times - 1) }
    }
}

/// At least once. None is without an end.
fn times(lasts: Lasts) -> Option<u16> {
    match lasts {
        Lasts::Once => Some(1),
        Lasts::Times(times) => Some(times.max(1)),
        Lasts::WhileHeld | Lasts::UntilStopped => None,
    }
}

impl<I: Iterator<Item = Pulse> + Clone> Iterator for Rounds<I> {
    type Item = Pulse;

    fn next(&mut self) -> Option<Pulse> {
        if let Some(pulse) = self.now.next() {
            return Some(pulse);
        }
        if let Some(left) = &mut self.left {
            *left = left.checked_sub(1)?;
        }
        self.now = self.all.clone();
        self.now.next()
    }
}
