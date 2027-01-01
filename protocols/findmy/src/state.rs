// SPDX-License-Identifier: GPL-3.0-only

use core::{array, iter::Chain, option};

use oxiflipper_bluetooth::{Address, Beacon, LONGEST, Name};
use oxiflipper_files::{Data, Error, Fault, Header, Kind, Line, Value, Writer, header, parts};
use oxiflipper_stays::Stays;

use crate::{Battery, Network, Tag};

/// Where the files of tags are looked for first.
pub const FOLDER: &str = "/ext/apps_data/findmy";
pub const PATH: &str = "/ext/apps_data/findmy/findmy_state.txt";

const NAME: &str = "FindMy Flipper State";
const KINDS: &[Kind<()>] = &[Kind { name: NAME, versions: 1..=1, kind: () }];

/// A number that a person chooses from `LEAST` to `MOST`. The default is `USUAL`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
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
    /// The one that is sent.
    pub tag: Option<Tag>,
    /// The file with the keys that it goes through, when it has several: the tag is one of them. Upstream does not know it,
    /// and goes on with the tag.
    pub keys: Option<Name<LONGEST_PATH>>,
    /// The file that somebody looked at last, for the list of files to open on. Upstream does not know it either.
    pub last: Option<Name<LONGEST_PATH>>,
}

/// In bytes.
pub const LONGEST_PATH: usize = 255;

/// The lines of the file. Of the last two each is only there when there is such a file.
pub type Lines<'a> = Chain<Chain<array::IntoIter<Line<'a>, 9>, option::IntoIter<Line<'a>>>, option::IntoIter<Line<'a>>>;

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
                "Keys file" => state.keys = path(field.value),
                "Last file" => state.last = path(field.value),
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
        state.keys = state.keys.filter(|_| state.tag.is_some_and(|tag| tag.network() == Network::Apple));
        Ok(state)
    }

    /// Calls `write` with the lines of the file. Upstream reads them only in this order.
    pub fn lines<R>(&self, write: impl FnOnce(Lines<'_>) -> R) -> R {
        let placeholder = Tag::placeholder();
        let tag = self.tag.as_ref().unwrap_or(&placeholder);
        let address = tag.address().reversed();
        let [kind, version] = header(NAME, 1);
        let keys = self.keys.as_ref().map(|path| Line::Field("Keys file", Data::Text(path.as_str())));
        let lines = [
            kind,
            version,
            Line::Field("beacon_active", Data::Switch(self.is_on && self.tag.is_some())),
            Line::Field("broadcast_interval", Data::Number(self.every.get().into())),
            Line::Field("transmit_power", Data::Number(self.strength.get().into())),
            Line::Field("tag_type", Data::Number(tag.network().number())),
            Line::Field("show_mac", Data::Switch(self.shows_address)),
            Line::Field("mac", Data::Bytes(&address)),
            Line::Field("data", Data::Bytes(tag.data())),
        ];
        let last = self.last.as_ref().map(|path| Line::Field("Last file", Data::Text(path.as_str())));
        write(lines.into_iter().chain(keys).chain(last))
    }

    /// The file, in this room. There is always enough of it with 1024 bytes.
    pub fn text<'t>(&self, room: &'t mut [u8]) -> &'t [u8] {
        let length = self.lines(|lines| Writer::new(lines).fill(room));
        room.get(..length).unwrap_or(&[])
    }

    /// What to send, or None when it is off or there is no tag.
    pub fn beacon(&self, battery: Battery) -> Option<Beacon> {
        self.tag.filter(|_| self.is_on)?.beacon(self.every, self.strength, battery)
    }
}

fn path(value: Value<'_>) -> Option<Name<LONGEST_PATH>> {
    value.text().ok().filter(|path| (1..=LONGEST_PATH).contains(&path.len())).map(Name::new)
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
