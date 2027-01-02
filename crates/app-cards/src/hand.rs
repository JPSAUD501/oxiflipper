// SPDX-License-Identifier: GPL-3.0-only

//! The calls of the app. Its rights and its key were looked at before, by whoever passes them on. What is left is what the
//! hardware can do, who has it, and the lock.

use core::future::poll_fn;
use core::task::Poll;

use oxiflipper_calls::{KeyUse, Piece, RfidUse, WireUse, Writer};
use oxiflipper_ibutton::{Chip, Dallas, Rom};
use oxiflipper_kit::{
    Ban, By, Ending, Lasts, OnCoil, Part, Refusal, WireTalk,
    rfid::Waves,
    signal::{Level, Pulse},
};
use oxiflipper_sandbox::{Can, Drivers};

use crate::{
    AppCards, Hold, Host,
    host::Served,
    news::Item,
    place::Place,
    state::{Asks, Bench, Hears, Wire, Work},
    wire,
};

/// What does the app's work. When it is dropped, so is all that the app began, and it is at rest as soon as
/// [`AppCards::keep`] is polled the next time.
pub struct Hand<'a, 'm, H: Host> {
    cards: &'a AppCards<'m, H>,
    coming: Option<Coming<'a, 'm, H>>,
}

/// What goes out comes from the app in pieces. No job runs until the last one is here.
struct Coming<'a, 'm, H: Host> {
    work: Work,
    count: usize,
    /// What a key began before them, which ended for them.
    had_begun: bool,
    hold: Hold<'a, 'm, H>,
}

impl<'a, 'm, H: Host> Hand<'a, 'm, H> {
    pub(crate) const fn new(cards: &'a AppCards<'m, H>) -> Self {
        Self { cards, coming: None }
    }
}

impl<H: Host> Drop for Hand<'_, '_, H> {
    fn drop(&mut self) {
        self.cards.with(|state| [Part::Rfid, Part::ContactKey, Part::OneWire].map(|part| state.drop_part(part)));
    }
}

/// Somebody else needed the bench before the app had it.
const TAKEN: Refusal = Refusal::InUse(By::Other);

/// What the coil can take without a wave, which is a current that only its wire holds back. In microseconds: a stripe that
/// is pulled as slowly as a reader takes it turns every 2 to 3 ms.
const LONGEST_ON: u32 = 5_000;

impl<H: Host> Hand<'_, '_, H> {
    fn listen(&self, part: Part, hears: Hears) -> Result<(), Refusal> {
        let cards = self.cards;
        cards.with(|state| state.listen(&cards.host, part, hears))
    }

    /// Takes a piece of what goes out, and begins once all of it is here and makes sense.
    async fn send(&mut self, work: Work, Piece { bytes, is_first, is_last }: Piece<'_>) -> Result<(), Refusal> {
        let cards = self.cards;
        let before = self.coming.take_if(|coming| !is_first && coming.work == work);
        self.give_up();
        let mut coming = match before {
            Some(coming) => coming,
            None if !is_first => return Err(Refusal::NotPossible),
            None => {
                // It comes into the memory of what the key before began.
                let had_begun = cards.with(|state| {
                    state.claim(&cards.host, work.part())?;
                    Ok(state.quiet())
                })?;
                Coming { work, count: 0, had_begun, hold: cards.hold().await }
            }
        };
        let (at, place) = (coming.count, &mut coming.hold.place);
        coming.count += bytes.len();
        let room = place.memory.get_mut(at..coming.count);
        let has_room = room.map(|room| room.copy_from_slice(bytes)).is_some();
        if has_room && !is_last {
            self.coming = Some(coming);
            return Ok(());
        }
        let is_good = has_room && is_good(work, coming.count, place);
        let result = if is_good {
            cards.with(|state| {
                state.length = coming.count;
                state.begin(&cards.host, work)
            })
        } else {
            Err(Refusal::NotPossible)
        };
        self.end(coming, result.is_ok());
        result
    }

    /// The app went on with something else before all of it was here, so it is nothing.
    fn give_up(&mut self) {
        if let Some(coming) = self.coming.take() {
            self.end(coming, false);
        }
    }

    fn end(&self, coming: Coming<'_, '_, H>, has_begun: bool) {
        let Coming { work, had_begun, hold, .. } = coming;
        drop(hold);
        self.cards.with(|state| {
            if had_begun && !has_begun {
                state.news.push(Item::Ended(work.part(), Ending::Stopped));
            }
            state.settle();
        });
    }

    /// Waits until the job at the contact did this. The bytes that are written are in the place, and so are those that it
    /// read, right after them.
    async fn ask_the_key(&self, asks: Asks) -> Result<bool, Refusal> {
        self.cards.with(|state| state.asks = asks);
        poll_fn(|cx| {
            self.cards.hand.register(cx.waker());
            let state = &mut *self.cards.state.borrow_mut();
            if let Asks::Did(did) = state.asks {
                state.asks = Asks::Nothing;
                return Poll::Ready(did);
            }
            match self.listens_to_keys(state.is_locked, state.hears, state.is_begun()) {
                Ok(()) => Poll::Pending,
                Err(refusal) => {
                    state.asks = Asks::Nothing;
                    Poll::Ready(Err(refusal))
                }
            }
        })
        .await
    }

    /// Whether there is a job that answers.
    fn listens_to_keys(&self, is_locked: bool, hears: Option<Hears>, is_begun: bool) -> Result<(), Refusal> {
        match hears {
            _ if is_locked => Err(Refusal::NotAllowed(Ban::Locked)),
            Some(Hears::Contact) if !is_begun => Ok(()),
            _ => Err(Refusal::NotAllowed(Ban::Key)),
        }
    }

    async fn talk_to_a_key(
        &self,
        how: WireTalk,
        write: &[u8],
        read: usize,
        to: &mut Writer<'_>,
    ) -> Result<(), Refusal> {
        {
            let state = self.cards.state.borrow();
            self.listens_to_keys(state.is_locked, state.hears, state.is_begun())?;
        }
        let end = write.len() + read;
        {
            let place = &mut *self.cards.place.lock().await;
            let room = place.memory.get_mut(..end).ok_or(Refusal::NotPossible)?;
            room[..write.len()].copy_from_slice(write);
        }
        self.ask_the_key(Asks::Talk { how, write: write.len(), read }).await?;
        to.raw(&self.cards.place.lock().await.memory[write.len()..end]);
        Ok(())
    }

    /// What is in the key that the device was. While it is one, its memory changes with each answer.
    async fn memory(&self, at: usize, read: usize, to: &mut Writer<'_>) -> Result<(), Refusal> {
        let cards = self.cards;
        {
            let state = cards.state.borrow();
            if state.is_locked {
                return Err(Refusal::NotAllowed(Ban::Locked));
            }
            if let Some(user) = state.user.filter(|_| state.is_begun()) {
                return Err(Refusal::InUse(By::App(user)));
            }
        }
        let hold = cards.hold().await;
        let Place { memory, of_key } = &*hold.place;
        let left = memory[..*of_key].get(at..).unwrap_or_default();
        to.put(&left[..left.len().min(read)]);
        Ok(())
    }

    /// Takes the pin, and the bench if that takes it, from whatever the app had on a wire before.
    async fn wire(
        &self,
        needs_bench: bool,
        make: impl AsyncFnOnce(&H, Option<H::Bench>) -> Result<Wire<H>, Refusal>,
    ) -> Result<(), Refusal> {
        let cards = self.cards;
        cards.with(|state| {
            if state.is_locked {
                return Err(Refusal::NotAllowed(Ban::Locked));
            }
            state.drop_part(Part::OneWire);
            if needs_bench { state.claim(&cards.host, Part::OneWire) } else { Ok(()) }
        })?;
        let made = async {
            let bench = if needs_bench { Some(self.bench().await?) } else { None };
            make(&cards.host, bench).await
        };
        let made = made.await;
        cards.with(|state| {
            let done = match made {
                Ok(_) if state.is_locked => Err(Refusal::NotAllowed(Ban::Locked)),
                Ok(_) if needs_bench && state.user != Some(Part::OneWire) => Err(TAKEN),
                Ok(wire) => {
                    state.wire = wire;
                    return Ok(());
                }
                Err(refusal) => Err(refusal),
            };
            state.drop_part(Part::OneWire);
            done
        })
    }

    /// The bench that was claimed for the wire, once the last job gave it back. Somebody else can take it until then.
    async fn bench(&self) -> Result<H::Bench, Refusal> {
        poll_fn(|cx| {
            self.cards.hand.register(cx.waker());
            let mut state = self.cards.state.borrow_mut();
            if state.user != Some(Part::OneWire) {
                return Poll::Ready(Err(TAKEN));
            }
            match core::mem::replace(&mut state.bench, Bench::OnWire) {
                Bench::Here(bench) => Poll::Ready(Ok(bench)),
                other => {
                    state.bench = other;
                    Poll::Pending
                }
            }
        })
        .await
    }

    async fn ask<T>(&self, work: impl AsyncFnOnce(&mut H::Master) -> Result<T, Refusal>) -> Result<T, Refusal> {
        let cards = self.cards;
        let mut master = cards.with(|state| {
            if state.is_locked {
                return Err(Refusal::NotAllowed(Ban::Locked));
            }
            match core::mem::replace(&mut state.wire, Wire::Out(None)) {
                Wire::Master(master) => Ok(master),
                other => {
                    let is_chip = matches!(other, Wire::Chip(_));
                    state.wire = other;
                    Err(if is_chip { Refusal::NotPossible } else { Refusal::NotAllowed(Ban::Key) })
                }
            }
        })?;
        let done = work(&mut master).await;
        let lost = wire::lost(&mut master).await;
        cards.with(|state| {
            let by = lost.or(if let Wire::Out(by) = state.wire { by } else { None });
            state.wire = Wire::Master(master);
            if let Some(by) = by {
                state.lose_wire(by);
            }
        });
        done
    }
}

impl<H: Host> Drivers for Hand<'_, '_, H> {
    const CAN: Can = Can::RFID.or(Can::CONTACT_KEY).or(Can::ONE_WIRE);

    async fn stop(&mut self, part: Part) {
        self.give_up();
        self.cards.with(|state| state.drop_part(part));
        self.cards.at_rest().await;
    }

    async fn keep_sending(&mut self, part: Part) -> Result<(), Refusal> {
        self.give_up();
        match part {
            Part::Rfid | Part::ContactKey => self.cards.with(|state| state.keep(&self.cards.host, part)),
            _ => Err(Refusal::NotPossible),
        }
    }

    async fn rfid(&mut self, ask: RfidUse<'_>) -> Result<(), Refusal> {
        let hears = match ask {
            RfidUse::Send { how, piece } => return self.send(Work::Antenna(how), piece).await,
            RfidUse::WatchField => Hears::Field,
            RfidUse::Listen(field) => Hears::Raw(field),
        };
        self.give_up();
        self.listen(Part::Rfid, hears)
    }

    async fn contact_key(&mut self, ask: KeyUse<'_>, to: &mut Writer<'_>) -> Result<(), Refusal> {
        match ask {
            KeyUse::Say(piece) => return self.send(Work::Say, piece).await,
            KeyUse::Be { number, piece } => return self.send(Work::Be(number), piece).await,
            _ => self.give_up(),
        }
        match ask {
            KeyUse::Talk { how, write, read } => self.talk_to_a_key(how, write, read.into(), to).await,
            KeyUse::Bit { bit, speed } => self.ask_the_key(Asks::Bit(bit, speed)).await.map(|bit| to.put(bit)),
            KeyUse::Memory { at, read } => self.memory(at.into(), read.into(), to).await,
            _ => self.listen(Part::ContactKey, Hears::Contact),
        }
    }

    async fn one_wire(&mut self, ask: WireUse<'_>, to: &mut Writer<'_>) -> Result<(), Refusal> {
        self.give_up();
        match ask {
            WireUse::Open(pin) => {
                let needs_bench = self.cards.host.is_on_bench(pin);
                let make = async |host: &H, bench| Ok(Wire::Master(host.open(pin, bench).await?));
                self.wire(needs_bench, make).await
            }
            WireUse::Talk { how, write, read } => {
                if how.pause > WireTalk::LONGEST_PAUSE {
                    return Err(Refusal::NotPossible);
                }
                self.ask(async |master| wire::talk(master, how, write, read.into(), &mut |byte| to.raw(&[byte])).await)
                    .await
            }
            WireUse::Bit { bit, speed } => {
                self.ask(async |master| wire::bit(master, bit, speed).await).await.map(|bit| to.put(bit))
            }
            WireUse::Next { which, after } => {
                self.ask(async |master| wire::next(master, which, after).await).await.map(|number| to.put(number))
            }
            WireUse::Be { pin, number, knows_overdrive, commands } => {
                let chip = Chip::new(Rom(number), knows_overdrive, commands.as_slice());
                let chip = &chip.ok_or(Refusal::NotPossible)?;
                let make = async |host: &H, bench: Option<H::Bench>| {
                    let bench = bench.ok_or(Refusal::InUse(By::Other))?;
                    Ok(Wire::Chip(host.be(pin, bench, chip).await?))
                };
                self.wire(true, make).await
            }
            WireUse::Answer { code, says } => self.cards.with(|state| match &mut state.wire {
                _ if state.is_locked => Err(Refusal::NotAllowed(Ban::Locked)),
                Wire::Chip(chip) => {
                    if chip.say(code, says) {
                        Ok(())
                    } else {
                        Err(Refusal::NotPossible)
                    }
                }
                Wire::None | Wire::Master(_) | Wire::Out(_) => Err(Refusal::NotAllowed(Ban::Key)),
            }),
        }
    }
}

/// Whether the hardware can do what is in so many bytes of the place. What begins again and again and takes no time, or is
/// always the same, would be over without an end.
fn is_good(work: Work, count: usize, place: &mut Place<'_>) -> bool {
    place.of_key = 0;
    if let Work::Be(number) = work {
        let size = Dallas::of(Rom(number)).model.memory().map_or(0, |(_, size)| size);
        if count > size {
            return false;
        }
        place.memory[count..size].fill(0);
        place.of_key = size;
        return true;
    }
    let has = |level| move |pulse: Pulse| pulse.level() == level;
    let mut train = place.train(count, Lasts::Once);
    count.is_multiple_of(Waves::SIZE)
        && match work {
            Work::Antenna(OnCoil::Ask(_)) => true,
            Work::Antenna(OnCoil::Bare(_)) => is_good_for_the_coil(&mut train),
            _ => train.clone().any(has(Level::High)) && train.any(has(Level::Low)),
        }
}

/// Whether the current ends each time after [`LONGEST_ON`], also where the pulses begin again, and goes on for at most
/// three quarters of all the time.
fn is_good_for_the_coil(pulses: &mut dyn Iterator<Item = Pulse>) -> bool {
    let (mut on, mut off) = (0u64, 0u64);
    let (mut now, mut first, mut longest) = (0u64, None, 0u64);
    for pulse in pulses {
        let length = u64::from(pulse.length());
        if pulse.level() == Level::High {
            (on, now) = (on + length, now + length);
            longest = longest.max(now);
        } else if length > 0 {
            off += length;
            first.get_or_insert(now);
            now = 0;
        }
    }
    longest.max(now + first.unwrap_or(0)) <= u64::from(LONGEST_ON) && off > 0 && on <= 3 * off
}
