// SPDX-License-Identifier: GPL-3.0-only

//! What each message asks for: the area it belongs to, what it does to the world, and its name in the record. Every
//! message of the old protocol is here by an exhaustive match, also when no area does it yet.

use oxiflipper_protocol::{
    oxi::{Effect, Request},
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

pub(crate) fn of_ours<'a>(request: &Request<'a>) -> Option<Meaning<'a>> {
    let area = match request {
        Request::Unknown => return None,
        Request::Hello(_) | Request::Pair(_) | Request::HistoryRead(_) => Area::Link,
        Request::ConnectionLeave => Area::Link,
        Request::JobGet(_) | Request::JobStop(_) | Request::EventsFollow(_) | Request::EventsLeave => Area::Link,
        Request::Status => Area::Device,
        Request::ScreenLook(_)
        | Request::ScreenImage
        | Request::ScreenChoose(_)
        | Request::ScreenPress(_)
        | Request::ScreenType(_) => Area::Screen,
        Request::TagRead(_)
        | Request::TagFacts(_)
        | Request::TagSave(_)
        | Request::TagEdit(_)
        | Request::TagContents(_)
        | Request::TagUse(_)
        | Request::TagCopy(_)
        | Request::IbuttonKinds
        | Request::IbuttonSearch(_)
        | Request::RfidKinds(_)
        | Request::RfidUnlock(_)
        | Request::RfidRecord(_)
        | Request::RfidSend(_)
        | Request::RfidAnalyze(_) => Area::Tags,
        Request::NfcUndo(_) | Request::NfcKinds | Request::NfcEdit(_) | Request::NfcLog => Area::Tags,
        Request::NfcOpen(_) | Request::NfcListen(_) | Request::NfcScan(_) | Request::NfcSend(_) => Area::Tags,
        Request::PageRead(_) | Request::PageWrite(_) => Area::Tags,
        Request::SignalSend(_)
        | Request::SubghzListen(_)
        | Request::SubghzFacts(_)
        | Request::SubghzSave(_)
        | Request::SubghzEdit(_)
        | Request::SubghzRecord(_)
        | Request::SubghzDecode(_)
        | Request::SubghzFrequencies(_)
        | Request::SubghzFind(_)
        | Request::SubghzRepeat(_)
        | Request::SubghzStatus
        | Request::SubghzKinds(_)
        | Request::SubghzCreate(_)
        | Request::SubghzSteps(_)
        | Request::SubghzRegion
        | Request::SubghzEncrypt(_)
        | Request::SubghzKeep(_)
        | Request::SubghzSend(_) => Area::Signals,
        Request::CardFormat(_) => Area::Format,
        Request::AppGet(_) | Request::AppInstall(_) | Request::AppDelete(_) => Area::Apps,
        Request::ScriptRun(_)
        | Request::ScriptTry(_)
        | Request::ScriptGoOn(_)
        | Request::ScriptEnd
        | Request::ScriptList(_)
        | Request::ScriptCheck(_)
        | Request::ScriptOutput => Area::Apps,
        Request::ConnectionList(_) | Request::ConnectionForget(_) => Area::Connection,
        Request::LoginRead | Request::LoginOpen => Area::Login,
        Request::SettingsList(_) | Request::SettingsGet(_) | Request::SettingsSet(_) => Area::Settings,
        Request::AlarmList | Request::AlarmSave(_) | Request::AlarmDelete(_) | Request::AlarmAnswer(_) => {
            Area::Settings
        }
        // It is answered at once, as all of the settings, and what takes a while is of another area.
        Request::DeviceOff => Area::Settings,
        Request::CardRead | Request::CardRelease | Request::CardUse | Request::CardMeasure => Area::Card,
        Request::DeviceReset | Request::DeviceWipe => Area::FactoryReset,
        Request::UpdateList(_) | Request::UpdateCheck(_) | Request::UpdateInstall(_) => Area::Update,
        Request::UpdateRepair(_) | Request::UpdateLast => Area::Update,
        Request::PartsList | Request::PartsRepair(_) => Area::Update,
        Request::SettingsSave(_) | Request::SettingsRestore(_) => Area::Backup,
        Request::DeviceRecovery(_) | Request::BatteryRead => Area::Power,
        Request::FindRead | Request::FindStart | Request::FindStop | Request::FindSave(_) => Area::Find,
        Request::PinsLook
        | Request::PinsSet(_)
        | Request::PinsPower(_)
        | Request::PinsWatch(_)
        | Request::SerialOpen(_)
        | Request::ChipsFind
        | Request::ChipsRead(_)
        | Request::ChipsWrite(_)
        | Request::SfpRead
        | Request::DoorRead(_)
        | Request::ModulesLook
        | Request::SerialWrite(_)
        | Request::SerialRead(_)
        | Request::SerialPass(_) => Area::Pins,
        Request::BadusbCheck(_)
        | Request::BadusbType(_)
        | Request::BadusbLayouts
        | Request::BadusbAssign(_)
        | Request::BadusbShuffle => Area::Typing,
        Request::RegistersRead(_)
        | Request::MemoryRead
        | Request::TasksRead(_)
        | Request::LogRead(_)
        | Request::LightSet(_)
        | Request::VibrationSet(_)
        | Request::SoundPlay(_)
        | Request::KeysFollow(_)
        | Request::DisplayTest(_)
        | Request::RadioListen(_)
        | Request::RadioSend(_)
        | Request::InfraredTest
        | Request::FieldSet(_)
        | Request::UsbLook
        | Request::UsbSet(_)
        | Request::CardFollow(_) => Area::Diagnostics,
        Request::FileFind(_)
        | Request::FileTree(_)
        | Request::FileCopy(_)
        | Request::FileMove(_)
        | Request::FileUnpack(_)
        | Request::FilePack(_)
        | Request::DiskLend(_)
        | Request::DiskMake(_)
        | Request::FileDelete(_)
        | Request::TrashList(_)
        | Request::TrashRestore(_)
        | Request::TrashEmpty(_) => Area::Files,
        Request::LookThemes(_) | Request::LookCheck(_) | Request::LookUse(_) => Area::Look,
        Request::FavoritesList(_)
        | Request::FavoritesAdd(_)
        | Request::FavoritesMove(_)
        | Request::FavoritesRemove(_)
        | Request::MenuList(_)
        | Request::MenuAdd(_)
        | Request::MenuMove(_)
        | Request::MenuRemove(_)
        | Request::MenuReset(_)
        | Request::ArrowsList
        | Request::ArrowsSet(_)
        | Request::ArrowsReset
        | Request::HomeOpen(_)
        | Request::DolphinRead
        | Request::DolphinSet(_)
        | Request::DolphinGoUp
        | Request::NoticeList
        | Request::CrashList(_)
        | Request::CrashRead(_)
        | Request::CrashDelete(_) => Area::Home,
        Request::AppList(_)
        | Request::AppFind(_)
        | Request::AppStart(_)
        | Request::AppStatus
        | Request::AppExit
        | Request::AppSignal(_) => Area::Apps,
        Request::LockRead | Request::LockNow(_) | Request::LockOpen => Area::Lock,
        Request::ComputerConnect(_)
        | Request::ComputerPress(_)
        | Request::ComputerType(_)
        | Request::ComputerPoint(_)
        | Request::ComputerClick(_)
        | Request::ComputerKeepAwake(_)
        | Request::MeetingPress(_)
        | Request::ComputerRead
        | Request::ComputerLeave => Area::Computer,
        Request::InfraredFacts(_)
        | Request::InfraredSend(_)
        | Request::InfraredTry(_)
        | Request::InfraredListen(_)
        | Request::InfraredSave(_)
        | Request::InfraredEdit(_)
        | Request::InfraredLibraries(_) => Area::Infrared,
    };
    let operation = request.operation()?;
    Some(means(area, operation.effect(), operation.name(), request.target()))
}
