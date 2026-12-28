// SPDX-License-Identifier: GPL-3.0-only

//! The calls of the app. Its rights and its key were looked at before, by whoever passes them on. What is left is what the
//! hardware can do, who has it, and the lock.

use core::future::poll_fn;
use core::task::Poll;

use oxiflipper_calls::{KeyUse, RfidUse, Row, WireUse, Writer};
use oxiflipper_ibutton::{Chip, Rom};
use oxiflipper_kit::{
    Ban, By, Ending, KeyRole, Lasts, Missing, PULSES, Part, Refusal, WireTalk,
    rfid::t5577,
    signal::{Carrier, Level, Pulse},
};
use oxiflipper_ports::Files;
use oxiflipper_rfid::Writing;
use oxiflipper_sandbox::Drivers;

use crate::{
    AppCards, Hold, Host,
    antenna::tape::{of_card, path},
    host::Served,
    news::Item,
    state::{Bench, Hears, Wire, Work, line},
    wire,
};

/// What does the app's work. When it is dropped, so is all that the app began, and it is at rest as soon as
/// [`AppCards::keep`] is polled the next time.
pub struct Hand<'a, 'm, H: Host> {
    cards: &'a AppCards<'m, H>,
    coming: Option<Coming<'a, 'm, H>>,
}

/// Pulses that come from the app in pieces. No job runs until the last one is here.
struct Coming<'a, 'm, H: Host> {
    sends: Sends,
    count: usize,
    /// What a key began before them, which ended for them.
    had_begun: bool,
    hold: Hold<'a, 'm, H>,
}

/// What the pulses of an app are for. It is the same in all of the pieces.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sends {
    Ask(Carrier),
    Load(Lasts),
    Bare(Lasts),
}

impl Sends {
    const fn work(self, count: usize) -> (Work, Lasts) {
        match self {
            Self::Ask(field) => (Work::Ask(field, count), Lasts::UntilStopped),
            Self::Load(lasts) => (Work::Load(count), lasts),
            Self::Bare(lasts) => (Work::Bare(count), lasts),
        }
    }

    fn is_good(self, pulses: &mut dyn Iterator<Item = Pulse>) -> bool {
        match self {
            Self::Ask(_) => true,
            Self::Load(_) => takes_time(pulses),
            Self::Bare(_) => is_good_for_the_coil(pulses),
        }
    }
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

    fn begin(&self, part: Part, work: Work, lasts: Lasts) -> Result<(), Refusal> {
        let cards = self.cards;
        cards.with(|state| state.begin(&cards.host, part, work, lasts))
    }

    /// Takes a piece of the pulses that go out, and begins once all of them are here and make sense.
    async fn send(&mut self, sends: Sends, pulses: Row<'_, Pulse>, goes_on: bool) -> Result<(), Refusal> {
        let cards = self.cards;
        let mut coming = match self.coming.take_if(|coming| coming.sends == sends) {
            Some(coming) => coming,
            None => {
                self.give_up();
                // They come into the memory of what the key before began.
                let had_begun = cards.with(|state| {
                    state.claim(&cards.host, Part::Rfid)?;
                    Ok(state.quiet())
                })?;
                Coming { sends, count: 0, had_begun, hold: cards.hold().await }
            }
        };
        let at = coming.count;
        coming.count += pulses.len();
        let has_room = coming.count <= PULSES;
        if has_room {
            coming.hold.place.put(at, pulses.values());
            if goes_on {
                self.coming = Some(coming);
                return Ok(());
            }
        }
        let is_good = has_room && sends.is_good(&mut coming.hold.place.pulses(coming.count));
        let (work, lasts) = sends.work(coming.count);
        let result = if is_good { self.begin(Part::Rfid, work, lasts) } else { Err(Refusal::NotPossible) };
        self.end(coming, result.is_ok());
        result
    }

    /// The app went on with something else before all of its pulses were here, so they are none.
    fn give_up(&mut self) {
        if let Some(coming) = self.coming.take() {
            self.end(coming, false);
        }
    }

    fn end(&self, coming: Coming<'_, '_, H>, has_begun: bool) {
        let Coming { had_begun, hold, .. } = coming;
        drop(hold);
        self.cards.with(|state| {
            if had_begun && !has_begun {
                state.news.push(Item::Ended(Part::Rfid, Ending::Stopped));
            }
            state.settle();
        });
    }

    async fn save(&self, file: &str) -> Result<(), Refusal> {
        let cards = self.cards;
        {
            let state = cards.state.borrow();
            if state.is_locked {
                return Err(Refusal::NotAllowed(Ban::Locked));
            }
            // What was begun, and what the other part records, have the memory.
            let user = state.user.filter(|user| state.is_begun() || *user != Part::ContactKey);
            if let Some(user) = user {
                return Err(Refusal::InUse(By::App(user)));
            }
        }
        let hold = cards.hold().await;
        let image = hold.place.image().ok_or(Refusal::Missing(Missing::Card))?;
        let file = line(file);
        let mut files = Files::new(cards.host.card());
        let mut saving = files.save(path(&file)?).await.map_err(of_card)?;
        saving.write_text(image.lines()).await.map_err(of_card)?;
        saving.finish().await.map_err(of_card)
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
        let is_possible = |is_so: bool| if is_so { Ok(()) } else { Err(Refusal::NotPossible) };
        if !matches!(ask, RfidUse::Ask { .. } | RfidUse::BePulses { .. } | RfidUse::SendPulses { .. }) {
            self.give_up();
        }
        let hears = |hears| self.listen(Part::Rfid, hears);
        let begins = |work, lasts| self.begin(Part::Rfid, work, lasts);
        match ask {
            RfidUse::Read => hears(Hears::Cards(None)),
            RfidUse::ReadOnly(how) => hears(Hears::Cards(Some(how))),
            RfidUse::WatchField => hears(Hears::Field),
            RfidUse::Listen(field) => {
                is_possible(is_field(field))?;
                hears(Hears::Raw(field))
            }
            RfidUse::Record { file, field } => {
                is_possible(is_field(field))?;
                hears(Hears::Record(line(file), field))
            }
            RfidUse::Be(card) => begins(Work::Card(card), Lasts::UntilStopped),
            RfidUse::Write(card) => {
                let has_chip = card.t5577().is_some() || card.em4305().is_some();
                is_possible(has_chip && Writing::new(&card).is_some())?;
                begins(Work::Write(card), Lasts::UntilStopped)
            }
            RfidUse::WriteT5577 { image, old, new } => {
                let gaps = image.write(old, new).ok_or(Refusal::NotPossible)?;
                begins(Work::WriteT5577(gaps), Lasts::Once)
            }
            RfidUse::WriteEm4305(image) => begins(Work::WriteEm4305(image), Lasts::Once),
            RfidUse::WriteBlocks { blocks, password } => {
                let mut room = [t5577::Block { page: t5577::Page::First, at: 0, data: 0 }; BLOCKS];
                is_possible(blocks.len() <= BLOCKS)?;
                let blocks = blocks.copy_to(&mut room);
                let gaps = t5577::write_blocks(blocks, password).ok_or(Refusal::NotPossible)?;
                begins(Work::WriteT5577(gaps), Lasts::Once)
            }
            RfidUse::LockBlock { block: t5577::Block { page, at, data }, password } => {
                let gaps = t5577::write_block(page, at, data, true, password).ok_or(Refusal::NotPossible)?;
                begins(Work::WriteT5577(gaps), Lasts::Once)
            }
            RfidUse::HoldField(frequency) => {
                is_possible((100_000..=150_000).contains(&frequency))?;
                begins(Work::HoldField(frequency), Lasts::UntilStopped)
            }
            RfidUse::Play { file, lasts } => begins(Work::Play(line(file)), lasts),
            RfidUse::Ask { field, pulses, goes_on } => {
                is_possible(is_field(field))?;
                self.send(Sends::Ask(field), pulses, goes_on).await
            }
            RfidUse::BePulses { pulses, lasts, goes_on } => self.send(Sends::Load(lasts), pulses, goes_on).await,
            RfidUse::SendPulses { pulses, lasts, goes_on } => self.send(Sends::Bare(lasts), pulses, goes_on).await,
        }
    }

    async fn contact_key(&mut self, ask: KeyUse<'_>) -> Result<(), Refusal> {
        self.give_up();
        let begins = |work| self.begin(Part::ContactKey, work, Lasts::UntilStopped);
        match ask {
            KeyUse::Read => self.listen(Part::ContactKey, Hears::Keys),
            KeyUse::Save(file) => self.save(file).await,
            KeyUse::Be(role) => begins(Work::Key(role.into())),
            KeyUse::Write(KeyRole::Key(key)) if !matches!(key, oxiflipper_kit::ContactKey::Dallas(_)) => {
                Err(Refusal::NotPossible)
            }
            KeyUse::Write(role) => begins(Work::WriteKey(role.into())),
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
                self.ask(async |master| wire::talk(master, how, write, read, to).await).await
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

/// What [`t5577::write_blocks`] takes at most.
const BLOCKS: usize = 9;

/// Whether the device can make a field like this. One that is never off for a part of its waves would be no wave.
const fn is_field(Carrier { frequency, duty }: Carrier) -> bool {
    matches!(frequency, 10_000..=1_000_000) && matches!(duty, 1..=990_000)
}

/// What takes none would be over and begin again without an end.
fn takes_time(mut pulses: &mut dyn Iterator<Item = Pulse>) -> bool {
    Iterator::any(&mut pulses, |pulse| pulse.length() > 0)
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
