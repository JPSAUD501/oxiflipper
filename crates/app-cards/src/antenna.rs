// SPDX-License-Identifier: GPL-3.0-only

//! What is done with the antenna of 125 kHz.

use core::{convert::Infallible, pin::pin};

use embassy_futures::{select::select, yield_now};
use oxiflipper_kit::{
    Ending, Lasts, OnCoil, Part, Refusal,
    signal::{Carrier, Pulse},
};
use oxiflipper_ports::{Blanking, Coil, Ear, Heard, Listening, Loading, Reading, Watching};
use oxiflipper_rfid::Writing;

use crate::{
    AppCards, Began, Host,
    news::Item,
    place::Train,
    state::{Hears, Job, Work},
};

/// How many pulses a job takes from a driver at a time.
const PIECE: usize = 64;
/// How often something that has an end is begun again when its pulses came too late.
const TRIES: usize = 3;
/// How long the last pulses that a driver took may still go out, in milliseconds.
const TAIL: u64 = 50;

impl<H: Host> AppCards<'_, H> {
    pub(crate) async fn at_the_antenna(&self, coil: &mut dyn Coil) {
        while let Some((turn, job)) = self.job(Part::Rfid) {
            match job {
                Job::Hears(Hears::Raw(field)) => {
                    let mut reading = Reading::new(coil, field);
                    select(self.changed(turn), self.give_all(async |into| reading.hear(into).await)).await;
                }
                Job::Hears(_) => {
                    select(self.changed(turn), self.feel_the_field(coil)).await;
                }
                Job::Begun(work) => self.run(turn, pin!(self.do_with(coil, work))).await,
            }
        }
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

    async fn give_all(&self, mut hear: impl AsyncFnMut(&mut [Pulse]) -> Heard) -> Infallible {
        let mut pulses = [Pulse::low(0); PIECE];
        loop {
            let heard = hear(&mut pulses).await;
            self.give(heard, &pulses).await;
        }
    }

    pub(crate) async fn give_all_of(&self, ear: &mut dyn Ear, silence: u32) -> Infallible {
        let mut listening = Listening::new(ear, silence);
        self.give_all(async |into| listening.hear(into).await).await
    }

    async fn do_with(&self, coil: &mut dyn Coil, work: Work) -> Ending {
        let place = self.place.lock().await;
        let times = if let Work::Antenna(OnCoil::Ask(_)) = work { Lasts::Once } else { work.lasts() };
        let mut train = place.train(self.state.borrow().length, times);
        match work {
            Work::Antenna(OnCoil::Load(Lasts::WhileHeld | Lasts::UntilStopped)) => {
                // A reader reads a card again and again, so what came too late is only one time that it did not.
                Loading::new(coil, &Began).load(&mut train).await;
                Ending::Whole
            }
            Work::Antenna(OnCoil::Load(_)) => {
                let mut loading = Loading::new(coil, &Began);
                loop {
                    // The pulses count the waves of a reader, so before one is there they do not begin.
                    loading.reader(false).await;
                    if loading.load(&mut train.clone()).await == 0 {
                        self.host.clock().sleep(TAIL).await;
                        return Ending::Whole;
                    }
                    yield_now().await;
                }
            }
            Work::Antenna(OnCoil::Bare(_)) => {
                for _ in 0..TRIES {
                    let Some(mut bare) = Blanking::bare(coil, &Began) else { break };
                    if bare.write(&mut train.clone()).await.is_ok() {
                        return Ending::Whole;
                    }
                }
                Ending::Refused(Refusal::NotPossible)
            }
            Work::Antenna(OnCoil::Ask(field)) => match self.ask(coil, field, &mut train).await {},
            Work::Say | Work::Be(_) => Ending::Refused(Refusal::NotPossible),
        }
    }

    /// The chip of a card counts from when its field is there, and this rest before the first gap is longer than any time
    /// in a command. So each of these begins a command of its own, whatever went out before.
    async fn ask(&self, coil: &mut dyn Coil, field: Carrier, train: &mut Train<'_>) -> Infallible {
        let clock = self.host.clock();
        clock.sleep(Writing::HALT.into()).await;
        let mut blanking = Blanking::new(coil, &Began, field);
        clock.sleep(Writing::WAKE.into()).await;
        if blanking.write(train).await.is_err() {
            self.give(Heard::Lost, &[]).await;
        }
        self.give_all(async |into| blanking.hear(into).await).await
    }
}
