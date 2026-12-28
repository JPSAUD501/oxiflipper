// SPDX-License-Identifier: GPL-3.0-only

//! What is done with the pins for contact keys.
//!
//! A person holds a key there with a finger, so it comes and goes all the time. Nothing here believes in a single look
//! that is not checked by a number, neither that a key is there nor that it is gone.

use core::{
    convert::Infallible,
    ops::ControlFlow,
    pin::pin,
    sync::atomic::{AtomicBool, Ordering},
};

use embassy_futures::{join::join, select::select};
use oxiflipper_design::Line;
use oxiflipper_files::{Header, Place as Start};
use oxiflipper_ibutton::{
    Asked, Asking, Copied, Copying, Cyfral, Dallas, Decoder, Found, Host as Master, Job as Talk, KINDS, Key, KeyReader,
    Metakom, Model, Reading, Rom, Served, Slave, Slot, Writing, Written,
};
use oxiflipper_kit::{ContactKey, Ending, Missing, Part, Refusal, Try};
use oxiflipper_ports::{Answering, Clock, Contact, Files, Heard, Late, Listening, contact::Pull};
use oxiflipper_signal::{Decoder as _, Encoder, Level, Pulse, Repeat};

use crate::{
    AppCards, Began, Host,
    antenna::tape::{of_card, path},
    news::Item,
    place::Place,
    state::{Job, Role, Thing, Work},
};

// All of these are in milliseconds, and all are starting points, as in the area for keys: nobody held a key to a device
// yet.

/// Between two looks for a key.
const PAUSE: u64 = 50;
/// For how long to listen for a key that talks by itself. Cyfral and Metakom say all of their number in 5 to 10 ms.
const LISTENS: u64 = 100;
/// A key that is away for so long was taken away, and did not just lose the contact.
const AWAY: u64 = 2_000;
/// How often to look whether a reader asked.
const TELLS: u64 = 50;
/// Before a blank is tried again that did not take it.
const AGAIN: u64 = 500;

/// A pause between two rounds of a key that talks by itself, in microseconds.
const SILENCE: u32 = 5_000;
/// How often the same wrong check comes before it is what the key has, and not a bad contact.
const SURE: u8 = 3;
/// How often a memory stops at the same place before the number has to do.
const STUCK: u8 = 5;
/// How often a key may say nothing that helps before it is taken for gone.
const IDLE: u8 = 10;

/// The bytes of a number in the order in which they are shown and kept: the first one is the highest.
pub(crate) fn of(key: Key) -> ContactKey {
    match key {
        Key::Dallas(key) => ContactKey::Dallas(key.rom.0),
        Key::Cyfral(key) => ContactKey::Cyfral(u16::from_be_bytes(key.0)),
        Key::Metakom(key) => ContactKey::Metakom(u32::from_be_bytes(key.0)),
    }
}

fn to(key: ContactKey) -> Key {
    match key {
        ContactKey::Dallas(number) => Key::Dallas(Dallas::of(Rom(number))),
        ContactKey::Cyfral(number) => Key::Cyfral(Cyfral(number.to_be_bytes())),
        ContactKey::Metakom(number) => Key::Metakom(Metakom(number.to_be_bytes())),
    }
}

/// What is known of a key whose memory could not be read: it is as good as one that has none.
const fn number_only(rom: Rom) -> Key {
    let Dallas { model, rom } = Dallas::of(rom);
    Key::Dallas(Dallas { model: if model.memory().is_some() { Model::Generic } else { model }, rom })
}

async fn talk<C: Contact, J: Talk>(contact: &mut C, host: &mut Master<J>) {
    while let Some(Slot { low, look, rest }) = host.slot() {
        let is_high = contact.pull(Pull { low, look, rest }).await;
        host.saw(if is_high { Level::High } else { Level::Low });
    }
}

async fn ask<C: Contact>(contact: &mut C) -> Asked {
    let mut host = Master::new(Asking::new());
    talk(contact, &mut host).await;
    host.outcome().copied().unwrap_or(Asked::Nobody)
}

impl<H: Host> AppCards<'_, H> {
    pub(crate) async fn at_the_contact<C: Contact>(&self, contact: &mut C) {
        while let Some((turn, job)) = self.job(Part::ContactKey) {
            match job {
                Job::Hears(_) => {
                    select(self.changed(turn), self.read_keys(contact)).await;
                }
                Job::Begun(Work::Key(role), _) => self.run(turn, pin!(self.be_a_key(contact, role))).await,
                Job::Begun(Work::WriteKey(role), _) => self.run(turn, pin!(self.write_a_key(contact, role))).await,
                Job::Begun(..) => self.run(turn, pin!(async { Ending::Refused(Refusal::NotPossible) })).await,
            }
        }
    }

    async fn read_keys<C: Contact>(&self, contact: &mut C) -> Infallible {
        let clock = self.host.clock();
        let mut place = self.place.lock().await;
        self.state.borrow_mut().looks_again(clock.now());
        loop {
            let known = match self.state.borrow().there {
                Some((Thing::Key(ContactKey::Dallas(number)), _)) => Some(Rom(number)),
                _ => None,
            };
            let there = match ask(contact).await {
                Asked::One(rom) | Asked::Wrong(rom) if known == Some(rom) => Some(ContactKey::Dallas(rom.0)),
                Asked::One(_) | Asked::Several => read_whole(contact, clock, &mut place).await,
                // Something that talks by itself makes no sense as an answer.
                Asked::Wrong(_) => match listen(contact, clock, &mut place).await {
                    None => read_whole(contact, clock, &mut place).await,
                    there => there,
                },
                Asked::Nobody => listen(contact, clock, &mut place).await,
            };
            match there {
                Some(key) => {
                    self.state.borrow_mut().sees(Thing::Key(key), clock.now());
                    self.app.wake();
                }
                None => self.misses(AWAY, clock.now()),
            }
            clock.sleep(PAUSE).await;
        }
    }

    async fn be_a_key<C: Contact>(&self, contact: &mut C, role: Role) -> Ending {
        let clock = self.host.clock();
        let mut place = self.place.lock().await;
        let key = match self.prepare(&mut place, role).await {
            Ok((key, _)) => key,
            Err(refusal) => return Ending::Refused(refusal),
        };
        match key {
            Key::Dallas(key) => {
                let Some(slave) = Slave::new(key, place.of_key()) else {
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
            Key::Cyfral(key) => say(contact, key.encoder()).await,
            Key::Metakom(key) => say(contact, key.encoder()).await,
        }
    }

    async fn write_a_key<C: Contact>(&self, contact: &mut C, role: Role) -> Ending {
        let clock = self.host.clock();
        let mut place = self.place.lock().await;
        let (key, knows_memory) = match self.prepare(&mut place, role).await {
            Ok((Key::Dallas(key), knows_memory)) => (key, knows_memory),
            // There is no blank for the others that this could write.
            Ok(_) => return Ending::Refused(Refusal::NotPossible),
            Err(refusal) => return Ending::Refused(refusal),
        };
        // That there is nobody, or somebody else, is told when it begins to be so. A try is told each time.
        let mut told = None;
        let mut finds = |how| {
            if told.replace(how) != Some(how) {
                self.say(Item::Tried(Part::ContactKey, how));
            }
        };
        loop {
            clock.sleep(PAUSE).await;
            let had = match ask(contact).await {
                Asked::Nobody => {
                    finds(Try::Nothing);
                    continue;
                }
                // With a second one there, both would be written.
                Asked::Several => {
                    finds(Try::Other);
                    continue;
                }
                Asked::One(rom) | Asked::Wrong(rom) => rom,
            };
            let failed = if had == key.rom {
                let copying = place.image().filter(|_| knows_memory).and_then(|image| Copying::new(image, had));
                let Some(copying) = copying else { return Ending::Whole };
                let mut host = Master::new(copying);
                talk(contact, &mut host).await;
                match host.outcome() {
                    Some(Copied::Whole) => return Ending::Whole,
                    Some(Copied::Refused) => Try::Refused,
                    Some(Copied::Part) => Try::Part,
                    Some(Copied::Other(_)) => Try::Other,
                    Some(Copied::Nothing) | None => Try::Nothing,
                }
            } else if Dallas::of(had).model.memory().is_some() {
                finds(Try::Other);
                continue;
            } else {
                let mut host = Master::new(Writing::new(key.rom, key.model.blanks()));
                talk(contact, &mut host).await;
                match host.outcome() {
                    // It is looked at once more, and may have a memory to write too.
                    Some(Written::As(_)) => continue,
                    Some(Written::Refused(_)) => Try::Refused,
                    Some(Written::Gone) | None => Try::Part,
                }
            };
            self.say(Item::Tried(Part::ContactKey, failed));
            clock.sleep(AGAIN).await;
        }
    }

    /// Has the key in the place, and says whether what is in its memory is known.
    async fn prepare(&self, place: &mut Place<'_>, role: Role) -> Result<(Key, bool), Refusal> {
        match role {
            Role::File(file) => Ok((self.load_key(place, &file).await?, true)),
            Role::Key(wanted) => match place.key().filter(|key| of(*key) == wanted) {
                Some(key) => Ok((key, true)),
                None => {
                    place.empty().fill(0);
                    place.keep(to(wanted));
                    Ok((to(wanted), false))
                }
            },
        }
    }

    async fn load_key(&self, place: &mut Place<'_>, file: &Line) -> Result<Key, Refusal> {
        let mut files = Files::new(self.host.card());
        let mut file = files.open(path(file)?).await.map_err(of_card)?;
        let mut header = Header::new(KINDS);
        let mut memory = Some(place.empty());
        let mut reader = None;
        let read = files.read_text(&mut file, Start::START, |part| {
            let step = match &mut reader {
                Some(reader) => KeyReader::read(reader, &part),
                None => header.read(&part).map(|kind| {
                    if let Some((_, version)) = kind {
                        reader = memory.take().map(|memory| KeyReader::new(version, memory));
                    }
                    None
                }),
            };
            match step {
                Ok(None) => ControlFlow::Continue(()),
                Ok(Some(key)) => ControlFlow::Break(Some(key)),
                Err(_) => ControlFlow::Break(None),
            }
        });
        match read.await.map_err(of_card)? {
            ControlFlow::Break(Some(key)) => {
                place.keep(key);
                Ok(key)
            }
            ControlFlow::Break(None) | ControlFlow::Continue(()) => Err(Refusal::Missing(Missing::File)),
        }
    }
}

/// Reads all of the key that is there. None when it went away before anything of it was sure.
async fn read_whole<C: Contact>(contact: &mut C, clock: &dyn Clock, place: &mut Place<'_>) -> Option<ContactKey> {
    let mut host = Master::new(Reading::new(place.empty()));
    let (mut wrong, mut is_wrong) = (None, 0);
    let (mut read, mut is_stuck, mut is_idle) = (0, 0, 0);
    let key = loop {
        talk(contact, &mut host).await;
        let has_more = host.job().read() > read;
        read = host.job().read();
        match host.outcome().copied().unwrap_or(Found::Nothing) {
            Found::Whole(key) => break Key::Dallas(key),
            Found::Wrong(rom) => {
                is_wrong = if wrong == Some(rom) { is_wrong + 1 } else { 1 };
                wrong = Some(rom);
                if is_wrong == SURE {
                    break number_only(rom);
                }
            }
            Found::Part(key) => {
                is_stuck = if has_more { 1 } else { is_stuck + 1 };
                if is_stuck == STUCK {
                    break number_only(key.rom);
                }
            }
            Found::Nothing | Found::Unknown => {}
        }
        is_idle = if has_more { 0 } else { is_idle + 1 };
        if is_idle == IDLE {
            return None;
        }
        clock.sleep(PAUSE).await;
        host.again();
    };
    place.keep(key);
    Some(of(key))
}

/// Hears the same key of Cyfral or Metakom twice. Neither says anything that could be checked.
async fn listen<C: Contact>(contact: &mut C, clock: &dyn Clock, place: &mut Place<'_>) -> Option<ContactKey> {
    let twice = async || {
        let mut listening = Listening::new(contact.ear(), SILENCE);
        let mut decoder = Decoder::new();
        let mut pulses = [Pulse::low(0); 32];
        let mut last = None;
        loop {
            match listening.hear(&mut pulses).await {
                Heard::Pulses(count) => {
                    for pulse in &pulses[..count] {
                        let Some(key) = decoder.feed(*pulse) else { continue };
                        if last.replace(key) == Some(key) {
                            return key;
                        }
                    }
                }
                Heard::Lost => decoder.reset(),
                Heard::Silence => {}
            }
        }
    };
    let key = clock.within(LISTENS, twice).await?;
    place.empty();
    place.keep(key);
    Some(of(key))
}

/// Is a key that says its number again and again, whether somebody hears it or not.
async fn say<C: Contact>(contact: &mut C, encoder: impl Encoder) -> Ending {
    let mut pulses = Repeat::new(encoder, 1, || true);
    while contact.talk(&Began, &mut pulses).await == Err(Late) {}
    Ending::Whole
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
