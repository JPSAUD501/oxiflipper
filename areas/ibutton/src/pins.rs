// SPDX-License-Identifier: GPL-3.0-only

//! What is done with a key on the pins, and to be one for a reader.
//!
//! A person holds a key there with a finger, so it comes and goes all the time. Nothing here believes in a single look
//! that is not checked by a number, neither that a key is there nor that it is gone.

use core::convert::Infallible;
use core::future::{Future, poll_fn};
use core::pin::pin;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use core::task::Poll;

use oxiflipper_ibutton::{
    Copied, Copying, Dallas, Decoder, Exchange, Found as Heard, Host, Image, Job, Key, Reading, Rom, Search, Served,
    Slave, Slot, Speed, Writing, Written,
};
use oxiflipper_ports::{self as ports, Answering, Clock, Contact, Hold, Listening, Stop, contact::Pull};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_signal::{Decoder as _, Encoder, Level, Pulse, Repeat};
use oxiflipper_ui::Permit;

use crate::{
    Bench, End, Found, Seen, Shelf, What, Which,
    doing::{Done, Fail, Tell},
    subject::number_only,
    words::memory_of,
};

// All of these are in milliseconds, and all are starting points: nobody held a key to a device yet.

/// Between two looks for a key.
const PAUSE: u64 = 50;
/// For how long to listen for a key that talks by itself. Cyfral and Metakom say all of their number in 5 to 10 ms.
const LISTENS: u64 = 100;
/// Something that says nothing known for so long is not a key on its way to the pins.
const PUZZLED: u64 = 2_000;
/// A key that is away for so long was taken away, and did not just lose the contact.
const AWAY: u64 = 2_000;
/// How long to wait for the key that is written to.
const COMES: u64 = 3_000;
/// Between two rounds of a search.
const ROUND: u64 = 1_000;
/// How often to say that a reader asked.
const TELLS: u64 = 100;

/// A pause between two rounds of a key that talks by itself, in microseconds.
const SILENCE: u32 = 5_000;
/// How often the same wrong check comes before it is what the key has, and not a bad contact.
const SURE: u8 = 3;
/// How often a memory stops at the same place before the number has to do.
const TRIES: u8 = 5;
/// How often all sorts of blanks are tried.
const ROUNDS: u32 = 3;

/// Carries out the job until it is done. `each` looks at it after every slot, and can stop it there.
async fn talk<C: Contact, J: Job>(contact: &mut C, host: &mut Host<J>, mut each: impl FnMut(&J) -> bool) -> bool {
    while let Some(Slot { low, look, rest }) = host.slot() {
        let is_high = contact.pull(Pull { low, look, rest }).await;
        host.saw(if is_high { Level::High } else { Level::Low });
        if !each(host.job()) {
            return false;
        }
    }
    true
}

/// Says that pin 1 has no 5 V, once for each time that it is so.
#[derive(Default)]
struct Feed {
    is_missing: bool,
}

impl Feed {
    async fn look(&mut self, contact: &impl Contact, tell: Tell<'_>) {
        let is_missing = contact.fault().is_some();
        if core::mem::replace(&mut self.is_missing, is_missing) != is_missing {
            tell.fact(Found::Unfed(is_missing)).await;
        }
    }
}

/// The keys that a search found, in its order.
struct Keys {
    roms: [Rom; Self::MOST],
    count: usize,
}

impl Keys {
    const MOST: usize = 16;
    const NONE: Self = Self { roms: [Rom([0; 8]); Self::MOST], count: 0 };

    fn all(&self) -> &[Rom] {
        self.roms.get(..self.count).unwrap_or_default()
    }

    fn place(&self, rom: Rom) -> Option<usize> {
        self.all().iter().position(|other| *other == rom)
    }

    fn has(&self, rom: Rom) -> bool {
        self.place(rom).is_some()
    }

    fn add(&mut self, rom: Rom) {
        if let Some(place) = self.roms.get_mut(self.count) {
            *place = rom;
            self.count += 1;
        }
    }

    fn remove(&mut self, rom: Rom) {
        if let Some(at) = self.place(rom) {
            self.count -= 1;
            self.roms.swap(at, self.count);
        }
    }

    async fn find<C: Contact>(contact: &mut C) -> Self {
        let mut keys = Self::NONE;
        let mut host = Host::new(Search::new());
        for _ in 0..Self::MOST {
            talk(contact, &mut host, |_| true).await;
            let Some(Some(rom)) = host.outcome() else { break };
            // Something that holds the wire low says nothing but zeros.
            if *rom != Rom([0; 8]) {
                keys.add(*rom);
            }
            if !host.job().has_more() {
                break;
            }
            host.again();
        }
        keys
    }
}

/// The number that a key says when it is alone, right or wrong.
async fn number<C: Contact>(contact: &mut C) -> Option<Rom> {
    const READ_ROM: u8 = 0x33;
    let mut host = Host::new(Exchange::new(Speed::Regular).send(&[READ_ROM]).read(8));
    talk(contact, &mut host, |_| true).await;
    let said = host.outcome()?.as_ref()?;
    let rom = Rom(*said.first_chunk()?);
    (rom.0 != [0xFF; 8] && rom.0 != [0; 8]).then_some(rom)
}

/// How often the same thing went wrong with the key that is being read.
#[derive(Default)]
struct Trouble {
    wrong: Option<Rom>,
    is_wrong: u8,
    read: usize,
    is_short: u8,
}

impl Trouble {
    /// What there is of the key, once there is no more to wait for.
    fn judge(&mut self, heard: Heard, read: usize) -> Option<(Rom, Key)> {
        match heard {
            Heard::Whole(key) => return Some((key.rom, Key::Dallas(key))),
            Heard::Wrong(rom) => {
                self.is_wrong = if self.wrong == Some(rom) { self.is_wrong + 1 } else { 1 };
                self.wrong = Some(rom);
                if self.is_wrong == SURE {
                    return Some((rom, number_only(rom)));
                }
            }
            Heard::Part(key) => {
                self.is_short = if self.read == read { self.is_short + 1 } else { 1 };
                self.read = read;
                if self.is_short == TRIES {
                    return Some((key.rom, number_only(key.rom)));
                }
            }
            Heard::Nothing | Heard::Unknown => {}
        }
        None
    }
}

/// Says what is on the pins, once for each time that it is something else.
struct Watch {
    seen: Seen,
    /// Since when something is there that says nothing known.
    since: Option<u64>,
}

impl Watch {
    const NEW: Self = Self { seen: Seen::Nothing, since: None };

    async fn see(&mut self, seen: Seen, tell: Tell<'_>) {
        if self.seen != seen {
            self.seen = seen;
            tell.fact(Found::Seen(seen)).await;
        }
    }

    async fn hear(&mut self, heard: Heard, now: u64, tell: Tell<'_>) {
        match heard {
            Heard::Nothing => {
                self.since = None;
                self.see(Seen::Nothing, tell).await;
            }
            Heard::Unknown | Heard::Wrong(_) => {
                if now >= *self.since.get_or_insert(now) + PUZZLED {
                    self.see(Seen::Something, tell).await;
                }
            }
            Heard::Part(_) | Heard::Whole(_) => self.since = None,
        }
    }
}

/// Reads a key, whatever it is, and leaves its memory on the shelf. There is none when its check is wrong, which goes
/// by itself.
pub(crate) async fn read<C: Contact>(
    contact: &mut C,
    clock: &dyn Clock,
    shelf: &mut Shelf,
    which: Which,
    tell: Tell<'_>,
) -> Option<Key> {
    shelf.of = None;
    let (rom, key, keys) = match which {
        Which::Any => read_any(contact, clock, shelf, tell).await,
        Which::After(_) | Which::This(_) => read_one(contact, clock, shelf, which, tell).await,
    };
    if rom.is_some_and(|rom| !rom.is_right()) {
        tell.fact(Found::Wrong(rom?)).await;
        return None;
    }
    let at = rom.and_then(|rom| keys.place(rom)).map_or(1, |at| at as u8 + 1);
    tell.fact(Found::Key { key, at, of: keys.count.max(1) as u8 }).await;
    Some(key)
}

type Read = (Option<Rom>, Key, Keys);

async fn read_any<C: Contact>(contact: &mut C, clock: &dyn Clock, shelf: &mut Shelf, tell: Tell<'_>) -> Read {
    let (mut watch, mut trouble, mut feed) = (Watch::NEW, Trouble::default(), Feed::default());
    let mut host = Host::new(Reading::new(&mut shelf.memory));
    loop {
        reading(contact, &mut host, &mut watch, tell).await;
        feed.look(contact, tell).await;
        let heard = *host.outcome().unwrap_or(&Heard::Nothing);
        if let Some((rom, key)) = trouble.judge(heard, host.job().read()) {
            let keys = if host.job().is_crowded() { Keys::find(contact).await } else { Keys::NONE };
            return (Some(rom), key, keys);
        }
        watch.hear(heard, clock.now(), tell).await;
        if matches!(heard, Heard::Nothing | Heard::Unknown)
            && let Some(key) = listen(contact, clock).await
        {
            return (None, key, Keys::NONE);
        }
        clock.sleep(PAUSE).await;
        host.again();
    }
}

/// One of several that are there at once.
async fn read_one<C: Contact>(
    contact: &mut C,
    clock: &dyn Clock,
    shelf: &mut Shelf,
    which: Which,
    tell: Tell<'_>,
) -> Read {
    let (mut watch, mut feed) = (Watch::NEW, Feed::default());
    loop {
        let keys = Keys::find(contact).await;
        feed.look(contact, tell).await;
        let wanted = match which {
            Which::This(rom) => keys.has(rom).then_some(rom),
            Which::After(rom) => {
                let next = keys.place(rom).map_or(0, |at| (at + 1) % keys.count);
                keys.all().get(next).copied().filter(|rom| rom.is_right())
            }
            Which::Any => None,
        };
        let Some(wanted) = wanted else {
            watch.hear(Heard::Nothing, clock.now(), tell).await;
            clock.sleep(PAUSE).await;
            continue;
        };
        let mut trouble = Trouble::default();
        let mut host = Host::new(Reading::of(wanted, &mut shelf.memory));
        loop {
            reading(contact, &mut host, &mut watch, tell).await;
            let heard = *host.outcome().unwrap_or(&Heard::Nothing);
            // Without it there, what was read since the last search is silence.
            let keys = Keys::find(contact).await;
            if !keys.has(wanted) {
                break;
            }
            if let Some((rom, key)) = trouble.judge(heard, host.job().read()) {
                return (Some(rom), key, keys);
            }
            clock.sleep(PAUSE).await;
            host.again();
        }
    }
}

/// One try, which says so as soon as there is a memory to wait for.
async fn reading<C: Contact>(contact: &mut C, host: &mut Host<Reading<'_>>, watch: &mut Watch, tell: Tell<'_>) {
    let has_no_memory = |reading: &Reading<'_>| reading.key().is_none_or(|key| key.model.memory().is_none());
    if !talk(contact, host, has_no_memory).await {
        watch.see(Seen::Reading, tell).await;
        talk(contact, host, |_| true).await;
    }
}

/// Hears the same key of Cyfral or Metakom twice. Neither says anything that could be checked.
async fn listen<C: Contact>(contact: &mut C, clock: &dyn Clock) -> Option<Key> {
    let twice = async || {
        let mut listening = Listening::new(contact.ear(), SILENCE);
        let mut decoder = Decoder::new();
        let mut pulses = [Pulse::low(0); 32];
        let mut last = None;
        loop {
            match listening.hear(&mut pulses).await {
                ports::Heard::Pulses(count) => {
                    for pulse in pulses.iter().take(count) {
                        let Some(key) = decoder.feed(*pulse) else { continue };
                        if last.replace(key) == Some(key) {
                            return key;
                        }
                    }
                }
                ports::Heard::Lost => decoder.reset(),
                ports::Heard::Silence => {}
            }
        }
    };
    clock.within(LISTENS, twice).await
}

/// Says which key is there, for as long as somebody wants to know.
pub(crate) async fn look<C: Contact>(contact: &mut C, clock: &dyn Clock, tell: Tell<'_>) {
    let mut told = None;
    let mut wrong = None;
    let mut last = clock.now();
    let mut feed = Feed::default();
    loop {
        let now = number(contact).await;
        feed.look(contact, tell).await;
        // Two keys at once say something that neither of them has, and always the same.
        let is_sure = match now {
            Some(rom) if rom.is_right() => true,
            Some(rom) if wrong == Some(rom) => Keys::find(contact).await.all() == [rom],
            _ => false,
        };
        wrong = now.filter(|rom| !rom.is_right());
        if is_sure {
            last = clock.now();
        }
        let is_away = clock.now() >= last + AWAY;
        if (is_sure && told != now) || (is_away && told.is_some()) {
            told = now.filter(|_| is_sure);
            tell.fact(Found::There(told)).await;
        }
        clock.sleep(PAUSE).await;
    }
}

/// Lists the keys that are there. One that says so once and never again was a bad contact, unless its check is right.
pub(crate) async fn search<C: Contact>(contact: &mut C, clock: &dyn Clock, seconds: Option<u32>, tell: Tell<'_>) {
    let end = seconds.map(|seconds| clock.now() + u64::from(seconds) * 1_000);
    let (mut there, mut before) = (Keys::NONE, Keys::NONE);
    let (mut is_first, mut feed) = (true, Feed::default());
    loop {
        let now = Keys::find(contact).await;
        feed.look(contact, tell).await;
        for rom in now.all() {
            if !there.has(*rom) && (rom.is_right() || before.has(*rom)) {
                there.add(*rom);
                tell.fact(Found::Device { rom: *rom, is_there: true }).await;
            }
        }
        while let Some(rom) = there.all().iter().copied().find(|rom| !now.has(*rom) && !before.has(*rom)) {
            there.remove(rom);
            tell.fact(Found::Device { rom, is_there: false }).await;
        }
        before = now;
        if !is_first {
            if end.is_some_and(|end| clock.now() >= end) {
                return;
            }
            clock.sleep(ROUND.min(end.map_or(ROUND, |end| end - clock.now()))).await;
        }
        is_first = false;
    }
}

/// Is this key for a reader. Its memory is on the shelf, and what a reader writes there is gone after it.
pub(crate) async fn be<C: Contact>(
    contact: &mut C,
    clock: &dyn Clock,
    shelf: &mut Shelf,
    key: Key,
    seconds: u32,
    permit: &Permit,
    tell: Tell<'_>,
) -> Done {
    let end = (seconds > 0).then(|| clock.now() + u64::from(seconds) * 1_000);
    let is_wanted = || end.is_none_or(|end| clock.now() < end);
    match key {
        Key::Dallas(key) => {
            let (times, is_crowded) = (AtomicU32::new(0), AtomicBool::new(false));
            let memory = shelf.memory.get_mut(..memory_of(Key::Dallas(key).protocol())).unwrap_or_default();
            let slave = Slave::new(key, memory).ok_or(ProblemCode::Failed)?;
            let mut answers = Answers { slave, times: &times, is_crowded: &is_crowded };
            let watching = async {
                let mut told = (0, false);
                while is_wanted() {
                    clock.sleep(TELLS).await;
                    let now = (times.load(Ordering::Relaxed), is_crowded.load(Ordering::Relaxed));
                    if now != told {
                        told = now;
                        tell.fact(Found::Asked { times: now.0, is_crowded: now.1 }).await;
                    }
                }
            };
            beside(contact.be(permit, &mut answers), watching).await;
            Ok(())
        }
        // Nobody asks these for anything, so nothing says that a reader is there.
        Key::Cyfral(key) => say(contact, permit, key.encoder(), is_wanted).await,
        Key::Metakom(key) => say(contact, permit, key.encoder(), is_wanted).await,
    }
}

async fn say<C: Contact>(
    contact: &mut C,
    permit: &Permit,
    encoder: impl Encoder,
    is_wanted: impl FnMut() -> bool,
) -> Done {
    let mut pulses = Repeat::new(encoder, 1, is_wanted);
    contact.talk(permit, &mut pulses).await.map_err(|ports::Late| ProblemCode::Failed.into())
}

/// A key that counts how often somebody got its number, and knows whether it is alone.
struct Answers<'a> {
    slave: Slave<'a>,
    times: &'a AtomicU32,
    is_crowded: &'a AtomicBool,
}

impl Answering for Answers<'_> {
    fn answer(&self) -> Option<u32> {
        self.slave.answer()
    }

    fn rose(&mut self, low: u32) -> Option<Hold> {
        let hold = self.slave.rose(low);
        match self.slave.news() {
            Some(Served::Identified) => {
                self.times.fetch_add(1, Ordering::Relaxed);
                self.is_crowded.store(false, Ordering::Relaxed);
            }
            Some(Served::Crowded) => self.is_crowded.store(true, Ordering::Relaxed),
            Some(Served::Changed) | None => {}
        }
        hold
    }

    fn missed(&mut self) {
        self.slave.missed();
    }

    fn is_fast(&self) -> bool {
        self.slave.is_fast()
    }
}

/// Goes on with the first one, which never ends, until the second one is over.
async fn beside<T>(first: impl Future<Output = Infallible>, second: impl Future<Output = T>) -> T {
    let (mut first, mut second) = (pin!(first), pin!(second));
    poll_fn(|cx| {
        if let Poll::Ready(never) = first.as_mut().poll(cx) {
            match never {}
        }
        second.as_mut().poll(cx)
    })
    .await
}

/// The key that is there, or comes soon. A blank may say a wrong check, and says it twice then.
async fn comes<C: Contact>(contact: &mut C, clock: &dyn Clock) -> Option<Rom> {
    let end = clock.now() + COMES;
    let mut last = None;
    loop {
        let now = number(contact).await;
        if now.is_some_and(|rom| rom.is_right() || last == now) {
            return now;
        }
        last = now;
        if clock.now() >= end {
            return None;
        }
        clock.sleep(PAUSE).await;
    }
}

async fn over(end: End, tell: Tell<'_>) -> Done {
    tell.fact(Found::Ended(end)).await;
    match end {
        End::Copied(_) | End::MemoryCopied | End::Same => Ok(()),
        End::NoKey => Err(ProblemCode::NotFound.into()),
        End::Other | End::OtherKind => Err(ProblemCode::Invalid.into()),
        End::NoChange => Err(ProblemCode::Failed.into()),
    }
}

impl<C: Contact> Bench<'_, C> {
    /// The key to write to, when it is the one that was meant.
    async fn target(&mut self, wanted: Option<Rom>, stop: &Stop, tell: Tell<'_>) -> Done<Result<Rom, End>> {
        let had = stop.race(|| comes(self.contact, self.clock)).await?;
        Feed::default().look(self.contact, tell).await;
        let Some(had) = had else { return Ok(Err(End::NoKey)) };
        // With a second one there, both would be written.
        let is_alone = stop.race(|| Keys::find(self.contact)).await?.count < 2;
        if !is_alone || wanted.is_some_and(|wanted| wanted != had) {
            return Ok(Err(End::Other));
        }
        tell.fact(Found::Had(had)).await;
        Ok(Ok(had))
    }

    /// Writes the number onto a blank. Nothing says which sort it is, so each has its try. It stops between two of
    /// them, because half of a number is worse than either.
    pub(crate) async fn copy(
        &mut self,
        what: &What,
        wanted: Option<Rom>,
        opening: u32,
        _permit: &Permit,
        stop: &Stop,
        tell: Tell<'_>,
    ) -> Done {
        let key = stop.race(|| self.load(what, opening, tell)).await??;
        let Key::Dallas(Dallas { model, rom }) = key else { return Err(ProblemCode::Unsupported.into()) };
        let had = match self.target(wanted, stop, tell).await? {
            Ok(had) if had == rom => return over(End::Same, tell).await,
            Ok(had) => had,
            Err(end) => return over(end, tell).await,
        };
        for round in 0..ROUNDS {
            tell.progress(round, ROUNDS);
            for blank in model.blanks().chunks(1) {
                if stop.is_stopped() {
                    return Err(Fail::Stopped);
                }
                let mut host = Host::new(Writing::new(rom, blank));
                talk(self.contact, &mut host, |_| true).await;
                let now = match host.outcome() {
                    Some(Written::As(blank)) => return over(End::Copied(*blank), tell).await,
                    Some(Written::Refused(now)) => Some(*now),
                    Some(Written::Gone) | None => stop.race(|| comes(self.contact, self.clock)).await?,
                };
                match now {
                    None => return over(End::NoKey, tell).await,
                    Some(now) if now == rom => return over(End::Same, tell).await,
                    // A broken number is what became of this one. A right one is another key.
                    Some(now) if now != had && now.is_right() => return over(End::Other, tell).await,
                    Some(_) => {}
                }
            }
        }
        over(End::NoChange, tell).await
    }

    /// Writes the memory. It stops between two parts, and what was written until then stays.
    pub(crate) async fn copy_memory(
        &mut self,
        what: &What,
        wanted: Option<Rom>,
        opening: u32,
        _permit: &Permit,
        stop: &Stop,
        tell: Tell<'_>,
    ) -> Done {
        let key = stop.race(|| self.load(what, opening, tell)).await??;
        let total = memory_of(key.protocol()) as u32;
        if total == 0 {
            return Err(ProblemCode::Unsupported.into());
        }
        let had = match self.target(wanted, stop, tell).await? {
            Ok(had) if matches!(key, Key::Dallas(key) if key.rom == had) => return over(End::Same, tell).await,
            Ok(had) => had,
            Err(end) => return over(end, tell).await,
        };
        let copying = Image::new(key, &self.shelf.memory).and_then(|image| Copying::new(image, had));
        let Some(copying) = copying else { return over(End::OtherKind, tell).await };
        let mut host = Host::new(copying);
        tell.progress(0, total);
        let (mut written, mut away) = (0, None);
        loop {
            let each = |copying: &Copying<'_>| {
                let now = copying.written();
                if now == written {
                    return true;
                }
                (written, away) = (now, None);
                tell.progress(now as u32, total);
                !stop.is_stopped()
            };
            if !talk(self.contact, &mut host, each).await {
                return Err(Fail::Stopped);
            }
            let is_other = match host.outcome() {
                Some(Copied::Whole) => return over(End::MemoryCopied, tell).await,
                Some(Copied::Refused) => return over(End::NoChange, tell).await,
                Some(Copied::Other(_)) => true,
                Some(Copied::Nothing | Copied::Part) | None => false,
            };
            if away.replace(is_other) != Some(is_other) {
                tell.fact(Found::Away { is_other }).await;
            }
            stop.race(|| self.clock.sleep(PAUSE)).await?;
            host.again();
        }
    }
}
