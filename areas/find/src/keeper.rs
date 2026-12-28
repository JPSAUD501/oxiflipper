// SPDX-License-Identifier: GPL-3.0-only

//! Between the card and the device. The device goes on with the beacon by itself, and this reads the files that it comes
//! from and keeps the one that Momentum goes by. So nothing of it has to be there while no screen is about the beacon.

use core::{fmt::Write as _, ops::ControlFlow};

use oxiflipper_bluetooth::Name;
use oxiflipper_design::{Line, Text};
use oxiflipper_files::Place;
use oxiflipper_findmy::{PublicKey, Signal, State, Tag};
use oxiflipper_hash::Crc32;
use oxiflipper_ports::{
    Card, Clock, Files, Folder, LastingYes, Path, Unkept,
    finding::{Finding, How, KEYS, KeyRecord, Owner},
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::{Error, Stamp};
use oxiflipper_ui::{Ending, Permit, card_code};

use crate::{
    beacon,
    work::{Found, New, Put, Source, Standing, Work, Wrong, sort, with},
};

const FOLDER: Folder = Folder::new("apps_data/findmy");
const STATE: &str = "findmy_state.txt";
/// Where a file goes that has the name of ours and is of another kind.
const NOT_OURS: &str = "findmy_state.old.txt";
/// The store of the device has room for the keys once it wrote down what came before them.
const STORE_TRIES: u8 = 50;
const STORE_WAIT: u64 = 100;

/// What of the device it needs.
#[derive(Clone, Copy)]
pub struct Parts<'p> {
    pub card: &'p dyn Card,
    pub clock: &'p dyn Clock,
    pub finding: &'p dyn Finding,
}

/// Whoever has it calls [`Keeper::tend`] at first and from time to time.
pub struct Keeper<'p> {
    parts: Parts<'p>,
    /// What the card has, once somebody looked.
    there: Option<There>,
    /// The file that was read last, when the card does not say so yet.
    last: Option<Line>,
    /// What the card had set, until it is told.
    how: Option<How>,
    /// The first keys of the file that was read last.
    keys: [PublicKey; KEYS],
}

struct There {
    /// As it is in the file. Of several keys the tag is the first one, which stands for all of them.
    state: State,
    /// Of the keys that the file names, or 0.
    keys_sum: u32,
    /// The file is of another kind or version.
    is_not_ours: bool,
}

/// What is in a file of keys, beside the first ones of them.
#[derive(Clone, Copy)]
struct KeyFile {
    first: PublicKey,
    count: u32,
    sum: u32,
}

impl<'p> Keeper<'p> {
    pub const fn new(parts: Parts<'p>) -> Self {
        Self { parts, there: None, last: None, how: None, keys: [PublicKey([0; 28]); KEYS] }
    }

    pub fn standing(&self) -> Standing {
        let finds = self.parts.finding.finds();
        let there = self.there.as_ref().map(|there| &there.state);
        let on_card = there.and_then(|state| state.last.as_ref().or(state.keys.as_ref()));
        Standing {
            tag: finds.tag,
            keys: if finds.tag.is_some() { finds.keys } else { 0 },
            owner: finds.owner,
            silent: self.parts.finding.silent(),
            file: self.last.clone().or_else(|| on_card.map(|path| Line::of(path.as_str()))).unwrap_or_default(),
        }
    }

    /// Does one of the works. Two have no end by themselves and give none: [`Work::Watch`], for which there is
    /// [`Watching`], and [`Work::Beacon`]. `who` is the name of the program that has the link, for what a program chose on
    /// the screen.
    pub async fn work(
        &mut self,
        work: &Work,
        permit: Option<&Permit>,
        who: &str,
        tell: &mut dyn FnMut(Found),
    ) -> Option<Ending> {
        let done = match (work, permit) {
            (Work::Watch, _) => return None,
            (Work::Beacon { every, strength }, Some(permit)) => {
                let begun = beacon::begin(self.parts.finding, *every, *strength, permit, who);
                return begun.err().map(Ending::Failed);
            }
            (Work::Read { path }, _) => {
                self.last = Some(path.clone());
                self.read(path.as_str()).await.map(&mut *tell)
            }
            (Work::Save(new), Some(permit)) => self.save(new, permit).await.map(|_| ()),
            (Work::Put(put), Some(permit)) => {
                self.put(put, permit).await.map(|replaced| tell(Found::Replaced(replaced)))
            }
            (Work::Agree, _) => self.agree().await.map_err(card_code),
            (Work::Save(_) | Work::Put(_) | Work::Beacon { .. }, None) => Err(ProblemCode::Refused),
        };
        self.how.take().map(Found::How).map(&mut *tell);
        if !matches!(work, Work::Read { .. }) {
            tell(Found::Standing(self.standing()));
        }
        Some(done.map_or_else(Ending::Failed, |()| Ending::Done))
    }

    /// Looks at the card the first time, and writes there what changed. When the card had options that count here, it gives
    /// them, and they go to the settings of the device as [`Options`](crate::Options). Without a card the next time does it.
    pub async fn tend(&mut self) -> Option<How> {
        let _ = self.agree().await;
        self.how.take()
    }

    async fn agree(&mut self) -> Result<(), Error> {
        if self.there.is_none() {
            return self.look().await;
        }
        let has_last = self.last.is_none();
        if self.parts.finding.finds().is_ahead || !has_last {
            self.write_down().await?;
        }
        Ok(())
    }

    /// Reads what the card has. When somebody changed it since both agreed, the tag there counts, and how it is sent. The
    /// switch there only counts for a device that has no tag yet.
    async fn look(&mut self) -> Result<(), Error> {
        let Parts { finding, card, .. } = self.parts;
        let mut files = Files::new(card);
        let mut room = [0; 1024];
        let length = match files.open(FOLDER.path(STATE)?).await {
            Ok(mut file) => files.read(&mut file, 0, &mut room).await?,
            Err(Error::NotFound) => 0,
            Err(error) => return Err(error),
        };
        let text = room.get(..length).unwrap_or(&[]);
        let read = State::read(text).ok();
        let (is_not_ours, state) = (length > 0 && read.is_none(), read.unwrap_or_default());
        let keys = match state.keys.as_ref().and_then(|path| on_card(path.as_str())) {
            Some(path) => self.keys_in(path).await.ok().and_then(Result::ok),
            None => None,
        };
        let keys_sum = keys.map_or(0, |keys| keys.sum);
        let sum = Crc32::of(text) ^ keys_sum;
        self.there = Some(There { state, keys_sum, is_not_ours });

        let ours = finding.finds();
        // When its file with several keys is gone, the ones that the device has go on.
        let has_tag = state.tag.is_some() && (state.keys.is_none() || keys.is_some());
        if read.is_some() && ours.card != Some(sum) && (has_tag || ours.tag.is_none()) {
            if !ours.is_ahead {
                let State { every, strength, shows_address, .. } = state;
                let how = How { every, strength, shows_address };
                finding.set(how);
                self.how = Some(how);
            }
            if let Some(tag) = state.tag {
                self.spread(&state, keys).await?;
                if !self.hand_over(tag, keys, sum).await {
                    return Err(Error::InUse);
                }
                if ours.tag.is_none() && state.is_on {
                    finding.begin(Owner::Person, &LastingYes::that_was_kept());
                }
            }
        }

        let ours = finding.finds();
        let is_same = !is_not_ours && *self.next().text(&mut [0; 1024]) == *text;
        if !is_same && (ours.is_ahead || self.last.is_some() || ours.tag.is_some() && !is_not_ours) {
            return self.write_down().await;
        }
        if !is_not_ours {
            finding.agrees(sum);
        }
        Ok(())
    }

    /// What the card is to have.
    fn next(&self) -> State {
        let finds = self.parts.finding.finds();
        let there = self.there.as_ref().map(|there| there.state).unwrap_or_default();
        State {
            is_on: finds.is_on,
            every: finds.how.every,
            strength: finds.how.strength,
            shows_address: finds.how.shows_address,
            tag: if there.keys.is_some() { there.tag } else { finds.tag },
            keys: there.keys,
            last: self.last.as_ref().map(|path| Name::new(path.as_str())).or(there.last),
        }
    }

    async fn write_down(&mut self) -> Result<(), Error> {
        let keys_sum = self.there.as_ref().map_or(0, |there| there.keys_sum);
        let sum = self.write(&self.next(), keys_sum).await?;
        self.parts.finding.agrees(sum);
        Ok(())
    }

    /// The state on the card is the old one or the new one, and never a part of it. It gives the sum of what is there now.
    async fn write(&mut self, state: &State, keys_sum: u32) -> Result<u32, Error> {
        let mut files = Files::new(self.parts.card);
        if self.there.as_ref().is_some_and(|there| there.is_not_ours) {
            files.replace(FOLDER.path(STATE)?, FOLDER.path(NOT_OURS)?).await?;
        }
        let mut room = [0; 1024];
        let text = state.text(&mut room);
        let mut saving = files.save(FOLDER.path(STATE)?).await?;
        saving.write(text).await?;
        saving.finish().await?;
        self.there = Some(There { state: *state, keys_sum, is_not_ours: false });
        self.last = None;
        Ok(Crc32::of(text) ^ keys_sum)
    }

    /// Puts another finder tag in the place of the one that is there, and gives the file that has the old one now. Until all
    /// of the new one is there, the old one goes on.
    async fn save(&mut self, new: &New, _: &Permit) -> Result<Line, ProblemCode> {
        if self.there.is_none() {
            self.look().await.map_err(card_code)?;
        }
        let (path, keys) = match new {
            New::Tag(_) => (None, None),
            New::Keys { path, .. } => {
                let place = on_card(path.as_str()).ok_or(ProblemCode::NotFound)?;
                let keys = self.keys_in(place).await.map_err(card_code)?.map_err(|_| ProblemCode::Invalid)?;
                (Some(Name::new(path.as_str())), Some(keys))
            }
        };
        let before = self.next();
        let mut replaced = Line::default();
        match (before.keys, before.tag) {
            (Some(keys), Some(_)) if Some(keys) != path => replaced = Line::of(keys.as_str()),
            (None, Some(tag)) if tag != new.tag() => {
                let name = name_of(&tag);
                self.set_aside(&tag, name.as_str()).await.map_err(card_code)?;
                replaced = Line::from_format(format_args!("{}/{}", oxiflipper_findmy::FOLDER, name.as_str()));
            }
            _ => {}
        }
        let state = State { tag: Some(new.tag()), keys: path, ..before };
        self.spread(&state, keys).await.map_err(card_code)?;
        let sum = self.write(&state, keys.map_or(0, |keys| keys.sum)).await.map_err(card_code)?;
        if self.hand_over(new.tag(), keys, sum).await { Ok(replaced) } else { Err(ProblemCode::Failed) }
    }

    async fn set_aside(&mut self, tag: &Tag, name: &str) -> Result<(), Error> {
        let line = nrf_line(tag, self.parts.clock.date());
        let mut files = Files::new(self.parts.card);
        let mut saving = files.save(FOLDER.path(name)?).await?;
        saving.write(line.as_str().as_bytes()).await?;
        saving.finish().await
    }

    /// From here on the device sends this one. The keys are those that [`Keeper::keys_in`] read last.
    async fn hand_over(&mut self, tag: Tag, keys: Option<KeyFile>, sum: u32) -> bool {
        let Parts { finding, clock, .. } = self.parts;
        let count = keys.map_or(1, |keys| keys.count);
        if count > 1 {
            let keys = self.keys.get(..count as usize).unwrap_or(&self.keys);
            let mut tries = 0;
            while let Err(why) = finding.keep_keys(keys) {
                tries += 1;
                if why == Unkept::Never || tries == STORE_TRIES {
                    return false;
                }
                clock.sleep(STORE_WAIT).await;
            }
        }
        finding.replace(tag, count, sum);
        true
    }

    /// When there are more keys than the device keeps, it finds each of them here.
    async fn spread(&mut self, state: &State, keys: Option<KeyFile>) -> Result<(), Error> {
        let Some(keys) = keys.filter(|keys| keys.count as usize > KEYS) else { return Ok(()) };
        let Some(path) = state.keys.as_ref().and_then(|path| on_card(path.as_str())) else { return Ok(()) };
        let mut files = Files::new(self.parts.card);
        let mut file = files.open(path).await?;
        let mut saving = files.save(FOLDER.path(KeyRecord::FILE)?).await?;
        let mut from = Some(Place::START);
        while let Some(place) = from {
            let mut records = [0; 16 * KeyRecord::LENGTH];
            let mut length = 0;
            let read = saving.read_text(&mut file, place, |part| {
                let Some(Ok(key)) = PublicKey::in_part(&part) else { return ControlFlow::Continue(()) };
                let Some(room) = records.get_mut(length..length + KeyRecord::LENGTH) else {
                    return ControlFlow::Break(part.place);
                };
                room.copy_from_slice(&KeyRecord::of(&key, &keys.first));
                length += KeyRecord::LENGTH;
                ControlFlow::Continue(())
            });
            from = read.await?.break_value();
            saving.write(records.get(..length).unwrap_or(&[])).await?;
        }
        saving.finish().await
    }

    /// Reads a file of keys or of nRF Connect. What is in it says which it is, and not its name.
    async fn read(&mut self, path: &str) -> Result<Found, ProblemCode> {
        const DOES_NOT_OPEN: Found = Found::Wrong(Wrong::DoesNotOpen);
        let Some(place) = on_card(path) else { return Ok(DOES_NOT_OPEN) };
        let mut files = Files::new(self.parts.card);
        // The first line is enough for nRF Connect.
        let mut start = [0; 512];
        let read = async {
            let mut file = files.open(place).await?;
            files.read(&mut file, 0, &mut start).await
        };
        let start = match read.await {
            Ok(length) => start.get(..length).unwrap_or(&[]),
            Err(error @ (Error::Gone | Error::Unknown)) => return Err(card_code(error)),
            Err(_) => return Ok(DOES_NOT_OPEN),
        };
        if Signal::is_in(start) {
            let name = path.rsplit('/').next().unwrap_or(path);
            return Ok(Signal::in_file(name, start).map_or_else(|fault| Found::Wrong(fault.into()), sort));
        }
        let KeyFile { first, count, .. } = match self.keys_in(place).await {
            Ok(Ok(keys)) => keys,
            Ok(Err(wrong)) => return Ok(Found::Wrong(wrong)),
            Err(error) => return Err(card_code(error)),
        };
        Ok(match (Line::whole(path), count) {
            (None, _) => DOES_NOT_OPEN,
            (Some(_), 1) => Found::New(New::Tag(Tag::of_key(&first))),
            (Some(path), _) => Found::New(New::Keys { path, count, first }),
        })
    }

    /// Reads what a program wants there, and saves it.
    async fn put(&mut self, put: &Put, permit: &Permit) -> Result<Line, ProblemCode> {
        let found = match &put.from {
            Source::File(path) => self.read(path.as_str()).await?,
            Source::Key(key) => Found::New(New::Tag(Tag::of_key(key))),
            Source::Signal(signal) => sort(*signal),
        };
        let new = match (found, put.network) {
            (Found::New(new), _) => new,
            (Found::Unsure(signal), Some(network)) => with(signal, network).map_err(|_| ProblemCode::Invalid)?,
            (Found::Wrong(Wrong::DoesNotOpen), _) => return Err(ProblemCode::NotFound),
            _ => return Err(ProblemCode::Invalid),
        };
        self.save(&new, permit).await
    }

    /// Goes through the keys of a file, and has the first ones at hand after it.
    async fn keys_in(&mut self, path: Path<'_>) -> Result<Result<KeyFile, Wrong>, Error> {
        let (mut count, mut sum) = (0, Crc32::new());
        let mut files = Files::new(self.parts.card);
        let mut file = files.open(path).await?;
        let read = files.read_text(&mut file, Place::START, |part| {
            let key = match PublicKey::in_part(&part) {
                None => return ControlFlow::Continue(()),
                Some(Err(fault)) => return ControlFlow::Break(fault.into()),
                Some(Ok(key)) => key,
            };
            sum.add(&key.0);
            if let Some(room) = self.keys.get_mut(count) {
                *room = key;
            }
            count += 1;
            ControlFlow::Continue(())
        });
        if let ControlFlow::Break(wrong) = read.await? {
            return Ok(Err(wrong));
        }
        let [first, ..] = self.keys;
        let count = u32::try_from(count).unwrap_or(u32::MAX);
        Ok(if count == 0 { Err(Wrong::Format) } else { Ok(KeyFile { first, count, sum: sum.sum() }) })
    }
}

/// For [`Work::Watch`]: what of the keeper was told already.
#[derive(Default)]
pub struct Watching(Option<Standing>);

impl Watching {
    /// How it is, when that is not what was told last. Whoever does the work asks after anything that happened.
    pub fn look(&mut self, keeper: &Keeper<'_>) -> Option<Standing> {
        let standing = keeper.standing();
        if self.0.as_ref() == Some(&standing) {
            return None;
        }
        self.0 = Some(standing.clone());
        Some(standing)
    }
}

/// A place anywhere on the card.
fn on_card(path: &str) -> Option<Path<'_>> {
    Folder::CARD.path(path.strip_prefix("/ext/")?).ok().filter(|path| !path.rest().is_empty())
}

/// The file for one that another took the place of. It is as one of nRF Connect, which has room for a tag of any network,
/// so it can be put in again.
fn name_of(tag: &Tag) -> Text<32> {
    let [a, b, c, d, e, f] = tag.address().0;
    Text::from_format(format_args!("{a:02X}-{b:02X}-{c:02X}-{d:02X}-{e:02X}-{f:02X}_old.txt"))
}

fn nrf_line(tag: &Tag, date: Stamp) -> Text<128> {
    let Stamp { year, month, day, hour, minute, second } = date;
    let mut line = Text::from_format(format_args!(
        "{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}.000, 0 dBm, 0x"
    ));
    for byte in tag.data() {
        // There is room for the longest.
        let _ = write!(line, "{byte:02X}");
    }
    line.push('\n');
    line
}
