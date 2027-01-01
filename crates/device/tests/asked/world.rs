// SPDX-License-Identifier: GPL-3.0-only

//! The radios, the pins, the keys and the apps that the commands of the areas talk to, none of which is there. The same
//! made-up world is around Momentum's commands in `tools/oracle/console/areas.c`, so that both can be asked the same.

use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    fmt::Write as _,
    rc::Rc,
};

use oxiflipper_device::{
    AboutCommands, BasicCommands, DeviceCommands, FileCommands, Moment, Still,
    apps::{AppCommands, Apps, NotOpened, Shelf},
    bluetooth::{Bluetooth, BluetoothCommands, NotTested, Test, Version},
    buzzer::{Buzzer, BuzzerCommands},
    contacts::{ContactCommands, Contacts, Key, KeyKind, NotWritten},
    infrared::{self, Infrared, InfraredCommands, Message, NoRemote, NotDecoded, Protocol, Signal},
    nfc::{
        self, Answer, CardTrouble, Chosen, Counter, Counters, Exchange, Kind, Nfc, NfcCommands, NotLoaded, Place,
        Technology, Ultralight,
    },
    pins::{Bus, NotSet, Pin, PinCommands, PinMode, Pins, Pull},
    rfid::{self, LONGEST_TAG, NotRaw, RawHead, Rfid, RfidCommands, Tag, TagKind, Trouble, Wave, Written},
    scripts::{Said, ScriptCommands, Scripts},
    secrets::{NewKey, NotStored, SecretCommands, Secrets},
    subghz::{
        self, FileTrouble, Keys, Listening, Loaded, NotEncrypted, Plain, Radio, SimpleKey, SubGhz, SubGhzCommands,
    },
    updates::{self, UpdateCommands, Updates},
};

use crate::fake::{Fake, Files};

/// What all of them share.
#[derive(Clone)]
pub struct World {
    pub did: Rc<RefCell<Vec<String>>>,
    pub files: Files,
    /// In milliseconds, as the terminal has it.
    pub now: Rc<Cell<u64>>,
    pub is_debug: Rc<Cell<bool>>,
    still: Option<Still>,
    /// Something of it goes out, through the air or the contacts.
    pub sends: Rc<Cell<bool>>,
    /// What the person says when they are asked about a key.
    pub answer: Rc<Cell<Option<Result<u8, NotStored>>>>,
    running: Rc<Cell<Option<&'static str>>>,
}

pub type All = (
    (
        (BasicCommands<Fake, Files>, (FileCommands<Files>, DeviceCommands<Fake>)),
        (AboutCommands<Fake, Files>, ScriptCommands<Engine>),
    ),
    (
        ((AppCommands<Loader>, UpdateCommands<Updater>), (SecretCommands<Enclave>, BuzzerCommands<Speaker>)),
        (
            ((PinCommands<Header, Wires>, ContactCommands<Probe>), (RfidCommands<Coil>, InfraredCommands<Light>)),
            (BluetoothCommands<Tester>, (SubGhzCommands<Remotes>, NfcCommands<Antenna>)),
        ),
    ),
);

impl World {
    pub fn around(files: &Files, device: &Fake) -> Self {
        Self {
            did: device.did.clone(),
            files: files.clone(),
            now: Rc::new(Cell::new(100)),
            is_debug: device.is_debug.clone(),
            still: device.still,
            sends: Rc::default(),
            answer: Rc::default(),
            running: Rc::default(),
        }
    }

    pub fn commands(&self, device: Fake) -> All {
        let world = || self.clone();
        let files = || self.files.clone();
        let basics = BasicCommands::new(device.clone(), files());
        let core = (basics, (FileCommands::new(files()), DeviceCommands::new(device)));
        let about = AboutCommands::new(Fake::default(), files());
        let scripts = ScriptCommands::new(Engine { world: world(), says: VecDeque::new() });
        let apps = AppCommands::new(Loader(world()));
        let updates = UpdateCommands::new(Updater { world: world(), ended: None });
        let secrets = SecretCommands::new(Enclave(world()));
        let buzzer = BuzzerCommands::new(Speaker(world()));
        let pins = PinCommands::new(Header { world: world(), modes: [None; 15] }, Wires);
        let contacts = ContactCommands::new(Probe { world: world(), found: 0, written: None });
        let rfid = RfidCommands::new(Coil { world: world(), found: None, written: None, trouble: None, raw: None });
        let infrared = InfraredCommands::new(Light::new(world()));
        let bluetooth = BluetoothCommands::new(Tester(world()));
        let subghz = SubGhzCommands::new(Remotes::new(world()));
        let nfc = NfcCommands::new(Antenna::new(world()));
        (
            (core, (about, scripts)),
            (((apps, updates), (secrets, buzzer)), (((pins, contacts), (rfid, infrared)), (bluetooth, (subghz, nfc)))),
        )
    }

    fn has(&self, path: &str) -> bool {
        self.files.has(on_card(path))
    }

    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.files.read(on_card(path))
    }

    fn note(&self, text: impl Into<String>) {
        self.did.borrow_mut().push(text.into());
    }

    fn note_bytes(&self, what: &str, bytes: &[u8]) {
        self.note(format!("{what} {}", hex(&bytes[..bytes.len().min(24)])));
    }
}

fn on_card(path: &str) -> &str {
    path.strip_prefix("/ext").unwrap_or(path)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").expect("a text takes all");
        text
    })
}

/// Puts a text into the room for it.
fn put(text: &str, into: &mut [u8]) -> usize {
    into[..text.len()].copy_from_slice(text.as_bytes());
    text.len()
}

/// Something that comes a while after it was started.
struct Later<T> {
    at: u64,
    what: VecDeque<T>,
}

impl<T> Later<T> {
    const fn never() -> Self {
        Self { at: 0, what: VecDeque::new() }
    }

    fn soon(world: &World, what: impl IntoIterator<Item = T>) -> Self {
        Self { at: world.now.get() + 100, what: what.into_iter().collect() }
    }

    fn next(&mut self, world: &World) -> Option<T> {
        if world.now.get() < self.at { None } else { self.what.pop_front() }
    }
}

pub struct Header {
    world: World,
    /// None when something else uses it, but for the one that is an input from the start.
    modes: [Option<PinMode>; 15],
}

const PINS: [(&str, bool); 15] = [
    ("PA7", false),
    ("PA6", false),
    ("PA4", false),
    ("PB3", false),
    ("PB2", false),
    ("PC3", false),
    ("PA14", true),
    ("PA13", true),
    ("PB6", true),
    ("PB7", true),
    ("PC1", false),
    ("PC0", false),
    ("PB14", true),
    ("PB8", true),
    ("PB9", true),
];
/// This one is an input, and something holds it high.
const HIGH: usize = 2;

impl Pins for Header {
    fn is_debug(&self) -> bool {
        self.world.is_debug.get()
    }

    fn pin(&self, number: usize) -> Option<Pin> {
        PINS.get(number).map(|(name, is_risky)| Pin { name, is_risky: *is_risky })
    }

    fn mode(&self, number: usize) -> PinMode {
        self.modes[number].unwrap_or(if number == HIGH { PinMode::Input } else { PinMode::Other })
    }

    async fn set_mode(&mut self, number: usize, mode: PinMode) -> Result<(), NotSet> {
        self.modes[number] = Some(mode);
        self.world.note(format!("{} {mode:?}", PINS[number].0));
        Ok(())
    }

    async fn set_pull(&mut self, number: usize, pull: Pull) -> Result<(), NotSet> {
        self.world.note(format!("{} pull {pull:?}", PINS[number].0));
        Ok(())
    }

    async fn is_high(&mut self, number: usize) -> Result<bool, NotSet> {
        Ok(number == HIGH)
    }

    async fn set_high(&mut self, number: usize, is_high: bool) -> Result<(), NotSet> {
        self.world.note(format!("{} {is_high}", PINS[number].0));
        Ok(())
    }

    async fn has_power(&mut self) -> bool {
        false
    }

    async fn set_power(&mut self, is_on: bool) -> Result<(), NotSet> {
        self.world.note(format!("5 V {is_on}"));
        Ok(())
    }

    fn let_go(&mut self) {
        self.modes = [None; 15];
    }
}

pub struct Wires;

impl Bus for Wires {
    async fn find_chips(&mut self) -> Option<u128> {
        Some(1 << 0x3c | 1 << 0x68)
    }
}

pub struct Speaker(World);

impl Buzzer for Speaker {
    fn still(&self) -> Option<Still> {
        self.0.still
    }

    fn sound(&mut self, frequency: Option<u32>) {
        self.0.note(match frequency {
            Some(frequency) => format!("sound {}.{:02}", frequency / 100, frequency % 100),
            None => "silence".into(),
        });
    }
}

pub struct Loader(World);

const APPS: [(Shelf, &str); 5] = [
    (Shelf::App, "Sub-GHz"),
    (Shelf::App, "NFC"),
    (Shelf::App, "Snake Game"),
    (Shelf::Setting, "Bluetooth"),
    (Shelf::Setting, "System"),
];

impl Apps for Loader {
    fn listed(&self, number: usize) -> Option<(Shelf, &str)> {
        APPS.get(number).copied()
    }

    fn running(&self) -> Option<&str> {
        self.0.running.get()
    }

    fn open(&mut self, name: &str, arguments: &str) -> Result<(), NotOpened> {
        if self.0.running.get().is_some() {
            return Err(NotOpened::Busy);
        }
        let (_, name) = APPS.iter().find(|(_, app)| *app == name).ok_or(NotOpened::Unknown)?;
        self.0.running.set(Some(name));
        self.0.note(format!("open {name} [{arguments}]"));
        Ok(())
    }

    /// The game does not close by itself.
    fn close(&mut self) -> bool {
        if self.0.running.get() == Some("Snake Game") {
            return false;
        }
        self.0.running.set(None);
        self.0.note("close");
        true
    }

    fn signal(&mut self, signal: u32, argument: u32) -> bool {
        self.0.note(format!("signal {signal} {argument:#x}"));
        false
    }
}

pub struct Updater {
    world: World,
    ended: Option<Result<(), &'static str>>,
}

impl Updates for Updater {
    fn start(&mut self, work: updates::Work, path: &str) {
        let what = match work {
            updates::Work::Check => "check",
            updates::Work::Backup => "keep",
            updates::Work::Restore => "take",
        };
        self.world.note(format!("{what} {path}"));
        self.ended = Some(if path.contains("bad") { Err("Invalid manifest data") } else { Ok(()) });
    }

    fn ended(&mut self) -> Option<Result<(), &'static str>> {
        self.ended.take()
    }

    fn stop(&mut self) {
        self.ended = None;
    }

    fn restart(&mut self) {
        self.world.note("restart into the update");
    }
}

pub struct Enclave(World);

impl Enclave {
    /// No cipher at all. It only shows which key and which IV it got.
    fn change(slot: u8, iv: &[u8; 16], blocks: &mut [u8]) -> bool {
        for (byte, mask) in blocks.iter_mut().zip(iv.iter().cycle()) {
            *byte ^= mask ^ slot;
        }
        true
    }
}

impl Secrets for Enclave {
    async fn has_key(&mut self, slot: u8) -> bool {
        (1..=11).contains(&slot)
    }

    async fn encrypt(&mut self, slot: u8, iv: &[u8; 16], blocks: &mut [u8]) -> bool {
        Self::change(slot, iv, blocks)
    }

    async fn decrypt(&mut self, slot: u8, iv: &[u8; 16], blocks: &mut [u8]) -> bool {
        Self::change(slot, iv, blocks)
    }

    fn ask_to_store(&mut self, key: &NewKey) {
        self.0.note_bytes(&format!("ask about slot {}", key.slot), key.bytes());
    }

    async fn stored(&mut self) -> Option<Result<u8, NotStored>> {
        self.0.answer.get()
    }

    fn forget_question(&mut self) {
        self.0.note("ask no more");
    }
}

pub struct Tester(World);

impl Bluetooth for Tester {
    fn can_test(&self) -> bool {
        self.0.is_debug.get()
    }

    async fn version(&mut self) -> Option<Version> {
        Some(Version { status: 0, hci: 12, hci_revision: 309, link: 12, maker: 48, link_revision: 8_449 })
    }

    fn has_company(&self) -> bool {
        false
    }

    async fn begin(&mut self, test: Test) -> Result<(), NotTested> {
        self.0.sends.set(matches!(test, Test::SendTone { .. } | Test::SendPackets { .. }));
        self.0.note(match test {
            Test::SendTone { channel, power } => format!("send a tone {channel} {power}"),
            Test::SendPackets { channel, pattern, megabits } => format!("send packets {channel} {pattern} {megabits}"),
            // There is no other way to hear a tone.
            Test::HearTone { channel } => format!("hear packets {channel} 1"),
            Test::HearPackets { channel, megabits } => format!("hear packets {channel} {megabits}"),
        });
        Ok(())
    }

    fn goes_on(&self) -> bool {
        true
    }

    fn strength(&mut self) -> Option<i32> {
        Some(-475)
    }

    async fn end(&mut self) -> u32 {
        self.0.sends.set(false);
        self.0.note("the test ends");
        1_200
    }
}

pub struct Probe {
    world: World,
    found: usize,
    written: Option<Result<(), NotWritten>>,
}

const TOUCHED: [u8; 8] = [0x01, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x93];

impl Probe {
    fn note(&self, what: &str, key: Key) {
        let (name, size) = match key.kind {
            KeyKind::Cyfral => ("Cyfral", 2),
            KeyKind::Metakom => ("Metakom", 4),
            KeyKind::Ds1990 => ("DS1990", 8),
            kind => panic!("no dialog has a {kind:?}"),
        };
        self.world.note(format!("{what} {name}"));
        self.world.note_bytes("key", &key.bytes[..size]);
    }
}

impl Contacts for Probe {
    async fn search(&mut self, is_on: bool) {
        self.found = 0;
        self.world.note(format!("FiveVolts {is_on}"));
    }

    async fn found(&mut self) -> Option<[u8; 8]> {
        self.found += 1;
        [TOUCHED, [0x28, 0xff, 0x64, 0x1e, 0x82, 0x16, 0x03, 0x0a]].get(self.found - 1).copied()
    }

    fn start_reading(&mut self) {}

    fn read(&mut self) -> Option<Key> {
        Some(Key { kind: KeyKind::Ds1990, bytes: TOUCHED })
    }

    /// The second byte of a key says what the blank does with it.
    fn start_writing(&mut self, key: Key) {
        self.note("write", key);
        self.written = match key.bytes[1] {
            0xaa => None,
            0xbb => Some(Err(NotWritten)),
            _ => Some(Ok(())),
        };
    }

    fn written(&mut self) -> Option<Result<(), NotWritten>> {
        self.written
    }

    fn emulate(&mut self, key: Key) {
        self.note("emulate", key);
        self.world.sends.set(true);
    }

    fn stop(&mut self) {
        self.world.sends.set(false);
    }
}

pub struct Coil {
    world: World,
    found: Option<Tag>,
    written: Option<Written>,
    trouble: Option<Trouble>,
    /// The pairs of a file that were not read yet.
    raw: Option<VecDeque<(u32, u32)>>,
}

const TAG_KINDS: [(&str, usize); 25] = [
    ("EM4100", 5),
    ("EM4100/32", 5),
    ("EM4100/16", 5),
    ("Electra", 8),
    ("H10301", 3),
    ("Idteck", 8),
    ("Indala26", 4),
    ("IoProxXSF", 4),
    ("AWID", 9),
    ("FDX-A", 5),
    ("FDX-B", 11),
    ("HIDProx", 6),
    ("HIDExt", 12),
    ("Pyramid", 4),
    ("Viking", 4),
    ("Jablotron", 5),
    ("Paradox", 6),
    ("PAC/Stanley", 4),
    ("Keri", 4),
    ("Gallagher", 8),
    ("Nexwatch", 8),
    ("Radio Key", 6),
    ("GProxII", 12),
    ("Noralsy", 12),
    ("InstaFob", 8),
];

impl Coil {
    fn tag() -> Tag {
        let mut bytes = [0; LONGEST_TAG];
        bytes[..5].copy_from_slice(&[0x12, 0x34, 0x56, 0x78, 0x9a]);
        Tag { kind: 0, bytes }
    }

    fn note(&self, what: &str, tag: &Tag) {
        let (name, size) = TAG_KINDS[tag.kind];
        self.world.note(format!("{what} {name}"));
        self.world.note_bytes("tag", &tag.bytes[..size]);
    }
}

impl Rfid for Coil {
    fn kind(&self, number: usize) -> Option<TagKind> {
        TAG_KINDS.get(number).map(|(name, size)| TagKind { name, size: *size })
    }

    fn describe(&self, _: &Tag, into: &mut [u8]) -> usize {
        put("FC: 086 Card: 30874 CL:64\nDEZ 8: 05666970\nDEZ 10: 0878082202", into)
    }

    fn read(&mut self, wave: Wave) {
        self.found = (wave != Wave::Psk).then(Self::tag);
    }

    fn found(&mut self) -> Option<Tag> {
        self.found.take()
    }

    /// There is no blank for a Viking, and the one that is there does not take an AWID.
    fn write(&mut self, tag: &Tag) {
        self.note("write", tag);
        self.written = Some(match TAG_KINDS[tag.kind].0 {
            "Viking" => Written::NoBlank,
            "AWID" => Written::Refused,
            _ => Written::Done,
        });
    }

    fn written(&mut self) -> Option<Written> {
        self.written.take()
    }

    fn emulate(&mut self, tag: &Tag) {
        self.note("emulate", tag);
        self.world.sends.set(true);
    }

    async fn read_raw(&mut self, wave: Wave, path: &str) {
        self.world.note(format!("read pulses {wave:?} {path}"));
        self.trouble = match path {
            _ if path.contains("bad") => Some(Trouble::BadFile),
            _ if path.contains("slow") => Some(Trouble::Missed),
            _ => None,
        };
    }

    async fn emulate_raw(&mut self, path: &str) -> bool {
        if !self.world.has(path) {
            return false;
        }
        self.world.note(format!("send pulses {path}"));
        self.world.sends.set(true);
        true
    }

    fn trouble(&mut self) -> Option<Trouble> {
        self.trouble.take()
    }

    /// No number in the files of the dialogs takes more than a byte.
    async fn analyze(&mut self, path: &str) -> Result<RawHead, NotRaw> {
        let content = self.world.read(path).ok_or(NotRaw::NoFile)?;
        let content = content.strip_prefix(b"RIFL\x01\0\0\0").ok_or(NotRaw::BadHead)?;
        let float = |at: usize| f32::from_le_bytes([content[at], content[at + 1], content[at + 2], content[at + 3]]);
        let millionths = |at| (f64::from(float(at)) * 1e6) as u64;
        let pairs = content[16..].as_chunks().0.iter().map(|[on, whole]| (u32::from(*on), u32::from(*whole)));
        // There, a file starts again before it says that it is over.
        self.raw = Some(pairs.clone().chain(pairs.take(1)).collect());
        Ok(RawHead { frequency: millionths(0), duty: millionths(4) })
    }

    /// One pulse is enough to know a tag.
    async fn pulse(&mut self) -> rfid::Pulse {
        match self.raw.as_mut().and_then(VecDeque::pop_front) {
            Some((on, whole)) => rfid::Pulse::Pair { on, whole, tag: (on == 100).then(Self::tag) },
            None => rfid::Pulse::End,
        }
    }

    async fn stop(&mut self) {
        self.world.sends.set(false);
        self.raw = None;
    }
}

pub struct Light {
    world: World,
    heard: Later<Signal>,
    /// The next pulse of the signal that is shown.
    shown: usize,
    added: Vec<u32>,
    decoded: VecDeque<infrared::Decoded>,
    names: VecDeque<&'static str>,
}

const LIGHT_PROTOCOLS: [(&str, u8, u8); 14] = [
    ("NEC", 8, 8),
    ("NECext", 16, 16),
    ("NEC42", 13, 8),
    ("NEC42ext", 26, 16),
    ("Samsung32", 8, 8),
    ("RC6", 8, 8),
    ("RC5", 5, 6),
    ("RC5X", 5, 7),
    ("SIRC", 5, 7),
    ("SIRC15", 8, 7),
    ("SIRC20", 13, 7),
    ("Kaseikyo", 26, 10),
    ("RCA", 4, 8),
    ("Pioneer", 8, 8),
];
const NEC: Message = Message { protocol: 0, address: 4, command: 8, is_repeat: false };
const SAMSUNG: Message = Message { protocol: 4, address: 7, command: 2, is_repeat: false };
const PULSES: [u32; 7] = [9_000, 4_500, 560, 1_690, 560, 40_000, 560];

impl Light {
    const fn new(world: World) -> Self {
        Self {
            world,
            heard: Later::never(),
            shown: 0,
            added: Vec::new(),
            decoded: VecDeque::new(),
            names: VecDeque::new(),
        }
    }

    fn has(&self, remote: &str) -> Result<(), NoRemote> {
        if self.world.has(&format!("/ext/infrared/assets/{remote}.ir")) { Ok(()) } else { Err(NoRemote) }
    }
}

impl Infrared for Light {
    fn is_busy(&self) -> bool {
        false
    }

    fn protocol(&self, number: usize) -> Option<Protocol> {
        LIGHT_PROTOCOLS.get(number).map(|(name, address, command)| Protocol {
            name,
            address: *address,
            command: *command,
        })
    }

    fn listen(&mut self, decodes: bool) {
        let known = [Signal::Message(NEC), Signal::Message(Message { is_repeat: true, ..NEC })];
        let known = known.into_iter().filter(|_| decodes);
        self.heard = Later::soon(&self.world, known.chain([Signal::Raw(PULSES.len())]));
    }

    fn heard(&mut self) -> Option<Signal> {
        self.heard.next(&self.world)
    }

    async fn pulse(&mut self) -> Option<u32> {
        self.shown = (self.shown + 1) % PULSES.len();
        Some(PULSES[(self.shown + PULSES.len() - 1) % PULSES.len()])
    }

    fn clear(&mut self) {
        self.added.clear();
    }

    fn add(&mut self, pulse: u32) -> bool {
        self.added.push(pulse);
        self.added.len() <= 512
    }

    fn send_raw(&mut self, frequency: u32, duty: u8) {
        let sum: u32 = self.added.iter().sum();
        self.world.note(format!("send light {frequency} {duty} {} {sum}", self.added.len()));
    }

    fn send(&mut self, message: Message) {
        let Message { protocol, address, command, .. } = message;
        self.world.note(format!("send {} {address:#x} {command:#x}", LIGHT_PROTOCOLS[protocol].0));
    }

    fn is_sending(&self) -> bool {
        false
    }

    fn stop(&mut self) {
        self.heard = Later::never();
    }

    async fn remote(&mut self, number: usize, into: &mut [u8]) -> Option<usize> {
        (number == 0 && self.has("tv").is_ok()).then(|| put("tv", into))
    }

    async fn signal(&mut self, remote: &str, number: usize, into: &mut [u8]) -> Result<Option<usize>, NoRemote> {
        self.has(remote)?;
        Ok(["Power", "Mute"].get(number).map(|name| put(name, into)))
    }

    async fn count(&mut self, remote: &str, signal: &str) -> Result<u32, NoRemote> {
        self.has(remote)?;
        Ok(match signal {
            "Power" => 2,
            "Mute" => 1,
            _ => 0,
        })
    }

    async fn send_one(&mut self, _: &str, signal: &str, number: u32) {
        match (signal, number) {
            ("Power", 0) => self.send(NEC),
            ("Power", _) => self.send(SAMSUNG),
            _ => {
                self.added = PULSES[..5].to_vec();
                self.send_raw(38_000, 33);
            }
        }
    }

    async fn decode(&mut self, from: &str, to: Option<&str>) -> Result<(), NotDecoded> {
        let content = self.world.read(from).ok_or(NotDecoded::NoFile)?;
        if !content.starts_with(b"Filetype: IR signals file") {
            return Err(NotDecoded::BadHead);
        }
        if to.is_some_and(|to| !self.world.has(folder(to))) {
            return Err(NotDecoded::NotWritten);
        }
        let raw = |name: &str, pulses| infrared::Decoded::Raw { name: name.len(), pulses };
        self.names = ["Pulses", "Noise"].into();
        self.decoded = [
            infrared::Decoded::Known,
            raw("Pulses", 69),
            infrared::Decoded::Message(SAMSUNG),
            raw("Noise", 3),
            infrared::Decoded::End,
        ]
        .into();
        Ok(())
    }

    async fn decoded(&mut self, into: &mut [u8]) -> infrared::Decoded {
        let next = self.decoded.pop_front().expect("it was over");
        if let infrared::Decoded::Raw { .. } = next {
            put(self.names.pop_front().expect("a name"), into);
        }
        next
    }
}

fn folder(path: &str) -> &str {
    path.rsplit_once('/').expect("a folder").0
}

/// It may not send above 800 MHz, and is always a little lower than it was asked to be.
pub struct Remotes {
    world: World,
    has_power: bool,
    sends_until: Option<u64>,
    decoded: Later<()>,
    pulses: Later<subghz::Pulse>,
    /// What others say in the chat.
    said: Later<&'static str>,
    loaded: Option<(Radio, u32, String)>,
}

const LOWER: u32 = 43;

impl Remotes {
    fn may_send(frequency: u32) -> bool {
        frequency <= 800_000_000
    }

    const fn new(world: World) -> Self {
        Self {
            world,
            has_power: false,
            sends_until: None,
            decoded: Later::never(),
            pulses: Later::never(),
            said: Later::never(),
            loaded: None,
        }
    }

    fn set_power(&mut self, is_on: bool) {
        if self.has_power != is_on {
            self.world.note(format!("FiveVolts {is_on}"));
        }
        self.has_power = is_on;
    }

    fn send(&mut self, radio: Radio, frequency: u32, what: &str) -> bool {
        if !Self::may_send(frequency) {
            return false;
        }
        self.world.note(format!("send {radio:?} {frequency} {what}"));
        self.world.sends.set(true);
        self.sends_until = Some(self.world.now.get() + 500);
        true
    }
}

impl SubGhz for Remotes {
    fn is_debug(&self) -> bool {
        self.world.is_debug.get()
    }

    fn name(&self) -> &str {
        "Lontra"
    }

    async fn take(&mut self, radio: Radio) -> Radio {
        self.set_power(radio == Radio::Outside);
        radio
    }

    fn reaches(&self, _: Radio, frequency: u32) -> bool {
        matches!(frequency, 281_000_000..=361_000_000 | 378_000_000..=481_000_000 | 749_000_000..=962_000_000)
    }

    async fn stop(&mut self) {
        self.set_power(false);
        self.world.sends.set(false);
        *self = Self::new(self.world.clone());
    }

    async fn load_keys(&mut self) -> Keys {
        Keys { has_makers: true, has_own: false }
    }

    async fn listen(&mut self, _: Radio, frequency: u32, for_what: Listening) -> u32 {
        use subghz::Pulse::{High, Low};
        match for_what {
            Listening::Decoded => self.decoded = Later::soon(&self.world, [()]),
            Listening::Pulses => self.pulses = Later::soon(&self.world, [High(400), Low(800), High(1_234)]),
            Listening::Strength => {}
        }
        frequency - LOWER
    }

    fn decoded(&mut self, into: &mut [u8]) -> Option<subghz::Decoded> {
        self.decoded.next(&self.world)?;
        Some(subghz::Decoded::Text(put("Princeton 24bit\r\nKey:0x0074BADE\r\nTe:403us\r\n", into)))
    }

    fn pulse(&mut self) -> Option<subghz::Pulse> {
        self.pulses.next(&self.world)
    }

    fn strength(&self) -> i32 {
        -635
    }

    async fn decode_file(&mut self, path: &str) -> Result<(), FileTrouble> {
        let content = self.world.read(path).ok_or(FileTrouble::NoFile)?;
        if content.starts_with(b"Filetype: Flipper SubGhz Key File") {
            return Err(FileTrouble::WrongKind);
        }
        if !content.starts_with(b"Filetype: Flipper SubGhz RAW File") {
            return Err(FileTrouble::NoHead);
        }
        self.decoded = Later { at: 0, what: [()].into() };
        Ok(())
    }

    async fn decode_more(&mut self) -> bool {
        false
    }

    async fn send_key(&mut self, radio: Radio, frequency: u32, key: SimpleKey) -> bool {
        let SimpleKey { key, pulse, repeat } = key;
        self.send(radio, frequency, &format!("{key:x} {pulse} {repeat}"))
    }

    async fn send_loaded(&mut self) -> bool {
        let (radio, frequency, what) = self.loaded.take().expect("a file");
        self.send(radio, frequency, &what)
    }

    async fn send_carrier(&mut self, frequency: u32) -> Option<u32> {
        Self::may_send(frequency).then(|| {
            self.world.note(format!("send a wave {frequency}"));
            self.world.sends.set(true);
            frequency - LOWER
        })
    }

    fn is_sending(&self) -> bool {
        self.sends_until.is_some_and(|until| self.world.now.get() < until)
    }

    async fn load(&mut self, radio: Radio, path: &str, repeat: u32, into: &mut [u8]) -> Result<Loaded, FileTrouble> {
        let content = self.world.read(path).ok_or(FileTrouble::NoFile)?;
        let content = String::from_utf8(content).map_err(|_| FileTrouble::NoHead)?;
        if !content.starts_with("Filetype: Flipper SubGhz") {
            return Err(FileTrouble::NoHead);
        }
        let protocol = content.lines().find_map(|line| line.strip_prefix("Protocol: "));
        let (protocol, what) = match protocol.ok_or(FileTrouble::NoProtocol)? {
            "RAW" => ("RAW", "RAW".into()),
            "Princeton" => ("Princeton", format!("74bade 403 {repeat}")),
            _ => return Err(FileTrouble::NoSender),
        };
        self.loaded = Some((radio, 433_920_000, what));
        Ok(Loaded { frequency: 433_920_000, protocol: put(protocol, into) })
    }

    async fn start_chat(&mut self, _: Radio, frequency: u32) -> Result<(), subghz::NoChat> {
        self.world.sends.set(Self::may_send(frequency));
        Self::may_send(frequency).then_some(()).ok_or(subghz::NoChat::Barred)
    }

    /// Someone else is in the chat, and answers each line that is no news of who comes and goes.
    fn say(&mut self, text: &[u8]) -> bool {
        let text = String::from_utf8(text.into()).expect("text");
        self.world.note(format!("say {}", text.trim_end()));
        if text.contains(':') {
            self.said = Later::soon(&self.world, ["\x1b[0;33mBorsuk\x1b[0m: hello\r\n"]);
        }
        true
    }

    fn hear(&mut self, into: &mut [u8]) -> usize {
        let Some(text) = self.said.next(&self.world) else { return 0 };
        self.world.note("vibrate once");
        put(text, into)
    }

    fn chat_trouble(&mut self) -> Option<subghz::ChatTrouble> {
        None
    }

    async fn encrypt(&mut self, what: Plain, from: &str, to: &str, iv: &[u8; 16]) -> Result<(), NotEncrypted> {
        if what == Plain::Keys {
            self.world.note(format!("read keys {from}"));
            if from.contains("bad") {
                return Err(NotEncrypted::NotRead);
            }
            self.world.note(format!("write keys {to}"));
        } else {
            self.world.note(format!("encrypt {from} {to}"));
        }
        self.world.note_bytes("iv", iv);
        if from.contains("bad") || to.contains("bad") { Err(NotEncrypted::NotWritten) } else { Ok(()) }
    }
}

/// There is a different card for each way to ask.
pub struct Antenna {
    world: World,
    is_field_on: bool,
    ended: Later<Result<(), CardTrouble>>,
    found: &'static [Kind],
    page: [u8; 4],
    pages: Vec<[u8; 4]>,
    card: Option<Chosen>,
    check: Option<[u8; 2]>,
    answer: &'static [u8],
    opened: Result<Kind, NotLoaded>,
}

const UID: [u8; 7] = [0x04, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66];
const PAGES: [[u8; 4]; 5] =
    [[0x04, 0x11, 0x22, 0xbf], [0x33, 0x44, 0x55, 0x66], [0x44, 0x48, 0, 0], [0xe1, 0x10, 0x12, 0], [3, 0, 0xfe, 0]];
const SIGNATURE: [u8; 32] = {
    let (mut signature, mut at) = ([0; 32], 0);
    while at < 32 {
        signature[at] = (at * 7) as u8;
        at += 1;
    }
    signature
};
const DUMP: &[u8] = b"Filetype: Flipper NFC device\n";

impl Antenna {
    fn new(world: World) -> Self {
        let mut pages = PAGES.to_vec();
        pages.resize(41, [0; 4]);
        Self {
            world,
            is_field_on: false,
            ended: Later::never(),
            found: &[],
            page: [0; 4],
            pages,
            card: None,
            check: None,
            answer: &[],
            opened: Err(NotLoaded::NoFile),
        }
    }

    fn exchange(&mut self, exchange: Exchange<'_>) -> Result<(), CardTrouble> {
        let Exchange { technology, selects, adds_check, waits, .. } = exchange;
        if technology == Technology::B && selects {
            return Err(CardTrouble::NotPresent);
        }
        // How long each technology waits, the card, the check of what the dialogs send, and what comes back.
        let (time, card, check, answer, result): (_, _, _, &[u8], _) = match technology {
            Technology::A => {
                let mut uid = [0; 10];
                uid[..7].copy_from_slice(&UID);
                let card = Chosen::A { uid, uid_size: 7, atqa: [0x44, 0], sak: 0 };
                (1_172, Some(card), [0x02, 0xa8], PAGES[..4].as_flattened(), Ok(()))
            }
            Technology::B => (9_000, None, [0; 2], &[], Err(CardTrouble::Timeout)),
            Technology::V => {
                let card = Chosen::V { uid: [0xe0, 0x04, 0x01, 0x50, 0x12, 0x34, 0x56, 0x78] };
                (4_202, Some(card), [0x7e, 0x2d], &[], Err(CardTrouble::Timeout))
            }
            Technology::F => {
                let idm = [0x01, 0x2e, 0x3d, 0x4c, 0x5b, 0x6a, 0x79, 0x88];
                let card = Chosen::F { idm, pmm: [0x03, 0x01, 0x4b, 0x02, 0x4f, 0x49, 0x93, 0xff] };
                (10_000, Some(card), [0; 2], &[4, 1, 0, 0], Err(CardTrouble::WrongCheck))
            }
        };
        self.world.note(format!("wait {}", waits.unwrap_or(time)));
        self.card = card.filter(|_| selects);
        self.check = adds_check.then_some(check);
        self.answer = answer;
        result
    }

    /// The last pages of a card want a password, and after them there is nothing.
    fn reach(&self, page: u16) -> Result<(), CardTrouble> {
        match page {
            ..41 => Ok(()),
            41..45 => Err(CardTrouble::Refused),
            _ => Err(CardTrouble::Protocol),
        }
    }
}

impl Nfc for Antenna {
    fn is_busy(&self) -> bool {
        self.world.running.get() == Some("NFC")
    }

    async fn start(&mut self, work: nfc::Work<'_>) {
        let ended = match work {
            nfc::Work::Field => {
                self.is_field_on = true;
                self.world.sends.set(true);
                return self.world.note("the field is on");
            }
            nfc::Work::Emulate(_) => {
                self.world.sends.set(true);
                return self.world.note("emulate the card");
            }
            // As long as the one that Momentum writes for this card.
            nfc::Work::Save(path) => {
                let mut content = DUMP.to_vec();
                content.resize(1_682, b'\n');
                self.world.files.save(on_card(path), &content);
                Ok(())
            }
            nfc::Work::Open(path) => {
                self.opened = match self.world.read(path) {
                    None => Err(NotLoaded::NoFile),
                    Some(content) if content.starts_with(DUMP) => Ok(Kind::Ultralight),
                    Some(_) => Err(NotLoaded::BadFile),
                };
                Ok(())
            }
            nfc::Work::Scan => {
                self.found = &[Kind::Ultralight, Kind::Desfire];
                self.ended = Later::soon(&self.world, [Ok(())]);
                return;
            }
            nfc::Work::Detect(nfc::Protocol::Iso14443_4b) => Ok(()),
            nfc::Work::Detect(_) => Err(CardTrouble::NotPresent),
            nfc::Work::Exchange(exchange) => self.exchange(exchange),
            nfc::Work::Send(_, payload) => {
                self.world.note_bytes("send", payload);
                self.answer = if payload[0] == 0 { &[0x90, 0] } else { &[] };
                if payload[0] == 0 { Ok(()) } else { Err(CardTrouble::Timeout) }
            }
            nfc::Work::ReadPage(page) => {
                self.page = self.pages.get(usize::from(page)).copied().unwrap_or_default();
                self.reach(page)
            }
            nfc::Work::WritePage(page, bytes) => {
                if self.reach(page).is_ok() {
                    self.world.note(format!("write page {page}"));
                    self.world.note_bytes("page", &bytes);
                }
                self.reach(page)
            }
            nfc::Work::ReadUltralight | nfc::Work::Dump(Kind::Ultralight, _) => Ok(()),
            nfc::Work::Dump(..) => {
                self.found = &[];
                self.ended = Later::never();
                return;
            }
        };
        self.ended = Later { at: 0, what: [ended].into() };
    }

    fn ended(&mut self) -> Option<Result<(), CardTrouble>> {
        self.ended.next(&self.world)
    }

    fn why_late(&self) -> CardTrouble {
        CardTrouble::Timeout
    }

    async fn stop(&mut self) {
        if self.is_field_on {
            self.world.note("the field is off");
        }
        self.world.sends.set(false);
        *self = Self::new(self.world.clone());
    }

    fn found(&self, number: usize) -> Option<Kind> {
        self.found.get(number).copied()
    }

    fn answer(&self) -> Answer<'_> {
        Answer { card: self.card, check: self.check, bytes: self.answer }
    }

    fn page(&self) -> [u8; 4] {
        self.page
    }

    fn ultralight(&self) -> Option<Ultralight<'_>> {
        let counter = |count| Counter { count, tearing: Some(0xbd) };
        Some(Ultralight {
            name: "NTAG213",
            uid: &UID,
            atqa: [0x44, 0],
            sak: 0,
            pages: [PAGES[0], PAGES[1], PAGES[2], PAGES[3]],
            read: self.pages.len() as u16,
            page_count: 45,
            counters: [counter(0), counter(0), counter(5)],
            has_counters: Counters::One,
            signature: Some(&SIGNATURE),
            version: Some([0, 4, 4, 2, 1, 0, 0x0f, 3]),
        })
    }

    async fn maker(&mut self, number: u8, into: &mut [u8]) -> Option<usize> {
        let list = String::from_utf8(self.world.read("/ext/nfc/assets/vendors.nfc")?).ok()?;
        list.lines().find_map(|line| Some(put(line.strip_prefix(&format!("{number}: "))?, into)))
    }

    fn time(&self) -> Moment {
        Fake::default().now
    }

    async fn place(&mut self, path: &str) -> Place {
        match path {
            _ if self.world.has(path) => Place::Taken,
            _ if self.world.has(folder(path)) => Place::Free,
            _ => Place::NoFolder,
        }
    }

    fn opened(&self) -> Result<Kind, NotLoaded> {
        self.opened
    }
}

/// A script is a text with what it says. A line that starts with `!` ends it.
pub struct Engine {
    world: World,
    says: VecDeque<(Said, String)>,
}

impl Scripts for Engine {
    async fn run(&mut self, path: &str) -> bool {
        let Some(text) = self.world.read(path) else { return false };
        self.says.clear();
        // A question, and nobody answers it.
        if text == b"?" {
            return true;
        }
        for line in String::from_utf8(text).expect("text").lines() {
            match line.strip_prefix('!') {
                None => {
                    self.says.push_back((Said::Text(line.len()), line.into()));
                    self.says.push_back((Said::LineEnd, String::new()));
                }
                Some(error) => {
                    self.says.push_back((Said::Error(error.len()), error.into()));
                    self.says.push_back((Said::Trace(9), "at line 3".into()));
                }
            }
        }
        self.says.push_back((Said::Done, String::new()));
        true
    }

    fn said(&mut self, into: &mut [u8]) -> Option<Said> {
        let (said, text) = self.says.pop_front()?;
        put(&text, into);
        Some(said)
    }

    fn stop(&mut self) {
        self.world.note("the script ends");
    }
}
