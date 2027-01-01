// SPDX-License-Identifier: GPL-3.0-only

//! What each message asks for: the area it belongs to, what it does to the world, its name in the record and what its
//! fields have to be. Every message of the old protocol is here, also when no area does it yet.

use oxiflipper_protocol::oxi::{Effect, Operation};

use crate::heard::{
    Kind::{self, *},
    Kinds,
};

/// The part of the firmware that does it. One that the device does not have answers that it is not implemented.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    /// This crate answers by itself.
    Link,
    /// What the device says about itself.
    Device,
    Clock,
    /// The battery, and turning off and on again.
    Power,
    /// The light, the sound and the vibration that say "here I am".
    Alert,
    Update,
    FactoryReset,
    Storage,
    /// What goes on by itself over many files, as a job: finding, copying, unpacking and the trash.
    Files,
    /// Deleting all of the card at once.
    Format,
    /// The copy of what is in the internal memory.
    Backup,
    Apps,
    Keys,
    /// The picture that is on the display, sent to a program that shows it.
    Mirror,
    /// The display, drawn by a program.
    Display,
    Lock,
    Pins,
    /// The beacon that makes the device easy to find.
    Find,
    /// The screen, as data.
    Screen,
    Tags,
    Signals,
    /// Who is let in.
    Connection,
    /// The key to log in on a computer.
    Login,
    /// How the device works: its settings and its alarms, and turning it off. All of it has its answer at once.
    Settings,
    /// The SD card as a whole, but for deleting it.
    Card,
    /// Being the keyboard of a computer.
    Typing,
    /// What is inside, and a test for each part of the device.
    Diagnostics,
    Look,
    /// What the person has at hand: favorites, the menu, the arrows, the dolphin and the notices.
    Home,
    /// The device as the keyboard and the mouse of a computer.
    Computer,
    Infrared,
}

/// The areas that this device has.
#[derive(Clone, Copy, Debug)]
pub struct Areas(u32);

impl Areas {
    /// Not even the link itself, for a place that waits for its first value. All of its bits are 0, as those of everything
    /// around it are, or the whole of that would be kept in the flash.
    pub(crate) const EMPTY: Self = Self(0);
    pub const NONE: Self = Self(1 << Area::Link as u32);
    /// Also those that come later.
    pub const ALL: Self = Self(u32::MAX);

    pub const fn with(self, area: Area) -> Self {
        Self(self.0 | 1 << area as u32)
    }

    pub const fn without(self, area: Area) -> Self {
        Self(self.0 & !(1 << area as u32))
    }

    pub(crate) const fn has(self, area: Area) -> bool {
        self.0 & 1 << area as u32 != 0
    }
}

/// An old message: the number of its content in `flipper.proto`, and what it means.
pub(crate) struct Row {
    pub name: &'static str,
    pub number: u16,
    pub area: Area,
    pub effect: Effect,
    /// Which of [`KINDS`] it has.
    pub kinds: u8,
    /// The field that says what it acts on, or 0.
    pub target: u8,
}

const fn row(number: u32, kinds: u8, area: Area, effect: Effect, name: &'static str, target: u8) -> Row {
    Row { name, number: number as u16, area, effect, kinds, target }
}

/// What a program says in the words of every Flipper, by the numbers of `flipper.proto`.
pub mod say {
    pub const PING: u32 = 5;
    pub const LIST: u32 = 7;
    pub const READ: u32 = 9;
    pub const WRITE: u32 = 11;
    pub const DELETE: u32 = 12;
    pub const MAKE_FOLDER: u32 = 13;
    pub const SUM: u32 = 14;
    pub const APP_START: u32 = 16;
    pub const APP_STATUS: u32 = 17;
    pub const END_SESSION: u32 = 19;
    pub const MIRROR_START: u32 = 20;
    pub const MIRROR_STOP: u32 = 21;
    pub const PICTURE: u32 = 22;
    pub const KEY: u32 = 23;
    pub const STAT: u32 = 24;
    pub const DISPLAY_START: u32 = 26;
    pub const DISPLAY_STOP: u32 = 27;
    pub const SPACE: u32 = 28;
    pub const RENAME: u32 = 30;
    pub const REBOOT: u32 = 31;
    pub const DEVICE_INFO: u32 = 32;
    pub const RESET: u32 = 34;
    pub const CLOCK: u32 = 35;
    pub const SET_CLOCK: u32 = 37;
    pub const ALERT: u32 = 38;
    pub const VERSION: u32 = 39;
    pub const POWER_INFO: u32 = 44;
    pub const APP_EXIT: u32 = 47;
    pub const APP_LOAD: u32 = 48;
    pub const APP_PRESS: u32 = 49;
    pub const APP_RELEASE: u32 = 50;
    pub const TIME: u32 = 59;
    pub const PROPERTY: u32 = 61;
    pub const APP_ERROR: u32 = 63;
    pub const APP_DATA: u32 = 65;
    pub const IS_LOCKED: u32 = 66;
    pub const UNLOCK: u32 = 67;
    pub const FOLLOW_LOCK: u32 = 68;
    pub const LEAVE_LOCK: u32 = 69;
    pub const UNPACK: u32 = 71;
    pub const APP_TAP: u32 = 75;
    pub const LETTER: u32 = 100;
}

/// A client has to read `device.*` and the clock before it knows what the device is, and so before a person can say yes to
/// it. An application does what it does once it runs, and it can send as soon as it has a file. What ends something that goes
/// on only counts as reading, so that nothing stands in its way. A key does whatever the screen says, so it counts as the
/// strongest that a person can do with one.
pub(crate) const OLD: &[Row] = {
    use Effect::{Changes, Critical, Open, Reads, Replaces, Sends};
    &[
        row(say::PING, kinds::BYTES, Area::Link, Open, "device.ping", 0),
        row(say::LIST, kinds::LIST, Area::Storage, Reads, "storage.list", 1),
        row(say::READ, kinds::TEXT, Area::Storage, Reads, "storage.read", 1),
        row(say::WRITE, kinds::WRITE, Area::Storage, Replaces, "storage.write", 1),
        row(say::DELETE, kinds::DELETE, Area::Storage, Replaces, "storage.delete", 1),
        row(say::MAKE_FOLDER, kinds::TEXT, Area::Storage, Changes, "storage.mkdir", 1),
        row(say::SUM, kinds::TEXT, Area::Storage, Reads, "storage.md5", 1),
        row(say::APP_START, kinds::TEXTS, Area::Apps, Sends, "app.start", 1),
        row(say::APP_STATUS, kinds::NONE, Area::Apps, Reads, "app.status", 0),
        row(say::END_SESSION, kinds::NONE, Area::Link, Open, "session.end", 0),
        row(say::MIRROR_START, kinds::NONE, Area::Mirror, Reads, "mirror.start", 0),
        row(say::MIRROR_STOP, kinds::NONE, Area::Mirror, Reads, "mirror.stop", 0),
        row(say::PICTURE, kinds::PICTURE, Area::Display, Reads, "display.draw", 0),
        row(say::KEY, kinds::EVENT, Area::Keys, Sends, "key.press", 0),
        row(say::STAT, kinds::TEXT, Area::Storage, Reads, "storage.stat", 1),
        row(say::DISPLAY_START, kinds::DISPLAY, Area::Display, Changes, "display.start", 0),
        row(say::DISPLAY_STOP, kinds::NONE, Area::Display, Reads, "display.stop", 0),
        row(say::SPACE, kinds::TEXT, Area::Storage, Reads, "storage.info", 1),
        row(say::RENAME, kinds::TEXTS, Area::Storage, Replaces, "storage.move", 1),
        row(say::REBOOT, kinds::REBOOT, Area::Power, Changes, "device.reboot", 0),
        row(say::DEVICE_INFO, kinds::NONE, Area::Device, Open, "device.info", 0),
        row(say::RESET, kinds::NONE, Area::FactoryReset, Critical, "device.reset", 0),
        row(say::CLOCK, kinds::NONE, Area::Clock, Open, "clock.read", 0),
        row(say::SET_CLOCK, kinds::CLOCK, Area::Clock, Changes, "clock.set", 0),
        row(say::ALERT, kinds::NONE, Area::Alert, Changes, "device.alert", 0),
        row(say::VERSION, kinds::NONE, Area::Link, Open, "device.protocol", 0),
        row(41, kinds::TEXT, Area::Update, Critical, "device.update", 1),
        row(42, kinds::TEXT, Area::Backup, Replaces, "backup.create", 1),
        row(43, kinds::TEXT, Area::Backup, Critical, "backup.restore", 1),
        row(say::POWER_INFO, kinds::NONE, Area::Device, Open, "device.power", 0),
        row(say::APP_EXIT, kinds::NONE, Area::Apps, Reads, "app.exit", 0),
        row(say::APP_LOAD, kinds::TEXT, Area::Apps, Sends, "app.load", 1),
        row(say::APP_PRESS, kinds::BUTTON, Area::Apps, Sends, "app.press", 1),
        row(say::APP_RELEASE, kinds::NONE, Area::Apps, Reads, "app.release", 0),
        row(51, kinds::PIN_MODE, Area::Pins, Sends, "pin.set_mode", 0),
        row(52, kinds::PIN_PULL, Area::Pins, Sends, "pin.set_pull", 0),
        row(53, kinds::PIN, Area::Pins, Reads, "pin.mode", 0),
        row(55, kinds::PIN, Area::Pins, Reads, "pin.read", 0),
        row(57, kinds::PIN_LEVEL, Area::Pins, Sends, "pin.write", 0),
        row(say::TIME, kinds::TEXT, Area::Storage, Reads, "storage.time", 1),
        row(say::PROPERTY, kinds::TEXT, Area::Device, Open, "device.property", 1),
        row(say::APP_ERROR, kinds::NONE, Area::Apps, Reads, "app.error", 0),
        row(say::APP_DATA, kinds::BYTES, Area::Apps, Sends, "app.data", 0),
        row(say::IS_LOCKED, kinds::NONE, Area::Link, Open, "lock.read", 0),
        row(say::UNLOCK, kinds::NONE, Area::Lock, Changes, "lock.open", 0),
        row(say::FOLLOW_LOCK, kinds::NONE, Area::Link, Open, "lock.follow", 0),
        row(say::LEAVE_LOCK, kinds::NONE, Area::Link, Open, "lock.leave", 0),
        row(say::UNPACK, kinds::TEXTS, Area::Storage, Replaces, "storage.extract", 2),
        row(72, kinds::NONE, Area::Pins, Reads, "pin.power", 0),
        row(74, kinds::POWER, Area::Pins, Sends, "pin.set_power", 0),
        row(say::APP_TAP, kinds::BUTTON, Area::Apps, Sends, "app.tap", 1),
        row(say::LETTER, kinds::NUMBER, Area::Keys, Sends, "key.type", 0),
    ]
};

/// The places in [`KINDS`]. One with an [`Inside`] comes before what is inside of it.
mod kinds {
    pub const NONE: u8 = 0;
    pub const TEXT: u8 = 1;
    pub const BYTES: u8 = 2;
    pub const LIST: u8 = 3;
    pub const WRITE: u8 = 4;
    pub const DELETE: u8 = 6;
    pub const TEXTS: u8 = 7;
    pub const DISPLAY: u8 = 8;
    pub const PICTURE: u8 = 9;
    pub const EVENT: u8 = 10;
    pub const REBOOT: u8 = 11;
    pub const CLOCK: u8 = 12;
    pub const BUTTON: u8 = 14;
    pub const PIN: u8 = 15;
    pub const PIN_MODE: u8 = 16;
    pub const PIN_PULL: u8 = 17;
    pub const PIN_LEVEL: u8 = 18;
    pub const POWER: u8 = 19;
    pub const NUMBER: u8 = 20;
    pub const HELLO: u8 = 21;
    pub const PAIR: u8 = 22;
    pub const CHOOSE: u8 = 23;
    pub const PRESS: u8 = 24;
    pub const TYPE: u8 = 25;
    pub const FORGET: u8 = 26;
    pub const RADIO_LISTEN: u8 = 27;
    pub const RADIO_SEND: u8 = 28;
    pub const SETTING: u8 = 29;
    pub const ALARM: u8 = 30;
}

pub(crate) const KINDS: [Kinds; 31] = {
    const ALL: [&[Kind]; 31] = [
        &[],
        &[Text],
        &[Bytes],
        &[Text, Bool, Number],
        &[Text, Inside],
        &[UpTo1, Text, Number, Bytes, Text],
        &[Text, Bool],
        &[Text, Text],
        &[Inside, Bool],
        &[Bytes, UpTo3, Number, Number],
        &[UpTo5, UpTo4],
        &[UpTo2],
        &[Inside],
        &[Number, Number, Number, Number, Number, Number, Number],
        &[Text, Signed],
        &[UpTo7],
        &[UpTo7, UpTo1],
        &[UpTo7, UpTo2],
        &[UpTo7, Number],
        &[UpTo1],
        &[Number],
        &[Text32, Bytes16],
        &[Text32, Number],
        &[Number, Number],
        &[Number, UpTo5, Bool],
        &[Number, Text255, Bool],
        &[Number, Text32, Bool],
        &[UpTo2, Number, UpTo4, Number, Bool, Bool, Number],
        &[UpTo2, Number, UpTo4, Number, UpTo3, Number, Number, UpTo5, Bool, Number],
        &[Text, Text, Bool, Text],
        &[Number, Number, Number, Text32, Bool],
    ];
    let mut kinds = [Kinds(0); ALL.len()];
    let mut at = 0;
    while at < ALL.len() {
        kinds[at] = Kinds::of(ALL[at]);
        at += 1;
    }
    kinds
};

/// What is answered without an area. Of the others only the field that says what they act on is read here.
pub(crate) const KINDS_OF_OURS: &[(Operation, u8)] = &[
    (Operation::Hello, kinds::HELLO),
    (Operation::Pair, kinds::PAIR),
    (Operation::JobGet, kinds::NUMBER),
    (Operation::JobStop, kinds::NUMBER),
    (Operation::EventsFollow, kinds::NUMBER),
    (Operation::HistoryRead, kinds::NUMBER),
    (Operation::ScreenLook, kinds::NUMBER),
    (Operation::ScreenChoose, kinds::CHOOSE),
    (Operation::ScreenPress, kinds::PRESS),
    (Operation::ScreenType, kinds::TYPE),
    (Operation::ConnectionList, kinds::NUMBER),
    (Operation::ConnectionForget, kinds::FORGET),
    (Operation::CardFormat, kinds::NUMBER),
    (Operation::SettingsList, kinds::PAIR),
    (Operation::SettingsGet, kinds::TEXT),
    (Operation::SettingsSet, kinds::SETTING),
    (Operation::AlarmSave, kinds::ALARM),
    (Operation::AlarmDelete, kinds::NUMBER),
    (Operation::AlarmAnswer, kinds::POWER),
    // Whether they take the radio that somebody is connected by.
    (Operation::RadioListen, kinds::RADIO_LISTEN),
    (Operation::RadioSend, kinds::RADIO_SEND),
];

pub(crate) fn area_of(operation: Operation) -> Area {
    AREAS.get(operation as usize).copied().unwrap_or(Area::Link)
}

const AREAS: &[Area] = &{
    let mut areas = [Area::Link; Operation::ALL.len()];
    let mut at = 0;
    while at < areas.len() {
        areas[at] = written_area(Operation::ALL[at]);
        at += 1;
    }
    areas
};

const fn written_area(operation: Operation) -> Area {
    match operation {
        Operation::Hello | Operation::Pair | Operation::HistoryRead => Area::Link,
        Operation::ConnectionLeave => Area::Link,
        Operation::JobGet | Operation::JobStop | Operation::EventsFollow | Operation::EventsLeave => Area::Link,
        Operation::Status => Area::Device,
        Operation::ScreenLook
        | Operation::ScreenImage
        | Operation::ScreenChoose
        | Operation::ScreenPress
        | Operation::ScreenType => Area::Screen,
        Operation::TagRead
        | Operation::TagFacts
        | Operation::TagSave
        | Operation::TagEdit
        | Operation::TagContents
        | Operation::TagUse
        | Operation::TagCopy
        | Operation::IbuttonKinds
        | Operation::IbuttonSearch
        | Operation::RfidKinds
        | Operation::RfidUnlock
        | Operation::RfidRecord
        | Operation::RfidSend
        | Operation::RfidAnalyze => Area::Tags,
        Operation::NfcUndo | Operation::NfcKinds | Operation::NfcEdit | Operation::NfcLog => Area::Tags,
        Operation::NfcOpen | Operation::NfcListen | Operation::NfcScan | Operation::NfcSend => Area::Tags,
        Operation::PageRead | Operation::PageWrite => Area::Tags,
        Operation::SignalSend
        | Operation::SubghzListen
        | Operation::SubghzFacts
        | Operation::SubghzSave
        | Operation::SubghzEdit
        | Operation::SubghzRecord
        | Operation::SubghzDecode
        | Operation::SubghzFrequencies
        | Operation::SubghzFind
        | Operation::SubghzRepeat
        | Operation::SubghzStatus
        | Operation::SubghzKinds
        | Operation::SubghzCreate
        | Operation::SubghzSteps
        | Operation::SubghzRegion
        | Operation::SubghzEncrypt
        | Operation::SubghzKeep
        | Operation::SubghzSend => Area::Signals,
        Operation::CardFormat => Area::Format,
        Operation::AppGet | Operation::AppInstall | Operation::AppDelete => Area::Apps,
        Operation::ScriptRun
        | Operation::ScriptTry
        | Operation::ScriptGoOn
        | Operation::ScriptEnd
        | Operation::ScriptList
        | Operation::ScriptCheck
        | Operation::ScriptOutput => Area::Apps,
        Operation::ConnectionList | Operation::ConnectionForget => Area::Connection,
        Operation::LoginRead | Operation::LoginOpen => Area::Login,
        Operation::SettingsList | Operation::SettingsGet | Operation::SettingsSet => Area::Settings,
        Operation::AlarmList | Operation::AlarmSave | Operation::AlarmDelete | Operation::AlarmAnswer => Area::Settings,
        // It is answered at once, as all of the settings, and what takes a while is of another area.
        Operation::DeviceOff => Area::Settings,
        Operation::CardRead | Operation::CardRelease | Operation::CardUse | Operation::CardMeasure => Area::Card,
        Operation::DeviceReset | Operation::DeviceWipe => Area::FactoryReset,
        Operation::UpdateList | Operation::UpdateCheck | Operation::UpdateInstall => Area::Update,
        Operation::UpdateRepair | Operation::UpdateLast => Area::Update,
        Operation::PartsList | Operation::PartsRepair => Area::Update,
        Operation::SettingsSave | Operation::SettingsRestore => Area::Backup,
        Operation::DeviceRecovery | Operation::BatteryRead => Area::Power,
        Operation::FindRead | Operation::FindStart | Operation::FindStop | Operation::FindSave => Area::Find,
        Operation::PinsLook
        | Operation::PinsSet
        | Operation::PinsPower
        | Operation::PinsWatch
        | Operation::SerialOpen
        | Operation::ChipsFind
        | Operation::ChipsRead
        | Operation::ChipsWrite
        | Operation::SfpRead
        | Operation::DoorRead
        | Operation::ModulesLook
        | Operation::SerialWrite
        | Operation::SerialRead
        | Operation::SerialPass => Area::Pins,
        Operation::BadusbCheck
        | Operation::BadusbType
        | Operation::BadusbLayouts
        | Operation::BadusbAssign
        | Operation::BadusbShuffle => Area::Typing,
        Operation::RegistersRead
        | Operation::MemoryRead
        | Operation::TasksRead
        | Operation::LogRead
        | Operation::LightSet
        | Operation::VibrationSet
        | Operation::SoundPlay
        | Operation::KeysFollow
        | Operation::DisplayTest
        | Operation::RadioListen
        | Operation::RadioSend
        | Operation::InfraredTest
        | Operation::FieldSet
        | Operation::UsbLook
        | Operation::UsbSet
        | Operation::CardFollow => Area::Diagnostics,
        Operation::FileFind
        | Operation::FileTree
        | Operation::FileCopy
        | Operation::FileMove
        | Operation::FileUnpack
        | Operation::FilePack
        | Operation::DiskLend
        | Operation::DiskMake
        | Operation::FileDelete
        | Operation::TrashList
        | Operation::TrashRestore
        | Operation::TrashEmpty => Area::Files,
        Operation::LookThemes | Operation::LookCheck | Operation::LookUse => Area::Look,
        Operation::FavoritesList
        | Operation::FavoritesAdd
        | Operation::FavoritesMove
        | Operation::FavoritesRemove
        | Operation::MenuList
        | Operation::MenuAdd
        | Operation::MenuMove
        | Operation::MenuRemove
        | Operation::MenuReset
        | Operation::ArrowsList
        | Operation::ArrowsSet
        | Operation::ArrowsReset
        | Operation::HomeOpen
        | Operation::DolphinRead
        | Operation::DolphinSet
        | Operation::DolphinGoUp
        | Operation::NoticeList
        | Operation::CrashList
        | Operation::CrashRead
        | Operation::CrashDelete => Area::Home,
        Operation::AppList
        | Operation::AppFind
        | Operation::AppStart
        | Operation::AppStatus
        | Operation::AppExit
        | Operation::AppSignal => Area::Apps,
        Operation::LockRead | Operation::LockNow | Operation::LockOpen => Area::Lock,
        Operation::ComputerConnect
        | Operation::ComputerPress
        | Operation::ComputerType
        | Operation::ComputerPoint
        | Operation::ComputerClick
        | Operation::ComputerKeepAwake
        | Operation::MeetingPress
        | Operation::ComputerRead
        | Operation::ComputerLeave => Area::Computer,
        Operation::InfraredFacts
        | Operation::InfraredSend
        | Operation::InfraredTry
        | Operation::InfraredListen
        | Operation::InfraredSave
        | Operation::InfraredEdit
        | Operation::InfraredLibraries => Area::Infrared,
    }
}
