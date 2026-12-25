// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_bluetooth::{Address, Beacon, LONGEST, Pace, Power};
use oxiflipper_files::{Data, Error, Fault, Header, Kind, Line, Value, header, parts};

use crate::{Battery, Network, Tag};

/// Where the files of tags are looked for first.
pub const FOLDER: &str = "/ext/apps_data/findmy";
pub const PATH: &str = "/ext/apps_data/findmy/findmy_state.txt";

const NAME: &str = "FindMy Flipper State";
const KINDS: &[Kind<()>] = &[Kind { name: NAME, versions: 1..=1, kind: () }];

/// A number that a person chooses from `LEAST` to `MOST`. The default is `USUAL`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Choice<const LEAST: u8, const MOST: u8, const USUAL: u8>(u8);

/// The time from one signal to the next.
pub type Seconds = Choice<1, 10, 5>;
/// In dBm.
pub type Strength = Choice<0, 6, 6>;

/// What a person set, and what goes on after a restart.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct State {
    /// Whether the person turned it on. Without a tag it still sends nothing.
    pub is_on: bool,
    pub every: Seconds,
    pub strength: Strength,
    pub shows_address: bool,
    pub tag: Option<Tag>,
}

impl<const LEAST: u8, const MOST: u8, const USUAL: u8> Choice<LEAST, MOST, USUAL> {
    pub fn new(number: u32) -> Option<Self> {
        u8::try_from(number).ok().filter(|number| (LEAST..=MOST).contains(number)).map(Self)
    }

    pub const fn get(self) -> u8 {
        self.0
    }
}

impl<const LEAST: u8, const MOST: u8, const USUAL: u8> Default for Choice<LEAST, MOST, USUAL> {
    fn default() -> Self {
        Self(USUAL)
    }
}

impl State {
    /// What is missing or makes no sense is as usual, and data that is not of its network is no tag. A file of another
    /// kind or version is an error, so that nobody writes over it.
    pub fn read(text: &[u8]) -> Result<Self, Error> {
        let mut state = Self::default();
        let mut file = Header::new(KINDS);
        let mut last = 0;
        // A file from before there were others has no line for it.
        let mut network = Some(Network::Apple);
        let mut address = None;
        let mut data = ([0; LONGEST], 0);
        parts(text, |part| {
            last = part.place.line;
            if file.missing().is_some() {
                return file.read(&part).map(|_| ());
            }
            let Some(field) = part.field else { return Ok(()) };
            let number = || field.value.numbers::<u32>().one().ok();
            let switch = || field.value.switches().one().unwrap_or(false);
            match field.key {
                "beacon_active" => state.is_on = switch(),
                "broadcast_interval" => state.every = number().and_then(Seconds::new).unwrap_or_default(),
                "transmit_power" => state.strength = number().and_then(Strength::new).unwrap_or_default(),
                "tag_type" => network = number().and_then(Network::of_number),
                "show_mac" => state.shows_address = switch(),
                "mac" => address = field.value.bytes().all().ok().map(|bytes| Address(Address(bytes).reversed())),
                "data" => data = bytes(field.value).unwrap_or_default(),
                _ => {}
            }
            Ok(())
        })?;
        if let Some(fault) = file.missing() {
            return Err(Error { line: last, fault });
        }
        let (bytes, length) = data;
        if let (Some(network), Some(address)) = (network, address) {
            let tag = Tag::kept(network, address, bytes.get(..length).unwrap_or(&[])).ok();
            state.tag = tag.filter(|tag| !tag.is_placeholder());
        }
        Ok(state)
    }

    /// Calls `write` with the lines of the file. Upstream reads them only in this order.
    pub fn lines<R>(&self, write: impl FnOnce([Line<'_>; 9]) -> R) -> R {
        let placeholder = Tag::placeholder();
        let tag = self.tag.as_ref().unwrap_or(&placeholder);
        let address = tag.address().reversed();
        let [kind, version] = header(NAME, 1);
        write([
            kind,
            version,
            Line::Field("beacon_active", Data::Switch(self.is_on && self.tag.is_some())),
            Line::Field("broadcast_interval", Data::Number(self.every.get().into())),
            Line::Field("transmit_power", Data::Number(self.strength.get().into())),
            Line::Field("tag_type", Data::Number(tag.network().number())),
            Line::Field("show_mac", Data::Switch(self.shows_address)),
            Line::Field("mac", Data::Bytes(&address)),
            Line::Field("data", Data::Bytes(tag.data())),
        ])
    }

    /// What to send, or None when it is off or there is no tag. It has the level of the battery in it, so whoever sends it
    /// asks again when the level changes.
    pub fn beacon(&self, battery: Battery) -> Option<Beacon> {
        /// So that two tags with the same time do not go on sending over each other.
        const SPREAD_MS: u32 = 150;
        let tag = self.tag.filter(|_| self.is_on)?;
        let every = u32::from(self.every.get()) * 1000;
        let power = Power::up_to_dbm(self.strength.get().cast_signed());
        let data = tag.data_with(battery);
        let data = data.get(..tag.network().length())?;
        Beacon::new(tag.address(), tag.kind(), Pace::between(every, every + SPREAD_MS), power, data)
    }
}

/// The bytes of the data, and how many there are.
fn bytes(value: Value<'_>) -> Result<([u8; LONGEST], usize), Error> {
    let mut bytes = [0; LONGEST];
    let mut length = 0;
    for byte in value.bytes() {
        *bytes.get_mut(length).ok_or(value.error(Fault::TooMany))? = byte?;
        length += 1;
    }
    Ok((bytes, length))
}
