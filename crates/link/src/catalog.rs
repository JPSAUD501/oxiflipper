// SPDX-License-Identifier: GPL-3.0-only

//! What each message asks for: the area it belongs to, what it does to the world, and its name in the record. Every
//! message of the old protocol is here by an exhaustive match, also when no area does it yet.

use oxiflipper_protocol::{
    oxi::{Effect, Operation},
    pb::HeardMainContent as Old,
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

/// What a message asks for.
#[derive(Clone, Copy)]
pub(crate) struct Meaning<'a> {
    pub area: Area,
    pub effect: Effect,
    pub name: &'static str,
    /// What it acts on.
    pub target: &'a str,
}

const fn means<'a>(area: Area, effect: Effect, name: &'static str, target: &'a str) -> Meaning<'a> {
    Meaning { area, effect, name, target }
}

pub(crate) fn of_old<'a>(message: &Old<'a>) -> Option<Meaning<'a>> {
    use Effect::{Changes, Critical, Open, Reads, Replaces, Sends};
    Some(match message {
        // Ours has a meaning of its own.
        Old::Unknown | Old::Oxi(_) => return None,

        Old::SystemPingRequest(_) => means(Area::Link, Open, "device.ping", ""),
        Old::SystemProtobufVersionRequest => means(Area::Link, Open, "device.protocol", ""),
        Old::StopSession => means(Area::Link, Open, "session.end", ""),
        Old::DesktopIsLockedRequest => means(Area::Link, Open, "lock.read", ""),
        Old::DesktopStatusSubscribeRequest => means(Area::Link, Open, "lock.follow", ""),
        Old::DesktopStatusUnsubscribeRequest => means(Area::Link, Open, "lock.leave", ""),

        // A client has to read these before it knows what the device is, and so before a person can say yes to it.
        Old::SystemDeviceInfoRequest => means(Area::Device, Open, "device.info", ""),
        Old::SystemPowerInfoRequest => means(Area::Device, Open, "device.power", ""),
        Old::PropertyGetRequest(asked) => means(Area::Device, Open, "device.property", asked.key),
        Old::SystemGetDatetimeRequest => means(Area::Clock, Open, "clock.read", ""),

        Old::SystemSetDatetimeRequest(_) => means(Area::Clock, Changes, "clock.set", ""),
        Old::SystemPlayAudiovisualAlertRequest => means(Area::Alert, Changes, "device.alert", ""),
        Old::SystemRebootRequest(_) => means(Area::Power, Changes, "device.reboot", ""),
        Old::SystemUpdateRequest(asked) => means(Area::Update, Critical, "device.update", asked.update_manifest),
        Old::SystemFactoryResetRequest => means(Area::FactoryReset, Critical, "device.reset", ""),

        Old::StorageInfoRequest(asked) => means(Area::Storage, Reads, "storage.info", asked.path),
        Old::StorageTimestampRequest(asked) => means(Area::Storage, Reads, "storage.time", asked.path),
        Old::StorageStatRequest(asked) => means(Area::Storage, Reads, "storage.stat", asked.path),
        Old::StorageListRequest(asked) => means(Area::Storage, Reads, "storage.list", asked.path),
        Old::StorageReadRequest(asked) => means(Area::Storage, Reads, "storage.read", asked.path),
        Old::StorageMd5sumRequest(asked) => means(Area::Storage, Reads, "storage.md5", asked.path),
        Old::StorageMkdirRequest(asked) => means(Area::Storage, Changes, "storage.mkdir", asked.path),
        Old::StorageWriteRequest(asked) => means(Area::Storage, Replaces, "storage.write", asked.path),
        Old::StorageDeleteRequest(asked) => means(Area::Storage, Replaces, "storage.delete", asked.path),
        Old::StorageRenameRequest(asked) => means(Area::Storage, Replaces, "storage.move", asked.old_path),
        Old::StorageTarExtractRequest(asked) => means(Area::Storage, Replaces, "storage.extract", asked.out_path),
        Old::StorageBackupCreateRequest(asked) => means(Area::Backup, Replaces, "backup.create", asked.archive_path),
        Old::StorageBackupRestoreRequest(asked) => means(Area::Backup, Critical, "backup.restore", asked.archive_path),

        // An application does what it does once it runs, and it can send as soon as it has a file.
        Old::AppStartRequest(asked) => means(Area::Apps, Sends, "app.start", asked.name),
        Old::AppLoadFileRequest(asked) => means(Area::Apps, Sends, "app.load", asked.path),
        Old::AppButtonPressRequest(asked) => means(Area::Apps, Sends, "app.press", asked.args),
        Old::AppButtonPressReleaseRequest(asked) => means(Area::Apps, Sends, "app.tap", asked.args),
        Old::AppDataExchangeRequest(_) => means(Area::Apps, Sends, "app.data", ""),
        // These two end what goes on, so nothing may stand in their way once the program could start it.
        Old::AppButtonReleaseRequest => means(Area::Apps, Reads, "app.release", ""),
        Old::AppExitRequest => means(Area::Apps, Reads, "app.exit", ""),
        Old::AppLockStatusRequest => means(Area::Apps, Reads, "app.status", ""),
        Old::AppGetErrorRequest => means(Area::Apps, Reads, "app.error", ""),

        // A key does whatever the screen says, so it counts as the strongest that a person can do with one.
        Old::GuiSendInputEventRequest(event) => {
            let effect = if event.r#type == oxiflipper_protocol::gui::InputType::Release { Reads } else { Sends };
            means(Area::Keys, effect, "key.press", "")
        }
        Old::GuiSendAsciiEventRequest(_) => means(Area::Keys, Sends, "key.type", ""),

        Old::GuiStartScreenStreamRequest => means(Area::Mirror, Reads, "mirror.start", ""),
        Old::GuiStopScreenStreamRequest => means(Area::Mirror, Reads, "mirror.stop", ""),
        Old::GuiStartVirtualDisplayRequest(_) => means(Area::Display, Changes, "display.start", ""),
        // They only do something after a start, which is what counts.
        Old::GuiScreenFrame(_) => means(Area::Display, Reads, "display.draw", ""),
        Old::GuiStopVirtualDisplayRequest => means(Area::Display, Reads, "display.stop", ""),

        Old::DesktopUnlockRequest => means(Area::Lock, Changes, "lock.open", ""),

        Old::GpioGetPinMode(_) => means(Area::Pins, Reads, "pin.mode", ""),
        Old::GpioReadPin(_) => means(Area::Pins, Reads, "pin.read", ""),
        Old::GpioGetOtgMode => means(Area::Pins, Reads, "pin.power", ""),
        Old::GpioSetPinMode(_) => means(Area::Pins, Sends, "pin.set_mode", ""),
        Old::GpioSetInputPull(_) => means(Area::Pins, Sends, "pin.set_pull", ""),
        Old::GpioWritePin(_) => means(Area::Pins, Sends, "pin.write", ""),
        Old::GpioSetOtgMode(_) => means(Area::Pins, Sends, "pin.set_power", ""),
    })
}

pub(crate) const fn of_ours(operation: Operation, target: &str) -> Meaning<'_> {
    let area = match operation {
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
    };
    means(area, operation.effect(), operation.name(), target)
}
