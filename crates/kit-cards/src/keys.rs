// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::Header;
use oxiflipper_kit::{
    Ban, ContactKeys, Files, Hardware, Missing, News, Over, Part, Refusal,
    ibutton::{
        Asked, Asking, Copied, Copying, Dallas, Decoder, Found, Image, KINDS, Key, KeyReader, LARGEST, Model, Reading,
        Rom, Writing, Written,
    },
    read_lines,
    rfid::waves,
    save_lines,
    signal::{Decoder as _, Pulse},
};

use crate::{Seen, There, Try, is_over, wire::run};

/// Reads contact keys, keeps one of them with all of its memory, and makes blanks into it.
///
/// A person holds a key there with a finger, so it comes and goes all the time. Nothing here believes in a single look
/// that is not checked by a number, neither that a key is there nor that it is gone.
pub struct Keys {
    memory: [u8; LARGEST],
    /// What is in the memory is of this key.
    key: Option<Key>,
    /// Whether that is all of it, and not only its number.
    is_whole: bool,
    there: There<Key>,
    /// What talks by itself, and what it said last.
    decoder: Decoder,
    last: Option<Key>,
    said: Option<Key>,
    does: Does,
    next: u32,
}

#[derive(Clone, Copy)]
enum Does {
    Nothing,
    Looks,
    Reads(Reads),
    Writes { over: Option<usize>, told: Option<Try> },
}

/// How far a key is read.
#[derive(Clone, Copy)]
struct Reads {
    key: Option<(Dallas, usize)>,
    /// The last number with a wrong check, and how often it came.
    wrong: Option<Rom>,
    is_wrong: u8,
    is_stuck: u8,
    is_idle: u8,
}

// All of these are in milliseconds, and all are starting points: nobody held a key to a device yet.

/// Between two looks for a key. A key of Cyfral or Metakom that is there says all of its number twice meanwhile.
const PAUSE: u32 = 50;
/// A key that is away for so long was taken away, and did not just lose the contact.
const AWAY: u32 = 2_000;
/// Before a blank is tried again that did not take it.
const AGAIN: u32 = 500;

/// How often the same wrong check comes before it is what the key has, and not a bad contact.
const SURE: u8 = 3;
/// How often a memory stops at the same place before the number has to do.
const STUCK: u8 = 5;
/// How often a key may say nothing that helps before it is taken for gone.
const IDLE: u8 = 10;
/// How much of a memory is read or written before the app's own keys have their turn.
const PIECE: usize = 64;
/// A pause between two rounds of a key that talks by itself, in microseconds.
const SILENCE: u32 = 5_000;

impl Keys {
    pub const NEW: Self = Self {
        memory: [0; LARGEST],
        key: None,
        is_whole: false,
        there: There(None),
        decoder: Decoder::new(),
        last: None,
        said: None,
        does: Does::Nothing,
        next: 0,
    };

    /// Each key that is held to the device is a [`Seen::There`], and is then in the memory. It begins as
    /// [`ContactKeys::listen`] does.
    pub fn read(&mut self, keys: &mut dyn ContactKeys, now: u32) -> Result<(), Refusal> {
        keys.listen()?;
        (self.there, self.does, self.next) = (There(None), Does::Looks, now);
        Ok(())
    }

    /// Makes a blank the key that is in the memory, once one is there, and reads it back. It tries the kinds of blanks
    /// until one took it. There is none for the keys that talk by themselves. The key that the person pressed is for all
    /// of it, as with [`Hardware::keep_sending`].
    pub fn write(&mut self, hardware: &mut dyn Hardware, now: u32) -> Result<(), Refusal> {
        let Some(Key::Dallas(_)) = self.key else { return Err(Refusal::NotPossible) };
        hardware.keep_sending(Part::ContactKey)?;
        hardware.contact_keys().listen()?;
        (self.does, self.next) = (Does::Writes { over: None, told: None }, now);
        Ok(())
    }

    /// The device is the key that is in the memory. It begins as [`ContactKeys::be`] does.
    pub fn act(&mut self, keys: &mut dyn ContactKeys) -> Result<(), Refusal> {
        let image = self.image().ok_or(Refusal::Missing(Missing::Card))?;
        let silence = [Pulse::high(SILENCE)];
        match image.key() {
            Key::Dallas(key) => keys.be(key.rom.0, image.memory())?,
            Key::Cyfral(key) => keys.say(&mut waves(key.encoder().chain(silence)))?,
            Key::Metakom(key) => keys.say(&mut waves(key.encoder().chain(silence)))?,
        }
        self.does = Does::Nothing;
        Ok(())
    }

    /// Takes what a reader wrote in the key that the device was. It comes after [`stop`](Hardware::stop).
    pub fn take_back(&mut self, keys: &mut dyn ContactKeys) -> Result<(), Refusal> {
        let size = self.image().map_or(0, |image| image.memory().len());
        let mut at = 0;
        while at < size {
            match keys.memory(at as u16, &mut self.memory[at..size])? {
                0 => return Err(Refusal::Missing(Missing::Card)),
                count => at += count,
            }
        }
        Ok(())
    }

    /// The key that is in the memory.
    pub fn image(&self) -> Option<Image<'_>> {
        Image::new(self.key?, &self.memory)
    }

    /// The memory is this key from now on, of which only the number is known.
    pub fn put(&mut self, key: Key) {
        self.memory.fill(0);
        (self.key, self.is_whole) = (Some(key), false);
    }

    /// Takes the key of an `.ibtn` file.
    pub fn load(&mut self, files: &mut dyn Files, name: &str) -> Result<(), Refusal> {
        const NOTHING_IN_IT: Refusal = Refusal::Missing(Missing::File);

        self.key = None;
        let mut header = Header::new(KINDS);
        let mut memory = Some(&mut self.memory);
        let (mut reader, mut key) = (None, None);
        let read = read_lines::<256>(files, name, |part| {
            match &mut reader {
                _ if key.is_some() => {}
                Some(reader) => key = KeyReader::read(reader, &part)?,
                None => {
                    if let Some((_, version)) = header.read(&part)? {
                        reader = memory.take().map(|memory| KeyReader::new(version, memory));
                    }
                }
            }
            Ok(())
        });
        read.map_err(|fault| match fault {
            oxiflipper_kit::Fault::Card(trouble) => Refusal::File(trouble),
            oxiflipper_kit::Fault::Content(_) => NOTHING_IN_IT,
        })?;
        (self.key, self.is_whole) = (Some(key.ok_or(NOTHING_IN_IT)?), true);
        Ok(())
    }

    /// Puts the key in an `.ibtn` file, in the place of the one with this name.
    pub fn save(&self, files: &mut dyn Files, name: &str) -> Result<(), Refusal> {
        let image = self.image().ok_or(Refusal::Missing(Missing::Card))?;
        save_lines(files, name, Over::Itself, image.lines()).map_err(Refusal::File)
    }

    /// When [`wake`](Self::wake) is next.
    pub const fn wakes(&self) -> Option<u32> {
        match self.does {
            Does::Nothing => None,
            _ => Some(self.next),
        }
    }

    pub fn wake(&mut self, hardware: &mut dyn Hardware, now: u32) -> Result<Option<Seen<Key>>, Refusal> {
        if !is_over(self.next, now) {
            return Ok(None);
        }
        self.next = now.wrapping_add(PAUSE);
        match self.go_on(hardware, now) {
            // It goes on after the lock.
            Err(Refusal::NotAllowed(Ban::Locked)) => Ok(None),
            seen => seen,
        }
    }

    fn go_on(&mut self, hardware: &mut dyn Hardware, now: u32) -> Result<Option<Seen<Key>>, Refusal> {
        match self.does {
            Does::Nothing => Ok(None),
            Does::Looks => self.look(hardware.contact_keys(), now),
            Does::Reads(reads) => self.read_on(hardware.contact_keys(), reads, now),
            Does::Writes { over, told } => {
                let seen = self.write_on(hardware.contact_keys(), over, now)?;
                match seen {
                    Some(Seen::Written) => {
                        hardware.stop(Part::ContactKey);
                        self.does = Does::Nothing;
                    }
                    // That there is nobody, or somebody else, is told when it begins to be so. A try is told each time.
                    Some(Seen::Tried(how)) => {
                        if let Does::Writes { told, .. } = &mut self.does {
                            *told = Some(how);
                        }
                        if matches!(how, Try::Nothing | Try::Other) && told == Some(how) {
                            return Ok(None);
                        }
                    }
                    _ => {}
                }
                Ok(seen)
            }
        }
    }

    /// Takes what the app hears, all of it.
    pub fn news(&mut self, news: &News<'_>) {
        match news {
            News::Pulses(Part::ContactKey, pulses) => {
                for pulse in *pulses {
                    let Some(key) = self.decoder.feed(*pulse) else { continue };
                    // Neither of them says anything that could be checked, so it has to come twice.
                    if self.last.replace(key) == Some(key) {
                        self.said = Some(key);
                    }
                }
            }
            News::Broken(Part::ContactKey, _) => self.decoder.reset(),
            News::Lost(Part::ContactKey, _) | News::Ended(Part::ContactKey, _) => self.does = Does::Nothing,
            _ => {}
        }
    }

    fn look(&mut self, keys: &mut dyn ContactKeys, now: u32) -> Result<Option<Seen<Key>>, Refusal> {
        let asked = run(keys, &mut Asking::new(), |_| true)?;
        // Since the last look.
        (self.last, self.decoder) = (None, Decoder::new());
        let said = self.said.take();
        let known = match self.there.0 {
            Some((Key::Dallas(key), _)) => Some(key),
            _ => None,
        };
        match (asked, said, known) {
            (Some(Asked::One(rom) | Asked::Wrong(rom)), _, Some(key)) if key.rom == rom => {
                Ok(self.there.sees(Key::Dallas(key), now))
            }
            // Something that talks by itself makes no sense as an answer.
            (Some(Asked::Wrong(_) | Asked::Nobody) | None, Some(key), _) => {
                self.put(key);
                self.is_whole = true;
                Ok(self.there.sees(key, now))
            }
            (Some(Asked::Nobody) | None, None, _) => Ok(self.there.misses(AWAY, now)),
            (Some(Asked::One(_) | Asked::Several | Asked::Wrong(_)), ..) => {
                self.key = None;
                let reads = Reads { key: None, wrong: None, is_wrong: 0, is_stuck: 0, is_idle: 0 };
                (self.does, self.next) = (Does::Reads(reads), now);
                Ok(None)
            }
        }
    }

    /// Reads a piece more of the key that is there, and has it once all of it is sure.
    fn read_on(
        &mut self,
        keys: &mut dyn ContactKeys,
        mut reads: Reads,
        now: u32,
    ) -> Result<Option<Seen<Key>>, Refusal> {
        let before = reads.key.map_or(0, |(_, read)| read);
        // To look for its number again would take longer than the piece.
        let mut job = match reads.key {
            Some((key, read)) => Reading::of(key.rom, &mut self.memory).after(key, read),
            None => Reading::new(&mut self.memory),
        };
        let found = run(keys, &mut job, |job| job.read() < before + PIECE || job.key().is_none())?;
        let (read, has_more) = (job.read(), job.read() > before);
        reads.key = job.key().map(|key| (key, read));
        let mut is_idle = !has_more;
        let (key, is_whole) = match found {
            Some(Found::Whole(key)) => (Some(key), true),
            Some(Found::Wrong(rom)) => {
                reads.is_wrong = if reads.wrong == Some(rom) { reads.is_wrong + 1 } else { 1 };
                reads.wrong = Some(rom);
                ((reads.is_wrong == SURE).then(|| number_only(rom)), false)
            }
            Some(Found::Part(key)) => {
                reads.is_stuck = if has_more { 1 } else { reads.is_stuck + 1 };
                ((reads.is_stuck == STUCK).then(|| number_only(key.rom)), false)
            }
            Some(Found::Nothing | Found::Unknown) => (None, false),
            None => {
                is_idle = false;
                self.next = now;
                (None, false)
            }
        };
        if let Some(key) = key {
            (self.key, self.is_whole, self.does) = (Some(Key::Dallas(key)), is_whole, Does::Looks);
            return Ok(self.there.sees(Key::Dallas(key), now));
        }
        reads.is_idle = if is_idle { reads.is_idle + 1 } else { 0 };
        self.does = if reads.is_idle == IDLE { Does::Looks } else { Does::Reads(reads) };
        Ok(self.there.misses(AWAY, now))
    }

    fn write_on(
        &mut self,
        keys: &mut dyn ContactKeys,
        over: Option<usize>,
        now: u32,
    ) -> Result<Option<Seen<Key>>, Refusal> {
        let (Some(Key::Dallas(key)), Some(image)) = (self.key, self.image()) else {
            return Err(Refusal::NotPossible);
        };
        let tried = |how| Ok(Some(Seen::Tried(how)));
        let had = match run(keys, &mut Asking::new(), |_| true)? {
            Some(Asked::One(rom) | Asked::Wrong(rom)) => rom,
            Some(Asked::Nobody) | None => return tried(Try::Nothing),
            // With a second one there, both would be written.
            Some(Asked::Several) => return tried(Try::Other),
        };
        let failed = if had == key.rom {
            let copying = if self.is_whole { Copying::new(image, had) } else { None };
            let Some(copying) = copying else { return Ok(Some(Seen::Written)) };
            let before = over.unwrap_or(0);
            let mut copying = copying.after(before);
            let copied = run(keys, &mut copying, |job| job.written() < before + PIECE)?;
            let written = copying.written();
            self.does = Does::Writes { over: Some(written), told: None };
            match copied {
                None => {
                    self.next = now;
                    return Ok(None);
                }
                Some(Copied::Whole) => return Ok(Some(Seen::Written)),
                Some(Copied::Refused) => Try::Refused,
                Some(Copied::Part) => Try::Part,
                Some(Copied::Other(_)) => Try::Other,
                Some(Copied::Nothing) => Try::Nothing,
            }
        } else if Dallas::of(had).model.memory().is_some() {
            return tried(Try::Other);
        } else {
            match run(keys, &mut Writing::new(key.rom, key.model.blanks()), |_| true)? {
                // It is looked at once more, and may have a memory to write too.
                Some(Written::As(_)) => return Ok(None),
                Some(Written::Refused(_)) => Try::Refused,
                Some(Written::Gone) | None => Try::Part,
            }
        };
        self.next = now.wrapping_add(AGAIN);
        tried(failed)
    }
}

/// What is known of a key whose memory could not be read: it is as good as one that has none.
const fn number_only(rom: Rom) -> Dallas {
    let Dallas { model, rom } = Dallas::of(rom);
    Dallas { model: if model.memory().is_some() { Model::Generic } else { model }, rom }
}
