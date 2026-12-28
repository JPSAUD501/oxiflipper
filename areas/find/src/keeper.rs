// SPDX-License-Identifier: GPL-3.0-only

//! Whoever keeps the beacon. It goes on with no screen, behind the lock and after a restart, so it is of no area that is
//! open: the device has one of these for as long as it is on.

use core::{fmt::Write as _, ops::ControlFlow};

use oxiflipper_bluetooth::{Beacon, Name};
use oxiflipper_design::{Line, Text};
use oxiflipper_files::Writer;
use oxiflipper_findmy::{Battery, Network, PublicKey, Seconds, Signal, State, Strength, Tag};
use oxiflipper_ports::{self as ports, Beacons, Card, Clock, Files, Folder, LastingYes, Path, Silent};
use oxiflipper_protocol::oxi::{
    FindNetwork, FindState, FindStateBattery, FindStateOwner, FindStateSilence, ProblemCode, Reply, Request,
};
use oxiflipper_storage::{Error, Stamp};
use oxiflipper_ui::{By, Ending, Permit, card_code, options::Number};

use crate::{
    Options,
    work::{Found, New, Owner, Put, Source, Standing, Work, Wrong, sort, with},
};

const FOLDER: Folder = Folder::new("apps_data/findmy");
const STATE: &str = "findmy_state.txt";
/// Where a file goes that has the name of ours and is of another kind.
const NOT_OURS: &str = "findmy_state.old.txt";
/// How long each key of several is used.
const TURN_MINUTES: u8 = 15;

/// What of the device it needs.
#[derive(Clone, Copy)]
pub struct Parts<'p> {
    pub card: &'p dyn Card,
    pub clock: &'p dyn Clock,
    pub battery: &'p dyn ports::Battery,
    pub beacons: &'p dyn Beacons,
}

/// Whoever has it calls [`Keeper::tend`] when the device starts, when a card comes in, when the battery changes, after
/// anything else here, and once a minute.
pub struct Keeper<'p> {
    parts: Parts<'p>,
    /// `is_on` is of the person alone.
    state: State,
    /// How many keys the file has that [`State::keys`] names.
    keys: u32,
    /// Which of them is in use.
    key: Option<u32>,
    on: Option<(Owner, LastingYes)>,
    /// What the port was told last. Until it is told anything, the one that the device kept goes on.
    told: Option<Option<Beacon>>,
    kept: Kept,
    /// The one that was there before, on its way to a file of its own.
    old: Option<Tag>,
    /// The file that somebody read last.
    file: Line,
    /// The file that has the old one now, for the program that put another one in its place.
    replaced: Line,
}

/// What the card has of the state.
#[derive(Clone, Copy, Default)]
struct Kept {
    /// There was a card since the device started.
    is_read: bool,
    /// Something is not as the file has it.
    is_changed: bool,
    /// Who has the settings said how often and how strong, so that counts over what a card has.
    has_options: bool,
    /// Whether it is on was decided here, so that counts over what a card has.
    has_switch: bool,
    /// The file there is of another kind or version.
    is_not_ours: bool,
}

impl<'p> Keeper<'p> {
    /// `is_left_on` says that the device goes on by itself with the beacon that the person left on, before there is a card.
    /// Then it is on here too, and stays as it is until a card says whose signal it is.
    pub fn new(parts: Parts<'p>, is_left_on: bool) -> Self {
        Self {
            parts,
            state: State { is_on: is_left_on, ..State::default() },
            keys: 0,
            key: None,
            on: is_left_on.then(|| (Owner::Person, LastingYes::that_was_kept())),
            told: None,
            kept: Kept { has_switch: is_left_on, ..Kept::default() },
            old: None,
            file: Line::default(),
            replaced: Line::default(),
        }
    }

    pub fn standing(&self) -> Standing {
        Standing {
            tag: self.state.tag,
            keys: if self.state.tag.is_some() { self.keys.max(1) } else { 0 },
            owner: self.on.as_ref().map(|(owner, _)| owner.clone()),
            silent: self.parts.beacons.silent(),
            file: self.file.clone(),
        }
    }

    /// Does one of the works. Two have no end by themselves and give none: [`Work::Watch`], for which there is
    /// [`Watching`], and [`Work::Beacon`], which is over with [`Keeper::ends`]. That one comes here again whenever the
    /// shell changes it. `who` is the name of the program that has the link, for what a program chose on the screen.
    pub async fn work(
        &mut self,
        work: &Work,
        permit: Option<&Permit>,
        who: &str,
        tell: &mut dyn FnMut(Found),
    ) -> Option<Ending> {
        let done = match (work, permit) {
            (Work::Watch, _) => return None,
            (Work::Read { path }, _) => {
                self.file = path.clone();
                let read = self.read(path.as_str()).await.map(tell);
                return Some(read.map_or_else(Ending::Failed, |()| Ending::Done));
            }
            (Work::Beacon { every, strength }, Some(permit)) => {
                self.pace(*every, *strength);
                let begun = self.begin(permit, who);
                tell(Found::Standing(self.standing()));
                return begun.err().map(Ending::Failed);
            }
            (Work::Save(new), Some(permit)) => self.save(new, permit).await,
            (Work::Put(put), Some(permit)) => self.put(put, permit).await,
            (Work::Save(_) | Work::Put(_) | Work::Beacon { .. }, None) => Err(ProblemCode::Refused),
        };
        tell(Found::Standing(self.standing()));
        Some(done.map_or_else(Ending::Failed, |()| Ending::Done))
    }

    /// Does what has to be done from time to time: it reads what was kept, says how the battery is, goes on to the next
    /// key and keeps what changed. When the card had options that this did not know yet, it gives them, and they go to
    /// the settings of the device.
    pub async fn tend(&mut self) -> Option<Options> {
        let is_new = !self.kept.is_read && self.fetch().await.is_ok();
        self.go_on_to_the_next_key().await;
        self.send();
        // Without a card it goes on from memory, and the next time writes it.
        let _ = self.keep().await;
        is_new.then(|| Options {
            every: Number::near(self.state.every.get().into()),
            strength: Number::near(self.state.strength.get().into()),
            show_address: self.state.shows_address,
        })
    }

    /// The options, whenever they may be others. They count at once.
    pub fn set(&mut self, options: &Options) {
        self.options_are(options.show_address != self.state.shows_address);
        self.state.shows_address = options.show_address;
        self.pace(options.every, options.strength);
    }

    fn pace(&mut self, every: Number<1, 10>, strength: Number<0, 6>) {
        let number = |number: i32| u32::try_from(number).ok();
        let every = number(every.get()).and_then(Seconds::new).unwrap_or_default();
        let strength = number(strength.get()).and_then(Strength::new).unwrap_or_default();
        self.options_are((every, strength) != (self.state.every, self.state.strength));
        (self.state.every, self.state.strength) = (every, strength);
        self.send();
    }

    const fn options_are(&mut self, others: bool) {
        self.kept.is_changed |= others;
        self.kept.has_options |= others;
    }

    /// Whether it can be on for whoever this is. `who` is the name of the program. One that is on goes on, whatever keeps
    /// it silent and also without a finder tag, because that may only be for a while.
    pub fn can_begin(&self, by: By, who: &str) -> Result<(), ProblemCode> {
        match &self.on {
            Some((Owner::Agent(other), _)) if by == By::Agent && other.as_str() != who => Err(ProblemCode::Busy),
            Some(_) => Ok(()),
            None if self.state.tag.is_none() => Err(ProblemCode::Invalid),
            None => match self.parts.beacons.silent() {
                Some(Silent::NoStack | Silent::CannotDoIt) => Err(ProblemCode::Failed),
                Some(Silent::InUse) | None => Ok(()),
            },
        }
    }

    /// The switch is on: for the person until somebody turns it off, or for a program until it lets go. It is the same
    /// call when the person makes the one of a program theirs.
    fn begin(&mut self, permit: &Permit, who: &str) -> Result<(), ProblemCode> {
        self.can_begin(permit.by(), who)?;
        let owner = if permit.by() == By::Agent { Owner::Agent(Text::of(who)) } else { Owner::Person };
        if matches!(self.on, Some((Owner::Person, _))) || self.on.as_ref().is_some_and(|(now, _)| *now == owner) {
            return Ok(());
        }
        if owner == Owner::Person {
            self.switch(true);
        }
        self.on = Some((owner, LastingYes::from_permit(permit)));
        self.send();
        Ok(())
    }

    /// Whoever does [`Work::Beacon`] says so when the shell does not want it any more. `comes_back` is
    /// [`Shell::goes_on`](oxiflipper_ui::Shell::goes_on): while the device turns off the switch of the person is still on,
    /// and what the card has stays as it is.
    pub fn ends(&mut self, comes_back: bool) {
        self.on = None;
        if !comes_back && self.state.is_on {
            self.switch(false);
        }
        self.send();
    }

    /// The switch of the person.
    const fn switch(&mut self, is_on: bool) {
        self.state.is_on = is_on;
        (self.kept.is_changed, self.kept.has_switch) = (true, true);
    }

    /// Whether the person has it on, so it comes back after a restart. Whoever has the shell tells it with
    /// [`Shell::was_on`](oxiflipper_ui::Shell::was_on), at the start and once a card was read. The device keeps the beacon
    /// by this, each time that this did something.
    pub fn was_on(&self) -> bool {
        self.state.is_on
    }

    /// Puts another finder tag in the place of the one that is there. Until all of the new one is there, the old one goes
    /// on.
    async fn save(&mut self, new: &New, _: &Permit) -> Result<(), ProblemCode> {
        let before = (self.state, self.keys, self.key, self.old, self.kept);
        let replaced = self.state.tag.filter(|tag| *tag != new.tag());
        let file = match (replaced, self.state.keys) {
            (Some(_), Some(keys)) => Some(Line::of(keys.as_str())),
            (Some(tag), None) => {
                self.old = Some(tag);
                Some(Line::from_format(format_args!("{}/{}", oxiflipper_findmy::FOLDER, name_of(&tag).as_str())))
            }
            (None, _) => None,
        };
        (self.state.tag, self.key) = (Some(new.tag()), None);
        (self.state.keys, self.keys) = match new {
            New::Tag(_) => (None, 1),
            New::Keys { path, count, .. } => (Some(Name::new(path.as_str())), *count),
        };
        // A card that comes later does not turn it on.
        (self.kept.is_changed, self.kept.has_switch) = (true, true);
        self.go_on_to_the_next_key().await;
        match self.keep().await {
            // It is written once there is a card.
            Ok(()) | Err(Error::Gone) => {
                self.send();
                self.replaced = file.filter(|_| self.old.is_none()).unwrap_or_default();
                Ok(())
            }
            Err(error) => {
                (self.state, self.keys, self.key, self.old, self.kept) = before;
                Err(card_code(error))
            }
        }
    }

    /// Reads a file of keys or of nRF Connect. What is in it says which it is, and not its name.
    pub async fn read(&mut self, path: &str) -> Result<Found, ProblemCode> {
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
        let keys = match self.keys_in(place).await {
            Ok(Ok(keys)) => keys,
            Ok(Err(wrong)) => return Ok(Found::Wrong(wrong)),
            Err(error) => return Err(card_code(error)),
        };
        Ok(match (Line::whole(path), keys) {
            (None, _) => DOES_NOT_OPEN,
            (Some(_), (first, 1)) => Found::New(New::Tag(Tag::of_key(&first))),
            (Some(path), (first, count)) => Found::New(New::Keys { path, count, first }),
        })
    }

    /// What a program that asked for one of these by name hears, once it was done. To save is a work of the area, and
    /// [`turn`](crate::turn) does the other two.
    pub fn answer(&self, request: &Request<'_>, give: &mut dyn FnMut(Reply<'_>)) -> Result<(), ProblemCode> {
        match request {
            Request::FindRead => self.say("", &mut |state| give(Reply::FindRead(state))),
            Request::FindStart => self.say("", &mut |state| give(Reply::FindStart(state))),
            Request::FindStop => self.say("", &mut |state| give(Reply::FindStop(state))),
            Request::FindSave(_) => self.say(self.replaced.as_str(), &mut |state| give(Reply::FindSave(state))),
            _ => return Err(ProblemCode::Unsupported),
        }
        Ok(())
    }

    fn say(&self, old: &str, give: &mut dyn FnMut(FindState<'_>)) {
        let standing = self.standing();
        let (owner, program) = match &standing.owner {
            None => (FindStateOwner::Nobody, ""),
            Some(Owner::Person) => (FindStateOwner::Person, ""),
            Some(Owner::Agent(name)) => (FindStateOwner::Agent, name.as_str()),
        };
        let network = standing.tag.as_ref().map(Tag::network);
        let address = standing.tag.as_ref().map(Tag::address);
        give(FindState {
            has_tag: standing.tag.is_some(),
            owner,
            program,
            silence: match standing.silent {
                None => FindStateSilence::Nothing,
                Some(Silent::NoStack) => FindStateSilence::NoBluetooth,
                Some(Silent::CannotDoIt) => FindStateSilence::Cannot,
                Some(Silent::InUse) => FindStateSilence::InUse,
            },
            network: match network {
                None => FindNetwork::NotSaid,
                Some(Network::Apple) => FindNetwork::Apple,
                Some(Network::Samsung) => FindNetwork::Samsung,
                Some(Network::Tile) => FindNetwork::Tile,
            },
            address: address.as_ref().map_or(&[], |address| &address.0),
            battery: match (network, self.level()) {
                (Some(Network::Apple), Battery::Full) => FindStateBattery::Full,
                (Some(Network::Apple), Battery::Medium) => FindStateBattery::Medium,
                (Some(Network::Apple), Battery::Low) => FindStateBattery::Low,
                (Some(Network::Apple), Battery::Critical) => FindStateBattery::Critical,
                _ => FindStateBattery::Unsaid,
            },
            keys: standing.keys,
            old,
        });
    }

    /// Reads what a program wants there, and saves it.
    async fn put(&mut self, put: &Put, permit: &Permit) -> Result<(), ProblemCode> {
        let found = match &put.from {
            Source::File(path) => self.read(path.as_str()).await?,
            Source::Key(key) => Found::New(New::Tag(Tag::of_key(key))),
            Source::Signal(signal) => sort(*signal),
        };
        let new = match (found, put.network) {
            (Found::New(new), _) => new,
            (Found::Unsure(signal), Some(network)) => with(signal, network).map_err(|_| ProblemCode::Invalid)?,
            (Found::Wrong(Wrong::DoesNotOpen), _) => return Err(ProblemCode::NotFound),
            (Found::Unsure(_) | Found::Wrong(_) | Found::Standing(_), _) => return Err(ProblemCode::Invalid),
        };
        self.save(&new, permit).await
    }

    fn level(&self) -> Battery {
        // When the gauge does not know, nothing says that it is low.
        Battery::of_percent(self.parts.battery.charge().percent.unwrap_or(100))
    }

    /// Sends what there is to send now, when that is another thing than before.
    fn send(&mut self) {
        // Nobody knows the finder tag yet, or any more, and what the device kept is right as it is.
        if self.on.is_some() && self.state.tag.is_none() {
            return;
        }
        let state = State { is_on: self.on.is_some(), ..self.state };
        let beacon = state.beacon(self.level());
        if self.told == Some(beacon) {
            return;
        }
        match (&beacon, &self.on) {
            (Some(beacon), Some((_, yes))) => self.parts.beacons.send(beacon, yes),
            _ => self.parts.beacons.rest(),
        }
        self.told = Some(beacon);
    }

    /// Reads what was kept. What was decided since the device started, before there was a card, counts over it.
    async fn fetch(&mut self) -> Result<(), Error> {
        let mut files = Files::new(self.parts.card);
        let mut text = [0; 1024];
        let there = match files.open(FOLDER.path(STATE)?).await {
            Ok(mut file) => {
                let length = files.read(&mut file, 0, &mut text).await?;
                State::read(text.get(..length).unwrap_or(&[]))
            }
            Err(Error::NotFound) => Ok(State::default()),
            Err(error) => return Err(error),
        };
        self.kept.is_read = true;
        let Ok(there) = there else {
            self.kept.is_not_ours = true;
            return Ok(());
        };
        let ours = self.state;
        if !self.kept.has_options {
            let State { every, strength, shows_address, .. } = there;
            self.state = State { every, strength, shows_address, ..self.state };
        }
        if ours.tag.is_some() {
            self.old = there.tag.filter(|tag| there.keys.is_none() && Some(*tag) != ours.tag);
            return Ok(());
        }
        (self.state.tag, self.state.keys, self.keys) = (there.tag, there.keys, 1);
        if let (Some(path), "") = (&there.keys, self.file.as_str()) {
            self.file = Line::of(path.as_str());
        }
        if let Some(path) = &there.keys
            && let Some(place) = on_card(path.as_str())
            && let Ok(Ok((_, count))) = self.keys_in(place).await
        {
            self.keys = count;
        }
        if there.tag.is_none() {
            return Ok(());
        }
        if self.kept.has_switch {
            self.kept.is_changed |= ours.is_on != there.is_on;
        } else if there.is_on {
            self.state.is_on = true;
            self.on = Some((Owner::Person, LastingYes::that_was_kept()));
        }
        Ok(())
    }

    /// Writes what changed. The state on the card is the old one or the new one, and never a part of it.
    async fn keep(&mut self) -> Result<(), Error> {
        if !self.kept.is_changed && self.old.is_none() {
            return Ok(());
        }
        if !self.kept.is_read {
            self.fetch().await?;
        }
        let mut files = Files::new(self.parts.card);
        if let Some(old) = &self.old {
            let line = nrf_line(old, self.parts.clock.date());
            let name = name_of(old);
            let mut saving = files.save(FOLDER.path(name.as_str())?).await?;
            saving.write(line.as_str().as_bytes()).await?;
            saving.finish().await?;
            self.old = None;
        }
        if self.kept.is_not_ours {
            files.replace(FOLDER.path(STATE)?, FOLDER.path(NOT_OURS)?).await?;
            self.kept.is_not_ours = false;
        }
        // Its longest line is the path of a file.
        let mut text = [0; 768];
        let length = self.state.lines(|lines| Writer::new(lines).fill(&mut text));
        let mut saving = files.save(FOLDER.path(STATE)?).await?;
        saving.write(text.get(..length).unwrap_or(&[])).await?;
        saving.finish().await?;
        self.kept.is_changed = false;
        Ok(())
    }

    /// Of a file with several keys, the one whose turn it is. When the file is not there, the one in use goes on.
    async fn go_on_to_the_next_key(&mut self) {
        let Some(path) = self.state.keys.filter(|_| self.keys > 1) else { return };
        let turn = turn_of(self.parts.clock.date()) % self.keys;
        if self.key == Some(turn) {
            return;
        }
        if let Some(place) = on_card(path.as_str())
            && let Ok(Some(key)) = self.key_in(place, turn).await
        {
            (self.state.tag, self.key) = (Some(Tag::of_key(&key)), Some(turn));
        }
    }

    /// The first key of a file, and how many it has.
    async fn keys_in(&mut self, path: Path<'_>) -> Result<Result<(PublicKey, u32), Wrong>, Error> {
        let (mut first, mut count) = (None, 0);
        let wrong = self
            .each_key(path, |key| {
                let key = key?;
                first.get_or_insert(key);
                count += 1;
                Ok(())
            })
            .await?;
        Ok(match (wrong, first) {
            (Some(wrong), _) => Err(wrong),
            (None, None) => Err(Wrong::Format),
            (None, Some(first)) => Ok((first, count)),
        })
    }

    /// The key of a file that comes after so many others.
    async fn key_in(&mut self, path: Path<'_>, after: u32) -> Result<Option<PublicKey>, Error> {
        let (mut found, mut count) = (None, 0);
        self.each_key(path, |key| {
            if count == after {
                found = key.ok();
            }
            count += 1;
            Ok(())
        })
        .await?;
        Ok(found)
    }

    /// Gives the keys of a file one by one, until `each` does not want any more.
    async fn each_key(
        &mut self,
        path: Path<'_>,
        mut each: impl FnMut(Result<PublicKey, Wrong>) -> Result<(), Wrong>,
    ) -> Result<Option<Wrong>, Error> {
        let mut files = Files::new(self.parts.card);
        let mut file = files.open(path).await?;
        let read = files.read_text(&mut file, oxiflipper_files::Place::START, |part| {
            let Some(key) = PublicKey::in_part(&part) else { return ControlFlow::Continue(()) };
            each(key.map_err(Wrong::from)).map_or_else(ControlFlow::Break, ControlFlow::Continue)
        });
        Ok(read.await?.break_value())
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

/// Which turn of a quarter of an hour it is. A day has 96 of them, and here it has 97: with 24 keys each would otherwise
/// have the same hours every day, and whoever stands on the way to work would hear the same one again and again.
fn turn_of(date: Stamp) -> u32 {
    let days = (u32::from(date.year) * 12 + u32::from(date.month)) * 31 + u32::from(date.day);
    days * 97 + u32::from(date.hour) * 4 + u32::from(date.minute / TURN_MINUTES)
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
