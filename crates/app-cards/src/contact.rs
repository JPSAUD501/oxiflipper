// SPDX-License-Identifier: GPL-3.0-only

//! What is done with the pins for contact keys.

use core::{
    convert::Infallible,
    future::poll_fn,
    pin::pin,
    sync::atomic::{AtomicBool, Ordering},
    task::{Context, Poll},
};

use embassy_futures::{join::join, select::select};
use oxiflipper_edges::Slot;
use oxiflipper_ibutton::{Dallas, Rom, Served, Slave};
use oxiflipper_kit::{By, Ending, Part, Refusal};
use oxiflipper_ports::{Answering, Contact, Late, contact::Pull};

use crate::{
    AppCards, Began, Host,
    host::Master,
    news::Item,
    state::{Asks, Job, Work},
    wire,
};

/// How often to look whether a reader asked, in milliseconds.
const TELLS: u64 = 50;
/// What ends the pulses that belong together, in microseconds.
const SILENCE: u32 = 5_000;

impl<H: Host> AppCards<'_, H> {
    pub(crate) async fn at_the_contact<C: Contact>(&self, contact: &mut C) {
        while let Some((turn, job)) = self.job(Part::ContactKey) {
            match job {
                Job::Hears(_) => {
                    select(self.changed(turn), self.hear_key(contact)).await;
                }
                Job::Begun(work) => self.run(turn, pin!(self.be(contact, work))).await,
            }
        }
    }

    /// Hears the key that is there, and asks it what the app wants to know. A key lives of the wire, so what is there
    /// stays as it is between two of these.
    async fn hear_key<C: Contact>(&self, contact: &mut C) -> Infallible {
        loop {
            select(self.asked(), self.give_all_of(contact.ear(), SILENCE)).await;
            let asks = self.state.borrow().asks;
            let mut wire = OnContact(contact);
            let did = match asks {
                Asks::Talk { how, write, read } => {
                    let place = &mut *self.place.lock().await;
                    place.of_key = 0;
                    let (say, hear) = place.memory.split_at_mut(write);
                    let mut places = hear[..read].iter_mut();
                    wire::talk(&mut wire, how, say, read, &mut |byte| {
                        if let Some(place) = places.next() {
                            *place = byte;
                        }
                    })
                    .await
                    .map(|()| false)
                }
                Asks::Bit(bit, speed) => wire::bit(&mut wire, bit, speed).await,
                Asks::Nothing | Asks::Did(_) => continue,
            };
            self.with(|state| state.asks = Asks::Did(did));
        }
    }

    async fn asked(&self) {
        poll_fn(|cx| {
            self.runner.register(cx.waker());
            if let Asks::Talk { .. } | Asks::Bit(..) = self.state.borrow().asks {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        })
        .await;
    }

    async fn be<C: Contact>(&self, contact: &mut C, work: Work) -> Ending {
        let clock = self.host.clock();
        let mut place = self.place.lock().await;
        let Work::Be(number) = work else {
            let train = place.train(self.state.borrow().length, work.lasts());
            while contact.talk(&Began, &mut train.clone()).await == Err(Late) {}
            return Ending::Whole;
        };
        let (key, size) = (Dallas::of(Rom(number)), place.of_key);
        let Some(slave) = Slave::new(key, &mut place.memory[..size]) else {
            return Ending::Refused(Refusal::NotPossible);
        };
        let is_served = AtomicBool::new(false);
        let mut answers = Answers { slave, is_served: &is_served };
        let telling = async {
            loop {
                clock.sleep(TELLS).await;
                if is_served.swap(false, Ordering::Relaxed) {
                    self.say(Item::Served);
                }
            }
        };
        let (never, ()) = join(contact.be(&Began, &mut answers), telling).await;
        match never {}
    }
}

/// The contact as one more wire with chips on it.
struct OnContact<'c, C>(&'c mut C);

impl<C: Contact> Master for OnContact<'_, C> {
    async fn slot(&mut self, Slot { low, look, rest }: Slot) -> bool {
        self.0.pull(Pull { low, look, rest }).await
    }

    /// Whoever takes the contact ends the job.
    fn poll_lost(&mut self, _: &mut Context<'_>) -> Poll<By> {
        Poll::Pending
    }
}

/// Notes when somebody took the number of the key.
struct Answers<'a> {
    slave: Slave<'a>,
    is_served: &'a AtomicBool,
}

impl Answering for Answers<'_> {
    fn answer(&self) -> Option<u32> {
        oxiflipper_edges::Key::answer(&self.slave)
    }

    fn rose(&mut self, low: u32) -> Option<oxiflipper_ports::Hold> {
        let hold = oxiflipper_edges::Key::rose(&mut self.slave, low);
        if self.slave.news() == Some(Served::Identified) {
            self.is_served.store(true, Ordering::Relaxed);
        }
        hold
    }

    fn missed(&mut self) {
        oxiflipper_edges::Key::missed(&mut self.slave);
    }

    fn is_fast(&self) -> bool {
        oxiflipper_edges::Key::is_fast(&self.slave)
    }
}
