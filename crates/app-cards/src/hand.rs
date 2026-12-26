// SPDX-License-Identifier: GPL-3.0-only

//! The calls of the app. Its rights and its key were looked at before, by whoever passes them on. What is left is what the
//! hardware can do, who has it, and the lock.

use core::future::poll_fn;
use core::task::Poll;

use oxiflipper_calls::{KeyUse, RfidUse, WireAnswer, WireUse};
use oxiflipper_ibutton::{Chip, Command, Rom};
use oxiflipper_kit::{
    Ban, By, Ending, KeyRole, Lasts, Missing, PULSES, Part, Refusal, WireTalk,
    rfid::t5577,
    signal::{Carrier, Level, Pulse},
};
use oxiflipper_ports::Files;
use oxiflipper_rfid::Writing;
use oxiflipper_sandbox::{Drivers, Train};

use crate::{
    AppCards, Host,
    antenna::tape::{of_card, path},
    host::Served,
    news::Item,
    state::{Bench, Hears, State, Wire, Work, line},
    wire,
};

/// What does the app's work. When it is dropped, so is all that the app began, and it is at rest as soon as
/// [`AppCards::keep`] is polled the next time.
pub struct Hand<'a, 'm, H: Host> {
    cards: &'a AppCards<'m, H>,
}

impl<'a, 'm, H: Host> Hand<'a, 'm, H> {
    pub(crate) const fn new(cards: &'a AppCards<'m, H>) -> Self {
        Self { cards }
    }
}

impl<H: Host> Drop for Hand<'_, '_, H> {
    fn drop(&mut self) {
        self.cards.with(|state| [Part::Rfid, Part::ContactKey, Part::OneWire].map(|part| state.drop_part(part)));
    }
}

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

    /// Takes the pulses that go out, and begins once all of them are here and make sense.
    async fn begin_with(
        &self,
        pulses: &mut impl Train,
        count: u16,
        lasts: Lasts,
        work: impl FnOnce(usize) -> Work,
        makes_sense: impl FnOnce(&mut dyn Iterator<Item = Pulse>) -> bool,
    ) -> Result<(), Refusal> {
        let count = usize::from(count);
        if count > PULSES {
            return Err(Refusal::NotPossible);
        }
        let cards = self.cards;
        // They come into the memory of what the key before began.
        let had_begun = cards.with(|state| {
            state.claim(&cards.host, Part::Rfid)?;
            Ok(state.quiet())
        })?;
        let mut hold = cards.hold().await;
        let mut at = 0;
        while let Some(pulses) = pulses.next().await {
            if !hold.place.put(at, pulses) {
                break;
            }
            at += pulses.len();
        }
        let is_whole = at == count;
        let result = if is_whole && !makes_sense(&mut hold.place.pulses(count)) {
            Err(Refusal::NotPossible)
        } else if is_whole {
            self.begin(Part::Rfid, work(count), lasts)
        } else {
            // The app is over.
            Ok(())
        };
        drop(hold);
        if had_begun && result.is_err() {
            cards.with(|state| state.news.push(Item::Ended(Part::Rfid, Ending::Stopped)));
        }
        cards.with(State::settle);
        result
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
        let bench = if needs_bench { Some(self.bench().await) } else { None };
        let made = make(&cards.host, bench).await;
        cards.with(|state| {
            let done = match made {
                Ok(_) if state.is_locked => Err(Refusal::NotAllowed(Ban::Locked)),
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

    /// The bench that was claimed for the wire, once the last job gave it back.
    async fn bench(&self) -> H::Bench {
        poll_fn(|cx| {
            self.cards.hand.register(cx.waker());
            let mut state = self.cards.state.borrow_mut();
            match core::mem::replace(&mut state.bench, Bench::OnWire) {
                Bench::Here(bench) => Poll::Ready(bench),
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
        self.cards.with(|state| state.drop_part(part));
        self.cards.at_rest().await;
    }

    async fn keep_sending(&mut self, part: Part) -> Result<(), Refusal> {
        match part {
            Part::Rfid | Part::ContactKey => self.cards.with(|state| state.keep(&self.cards.host, part)),
            _ => Err(Refusal::NotPossible),
        }
    }

    fn keeps_sending(&self, part: Part) -> bool {
        self.cards.state.borrow().keeps(part)
    }

    async fn rfid(&mut self, work: RfidUse<'_>, pulses: &mut impl Train) -> Result<(), Refusal> {
        let is_possible = |is_so: bool| if is_so { Ok(()) } else { Err(Refusal::NotPossible) };
        let hears = |hears| self.listen(Part::Rfid, hears);
        let begins = |work, lasts| self.begin(Part::Rfid, work, lasts);
        match work {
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
                let blocks = blocks.collect(&mut room).ok_or(Refusal::NotPossible)?;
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
            RfidUse::Ask { field, count } => {
                is_possible(is_field(field))?;
                self.begin_with(pulses, count, Lasts::UntilStopped, |count| Work::Ask(field, count), |_| true).await
            }
            RfidUse::BePulses { count, lasts } => self.begin_with(pulses, count, lasts, Work::Load, takes_time).await,
            RfidUse::SendPulses { count, lasts } => {
                self.begin_with(pulses, count, lasts, Work::Bare, is_good_for_the_coil).await
            }
        }
    }

    async fn contact_key(&mut self, work: KeyUse<'_>) -> Result<(), Refusal> {
        let begins = |work| self.begin(Part::ContactKey, work, Lasts::UntilStopped);
        match work {
            KeyUse::Read => self.listen(Part::ContactKey, Hears::Keys),
            KeyUse::Save(file) => self.save(file).await,
            KeyUse::Be(role) => begins(Work::Key(role.into())),
            KeyUse::Write(KeyRole::Key(key)) if !matches!(key, oxiflipper_kit::ContactKey::Dallas(_)) => {
                Err(Refusal::NotPossible)
            }
            KeyUse::Write(role) => begins(Work::WriteKey(role.into())),
        }
    }

    async fn one_wire(&mut self, work: WireUse<'_>, read: &mut [u8]) -> Result<WireAnswer, Refusal> {
        match work {
            WireUse::Open(pin) => {
                let needs_bench = self.cards.host.is_on_bench(pin);
                let make = async |host: &H, bench| Ok(Wire::Master(host.open(pin, bench).await?));
                self.wire(needs_bench, make).await?;
            }
            WireUse::Talk { how, write, .. } => {
                if how.pause > WireTalk::LONGEST_PAUSE {
                    return Err(Refusal::NotPossible);
                }
                self.ask(async |master| wire::talk(master, how, write, read).await).await?;
            }
            WireUse::Bit { bit, speed } => {
                return self.ask(async |master| wire::bit(master, bit, speed).await).await.map(WireAnswer::Bit);
            }
            WireUse::Next { which, after } => {
                return self.ask(async |master| wire::next(master, which, after).await).await.map(WireAnswer::Chip);
            }
            WireUse::Be { pin, number, knows_overdrive, commands } => {
                let chip = {
                    let mut room = [Command { code: 0, takes: 0, says: &[], is_addressed: false }; Chip::COMMANDS];
                    let commands = commands.collect(&mut room).ok_or(Refusal::NotPossible)?;
                    &Chip::new(Rom(number), knows_overdrive, commands).ok_or(Refusal::NotPossible)?
                };
                let make = async |host: &H, bench: Option<H::Bench>| {
                    let bench = bench.ok_or(Refusal::InUse(By::Other))?;
                    Ok(Wire::Chip(host.be(pin, bench, chip).await?))
                };
                self.wire(true, make).await?;
            }
            WireUse::Answer { code, says } => {
                return self.cards.with(|state| match &mut state.wire {
                    _ if state.is_locked => Err(Refusal::NotAllowed(Ban::Locked)),
                    Wire::Chip(chip) => {
                        if chip.say(code, says) {
                            Ok(WireAnswer::Done)
                        } else {
                            Err(Refusal::NotPossible)
                        }
                    }
                    Wire::None | Wire::Master(_) | Wire::Out(_) => Err(Refusal::NotAllowed(Ban::Key)),
                });
            }
        }
        Ok(WireAnswer::Done)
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
