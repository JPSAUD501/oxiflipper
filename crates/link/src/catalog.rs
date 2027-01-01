// SPDX-License-Identifier: GPL-3.0-only

//! What each message asks for: the area it belongs to, what it does to the world, its name in the record and what its
//! fields have to be. Every message of the old protocol is here, also when no area does it yet.

use oxiflipper_protocol::{
    Shape,
    app::{AppButtonPressReleaseRequest, AppButtonPressRequest, AppLoadFileRequest, DataExchangeRequest, StartRequest},
    gpio::{GetPinMode, ReadPin, SetInputPull, SetOtgMode, SetPinMode, WritePin},
    gui::{ScreenFrame, SendAsciiEventRequest, SendInputEventRequest, StartVirtualDisplayRequest},
    oxi::{self, Effect, Operation},
    pb::HeardMain as Main,
    property::GetRequest,
    storage::{
        BackupCreateRequest, BackupRestoreRequest, DeleteRequest, File, InfoRequest, ListRequest, Md5sumRequest,
        MkdirRequest, ReadRequest, RenameRequest, StatRequest, TarExtractRequest, TimestampRequest, WriteRequest,
    },
    system::{DateTime, PingRequest, RebootRequest, SetDateTimeRequest, UpdateRequest},
};

use crate::heard::Kinds;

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

const fn row(number: u32, fields: &[Shape], area: Area, effect: Effect, name: &'static str, target: u32) -> Row {
    Row { name, number: number as u16, area, effect, kinds: place(fields), target: target as u8 }
}

/// What a program says in the words of every Flipper, by the numbers that `flipper.proto` gives it.
pub mod say {
    use super::Main;

    pub const PING: u32 = Main::SYSTEM_PING_REQUEST;
    pub const LIST: u32 = Main::STORAGE_LIST_REQUEST;
    pub const READ: u32 = Main::STORAGE_READ_REQUEST;
    pub const WRITE: u32 = Main::STORAGE_WRITE_REQUEST;
    pub const DELETE: u32 = Main::STORAGE_DELETE_REQUEST;
    pub const MAKE_FOLDER: u32 = Main::STORAGE_MKDIR_REQUEST;
    pub const SUM: u32 = Main::STORAGE_MD5SUM_REQUEST;
    pub const APP_START: u32 = Main::APP_START_REQUEST;
    pub const APP_STATUS: u32 = Main::APP_LOCK_STATUS_REQUEST;
    pub const END_SESSION: u32 = Main::STOP_SESSION;
    pub const MIRROR_START: u32 = Main::GUI_START_SCREEN_STREAM_REQUEST;
    pub const MIRROR_STOP: u32 = Main::GUI_STOP_SCREEN_STREAM_REQUEST;
    pub const PICTURE: u32 = Main::GUI_SCREEN_FRAME;
    pub const KEY: u32 = Main::GUI_SEND_INPUT_EVENT_REQUEST;
    pub const STAT: u32 = Main::STORAGE_STAT_REQUEST;
    pub const DISPLAY_START: u32 = Main::GUI_START_VIRTUAL_DISPLAY_REQUEST;
    pub const DISPLAY_STOP: u32 = Main::GUI_STOP_VIRTUAL_DISPLAY_REQUEST;
    pub const SPACE: u32 = Main::STORAGE_INFO_REQUEST;
    pub const RENAME: u32 = Main::STORAGE_RENAME_REQUEST;
    pub const REBOOT: u32 = Main::SYSTEM_REBOOT_REQUEST;
    pub const DEVICE_INFO: u32 = Main::SYSTEM_DEVICE_INFO_REQUEST;
    pub const RESET: u32 = Main::SYSTEM_FACTORY_RESET_REQUEST;
    pub const CLOCK: u32 = Main::SYSTEM_GET_DATETIME_REQUEST;
    pub const SET_CLOCK: u32 = Main::SYSTEM_SET_DATETIME_REQUEST;
    pub const ALERT: u32 = Main::SYSTEM_PLAY_AUDIOVISUAL_ALERT_REQUEST;
    pub const VERSION: u32 = Main::SYSTEM_PROTOBUF_VERSION_REQUEST;
    pub const POWER_INFO: u32 = Main::SYSTEM_POWER_INFO_REQUEST;
    pub const APP_EXIT: u32 = Main::APP_EXIT_REQUEST;
    pub const APP_LOAD: u32 = Main::APP_LOAD_FILE_REQUEST;
    pub const APP_PRESS: u32 = Main::APP_BUTTON_PRESS_REQUEST;
    pub const APP_RELEASE: u32 = Main::APP_BUTTON_RELEASE_REQUEST;
    pub const TIME: u32 = Main::STORAGE_TIMESTAMP_REQUEST;
    pub const PROPERTY: u32 = Main::PROPERTY_GET_REQUEST;
    pub const APP_ERROR: u32 = Main::APP_GET_ERROR_REQUEST;
    pub const APP_DATA: u32 = Main::APP_DATA_EXCHANGE_REQUEST;
    pub const IS_LOCKED: u32 = Main::DESKTOP_IS_LOCKED_REQUEST;
    pub const UNLOCK: u32 = Main::DESKTOP_UNLOCK_REQUEST;
    pub const FOLLOW_LOCK: u32 = Main::DESKTOP_STATUS_SUBSCRIBE_REQUEST;
    pub const LEAVE_LOCK: u32 = Main::DESKTOP_STATUS_UNSUBSCRIBE_REQUEST;
    pub const UNPACK: u32 = Main::STORAGE_TAR_EXTRACT_REQUEST;
    pub const APP_TAP: u32 = Main::APP_BUTTON_PRESS_RELEASE_REQUEST;
    pub const LETTER: u32 = Main::GUI_SEND_ASCII_EVENT_REQUEST;
}

/// A client has to read `device.*` and the clock before it knows what the device is, and so before a person can say yes to
/// it. An application does what it does once it runs, and it can send as soon as it has a file. What ends something that goes
/// on only counts as reading, so that nothing stands in its way. A key does whatever the screen says, so it counts as the
/// strongest that a person can do with one.
pub(crate) const OLD: &[Row] = {
    use Effect::{Changes, Critical, Open, Reads, Replaces, Sends};
    &[
        row(say::PING, PingRequest::FIELDS, Area::Link, Open, "device.ping", 0),
        row(say::LIST, ListRequest::FIELDS, Area::Storage, Reads, "storage.list", ListRequest::PATH),
        row(say::READ, ReadRequest::FIELDS, Area::Storage, Reads, "storage.read", ReadRequest::PATH),
        row(say::WRITE, WriteRequest::FIELDS, Area::Storage, Replaces, "storage.write", WriteRequest::PATH),
        row(say::DELETE, DeleteRequest::FIELDS, Area::Storage, Replaces, "storage.delete", DeleteRequest::PATH),
        row(say::MAKE_FOLDER, MkdirRequest::FIELDS, Area::Storage, Changes, "storage.mkdir", MkdirRequest::PATH),
        row(say::SUM, Md5sumRequest::FIELDS, Area::Storage, Reads, "storage.md5", Md5sumRequest::PATH),
        row(say::APP_START, StartRequest::FIELDS, Area::Apps, Sends, "app.start", StartRequest::NAME),
        row(say::APP_STATUS, NOTHING, Area::Apps, Reads, "app.status", 0),
        row(say::END_SESSION, NOTHING, Area::Link, Open, "session.end", 0),
        row(say::MIRROR_START, NOTHING, Area::Mirror, Reads, "mirror.start", 0),
        row(say::MIRROR_STOP, NOTHING, Area::Mirror, Reads, "mirror.stop", 0),
        row(say::PICTURE, ScreenFrame::FIELDS, Area::Display, Reads, "display.draw", 0),
        row(say::KEY, SendInputEventRequest::FIELDS, Area::Keys, Sends, "key.press", 0),
        row(say::STAT, StatRequest::FIELDS, Area::Storage, Reads, "storage.stat", StatRequest::PATH),
        row(say::DISPLAY_START, StartVirtualDisplayRequest::FIELDS, Area::Display, Changes, "display.start", 0),
        row(say::DISPLAY_STOP, NOTHING, Area::Display, Reads, "display.stop", 0),
        row(say::SPACE, InfoRequest::FIELDS, Area::Storage, Reads, "storage.info", InfoRequest::PATH),
        row(say::RENAME, RenameRequest::FIELDS, Area::Storage, Replaces, "storage.move", RenameRequest::OLD_PATH),
        row(say::REBOOT, RebootRequest::FIELDS, Area::Power, Changes, "device.reboot", 0),
        row(say::DEVICE_INFO, NOTHING, Area::Device, Open, "device.info", 0),
        row(say::RESET, NOTHING, Area::FactoryReset, Critical, "device.reset", 0),
        row(say::CLOCK, NOTHING, Area::Clock, Open, "clock.read", 0),
        row(say::SET_CLOCK, SetDateTimeRequest::FIELDS, Area::Clock, Changes, "clock.set", 0),
        row(say::ALERT, NOTHING, Area::Alert, Changes, "device.alert", 0),
        row(say::VERSION, NOTHING, Area::Link, Open, "device.protocol", 0),
        row(
            Main::SYSTEM_UPDATE_REQUEST,
            UpdateRequest::FIELDS,
            Area::Update,
            Critical,
            "device.update",
            UpdateRequest::UPDATE_MANIFEST,
        ),
        row(
            Main::STORAGE_BACKUP_CREATE_REQUEST,
            BackupCreateRequest::FIELDS,
            Area::Backup,
            Replaces,
            "backup.create",
            BackupCreateRequest::ARCHIVE_PATH,
        ),
        row(
            Main::STORAGE_BACKUP_RESTORE_REQUEST,
            BackupRestoreRequest::FIELDS,
            Area::Backup,
            Critical,
            "backup.restore",
            BackupRestoreRequest::ARCHIVE_PATH,
        ),
        row(say::POWER_INFO, NOTHING, Area::Device, Open, "device.power", 0),
        row(say::APP_EXIT, NOTHING, Area::Apps, Reads, "app.exit", 0),
        row(say::APP_LOAD, AppLoadFileRequest::FIELDS, Area::Apps, Sends, "app.load", AppLoadFileRequest::PATH),
        row(say::APP_PRESS, AppButtonPressRequest::FIELDS, Area::Apps, Sends, "app.press", AppButtonPressRequest::ARGS),
        row(say::APP_RELEASE, NOTHING, Area::Apps, Reads, "app.release", 0),
        row(Main::GPIO_SET_PIN_MODE, SetPinMode::FIELDS, Area::Pins, Sends, "pin.set_mode", 0),
        row(Main::GPIO_SET_INPUT_PULL, SetInputPull::FIELDS, Area::Pins, Sends, "pin.set_pull", 0),
        row(Main::GPIO_GET_PIN_MODE, GetPinMode::FIELDS, Area::Pins, Reads, "pin.mode", 0),
        row(Main::GPIO_READ_PIN, ReadPin::FIELDS, Area::Pins, Reads, "pin.read", 0),
        row(Main::GPIO_WRITE_PIN, WritePin::FIELDS, Area::Pins, Sends, "pin.write", 0),
        row(say::TIME, TimestampRequest::FIELDS, Area::Storage, Reads, "storage.time", TimestampRequest::PATH),
        row(say::PROPERTY, GetRequest::FIELDS, Area::Device, Open, "device.property", GetRequest::KEY),
        row(say::APP_ERROR, NOTHING, Area::Apps, Reads, "app.error", 0),
        row(say::APP_DATA, DataExchangeRequest::FIELDS, Area::Apps, Sends, "app.data", 0),
        row(say::IS_LOCKED, NOTHING, Area::Link, Open, "lock.read", 0),
        row(say::UNLOCK, NOTHING, Area::Lock, Changes, "lock.open", 0),
        row(say::FOLLOW_LOCK, NOTHING, Area::Link, Open, "lock.follow", 0),
        row(say::LEAVE_LOCK, NOTHING, Area::Link, Open, "lock.leave", 0),
        row(
            say::UNPACK,
            TarExtractRequest::FIELDS,
            Area::Storage,
            Replaces,
            "storage.extract",
            TarExtractRequest::OUT_PATH,
        ),
        row(Main::GPIO_GET_OTG_MODE, NOTHING, Area::Pins, Reads, "pin.power", 0),
        row(Main::GPIO_SET_OTG_MODE, SetOtgMode::FIELDS, Area::Pins, Sends, "pin.set_power", 0),
        row(
            say::APP_TAP,
            AppButtonPressReleaseRequest::FIELDS,
            Area::Apps,
            Sends,
            "app.tap",
            AppButtonPressReleaseRequest::ARGS,
        ),
        row(say::LETTER, SendAsciiEventRequest::FIELDS, Area::Keys, Sends, "key.type", 0),
    ]
};

/// Every row of fields that is heard. One with a message in it comes before what that has. Messages with the same fields
/// have one row, and one whose fields are not here does not build.
const SHAPES: [&[Shape]; 29] = [
    NOTHING,
    ReadRequest::FIELDS,
    ListRequest::FIELDS,
    WriteRequest::FIELDS,
    File::FIELDS,
    DeleteRequest::FIELDS,
    RenameRequest::FIELDS,
    PingRequest::FIELDS,
    RebootRequest::FIELDS,
    SetDateTimeRequest::FIELDS,
    DateTime::FIELDS,
    StartVirtualDisplayRequest::FIELDS,
    ScreenFrame::FIELDS,
    SendInputEventRequest::FIELDS,
    SendAsciiEventRequest::FIELDS,
    AppButtonPressRequest::FIELDS,
    ReadPin::FIELDS,
    SetPinMode::FIELDS,
    SetInputPull::FIELDS,
    WritePin::FIELDS,
    SetOtgMode::FIELDS,
    oxi::Hello::FIELDS,
    oxi::Pair::FIELDS,
    oxi::ScreenChoose::FIELDS,
    oxi::ScreenPress::FIELDS,
    oxi::ScreenType::FIELDS,
    oxi::ConnectionForget::FIELDS,
    oxi::RadioListen::FIELDS,
    oxi::RadioSend::FIELDS,
];

const NOTHING: &[Shape] = &[];

pub(crate) const KINDS: [Kinds; SHAPES.len()] = {
    let mut kinds = [Kinds(0); SHAPES.len()];
    let mut at = 0;
    while at < SHAPES.len() {
        kinds[at] = Kinds::of(SHAPES[at]);
        at += 1;
    }
    kinds
};

/// Which of [`KINDS`] these fields have.
const fn place(fields: &[Shape]) -> u8 {
    let mut at = 0;
    while KINDS[at].0 != Kinds::of(fields).0 || !is_followed(fields, at + 1) {
        at += 1;
    }
    at as u8
}

/// Whether the message in these fields, when there is one, has the kinds at a place.
const fn is_followed(fields: &[Shape], at: usize) -> bool {
    let mut one = 0;
    while one < fields.len() {
        if let Shape::Message(inner) = fields[one] {
            return KINDS[at].0 == Kinds::of(inner).0;
        }
        one += 1;
    }
    true
}

/// What is answered without an area. Of the others only the field that says what they act on is read here.
pub(crate) const KINDS_OF_OURS: &[(Operation, u8)] = &[
    (Operation::Hello, place(oxi::Hello::FIELDS)),
    (Operation::Pair, place(oxi::Pair::FIELDS)),
    (Operation::JobGet, place(oxi::JobGet::FIELDS)),
    (Operation::JobStop, place(oxi::JobStop::FIELDS)),
    (Operation::EventsFollow, place(oxi::EventsFollow::FIELDS)),
    (Operation::HistoryRead, place(oxi::HistoryRead::FIELDS)),
    (Operation::ScreenLook, place(oxi::ScreenLook::FIELDS)),
    (Operation::ScreenChoose, place(oxi::ScreenChoose::FIELDS)),
    (Operation::ScreenPress, place(oxi::ScreenPress::FIELDS)),
    (Operation::ScreenType, place(oxi::ScreenType::FIELDS)),
    (Operation::ConnectionList, place(oxi::ConnectionList::FIELDS)),
    (Operation::ConnectionForget, place(oxi::ConnectionForget::FIELDS)),
    (Operation::CardFormat, place(oxi::CardFormat::FIELDS)),
    (Operation::AlarmAnswer, place(oxi::AlarmAnswer::FIELDS)),
    // Whether they take the radio that somebody is connected by.
    (Operation::RadioListen, place(oxi::RadioListen::FIELDS)),
    (Operation::RadioSend, place(oxi::RadioSend::FIELDS)),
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
