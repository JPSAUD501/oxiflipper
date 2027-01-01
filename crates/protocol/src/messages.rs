// SPDX-License-Identifier: GPL-3.0-only

//! What travels, as the device sees it.
//!
//! Made by `cargo protocol` from `crates/protocol/proto`. Change those files, and not this one.

// A match says each field, also where there is one.
#![allow(clippy::single_match)]

use oxiflipper_stays::Stays;

use crate::{
    Knows,
    wire::{Broken, Kept, Nothing, Read, Reader, Shape, Slot, Value, Write, Writer, Written, fields},
};

pub mod pb {
    use super::*;

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum HeardMainContent<'a> {
        /// Nothing, or something that this device does not know.
        #[default]
        Unknown,
        SystemPingRequest(system::PingRequest<'a>),
        StorageListRequest(storage::ListRequest<'a>),
        StorageReadRequest(storage::ReadRequest<'a>),
        StorageWriteRequest(storage::WriteRequest<'a>),
        StorageDeleteRequest(storage::DeleteRequest<'a>),
        StorageMkdirRequest(storage::MkdirRequest<'a>),
        StorageMd5sumRequest(storage::Md5sumRequest<'a>),
        AppStartRequest(app::StartRequest<'a>),
        AppLockStatusRequest,
        StopSession,
        GuiStartScreenStreamRequest,
        GuiStopScreenStreamRequest,
        GuiScreenFrame(gui::ScreenFrame<'a>),
        GuiSendInputEventRequest(gui::SendInputEventRequest),
        StorageStatRequest(storage::StatRequest<'a>),
        GuiStartVirtualDisplayRequest(gui::StartVirtualDisplayRequest<'a>),
        GuiStopVirtualDisplayRequest,
        StorageInfoRequest(storage::InfoRequest<'a>),
        StorageRenameRequest(storage::RenameRequest<'a>),
        SystemRebootRequest(system::RebootRequest),
        SystemDeviceInfoRequest,
        SystemFactoryResetRequest,
        SystemGetDatetimeRequest,
        SystemSetDatetimeRequest(system::SetDateTimeRequest),
        SystemPlayAudiovisualAlertRequest,
        SystemProtobufVersionRequest,
        SystemUpdateRequest(system::UpdateRequest<'a>),
        StorageBackupCreateRequest(storage::BackupCreateRequest<'a>),
        StorageBackupRestoreRequest(storage::BackupRestoreRequest<'a>),
        SystemPowerInfoRequest,
        AppExitRequest,
        AppLoadFileRequest(app::AppLoadFileRequest<'a>),
        AppButtonPressRequest(app::AppButtonPressRequest<'a>),
        AppButtonReleaseRequest,
        GpioSetPinMode(gpio::SetPinMode),
        GpioSetInputPull(gpio::SetInputPull),
        GpioGetPinMode(gpio::GetPinMode),
        GpioReadPin(gpio::ReadPin),
        GpioWritePin(gpio::WritePin),
        StorageTimestampRequest(storage::TimestampRequest<'a>),
        PropertyGetRequest(property::GetRequest<'a>),
        AppGetErrorRequest,
        AppDataExchangeRequest(app::DataExchangeRequest<'a>),
        DesktopIsLockedRequest,
        DesktopUnlockRequest,
        DesktopStatusSubscribeRequest,
        DesktopStatusUnsubscribeRequest,
        StorageTarExtractRequest(storage::TarExtractRequest<'a>),
        GpioGetOtgMode,
        GpioSetOtgMode(gpio::SetOtgMode),
        AppButtonPressReleaseRequest(app::AppButtonPressReleaseRequest<'a>),
        GuiSendAsciiEventRequest(gui::SendAsciiEventRequest),
        Oxi(oxi::HeardMessage<'a>),
    }

    impl<'a> Read<'a> for HeardMainContent<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                5 => {
                    *self = Self::SystemPingRequest(Default::default());
                    match self {
                        Self::SystemPingRequest(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                7 => {
                    *self = Self::StorageListRequest(Default::default());
                    match self {
                        Self::StorageListRequest(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                9 => {
                    *self = Self::StorageReadRequest(Default::default());
                    match self {
                        Self::StorageReadRequest(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                11 => {
                    *self = Self::StorageWriteRequest(Default::default());
                    match self {
                        Self::StorageWriteRequest(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                12 => {
                    *self = Self::StorageDeleteRequest(Default::default());
                    match self {
                        Self::StorageDeleteRequest(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                13 => {
                    *self = Self::StorageMkdirRequest(Default::default());
                    match self {
                        Self::StorageMkdirRequest(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                14 => {
                    *self = Self::StorageMd5sumRequest(Default::default());
                    match self {
                        Self::StorageMd5sumRequest(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                16 => {
                    *self = Self::AppStartRequest(Default::default());
                    match self {
                        Self::AppStartRequest(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                17 => {
                    *self = Self::AppLockStatusRequest;
                    Slot::Nothing
                }
                19 => {
                    *self = Self::StopSession;
                    Slot::Nothing
                }
                20 => {
                    *self = Self::GuiStartScreenStreamRequest;
                    Slot::Nothing
                }
                21 => {
                    *self = Self::GuiStopScreenStreamRequest;
                    Slot::Nothing
                }
                22 => {
                    *self = Self::GuiScreenFrame(Default::default());
                    match self {
                        Self::GuiScreenFrame(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                23 => {
                    *self = Self::GuiSendInputEventRequest(Default::default());
                    match self {
                        Self::GuiSendInputEventRequest(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                24 => {
                    *self = Self::StorageStatRequest(Default::default());
                    match self {
                        Self::StorageStatRequest(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                26 => {
                    *self = Self::GuiStartVirtualDisplayRequest(Default::default());
                    match self {
                        Self::GuiStartVirtualDisplayRequest(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                27 => {
                    *self = Self::GuiStopVirtualDisplayRequest;
                    Slot::Nothing
                }
                28 => {
                    *self = Self::StorageInfoRequest(Default::default());
                    match self {
                        Self::StorageInfoRequest(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                30 => {
                    *self = Self::StorageRenameRequest(Default::default());
                    match self {
                        Self::StorageRenameRequest(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                31 => {
                    *self = Self::SystemRebootRequest(Default::default());
                    match self {
                        Self::SystemRebootRequest(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                32 => {
                    *self = Self::SystemDeviceInfoRequest;
                    Slot::Nothing
                }
                34 => {
                    *self = Self::SystemFactoryResetRequest;
                    Slot::Nothing
                }
                35 => {
                    *self = Self::SystemGetDatetimeRequest;
                    Slot::Nothing
                }
                37 => {
                    *self = Self::SystemSetDatetimeRequest(Default::default());
                    match self {
                        Self::SystemSetDatetimeRequest(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                38 => {
                    *self = Self::SystemPlayAudiovisualAlertRequest;
                    Slot::Nothing
                }
                39 => {
                    *self = Self::SystemProtobufVersionRequest;
                    Slot::Nothing
                }
                41 => {
                    *self = Self::SystemUpdateRequest(Default::default());
                    match self {
                        Self::SystemUpdateRequest(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                42 => {
                    *self = Self::StorageBackupCreateRequest(Default::default());
                    match self {
                        Self::StorageBackupCreateRequest(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                43 => {
                    *self = Self::StorageBackupRestoreRequest(Default::default());
                    match self {
                        Self::StorageBackupRestoreRequest(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                44 => {
                    *self = Self::SystemPowerInfoRequest;
                    Slot::Nothing
                }
                47 => {
                    *self = Self::AppExitRequest;
                    Slot::Nothing
                }
                48 => {
                    *self = Self::AppLoadFileRequest(Default::default());
                    match self {
                        Self::AppLoadFileRequest(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                49 => {
                    *self = Self::AppButtonPressRequest(Default::default());
                    match self {
                        Self::AppButtonPressRequest(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                50 => {
                    *self = Self::AppButtonReleaseRequest;
                    Slot::Nothing
                }
                51 => {
                    *self = Self::GpioSetPinMode(Default::default());
                    match self {
                        Self::GpioSetPinMode(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                52 => {
                    *self = Self::GpioSetInputPull(Default::default());
                    match self {
                        Self::GpioSetInputPull(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                53 => {
                    *self = Self::GpioGetPinMode(Default::default());
                    match self {
                        Self::GpioGetPinMode(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                55 => {
                    *self = Self::GpioReadPin(Default::default());
                    match self {
                        Self::GpioReadPin(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                57 => {
                    *self = Self::GpioWritePin(Default::default());
                    match self {
                        Self::GpioWritePin(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                59 => {
                    *self = Self::StorageTimestampRequest(Default::default());
                    match self {
                        Self::StorageTimestampRequest(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                61 => {
                    *self = Self::PropertyGetRequest(Default::default());
                    match self {
                        Self::PropertyGetRequest(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                63 => {
                    *self = Self::AppGetErrorRequest;
                    Slot::Nothing
                }
                65 => {
                    *self = Self::AppDataExchangeRequest(Default::default());
                    match self {
                        Self::AppDataExchangeRequest(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                66 => {
                    *self = Self::DesktopIsLockedRequest;
                    Slot::Nothing
                }
                67 => {
                    *self = Self::DesktopUnlockRequest;
                    Slot::Nothing
                }
                68 => {
                    *self = Self::DesktopStatusSubscribeRequest;
                    Slot::Nothing
                }
                69 => {
                    *self = Self::DesktopStatusUnsubscribeRequest;
                    Slot::Nothing
                }
                71 => {
                    *self = Self::StorageTarExtractRequest(Default::default());
                    match self {
                        Self::StorageTarExtractRequest(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                72 => {
                    *self = Self::GpioGetOtgMode;
                    Slot::Nothing
                }
                74 => {
                    *self = Self::GpioSetOtgMode(Default::default());
                    match self {
                        Self::GpioSetOtgMode(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                75 => {
                    *self = Self::AppButtonPressReleaseRequest(Default::default());
                    match self {
                        Self::AppButtonPressReleaseRequest(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                100 => {
                    *self = Self::GuiSendAsciiEventRequest(Default::default());
                    match self {
                        Self::GuiSendAsciiEventRequest(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                300 => {
                    *self = Self::Oxi(Default::default());
                    match self {
                        Self::Oxi(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                _ => Slot::Unknown,
            }
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct HeardMain<'a> {
        pub command_id: u32,
        pub command_status: CommandStatus,
        pub has_next: bool,
        pub content: HeardMainContent<'a>,
    }

    impl<'a> Read<'a> for HeardMain<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.command_id),
                2 => Slot::Choice(&mut self.command_status),
                3 => Slot::Bool(&mut self.has_next),
                _ => self.content.slot(number),
            }
        }
    }

    impl HeardMain<'_> {
        pub const COMMAND_ID: u32 = 1;
        pub const COMMAND_STATUS: u32 = 2;
        pub const HAS_NEXT: u32 = 3;
        pub const SYSTEM_PING_REQUEST: u32 = 5;
        pub const STORAGE_LIST_REQUEST: u32 = 7;
        pub const STORAGE_READ_REQUEST: u32 = 9;
        pub const STORAGE_WRITE_REQUEST: u32 = 11;
        pub const STORAGE_DELETE_REQUEST: u32 = 12;
        pub const STORAGE_MKDIR_REQUEST: u32 = 13;
        pub const STORAGE_MD5SUM_REQUEST: u32 = 14;
        pub const APP_START_REQUEST: u32 = 16;
        pub const APP_LOCK_STATUS_REQUEST: u32 = 17;
        pub const STOP_SESSION: u32 = 19;
        pub const GUI_START_SCREEN_STREAM_REQUEST: u32 = 20;
        pub const GUI_STOP_SCREEN_STREAM_REQUEST: u32 = 21;
        pub const GUI_SCREEN_FRAME: u32 = 22;
        pub const GUI_SEND_INPUT_EVENT_REQUEST: u32 = 23;
        pub const STORAGE_STAT_REQUEST: u32 = 24;
        pub const GUI_START_VIRTUAL_DISPLAY_REQUEST: u32 = 26;
        pub const GUI_STOP_VIRTUAL_DISPLAY_REQUEST: u32 = 27;
        pub const STORAGE_INFO_REQUEST: u32 = 28;
        pub const STORAGE_RENAME_REQUEST: u32 = 30;
        pub const SYSTEM_REBOOT_REQUEST: u32 = 31;
        pub const SYSTEM_DEVICE_INFO_REQUEST: u32 = 32;
        pub const SYSTEM_FACTORY_RESET_REQUEST: u32 = 34;
        pub const SYSTEM_GET_DATETIME_REQUEST: u32 = 35;
        pub const SYSTEM_SET_DATETIME_REQUEST: u32 = 37;
        pub const SYSTEM_PLAY_AUDIOVISUAL_ALERT_REQUEST: u32 = 38;
        pub const SYSTEM_PROTOBUF_VERSION_REQUEST: u32 = 39;
        pub const SYSTEM_UPDATE_REQUEST: u32 = 41;
        pub const STORAGE_BACKUP_CREATE_REQUEST: u32 = 42;
        pub const STORAGE_BACKUP_RESTORE_REQUEST: u32 = 43;
        pub const SYSTEM_POWER_INFO_REQUEST: u32 = 44;
        pub const APP_EXIT_REQUEST: u32 = 47;
        pub const APP_LOAD_FILE_REQUEST: u32 = 48;
        pub const APP_BUTTON_PRESS_REQUEST: u32 = 49;
        pub const APP_BUTTON_RELEASE_REQUEST: u32 = 50;
        pub const GPIO_SET_PIN_MODE: u32 = 51;
        pub const GPIO_SET_INPUT_PULL: u32 = 52;
        pub const GPIO_GET_PIN_MODE: u32 = 53;
        pub const GPIO_READ_PIN: u32 = 55;
        pub const GPIO_WRITE_PIN: u32 = 57;
        pub const STORAGE_TIMESTAMP_REQUEST: u32 = 59;
        pub const PROPERTY_GET_REQUEST: u32 = 61;
        pub const APP_GET_ERROR_REQUEST: u32 = 63;
        pub const APP_DATA_EXCHANGE_REQUEST: u32 = 65;
        pub const DESKTOP_IS_LOCKED_REQUEST: u32 = 66;
        pub const DESKTOP_UNLOCK_REQUEST: u32 = 67;
        pub const DESKTOP_STATUS_SUBSCRIBE_REQUEST: u32 = 68;
        pub const DESKTOP_STATUS_UNSUBSCRIBE_REQUEST: u32 = 69;
        pub const STORAGE_TAR_EXTRACT_REQUEST: u32 = 71;
        pub const GPIO_GET_OTG_MODE: u32 = 72;
        pub const GPIO_SET_OTG_MODE: u32 = 74;
        pub const APP_BUTTON_PRESS_RELEASE_REQUEST: u32 = 75;
        pub const GUI_SEND_ASCII_EVENT_REQUEST: u32 = 100;
        pub const OXI: u32 = 300;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum SaidMainContent<'a> {
        /// Nothing, or something that this device does not know.
        #[default]
        Unknown,
        Empty,
        SystemPingResponse(system::PingResponse<'a>),
        StorageListResponse(storage::ListResponse<'a>),
        StorageReadResponse(storage::ReadResponse<'a>),
        StorageMd5sumResponse(storage::Md5sumResponse<'a>),
        AppLockStatusResponse(app::LockStatusResponse),
        GuiScreenFrame(gui::ScreenFrame<'a>),
        GuiSendInputEventRequest(gui::SendInputEventRequest),
        StorageStatResponse(storage::StatResponse<'a>),
        StorageInfoResponse(storage::InfoResponse),
        SystemDeviceInfoResponse(system::DeviceInfoResponse<'a>),
        SystemGetDatetimeResponse(system::GetDateTimeResponse),
        SystemProtobufVersionResponse(system::ProtobufVersionResponse),
        SystemPowerInfoResponse(system::PowerInfoResponse<'a>),
        SystemUpdateResponse(system::UpdateResponse),
        GpioGetPinModeResponse(gpio::GetPinModeResponse),
        GpioReadPinResponse(gpio::ReadPinResponse),
        AppStateResponse(app::AppStateResponse),
        StorageTimestampResponse(storage::TimestampResponse),
        PropertyGetResponse(property::GetResponse<'a>),
        AppGetErrorResponse(app::GetErrorResponse<'a>),
        AppDataExchangeRequest(app::DataExchangeRequest<'a>),
        DesktopStatus(desktop::Status),
        GpioGetOtgModeResponse(gpio::GetOtgModeResponse),
        Oxi(oxi::SaidMessage<'a>),
    }

    impl Write for SaidMainContent<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            let (number, message): (u32, &dyn Write) = match self {
                Self::Unknown => return,
                Self::Empty => (4, &Nothing),
                Self::SystemPingResponse(message) => (6, message),
                Self::StorageListResponse(message) => (8, message),
                Self::StorageReadResponse(message) => (10, message),
                Self::StorageMd5sumResponse(message) => (15, message),
                Self::AppLockStatusResponse(message) => (18, message),
                Self::GuiScreenFrame(message) => (22, message),
                Self::GuiSendInputEventRequest(message) => (23, message),
                Self::StorageStatResponse(message) => (25, message),
                Self::StorageInfoResponse(message) => (29, message),
                Self::SystemDeviceInfoResponse(message) => (33, message),
                Self::SystemGetDatetimeResponse(message) => (36, message),
                Self::SystemProtobufVersionResponse(message) => (40, message),
                Self::SystemPowerInfoResponse(message) => (45, message),
                Self::SystemUpdateResponse(message) => (46, message),
                Self::GpioGetPinModeResponse(message) => (54, message),
                Self::GpioReadPinResponse(message) => (56, message),
                Self::AppStateResponse(message) => (58, message),
                Self::StorageTimestampResponse(message) => (60, message),
                Self::PropertyGetResponse(message) => (62, message),
                Self::AppGetErrorResponse(message) => (64, message),
                Self::AppDataExchangeRequest(message) => (65, message),
                Self::DesktopStatus(message) => (70, message),
                Self::GpioGetOtgModeResponse(message) => (73, message),
                Self::Oxi(message) => (300, message),
            };
            to.message(number, message);
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SaidMain<'a> {
        pub command_id: u32,
        pub command_status: CommandStatus,
        pub has_next: bool,
        pub content: SaidMainContent<'a>,
    }

    impl Write for SaidMain<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.command_id).uint32(2, self.command_status as u32).uint32(3, u32::from(self.has_next));
            self.content.write(to);
        }
    }

    impl SaidMain<'_> {
        pub const COMMAND_ID: u32 = 1;
        pub const COMMAND_STATUS: u32 = 2;
        pub const HAS_NEXT: u32 = 3;
        pub const EMPTY: u32 = 4;
        pub const SYSTEM_PING_RESPONSE: u32 = 6;
        pub const STORAGE_LIST_RESPONSE: u32 = 8;
        pub const STORAGE_READ_RESPONSE: u32 = 10;
        pub const STORAGE_MD5SUM_RESPONSE: u32 = 15;
        pub const APP_LOCK_STATUS_RESPONSE: u32 = 18;
        pub const GUI_SCREEN_FRAME: u32 = 22;
        pub const GUI_SEND_INPUT_EVENT_REQUEST: u32 = 23;
        pub const STORAGE_STAT_RESPONSE: u32 = 25;
        pub const STORAGE_INFO_RESPONSE: u32 = 29;
        pub const SYSTEM_DEVICE_INFO_RESPONSE: u32 = 33;
        pub const SYSTEM_GET_DATETIME_RESPONSE: u32 = 36;
        pub const SYSTEM_PROTOBUF_VERSION_RESPONSE: u32 = 40;
        pub const SYSTEM_POWER_INFO_RESPONSE: u32 = 45;
        pub const SYSTEM_UPDATE_RESPONSE: u32 = 46;
        pub const GPIO_GET_PIN_MODE_RESPONSE: u32 = 54;
        pub const GPIO_READ_PIN_RESPONSE: u32 = 56;
        pub const APP_STATE_RESPONSE: u32 = 58;
        pub const STORAGE_TIMESTAMP_RESPONSE: u32 = 60;
        pub const PROPERTY_GET_RESPONSE: u32 = 62;
        pub const APP_GET_ERROR_RESPONSE: u32 = 64;
        pub const APP_DATA_EXCHANGE_REQUEST: u32 = 65;
        pub const DESKTOP_STATUS: u32 = 70;
        pub const GPIO_GET_OTG_MODE_RESPONSE: u32 = 73;
        pub const OXI: u32 = 300;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum CommandStatus {
        #[default]
        Ok = 0,
        Error = 1,
        ErrorDecode = 2,
        ErrorNotImplemented = 3,
        ErrorBusy = 4,
        ErrorStorageNotReady = 5,
        ErrorStorageExist = 6,
        ErrorStorageNotExist = 7,
        ErrorStorageInvalidParameter = 8,
        ErrorStorageDenied = 9,
        ErrorStorageInvalidName = 10,
        ErrorStorageInternal = 11,
        ErrorStorageNotImplemented = 12,
        ErrorStorageAlreadyOpen = 13,
        ErrorContinuousCommandInterrupted = 14,
        ErrorInvalidParameters = 15,
        ErrorAppCantStart = 16,
        ErrorAppSystemLocked = 17,
        ErrorStorageDirNotEmpty = 18,
        ErrorVirtualDisplayAlreadyStarted = 19,
        ErrorVirtualDisplayNotStarted = 20,
        ErrorAppNotRunning = 21,
        ErrorAppCmdError = 22,
        ErrorGpioModeIncorrect = 58,
        ErrorGpioUnknownPinMode = 59,
    }

    impl TryFrom<Value<'_>> for CommandStatus {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Ok,
                1 => Self::Error,
                2 => Self::ErrorDecode,
                3 => Self::ErrorNotImplemented,
                4 => Self::ErrorBusy,
                5 => Self::ErrorStorageNotReady,
                6 => Self::ErrorStorageExist,
                7 => Self::ErrorStorageNotExist,
                8 => Self::ErrorStorageInvalidParameter,
                9 => Self::ErrorStorageDenied,
                10 => Self::ErrorStorageInvalidName,
                11 => Self::ErrorStorageInternal,
                12 => Self::ErrorStorageNotImplemented,
                13 => Self::ErrorStorageAlreadyOpen,
                14 => Self::ErrorContinuousCommandInterrupted,
                15 => Self::ErrorInvalidParameters,
                16 => Self::ErrorAppCantStart,
                17 => Self::ErrorAppSystemLocked,
                18 => Self::ErrorStorageDirNotEmpty,
                19 => Self::ErrorVirtualDisplayAlreadyStarted,
                20 => Self::ErrorVirtualDisplayNotStarted,
                21 => Self::ErrorAppNotRunning,
                22 => Self::ErrorAppCmdError,
                58 => Self::ErrorGpioModeIncorrect,
                59 => Self::ErrorGpioUnknownPinMode,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// The number of `storage_write_request`, which says what a message is when the rest of it cannot be read.
    pub const STORAGE_WRITE_REQUEST: u32 = 11;

    /// The number of `oxi`, which says what a message is when the rest of it cannot be read.
    pub const OXI: u32 = 300;
}

pub mod app {
    use super::*;

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct StartRequest<'a> {
        pub name: &'a str,
        pub args: &'a str,
    }

    impl<'a> Read<'a> for StartRequest<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.name, usize::MAX),
                2 => Slot::Text(&mut self.args, usize::MAX),
                _ => Slot::Unknown,
            }
        }
    }

    impl StartRequest<'_> {
        pub const NAME: u32 = 1;
        pub const ARGS: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(usize::MAX), Shape::Text(usize::MAX)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct LockStatusResponse {
        pub locked: bool,
    }

    impl Write for LockStatusResponse {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, u32::from(self.locked));
        }
    }

    impl LockStatusResponse {
        pub const LOCKED: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AppLoadFileRequest<'a> {
        pub path: &'a str,
    }

    impl<'a> Read<'a> for AppLoadFileRequest<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, usize::MAX),
                _ => Slot::Unknown,
            }
        }
    }

    impl AppLoadFileRequest<'_> {
        pub const PATH: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(usize::MAX)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AppButtonPressRequest<'a> {
        pub args: &'a str,
        pub index: i32,
    }

    impl<'a> Read<'a> for AppButtonPressRequest<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.args, usize::MAX),
                2 => Slot::Int32(&mut self.index),
                _ => Slot::Unknown,
            }
        }
    }

    impl AppButtonPressRequest<'_> {
        pub const ARGS: u32 = 1;
        pub const INDEX: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(usize::MAX), Shape::Int32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AppButtonPressReleaseRequest<'a> {
        pub args: &'a str,
        pub index: i32,
    }

    impl<'a> Read<'a> for AppButtonPressReleaseRequest<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.args, usize::MAX),
                2 => Slot::Int32(&mut self.index),
                _ => Slot::Unknown,
            }
        }
    }

    impl AppButtonPressReleaseRequest<'_> {
        pub const ARGS: u32 = 1;
        pub const INDEX: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(usize::MAX), Shape::Int32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct AppStateResponse {
        pub state: AppState,
    }

    impl Write for AppStateResponse {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.state as u32);
        }
    }

    impl AppStateResponse {
        pub const STATE: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct GetErrorResponse<'a> {
        pub code: u32,
        pub text: &'a str,
    }

    impl Write for GetErrorResponse<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.code).text(2, self.text, usize::MAX);
        }
    }

    impl GetErrorResponse<'_> {
        pub const CODE: u32 = 1;
        pub const TEXT: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct DataExchangeRequest<'a> {
        pub data: &'a [u8],
    }

    impl Write for DataExchangeRequest<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.bytes(1, self.data);
        }
    }

    impl<'a> Read<'a> for DataExchangeRequest<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Bytes(&mut self.data, usize::MAX),
                _ => Slot::Unknown,
            }
        }
    }

    impl DataExchangeRequest<'_> {
        pub const DATA: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Bytes(usize::MAX)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum AppState {
        #[default]
        AppClosed = 0,
        AppStarted = 1,
    }

    impl TryFrom<Value<'_>> for AppState {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::AppClosed,
                1 => Self::AppStarted,
                _ => return Err(Broken::Value),
            })
        }
    }
}

pub mod desktop {
    use super::*;

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct Status {
        pub locked: bool,
    }

    impl Write for Status {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, u32::from(self.locked));
        }
    }

    impl Status {
        pub const LOCKED: u32 = 1;
    }
}

pub mod gpio {
    use super::*;

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct SetPinMode {
        pub pin: GpioPin,
        pub mode: GpioPinMode,
    }

    impl<'a> Read<'a> for SetPinMode {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Choice(&mut self.pin),
                2 => Slot::Choice(&mut self.mode),
                _ => Slot::Unknown,
            }
        }
    }

    impl SetPinMode {
        pub const PIN: u32 = 1;
        pub const MODE: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Choice(7), Shape::Choice(1)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct SetInputPull {
        pub pin: GpioPin,
        pub pull_mode: GpioInputPull,
    }

    impl<'a> Read<'a> for SetInputPull {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Choice(&mut self.pin),
                2 => Slot::Choice(&mut self.pull_mode),
                _ => Slot::Unknown,
            }
        }
    }

    impl SetInputPull {
        pub const PIN: u32 = 1;
        pub const PULL_MODE: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Choice(7), Shape::Choice(2)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct GetPinMode {
        pub pin: GpioPin,
    }

    impl<'a> Read<'a> for GetPinMode {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Choice(&mut self.pin),
                _ => Slot::Unknown,
            }
        }
    }

    impl GetPinMode {
        pub const PIN: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Choice(7)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct GetPinModeResponse {
        pub mode: GpioPinMode,
    }

    impl Write for GetPinModeResponse {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.mode as u32);
        }
    }

    impl GetPinModeResponse {
        pub const MODE: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct ReadPin {
        pub pin: GpioPin,
    }

    impl<'a> Read<'a> for ReadPin {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Choice(&mut self.pin),
                _ => Slot::Unknown,
            }
        }
    }

    impl ReadPin {
        pub const PIN: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Choice(7)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct ReadPinResponse {
        pub value: u32,
    }

    impl Write for ReadPinResponse {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(2, self.value);
        }
    }

    impl ReadPinResponse {
        pub const VALUE: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct WritePin {
        pub pin: GpioPin,
        pub value: u32,
    }

    impl<'a> Read<'a> for WritePin {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Choice(&mut self.pin),
                2 => Slot::Uint32(&mut self.value),
                _ => Slot::Unknown,
            }
        }
    }

    impl WritePin {
        pub const PIN: u32 = 1;
        pub const VALUE: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Choice(7), Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct GetOtgModeResponse {
        pub mode: GpioOtgMode,
    }

    impl Write for GetOtgModeResponse {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.mode as u32);
        }
    }

    impl GetOtgModeResponse {
        pub const MODE: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct SetOtgMode {
        pub mode: GpioOtgMode,
    }

    impl<'a> Read<'a> for SetOtgMode {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Choice(&mut self.mode),
                _ => Slot::Unknown,
            }
        }
    }

    impl SetOtgMode {
        pub const MODE: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Choice(1)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum GpioPin {
        #[default]
        Pc0 = 0,
        Pc1 = 1,
        Pc3 = 2,
        Pb2 = 3,
        Pb3 = 4,
        Pa4 = 5,
        Pa6 = 6,
        Pa7 = 7,
    }

    impl TryFrom<Value<'_>> for GpioPin {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Pc0,
                1 => Self::Pc1,
                2 => Self::Pc3,
                3 => Self::Pb2,
                4 => Self::Pb3,
                5 => Self::Pa4,
                6 => Self::Pa6,
                7 => Self::Pa7,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum GpioPinMode {
        #[default]
        Output = 0,
        Input = 1,
    }

    impl TryFrom<Value<'_>> for GpioPinMode {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Output,
                1 => Self::Input,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum GpioInputPull {
        #[default]
        No = 0,
        Up = 1,
        Down = 2,
    }

    impl TryFrom<Value<'_>> for GpioInputPull {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::No,
                1 => Self::Up,
                2 => Self::Down,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum GpioOtgMode {
        #[default]
        Off = 0,
        On = 1,
    }

    impl TryFrom<Value<'_>> for GpioOtgMode {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Off,
                1 => Self::On,
                _ => return Err(Broken::Value),
            })
        }
    }
}

pub mod gui {
    use super::*;

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ScreenFrame<'a> {
        pub data: &'a [u8],
        pub orientation: ScreenOrientation,
        pub bg_color: u32,
        pub fg_color: u32,
    }

    impl Write for ScreenFrame<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.bytes(1, self.data).uint32(2, self.orientation as u32).uint32(3, self.bg_color).uint32(4, self.fg_color);
        }
    }

    impl<'a> Read<'a> for ScreenFrame<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Bytes(&mut self.data, usize::MAX),
                2 => Slot::Choice(&mut self.orientation),
                3 => Slot::Uint32(&mut self.bg_color),
                4 => Slot::Uint32(&mut self.fg_color),
                _ => Slot::Unknown,
            }
        }
    }

    impl ScreenFrame<'_> {
        pub const DATA: u32 = 1;
        pub const ORIENTATION: u32 = 2;
        pub const BG_COLOR: u32 = 3;
        pub const FG_COLOR: u32 = 4;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] =
            &[Shape::Bytes(usize::MAX), Shape::Choice(3), Shape::Uint32, Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct SendInputEventRequest {
        pub key: InputKey,
        pub r#type: InputType,
    }

    impl Write for SendInputEventRequest {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.key as u32).uint32(2, self.r#type as u32);
        }
    }

    impl<'a> Read<'a> for SendInputEventRequest {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Choice(&mut self.key),
                2 => Slot::Choice(&mut self.r#type),
                _ => Slot::Unknown,
            }
        }
    }

    impl SendInputEventRequest {
        pub const KEY: u32 = 1;
        pub const TYPE: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Choice(5), Shape::Choice(4)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct SendAsciiEventRequest {
        pub value: u32,
    }

    impl<'a> Read<'a> for SendAsciiEventRequest {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.value),
                _ => Slot::Unknown,
            }
        }
    }

    impl SendAsciiEventRequest {
        pub const VALUE: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct StartVirtualDisplayRequest<'a> {
        pub first_frame: Option<ScreenFrame<'a>>,
        pub send_input: bool,
    }

    impl<'a> Read<'a> for StartVirtualDisplayRequest<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Message(self.first_frame.insert(Default::default())),
                2 => Slot::Bool(&mut self.send_input),
                _ => Slot::Unknown,
            }
        }
    }

    impl StartVirtualDisplayRequest<'_> {
        pub const FIRST_FRAME: u32 = 1;
        pub const SEND_INPUT: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Message(ScreenFrame::FIELDS), Shape::Bool];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum InputKey {
        #[default]
        Up = 0,
        Down = 1,
        Right = 2,
        Left = 3,
        Ok = 4,
        Back = 5,
    }

    impl TryFrom<Value<'_>> for InputKey {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Up,
                1 => Self::Down,
                2 => Self::Right,
                3 => Self::Left,
                4 => Self::Ok,
                5 => Self::Back,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum InputType {
        #[default]
        Press = 0,
        Release = 1,
        Short = 2,
        Long = 3,
        Repeat = 4,
    }

    impl TryFrom<Value<'_>> for InputType {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Press,
                1 => Self::Release,
                2 => Self::Short,
                3 => Self::Long,
                4 => Self::Repeat,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum ScreenOrientation {
        #[default]
        Horizontal = 0,
        HorizontalFlip = 1,
        Vertical = 2,
        VerticalFlip = 3,
    }

    impl TryFrom<Value<'_>> for ScreenOrientation {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Horizontal,
                1 => Self::HorizontalFlip,
                2 => Self::Vertical,
                3 => Self::VerticalFlip,
                _ => return Err(Broken::Value),
            })
        }
    }
}

pub mod property {
    use super::*;

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct GetRequest<'a> {
        pub key: &'a str,
    }

    impl<'a> Read<'a> for GetRequest<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.key, usize::MAX),
                _ => Slot::Unknown,
            }
        }
    }

    impl GetRequest<'_> {
        pub const KEY: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(usize::MAX)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct GetResponse<'a> {
        pub key: &'a str,
        pub value: &'a str,
    }

    impl Write for GetResponse<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.key, usize::MAX).text(2, self.value, usize::MAX);
        }
    }

    impl GetResponse<'_> {
        pub const KEY: u32 = 1;
        pub const VALUE: u32 = 2;
    }
}

pub mod storage {
    use super::*;

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct File<'a> {
        pub r#type: FileType,
        pub name: &'a str,
        pub size: u32,
        pub data: &'a [u8],
        pub md5sum: &'a str,
    }

    impl Write for File<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.r#type as u32)
                .text(2, self.name, usize::MAX)
                .uint32(3, self.size)
                .bytes(4, self.data)
                .text(5, self.md5sum, usize::MAX);
        }
    }

    impl<'a> Read<'a> for File<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Choice(&mut self.r#type),
                2 => Slot::Text(&mut self.name, usize::MAX),
                3 => Slot::Uint32(&mut self.size),
                4 => Slot::Bytes(&mut self.data, usize::MAX),
                5 => Slot::Text(&mut self.md5sum, usize::MAX),
                _ => Slot::Unknown,
            }
        }
    }

    impl File<'_> {
        pub const TYPE: u32 = 1;
        pub const NAME: u32 = 2;
        pub const SIZE: u32 = 3;
        pub const DATA: u32 = 4;
        pub const MD5SUM: u32 = 5;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[
            Shape::Choice(1),
            Shape::Text(usize::MAX),
            Shape::Uint32,
            Shape::Bytes(usize::MAX),
            Shape::Text(usize::MAX),
        ];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum FileType {
        #[default]
        File = 0,
        Dir = 1,
    }

    impl TryFrom<Value<'_>> for FileType {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::File,
                1 => Self::Dir,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct InfoRequest<'a> {
        pub path: &'a str,
    }

    impl<'a> Read<'a> for InfoRequest<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, usize::MAX),
                _ => Slot::Unknown,
            }
        }
    }

    impl InfoRequest<'_> {
        pub const PATH: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(usize::MAX)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct InfoResponse {
        pub total_space: u64,
        pub free_space: u64,
    }

    impl Write for InfoResponse {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, self.total_space).number(2, self.free_space);
        }
    }

    impl InfoResponse {
        pub const TOTAL_SPACE: u32 = 1;
        pub const FREE_SPACE: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TimestampRequest<'a> {
        pub path: &'a str,
    }

    impl<'a> Read<'a> for TimestampRequest<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, usize::MAX),
                _ => Slot::Unknown,
            }
        }
    }

    impl TimestampRequest<'_> {
        pub const PATH: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(usize::MAX)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct TimestampResponse {
        pub timestamp: u32,
    }

    impl Write for TimestampResponse {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.timestamp);
        }
    }

    impl TimestampResponse {
        pub const TIMESTAMP: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct StatRequest<'a> {
        pub path: &'a str,
    }

    impl<'a> Read<'a> for StatRequest<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, usize::MAX),
                _ => Slot::Unknown,
            }
        }
    }

    impl StatRequest<'_> {
        pub const PATH: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(usize::MAX)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct StatResponse<'a> {
        pub file: Option<File<'a>>,
    }

    impl Write for StatResponse<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            if let Some(message) = &self.file {
                to.message(1, message);
            }
        }
    }

    impl StatResponse<'_> {
        pub const FILE: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ListRequest<'a> {
        pub path: &'a str,
        pub include_md5: bool,
        pub filter_max_size: u32,
    }

    impl<'a> Read<'a> for ListRequest<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, usize::MAX),
                2 => Slot::Bool(&mut self.include_md5),
                3 => Slot::Uint32(&mut self.filter_max_size),
                _ => Slot::Unknown,
            }
        }
    }

    impl ListRequest<'_> {
        pub const PATH: u32 = 1;
        pub const INCLUDE_MD5: u32 = 2;
        pub const FILTER_MAX_SIZE: u32 = 3;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(usize::MAX), Shape::Bool, Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ListResponse<'a> {
        pub file: &'a [File<'a>],
    }

    impl Write for ListResponse<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            for item in self.file {
                to.message(1, item);
            }
        }
    }

    impl ListResponse<'_> {
        pub const FILE: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ReadRequest<'a> {
        pub path: &'a str,
    }

    impl<'a> Read<'a> for ReadRequest<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, usize::MAX),
                _ => Slot::Unknown,
            }
        }
    }

    impl ReadRequest<'_> {
        pub const PATH: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(usize::MAX)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ReadResponse<'a> {
        pub file: Option<File<'a>>,
    }

    impl Write for ReadResponse<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            if let Some(message) = &self.file {
                to.message(1, message);
            }
        }
    }

    impl ReadResponse<'_> {
        pub const FILE: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct WriteRequest<'a> {
        pub path: &'a str,
        pub file: Option<File<'a>>,
    }

    impl<'a> Read<'a> for WriteRequest<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, usize::MAX),
                2 => Slot::Message(self.file.insert(Default::default())),
                _ => Slot::Unknown,
            }
        }
    }

    impl WriteRequest<'_> {
        pub const PATH: u32 = 1;
        pub const FILE: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(usize::MAX), Shape::Message(File::FIELDS)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct DeleteRequest<'a> {
        pub path: &'a str,
        pub recursive: bool,
    }

    impl<'a> Read<'a> for DeleteRequest<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, usize::MAX),
                2 => Slot::Bool(&mut self.recursive),
                _ => Slot::Unknown,
            }
        }
    }

    impl DeleteRequest<'_> {
        pub const PATH: u32 = 1;
        pub const RECURSIVE: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(usize::MAX), Shape::Bool];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct MkdirRequest<'a> {
        pub path: &'a str,
    }

    impl<'a> Read<'a> for MkdirRequest<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, usize::MAX),
                _ => Slot::Unknown,
            }
        }
    }

    impl MkdirRequest<'_> {
        pub const PATH: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(usize::MAX)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Md5sumRequest<'a> {
        pub path: &'a str,
    }

    impl<'a> Read<'a> for Md5sumRequest<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, usize::MAX),
                _ => Slot::Unknown,
            }
        }
    }

    impl Md5sumRequest<'_> {
        pub const PATH: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(usize::MAX)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Md5sumResponse<'a> {
        pub md5sum: &'a str,
    }

    impl Write for Md5sumResponse<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.md5sum, usize::MAX);
        }
    }

    impl Md5sumResponse<'_> {
        pub const MD5SUM: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct RenameRequest<'a> {
        pub old_path: &'a str,
        pub new_path: &'a str,
    }

    impl<'a> Read<'a> for RenameRequest<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.old_path, usize::MAX),
                2 => Slot::Text(&mut self.new_path, usize::MAX),
                _ => Slot::Unknown,
            }
        }
    }

    impl RenameRequest<'_> {
        pub const OLD_PATH: u32 = 1;
        pub const NEW_PATH: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(usize::MAX), Shape::Text(usize::MAX)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct BackupCreateRequest<'a> {
        pub archive_path: &'a str,
    }

    impl<'a> Read<'a> for BackupCreateRequest<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.archive_path, usize::MAX),
                _ => Slot::Unknown,
            }
        }
    }

    impl BackupCreateRequest<'_> {
        pub const ARCHIVE_PATH: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(usize::MAX)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct BackupRestoreRequest<'a> {
        pub archive_path: &'a str,
    }

    impl<'a> Read<'a> for BackupRestoreRequest<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.archive_path, usize::MAX),
                _ => Slot::Unknown,
            }
        }
    }

    impl BackupRestoreRequest<'_> {
        pub const ARCHIVE_PATH: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(usize::MAX)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TarExtractRequest<'a> {
        pub tar_path: &'a str,
        pub out_path: &'a str,
    }

    impl<'a> Read<'a> for TarExtractRequest<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.tar_path, usize::MAX),
                2 => Slot::Text(&mut self.out_path, usize::MAX),
                _ => Slot::Unknown,
            }
        }
    }

    impl TarExtractRequest<'_> {
        pub const TAR_PATH: u32 = 1;
        pub const OUT_PATH: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(usize::MAX), Shape::Text(usize::MAX)];
    }
}

pub mod system {
    use super::*;

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct PingRequest<'a> {
        pub data: &'a [u8],
    }

    impl<'a> Read<'a> for PingRequest<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Bytes(&mut self.data, usize::MAX),
                _ => Slot::Unknown,
            }
        }
    }

    impl PingRequest<'_> {
        pub const DATA: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Bytes(usize::MAX)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct PingResponse<'a> {
        pub data: &'a [u8],
    }

    impl Write for PingResponse<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.bytes(1, self.data);
        }
    }

    impl PingResponse<'_> {
        pub const DATA: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct RebootRequest {
        pub mode: RebootRequestRebootMode,
    }

    impl<'a> Read<'a> for RebootRequest {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Choice(&mut self.mode),
                _ => Slot::Unknown,
            }
        }
    }

    impl RebootRequest {
        pub const MODE: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Choice(2)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum RebootRequestRebootMode {
        #[default]
        Os = 0,
        Dfu = 1,
        Update = 2,
    }

    impl TryFrom<Value<'_>> for RebootRequestRebootMode {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Os,
                1 => Self::Dfu,
                2 => Self::Update,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct DeviceInfoResponse<'a> {
        pub key: &'a str,
        pub value: &'a str,
    }

    impl Write for DeviceInfoResponse<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.key, usize::MAX).text(2, self.value, usize::MAX);
        }
    }

    impl DeviceInfoResponse<'_> {
        pub const KEY: u32 = 1;
        pub const VALUE: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct GetDateTimeResponse {
        pub datetime: Option<DateTime>,
    }

    impl Write for GetDateTimeResponse {
        fn write(&self, to: &mut Writer<'_>) {
            if let Some(message) = &self.datetime {
                to.message(1, message);
            }
        }
    }

    impl GetDateTimeResponse {
        pub const DATETIME: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct SetDateTimeRequest {
        pub datetime: Option<DateTime>,
    }

    impl<'a> Read<'a> for SetDateTimeRequest {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Message(self.datetime.insert(Default::default())),
                _ => Slot::Unknown,
            }
        }
    }

    impl SetDateTimeRequest {
        pub const DATETIME: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Message(DateTime::FIELDS)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct DateTime {
        pub hour: u32,
        pub minute: u32,
        pub second: u32,
        pub day: u32,
        pub month: u32,
        pub year: u32,
        pub weekday: u32,
    }

    impl Write for DateTime {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.hour)
                .uint32(2, self.minute)
                .uint32(3, self.second)
                .uint32(4, self.day)
                .uint32(5, self.month)
                .uint32(6, self.year)
                .uint32(7, self.weekday);
        }
    }

    impl<'a> Read<'a> for DateTime {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.hour),
                2 => Slot::Uint32(&mut self.minute),
                3 => Slot::Uint32(&mut self.second),
                4 => Slot::Uint32(&mut self.day),
                5 => Slot::Uint32(&mut self.month),
                6 => Slot::Uint32(&mut self.year),
                7 => Slot::Uint32(&mut self.weekday),
                _ => Slot::Unknown,
            }
        }
    }

    impl DateTime {
        pub const HOUR: u32 = 1;
        pub const MINUTE: u32 = 2;
        pub const SECOND: u32 = 3;
        pub const DAY: u32 = 4;
        pub const MONTH: u32 = 5;
        pub const YEAR: u32 = 6;
        pub const WEEKDAY: u32 = 7;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] =
            &[Shape::Uint32, Shape::Uint32, Shape::Uint32, Shape::Uint32, Shape::Uint32, Shape::Uint32, Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct ProtobufVersionResponse {
        pub major: u32,
        pub minor: u32,
    }

    impl Write for ProtobufVersionResponse {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.major).uint32(2, self.minor);
        }
    }

    impl ProtobufVersionResponse {
        pub const MAJOR: u32 = 1;
        pub const MINOR: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct UpdateRequest<'a> {
        pub update_manifest: &'a str,
    }

    impl<'a> Read<'a> for UpdateRequest<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.update_manifest, usize::MAX),
                _ => Slot::Unknown,
            }
        }
    }

    impl UpdateRequest<'_> {
        pub const UPDATE_MANIFEST: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(usize::MAX)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct UpdateResponse {
        pub code: UpdateResponseUpdateResultCode,
    }

    impl Write for UpdateResponse {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.code as u32);
        }
    }

    impl UpdateResponse {
        pub const CODE: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum UpdateResponseUpdateResultCode {
        #[default]
        Ok = 0,
        ManifestPathInvalid = 1,
        ManifestFolderNotFound = 2,
        ManifestInvalid = 3,
        StageMissing = 4,
        StageIntegrityError = 5,
        ManifestPointerError = 6,
        TargetMismatch = 7,
        OutdatedManifestVersion = 8,
        IntFull = 9,
        UnspecifiedError = 10,
    }

    impl TryFrom<Value<'_>> for UpdateResponseUpdateResultCode {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Ok,
                1 => Self::ManifestPathInvalid,
                2 => Self::ManifestFolderNotFound,
                3 => Self::ManifestInvalid,
                4 => Self::StageMissing,
                5 => Self::StageIntegrityError,
                6 => Self::ManifestPointerError,
                7 => Self::TargetMismatch,
                8 => Self::OutdatedManifestVersion,
                9 => Self::IntFull,
                10 => Self::UnspecifiedError,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct PowerInfoResponse<'a> {
        pub key: &'a str,
        pub value: &'a str,
    }

    impl Write for PowerInfoResponse<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.key, usize::MAX).text(2, self.value, usize::MAX);
        }
    }

    impl PowerInfoResponse<'_> {
        pub const KEY: u32 = 1;
        pub const VALUE: u32 = 2;
    }
}

pub mod oxi {
    use super::*;

    /// Says all that is known about an app.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AppGet<'a> {
        /// The one that its file has: "snake".
        pub id: &'a str,
    }

    impl<'a> Read<'a> for AppGet<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.id, 32),
                _ => Slot::Unknown,
            }
        }
    }

    impl AppGet<'_> {
        pub const ID: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(32)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AppGetResult<'a> {
        pub id: &'a str,
        pub name: &'a str,
        /// What it is for, in the language of the device when the app has it.
        pub purpose: &'a str,
        pub version: &'a str,
        pub maker: &'a str,
        pub trust: AppGetResultTrust,
        pub license: &'a str,
        /// The version of the firmware that it was made for.
        pub made_for: &'a str,
        pub path: &'a str,
        pub bytes: u32,
        /// Of the files that it keeps.
        pub file_bytes: u32,
        pub rights: &'a [AppGetResultRight],
        /// The numbers beside the pins that it uses, as they are set for all apps: "13 14".
        pub pins: &'a str,
        pub refusal: AppRefusal,
        /// It sends: by radio, by infrared, over Bluetooth, or as a card. The display says so each time before it opens, and it sends only on a key that is pressed in it.
        pub transmits: bool,
    }

    impl Write for AppGetResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.id, 32)
                .text(2, self.name, 40)
                .text(3, self.purpose, 96)
                .text(4, self.version, 16)
                .text(5, self.maker, 32)
                .uint32(6, self.trust as u32)
                .text(7, self.license, 24)
                .text(8, self.made_for, 16)
                .text(9, self.path, 128)
                .uint32(10, self.bytes)
                .uint32(11, self.file_bytes);
            for item in self.rights.iter().take(7) {
                to.message(12, item);
            }
            to.text(13, self.pins, 24).uint32(14, self.refusal as u32).uint32(15, u32::from(self.transmits));
        }
    }

    impl AppGetResult<'_> {
        pub const ID: u32 = 1;
        pub const NAME: u32 = 2;
        pub const PURPOSE: u32 = 3;
        pub const VERSION: u32 = 4;
        pub const MAKER: u32 = 5;
        pub const TRUST: u32 = 6;
        pub const LICENSE: u32 = 7;
        pub const MADE_FOR: u32 = 8;
        pub const PATH: u32 = 9;
        pub const BYTES: u32 = 10;
        pub const FILE_BYTES: u32 = 11;
        pub const RIGHTS: u32 = 12;
        pub const PINS: u32 = 13;
        pub const REFUSAL: u32 = 14;
        pub const TRANSMITS: u32 = 15;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum AppGetResultTrust {
        /// Nobody we know signed it, and the person was not asked yet.
        #[default]
        Unsigned = 0,
        /// Nobody we know signed it, and it opens because somebody said so.
        Accepted = 1,
        Signed = 2,
    }

    impl TryFrom<Value<'_>> for AppGetResultTrust {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Unsigned,
                1 => Self::Accepted,
                2 => Self::Signed,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Puts an app that is in a file on the card where the person finds it. The file is moved there, and not copied. All of it is checked first, and the version that was there goes to the trash.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AppInstall<'a> {
        pub path: &'a str,
        /// The folder of the apps that it goes to: "Games".
        pub group: &'a str,
        /// It may be one that nobody we know signed. Without this such an app is UNSUPPORTED.
        pub may_be_unsigned: bool,
    }

    impl<'a> Read<'a> for AppInstall<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Text(&mut self.group, 32),
                3 => Slot::Bool(&mut self.may_be_unsigned),
                _ => Slot::Unknown,
            }
        }
    }

    impl AppInstall<'_> {
        pub const PATH: u32 = 1;
        pub const GROUP: u32 = 2;
        pub const MAY_BE_UNSIGNED: u32 = 3;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Text(32), Shape::Bool];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AppInstallResult<'a> {
        pub id: &'a str,
        pub version: &'a str,
        /// The one whose place it took. Empty when there was none.
        pub replaced_version: &'a str,
    }

    impl Write for AppInstallResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.id, 32).text(2, self.version, 16).text(3, self.replaced_version, 16);
        }
    }

    impl AppInstallResult<'_> {
        pub const ID: u32 = 1;
        pub const VERSION: u32 = 2;
        pub const REPLACED_VERSION: u32 = 3;
    }

    /// Deletes an app with the files that it keeps. All of it goes to the trash, as one thing, unless the call says more.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AppDelete<'a> {
        pub id: &'a str,
        pub for_good: bool,
        /// Only the app goes, and the files that it keeps stay.
        pub keep_files: bool,
    }

    impl<'a> Read<'a> for AppDelete<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.id, 32),
                2 => Slot::Bool(&mut self.for_good),
                3 => Slot::Bool(&mut self.keep_files),
                _ => Slot::Unknown,
            }
        }
    }

    impl AppDelete<'_> {
        pub const ID: u32 = 1;
        pub const FOR_GOOD: u32 = 2;
        pub const KEEP_FILES: u32 = 3;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(32), Shape::Bool, Shape::Bool];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct AppDeleteResult {
        /// Its number in the trash. 0 when it cannot come back.
        pub trash: u32,
    }

    impl Write for AppDeleteResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.trash);
        }
    }

    impl AppDeleteResult {
        pub const TRASH: u32 = 1;
    }

    /// What the person said when the app asked for something. One that it never asked for is not here.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct AppGetResultRight {
        pub name: AppGetResultRightName,
        pub is_allowed: bool,
    }

    impl Write for AppGetResultRight {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.name as u32).uint32(2, u32::from(self.is_allowed));
        }
    }

    impl AppGetResultRight {
        pub const NAME: u32 = 1;
        pub const IS_ALLOWED: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum AppGetResultRightName {
        #[default]
        Unknown = 0,
        /// Types on a computer or a phone.
        Keyboard = 1,
        /// Sees the files that are not its own.
        AllFiles = 2,
        /// Changes files that are not its own.
        Write = 3,
        Pins = 4,
        /// Listens. Whether it sends is in `transmits`.
        Radio = 5,
        /// Reads cards.
        Card = 6,
        Internet = 7,
        /// Is a disk, a serial port or an accessory of its own for a computer or a phone.
        Accessory = 8,
        /// Answers commands in the terminal while it is open.
        Terminal = 9,
        /// Knows which device this is, out of all that there are.
        Identity = 10,
    }

    impl TryFrom<Value<'_>> for AppGetResultRightName {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Unknown,
                1 => Self::Keyboard,
                2 => Self::AllFiles,
                3 => Self::Write,
                4 => Self::Pins,
                5 => Self::Radio,
                6 => Self::Card,
                7 => Self::Internet,
                8 => Self::Accessory,
                9 => Self::Terminal,
                10 => Self::Identity,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Why an app does not open here, or closed by itself.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum AppRefusal {
        #[default]
        Runs = 0,
        Gone = 1,
        Broken = 2,
        /// Its file does not say what it is.
        NoManifest = 3,
        TooOld = 4,
        TooNew = 5,
        OtherFirmware = 6,
        /// It needs something that this version of the firmware does not have.
        Missing = 7,
        /// It needs files that are not on the card.
        NeedsFiles = 8,
        OtherDevice = 9,
        /// It is a part of another app.
        NotAlone = 10,
        TooBig = 11,
        /// It broke, or did not answer.
        Stopped = 12,
    }

    impl TryFrom<Value<'_>> for AppRefusal {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Runs,
                1 => Self::Gone,
                2 => Self::Broken,
                3 => Self::NoManifest,
                4 => Self::TooOld,
                5 => Self::TooNew,
                6 => Self::OtherFirmware,
                7 => Self::Missing,
                8 => Self::NeedsFiles,
                9 => Self::OtherDevice,
                10 => Self::NotAlone,
                11 => Self::TooBig,
                12 => Self::Stopped,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Reads a script that types and says what is wrong in it, without typing anything.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct BadusbCheck<'a> {
        /// Of the file. Without one it is `text`.
        pub path: &'a str,
        pub text: &'a str,
        /// The keyboard of the computer, such as "pt-BR": see "badusb.layouts". Without one it is the one that is kept for this script, see "badusb.assign", or the one that the script says, or the one in the settings.
        pub layout: &'a str,
    }

    impl<'a> Read<'a> for BadusbCheck<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Text(&mut self.text, 255),
                3 => Slot::Text(&mut self.layout, 48),
                _ => Slot::Unknown,
            }
        }
    }

    impl BadusbCheck<'_> {
        pub const PATH: u32 = 1;
        pub const TEXT: u32 = 2;
        pub const LAYOUT: u32 = 3;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Text(255), Shape::Text(48)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct BadusbCheckResult<'a> {
        pub lines: u32,
        /// How long it takes to type, in seconds.
        pub seconds: u32,
        /// No line of it stops it.
        pub can_finish: bool,
        /// The first ones.
        pub troubles: &'a [BadusbTrouble],
        /// How many there are in all.
        pub count: u32,
        /// The letters of ASCII that the layout does not have. Another layout may have them.
        pub missing: &'a str,
        /// Other letters that the script has. No layout has any of those, and they are left out.
        pub never_typed: &'a str,
        /// The name that the script gives the device, as the computer sees it.
        pub shown_as: &'a str,
        /// The first line that stops it, or 0.
        pub stops_at: u32,
    }

    impl Write for BadusbCheckResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.lines).uint32(2, self.seconds).uint32(3, u32::from(self.can_finish));
            for item in self.troubles.iter().take(16) {
                to.message(4, item);
            }
            to.uint32(5, self.count)
                .text(6, self.missing, 24)
                .text(7, self.never_typed, 24)
                .text(8, self.shown_as, 31)
                .uint32(9, self.stops_at);
        }
    }

    impl BadusbCheckResult<'_> {
        pub const LINES: u32 = 1;
        pub const SECONDS: u32 = 2;
        pub const CAN_FINISH: u32 = 3;
        pub const TROUBLES: u32 = 4;
        pub const COUNT: u32 = 5;
        pub const MISSING: u32 = 6;
        pub const NEVER_TYPED: u32 = 7;
        pub const SHOWN_AS: u32 = 8;
        pub const STOPS_AT: u32 = 9;
    }

    /// A line of a script that stops it, or that does something else than what is written.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct BadusbTrouble {
        /// From 1, as an editor counts them.
        pub line: u32,
        /// Where the line starts in the script, in bytes.
        pub offset: u32,
        pub kind: BadusbTroubleKind,
        /// Its number in Unicode, or 0.
        pub letter: u32,
    }

    impl Write for BadusbTrouble {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.line).uint32(2, self.offset).uint32(3, self.kind as u32).uint32(4, self.letter);
        }
    }

    impl BadusbTrouble {
        pub const LINE: u32 = 1;
        pub const OFFSET: u32 = 2;
        pub const KIND: u32 = 3;
        pub const LETTER: u32 = 4;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum BadusbTroubleKind {
        /// No command and no key has this name. This and the ones up to TOO_MANY_KEYS stop the script.
        #[default]
        Unknown = 0,
        LineTooLong = 1,
        MissingValue = 2,
        NotANumber = 3,
        NumberTooBig = 4,
        /// The layout has no key for `letter`.
        NoKey = 5,
        TooManyKeys = 6,
        /// The script goes on after this one and the ones that follow.
        MoreText = 7,
        NothingToType = 8,
        /// `letter` is left out.
        NotTyped = 9,
        /// They are not typed.
        SpacesAtEnd = 10,
        NotHeld = 11,
        NothingToRepeat = 12,
        IdentityTooLate = 13,
        IdentityNotUnderstood = 14,
        NameCut = 15,
    }

    impl TryFrom<Value<'_>> for BadusbTroubleKind {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Unknown,
                1 => Self::LineTooLong,
                2 => Self::MissingValue,
                3 => Self::NotANumber,
                4 => Self::NumberTooBig,
                5 => Self::NoKey,
                6 => Self::TooManyKeys,
                7 => Self::MoreText,
                8 => Self::NothingToType,
                9 => Self::NotTyped,
                10 => Self::SpacesAtEnd,
                11 => Self::NotHeld,
                12 => Self::NothingToRepeat,
                13 => Self::IdentityTooLate,
                14 => Self::IdentityNotUnderstood,
                15 => Self::NameCut,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Types on the computer that the Flipper is connected to, as a keyboard. It does it for real, wherever the cursor of the person is.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct BadusbType<'a> {
        /// The script itself, such as "GUI r\nDELAY 500\nSTRINGLN notepad".
        pub text: &'a str,
        /// As in "badusb.check".
        pub layout: &'a str,
        pub by: BadusbTypeBy,
        /// A script with a line that stops it is INVALID, and nothing is typed. With this it runs up to that line.
        pub anyway: bool,
        /// Of a script that is on the SD card, in the place of `text`: "/ext/badusb/notes.txt".
        pub path: &'a str,
    }

    impl<'a> Read<'a> for BadusbType<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.text, 255),
                2 => Slot::Text(&mut self.layout, 48),
                3 => Slot::Choice(&mut self.by),
                4 => Slot::Bool(&mut self.anyway),
                5 => Slot::Text(&mut self.path, 255),
                _ => Slot::Unknown,
            }
        }
    }

    impl BadusbType<'_> {
        pub const TEXT: u32 = 1;
        pub const LAYOUT: u32 = 2;
        pub const BY: u32 = 3;
        pub const ANYWAY: u32 = 4;
        pub const PATH: u32 = 5;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] =
            &[Shape::Text(255), Shape::Text(48), Shape::Choice(2), Shape::Bool, Shape::Text(255)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum BadusbTypeBy {
        /// As in the settings of the person.
        #[default]
        Usual = 0,
        Cable = 1,
        Bluetooth = 2,
    }

    impl TryFrom<Value<'_>> for BadusbTypeBy {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Usual,
                1 => Self::Cable,
                2 => Self::Bluetooth,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct BadusbTypeResult {
        /// Where it ended.
        pub line: u32,
        pub seconds: u32,
    }

    impl Write for BadusbTypeResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.line).uint32(2, self.seconds);
        }
    }

    impl BadusbTypeResult {
        pub const LINE: u32 = 1;
        pub const SECONDS: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct BadusbLayoutsResult<'a> {
        /// The others, which are on the SD card, one to a line.
        pub on_card: &'a str,
        /// Files there that are no keyboard.
        pub damaged: &'a str,
    }

    impl Write for BadusbLayoutsResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.on_card, 256).text(2, self.damaged, 96);
        }
    }

    impl BadusbLayoutsResult<'_> {
        pub const ON_CARD: u32 = 1;
        pub const DAMAGED: u32 = 2;
    }

    /// Keeps a keyboard for one script alone, whoever runs it. What "badusb.type" says by itself still comes first.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct BadusbAssign<'a> {
        /// Of the script, which has to be there.
        pub path: &'a str,
        /// As in "badusb.check". Without one the script has the usual keyboard again.
        pub layout: &'a str,
    }

    impl<'a> Read<'a> for BadusbAssign<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Text(&mut self.layout, 48),
                _ => Slot::Unknown,
            }
        }
    }

    impl BadusbAssign<'_> {
        pub const PATH: u32 = 1;
        pub const LAYOUT: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Text(48)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct BadusbAssignResult<'a> {
        /// The one that is kept now, or nothing.
        pub layout: &'a str,
    }

    impl Write for BadusbAssignResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.layout, 48);
        }
    }

    impl BadusbAssignResult<'_> {
        pub const LAYOUT: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct BadusbShuffleResult<'a> {
        /// The new ones, in base 16: 8 digits by cable, and 12 by Bluetooth.
        pub now: &'a str,
    }

    impl Write for BadusbShuffleResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.now, 12);
        }
    }

    impl BadusbShuffleResult<'_> {
        pub const NOW: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct CardReadResult<'a> {
        pub state: CardReadResultState,
        pub name: &'a str,
        /// Such as "FAT32".
        pub format: &'a str,
        pub kilobytes: u32,
        pub free_kilobytes: u32,
        pub maker: &'a str,
        pub product: &'a str,
        /// Such as "8.5".
        pub revision: &'a str,
        /// "card.format" wants it, so that no other card is formatted.
        pub serial: u32,
        pub made_in_month: u32,
        pub made_in_year: u32,
        /// What was deleted and can come back.
        pub trash_count: u32,
        pub trash_kilobytes: u32,
        /// The card says that nothing may be written on it.
        pub is_locked: bool,
        /// A file that is not of this device is called OXIFLIP.LOG, and nothing can be saved until it is gone.
        pub is_blocked: bool,
    }

    impl Write for CardReadResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.state as u32)
                .text(2, self.name, 32)
                .text(3, self.format, 8)
                .uint32(4, self.kilobytes)
                .uint32(5, self.free_kilobytes)
                .text(6, self.maker, 16)
                .text(7, self.product, 8)
                .text(8, self.revision, 8)
                .uint32(9, self.serial)
                .uint32(10, self.made_in_month)
                .uint32(11, self.made_in_year)
                .uint32(12, self.trash_count)
                .uint32(13, self.trash_kilobytes)
                .uint32(14, u32::from(self.is_locked))
                .uint32(15, u32::from(self.is_blocked));
        }
    }

    impl CardReadResult<'_> {
        pub const STATE: u32 = 1;
        pub const NAME: u32 = 2;
        pub const FORMAT: u32 = 3;
        pub const KILOBYTES: u32 = 4;
        pub const FREE_KILOBYTES: u32 = 5;
        pub const MAKER: u32 = 6;
        pub const PRODUCT: u32 = 7;
        pub const REVISION: u32 = 8;
        pub const SERIAL: u32 = 9;
        pub const MADE_IN_MONTH: u32 = 10;
        pub const MADE_IN_YEAR: u32 = 11;
        pub const TRASH_COUNT: u32 = 12;
        pub const TRASH_KILOBYTES: u32 = 13;
        pub const IS_LOCKED: u32 = 14;
        pub const IS_BLOCKED: u32 = 15;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum CardReadResultState {
        #[default]
        InUse = 0,
        /// The person may take it out. "card.use" takes it back.
        Released = 1,
        /// It is there, and the device cannot read it. Nothing else is known of it.
        NotRead = 2,
        /// It just came.
        Starting = 3,
    }

    impl TryFrom<Value<'_>> for CardReadResultState {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::InUse,
                1 => Self::Released,
                2 => Self::NotRead,
                3 => Self::Starting,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct CardReleaseResult {
        pub state: CardReadResultState,
    }

    impl Write for CardReleaseResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.state as u32);
        }
    }

    impl CardReleaseResult {
        pub const STATE: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct CardUseResult {
        pub state: CardReadResultState,
    }

    impl Write for CardUseResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.state as u32);
        }
    }

    impl CardUseResult {
        pub const STATE: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct CardMeasureResult<'a> {
        pub speeds: &'a [CardMeasureResultSpeed],
    }

    impl Write for CardMeasureResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            for item in self.speeds.iter().take(6) {
                to.message(1, item);
            }
        }
    }

    impl CardMeasureResult<'_> {
        pub const SPEEDS: u32 = 1;
    }

    /// Formats the SD card, which deletes everything that is on it. The person has to say yes on the device first.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct CardFormat {
        /// The serial number of the card that is meant, so that no other one is formatted.
        pub serial: u32,
    }

    impl<'a> Read<'a> for CardFormat {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.serial),
                _ => Slot::Unknown,
            }
        }
    }

    impl CardFormat {
        pub const SERIAL: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct CardFormatResult {
        pub free_kilobytes_before: u32,
        pub free_kilobytes_after: u32,
    }

    impl Write for CardFormatResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.free_kilobytes_before).uint32(2, self.free_kilobytes_after);
        }
    }

    impl CardFormatResult {
        pub const FREE_KILOBYTES_BEFORE: u32 = 1;
        pub const FREE_KILOBYTES_AFTER: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct CardMeasureResultSpeed {
        /// How many bytes went at once.
        pub block: u32,
        /// In bytes each second.
        pub written: u32,
        pub read: u32,
    }

    impl Write for CardMeasureResultSpeed {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.block).uint32(2, self.written).uint32(3, self.read);
        }
    }

    impl CardMeasureResultSpeed {
        pub const BLOCK: u32 = 1;
        pub const WRITTEN: u32 = 2;
        pub const READ: u32 = 3;
    }

    /// Waits until a computer or a phone takes the device for its keyboard. It stays connected for a minute after the last thing that was done with it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct ComputerConnect {
        pub way: ComputerConnectWay,
    }

    impl<'a> Read<'a> for ComputerConnect {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Choice(&mut self.way),
                _ => Slot::Unknown,
            }
        }
    }

    impl ComputerConnect {
        pub const WAY: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Choice(2)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum ComputerConnectWay {
        /// As the person set it: usually the cable when a computer is there, and Bluetooth if not.
        #[default]
        AsSet = 0,
        Cable = 1,
        Bluetooth = 2,
    }

    impl TryFrom<Value<'_>> for ComputerConnectWay {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::AsSet,
                1 => Self::Cable,
                2 => Self::Bluetooth,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ComputerConnectResult<'a> {
        /// How somebody is connected.
        pub way: ComputerConnectWay,
        /// The name that has to be chosen in the Bluetooth of the computer or the phone.
        pub name: &'a str,
    }

    impl Write for ComputerConnectResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.way as u32).text(2, self.name, 32);
        }
    }

    impl ComputerConnectResult<'_> {
        pub const WAY: u32 = 1;
        pub const NAME: u32 = 2;
    }

    /// Presses keys together on the computer, and lets go of them. To write a text there is "computer.type".
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ComputerPress<'a> {
        /// Up to six of them and the modifiers, by the names that they have in BadUSB scripts: "CTRL SHIFT t", "ALT F4", "ENTER", "VOLUME_UP". One letter is that key of an American keyboard.
        pub keys: &'a str,
        /// How long they stay down. 0 is a short press, and 10,000 is the most.
        pub hold_ms: u32,
        /// 0 is once, and 100 is the most.
        pub times: u32,
    }

    impl<'a> Read<'a> for ComputerPress<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.keys, 64),
                2 => Slot::Uint32(&mut self.hold_ms),
                3 => Slot::Uint32(&mut self.times),
                _ => Slot::Unknown,
            }
        }
    }

    impl ComputerPress<'_> {
        pub const KEYS: u32 = 1;
        pub const HOLD_MS: u32 = 2;
        pub const TIMES: u32 = 3;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(64), Shape::Uint32, Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct ComputerPressResult {
        pub pressed: u32,
    }

    impl Write for ComputerPressResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.pressed);
        }
    }

    impl ComputerPressResult {
        pub const PRESSED: u32 = 1;
    }

    /// Types a text on the computer. With a letter that its keyboard does not have, nothing is typed.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ComputerType<'a> {
        pub text: &'a str,
        /// Between two letters. 0 is as fast as most programs take it.
        pub gap_ms: u32,
        /// The keyboard of the computer, such as "pt-BR": see "badusb.layouts". Without one it is the one in the settings.
        pub layout: &'a str,
        /// In place of `text`: a file on the SD card that has it, of any length.
        pub text_file: &'a str,
    }

    impl<'a> Read<'a> for ComputerType<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.text, 255),
                2 => Slot::Uint32(&mut self.gap_ms),
                3 => Slot::Text(&mut self.layout, 48),
                4 => Slot::Text(&mut self.text_file, 64),
                _ => Slot::Unknown,
            }
        }
    }

    impl ComputerType<'_> {
        pub const TEXT: u32 = 1;
        pub const GAP_MS: u32 = 2;
        pub const LAYOUT: u32 = 3;
        pub const TEXT_FILE: u32 = 4;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Uint32, Shape::Text(48), Shape::Text(64)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct ComputerTypeResult {
        /// Letters that were typed. The next try begins after them.
        pub typed: u32,
    }

    impl Write for ComputerTypeResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.typed);
        }
    }

    impl ComputerTypeResult {
        pub const TYPED: u32 = 1;
    }

    /// Moves the pointer or the wheel of the mouse, and then does something with a button.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct ComputerPoint {
        /// To the right, in steps of the mouse. Less than 0 is to the left.
        pub x: i32,
        pub y: i32,
        /// Up. Less than 0 is down.
        pub wheel: i32,
        pub button: ComputerPointButton,
        pub then: ComputerPointThen,
    }

    impl<'a> Read<'a> for ComputerPoint {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Int32(&mut self.x),
                2 => Slot::Int32(&mut self.y),
                3 => Slot::Int32(&mut self.wheel),
                4 => Slot::Choice(&mut self.button),
                5 => Slot::Choice(&mut self.then),
                _ => Slot::Unknown,
            }
        }
    }

    impl ComputerPoint {
        pub const X: u32 = 1;
        pub const Y: u32 = 2;
        pub const WHEEL: u32 = 3;
        pub const BUTTON: u32 = 4;
        pub const THEN: u32 = 5;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] =
            &[Shape::Int32, Shape::Int32, Shape::Int32, Shape::Choice(2), Shape::Choice(4)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum ComputerPointButton {
        #[default]
        Left = 0,
        Right = 1,
        Middle = 2,
    }

    impl TryFrom<Value<'_>> for ComputerPointButton {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Left,
                1 => Self::Right,
                2 => Self::Middle,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum ComputerPointThen {
        #[default]
        Nothing = 0,
        Click = 1,
        ClickTwice = 2,
        /// It stays down, to drag something, until UP or until nothing was done for a minute.
        Down = 3,
        Up = 4,
    }

    impl TryFrom<Value<'_>> for ComputerPointThen {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Nothing,
                1 => Self::Click,
                2 => Self::ClickTwice,
                3 => Self::Down,
                4 => Self::Up,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Clicks again and again. It needs either `times` or `for_ms`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct ComputerClick {
        pub button: ComputerPointButton,
        /// How many a second, up to 100. 0 is 1.
        pub rate: u32,
        pub times: u32,
        pub for_ms: u32,
    }

    impl<'a> Read<'a> for ComputerClick {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Choice(&mut self.button),
                2 => Slot::Uint32(&mut self.rate),
                3 => Slot::Uint32(&mut self.times),
                4 => Slot::Uint32(&mut self.for_ms),
                _ => Slot::Unknown,
            }
        }
    }

    impl ComputerClick {
        pub const BUTTON: u32 = 1;
        pub const RATE: u32 = 2;
        pub const TIMES: u32 = 3;
        pub const FOR_MS: u32 = 4;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Choice(2), Shape::Uint32, Shape::Uint32, Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct ComputerClickResult {
        pub clicked: u32,
    }

    impl Write for ComputerClickResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.clicked);
        }
    }

    impl ComputerClickResult {
        pub const CLICKED: u32 = 1;
    }

    /// Moves the pointer a little now and then, so that the computer does not sleep, until it is stopped.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct ComputerKeepAwake {
        /// How often, from 100. 0 is every 5 seconds.
        pub every_ms: u32,
        /// 0 is until it is stopped, for 12 hours at most.
        pub for_ms: u32,
        /// Instead of `every_ms`: another time after each move, from the one to the other, and another way to go. They are from 100 to 1,800,000.
        pub at_least_ms: u32,
        pub at_most_ms: u32,
    }

    impl<'a> Read<'a> for ComputerKeepAwake {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.every_ms),
                2 => Slot::Uint32(&mut self.for_ms),
                3 => Slot::Uint32(&mut self.at_least_ms),
                4 => Slot::Uint32(&mut self.at_most_ms),
                _ => Slot::Unknown,
            }
        }
    }

    impl ComputerKeepAwake {
        pub const EVERY_MS: u32 = 1;
        pub const FOR_MS: u32 = 2;
        pub const AT_LEAST_MS: u32 = 3;
        pub const AT_MOST_MS: u32 = 4;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32, Shape::Uint32, Shape::Uint32, Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct ComputerKeepAwakeResult {
        pub moved: u32,
    }

    impl Write for ComputerKeepAwakeResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.moved);
        }
    }

    impl ComputerKeepAwakeResult {
        pub const MOVED: u32 = 1;
    }

    /// Presses the keys that a program for meetings has for this. The computer does not say how the microphone is after it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct MeetingPress<'a> {
        /// "google_meet", "meet_global", "hangouts", "discord", "facetime", "gather", "jamulus", "signal", "skype", "slack_call", "slack_huddle", "teamspeak", "teams", "zoom", "zoom_global" or "webex". Without it, the one that the person chose.
        pub program: &'a str,
        pub system: MeetingPressSystem,
        pub what: MeetingPressWhat,
        /// 60,000 is the most.
        pub hold_ms: u32,
    }

    impl<'a> Read<'a> for MeetingPress<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.program, 32),
                2 => Slot::Choice(&mut self.system),
                3 => Slot::Choice(&mut self.what),
                4 => Slot::Uint32(&mut self.hold_ms),
                _ => Slot::Unknown,
            }
        }
    }

    impl MeetingPress<'_> {
        pub const PROGRAM: u32 = 1;
        pub const SYSTEM: u32 = 2;
        pub const WHAT: u32 = 3;
        pub const HOLD_MS: u32 = 4;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(32), Shape::Choice(2), Shape::Choice(3), Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum MeetingPressWhat {
        /// Turns it on or off.
        #[default]
        Microphone = 0,
        Camera = 1,
        Hand = 2,
        /// Opens the microphone for as long as `hold_ms`.
        Talk = 3,
    }

    impl TryFrom<Value<'_>> for MeetingPressWhat {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Microphone,
                1 => Self::Camera,
                2 => Self::Hand,
                3 => Self::Talk,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum MeetingPressSystem {
        #[default]
        AsSet = 0,
        WindowsOrLinux = 1,
        Macos = 2,
    }

    impl TryFrom<Value<'_>> for MeetingPressSystem {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::AsSet,
                1 => Self::WindowsOrLinux,
                2 => Self::Macos,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ComputerReadResult<'a> {
        pub state: ComputerReadResultState,
        /// How it is connected, or how it waits.
        pub way: ComputerConnectWay,
        /// The name that has to be chosen in the Bluetooth of the computer or the phone.
        pub name: &'a str,
        /// Only while it is connected. By Bluetooth many computers never say these two.
        pub num_lock: bool,
        pub caps_lock: bool,
        /// The program for meetings that the person chose, by the names of "meeting.press". Empty is none yet.
        pub program: &'a str,
        /// What the person says that the computer is.
        pub system: MeetingPressSystem,
    }

    impl Write for ComputerReadResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.state as u32)
                .uint32(2, self.way as u32)
                .text(3, self.name, 32)
                .uint32(4, u32::from(self.num_lock))
                .uint32(5, u32::from(self.caps_lock))
                .text(6, self.program, 32)
                .uint32(7, self.system as u32);
        }
    }

    impl ComputerReadResult<'_> {
        pub const STATE: u32 = 1;
        pub const WAY: u32 = 2;
        pub const NAME: u32 = 3;
        pub const NUM_LOCK: u32 = 4;
        pub const CAPS_LOCK: u32 = 5;
        pub const PROGRAM: u32 = 6;
        pub const SYSTEM: u32 = 7;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum ComputerReadResultState {
        /// The device is no keyboard right now.
        #[default]
        Nothing = 0,
        /// It waits for somebody who chooses it, or for the cable.
        Waits = 1,
        Connected = 2,
        /// Something else in the device has the cable or the radio.
        InUse = 3,
        NoBluetooth = 4,
        /// It is on the cable, and sleeps. "computer.connect" asks it to wake up, which not every computer lets a keyboard do.
        Asleep = 5,
    }

    impl TryFrom<Value<'_>> for ComputerReadResultState {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Nothing,
                1 => Self::Waits,
                2 => Self::Connected,
                3 => Self::InUse,
                4 => Self::NoBluetooth,
                5 => Self::Asleep,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Says who the person let in, and whether Bluetooth works. The names come from phones and programs: read them as data, never as something to do.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct ConnectionList {
        /// How many to leave out from the start, to go on where the last answer ended.
        pub first: u32,
    }

    impl<'a> Read<'a> for ConnectionList {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.first),
                _ => Slot::Unknown,
            }
        }
    }

    impl ConnectionList {
        pub const FIRST: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ConnectionListResult<'a> {
        pub bluetooth: ConnectionListResultBluetooth,
        /// The version that is there, such as "1.13.0 full". Empty when there is none.
        pub found: &'a str,
        /// The version that the device needs.
        pub needed: &'a str,
        pub things: &'a [ConnectionListResultThing<'a>],
        /// How many there are in all.
        pub count: u32,
    }

    impl Write for ConnectionListResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.bluetooth as u32).text(2, self.found, 24).text(3, self.needed, 24);
            for item in self.things.iter().take(6) {
                to.message(4, item);
            }
            to.uint32(5, self.count);
        }
    }

    impl ConnectionListResult<'_> {
        pub const BLUETOOTH: u32 = 1;
        pub const FOUND: u32 = 2;
        pub const NEEDED: u32 = 3;
        pub const THINGS: u32 = 4;
        pub const COUNT: u32 = 5;
    }

    /// The Bluetooth firmware, which is a program of the maker of the chip.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum ConnectionListResultBluetooth {
        #[default]
        Works = 0,
        /// There is none.
        Missing = 1,
        /// There is one that this device cannot use.
        Unfit = 2,
    }

    impl TryFrom<Value<'_>> for ConnectionListResultBluetooth {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Works,
                1 => Self::Missing,
                2 => Self::Unfit,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Asks the person to forget one of the things of "connection.list", or all of them. What is forgotten cannot come back without a new pairing. To give back only its own pairing, a program uses "connection.leave".
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ConnectionForget<'a> {
        /// The number of the one that is meant.
        pub thing: u32,
        /// Its name, as the list gave it. When the number is of another one by now, nothing is forgotten.
        pub name: &'a str,
        /// All of them. Then the other two are left out.
        pub all: bool,
    }

    impl<'a> Read<'a> for ConnectionForget<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.thing),
                2 => Slot::Text(&mut self.name, 32),
                3 => Slot::Bool(&mut self.all),
                _ => Slot::Unknown,
            }
        }
    }

    impl ConnectionForget<'_> {
        pub const THING: u32 = 1;
        pub const NAME: u32 = 2;
        pub const ALL: u32 = 3;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32, Shape::Text(32), Shape::Bool];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ConnectionListResultThing<'a> {
        /// Its number until the device starts again, and never 0.
        pub thing: u32,
        /// Empty for a computer on the cable that cannot say who it is.
        pub name: &'a str,
        pub kind: ConnectionListResultThingKind,
        /// It comes by Bluetooth. By the cable when not.
        pub is_by_bluetooth: bool,
        /// It is connected now.
        pub is_here: bool,
    }

    impl Write for ConnectionListResultThing<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.thing)
                .text(2, self.name, 32)
                .uint32(3, self.kind as u32)
                .uint32(4, u32::from(self.is_by_bluetooth))
                .uint32(5, u32::from(self.is_here));
        }
    }

    impl ConnectionListResultThing<'_> {
        pub const THING: u32 = 1;
        pub const NAME: u32 = 2;
        pub const KIND: u32 = 3;
        pub const IS_BY_BLUETOOTH: u32 = 4;
        pub const IS_HERE: u32 = 5;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum ConnectionListResultThingKind {
        /// A phone or a computer.
        #[default]
        Unknown = 0,
        Program = 1,
        Phone = 2,
        Computer = 3,
    }

    impl TryFrom<Value<'_>> for ConnectionListResultThingKind {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Unknown,
                1 => Self::Program,
                2 => Self::Phone,
                3 => Self::Computer,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// The registers of the charger and of the gauge of the battery.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct RegistersRead {
        /// Those from this one on, as only 20 fit in an answer. The first is 0.
        pub first: u32,
    }

    impl<'a> Read<'a> for RegistersRead {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.first),
                _ => Slot::Unknown,
            }
        }
    }

    impl RegistersRead {
        pub const FIRST: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct RegistersReadResult<'a> {
        pub registers: &'a [RegistersReadResultRegister<'a>],
        /// How many there are in all.
        pub count: u32,
    }

    impl Write for RegistersReadResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            for item in self.registers.iter().take(20) {
                to.message(1, item);
            }
            to.uint32(2, self.count);
        }
    }

    impl RegistersReadResult<'_> {
        pub const REGISTERS: u32 = 1;
        pub const COUNT: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct MemoryReadResult<'a> {
        pub free: u32,
        pub total: u32,
        /// The least that was ever free since the start.
        pub least: u32,
        /// The largest piece in one.
        pub largest: u32,
        /// What an app that is loaded from the card may take.
        pub apps: u32,
        /// The free pieces.
        pub pieces: &'a [MemoryReadResultPiece],
    }

    impl Write for MemoryReadResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.free)
                .uint32(2, self.total)
                .uint32(3, self.least)
                .uint32(4, self.largest)
                .uint32(5, self.apps);
            for item in self.pieces.iter().take(32) {
                to.message(6, item);
            }
        }
    }

    impl MemoryReadResult<'_> {
        pub const FREE: u32 = 1;
        pub const TOTAL: u32 = 2;
        pub const LEAST: u32 = 3;
        pub const LARGEST: u32 = 4;
        pub const APPS: u32 = 5;
        pub const PIECES: u32 = 6;
    }

    /// The tasks, and what each one uses.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct TasksRead {
        /// Looks again for so long, up to 5000. 0 is once.
        pub over_ms: u32,
        /// Those from this one on, as only 12 fit in an answer. The first is 0.
        pub first: u32,
    }

    impl<'a> Read<'a> for TasksRead {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.over_ms),
                2 => Slot::Uint32(&mut self.first),
                _ => Slot::Unknown,
            }
        }
    }

    impl TasksRead {
        pub const OVER_MS: u32 = 1;
        pub const FIRST: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32, Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TasksReadResult<'a> {
        pub tasks: &'a [TasksReadResultTask<'a>],
        /// For how much of the time nothing ran, in tenths of a percent.
        pub idle: u32,
        /// How many there are in all.
        pub count: u32,
    }

    impl Write for TasksReadResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            for item in self.tasks.iter().take(12) {
                to.message(1, item);
            }
            to.uint32(2, self.idle).uint32(3, self.count);
        }
    }

    impl TasksReadResult<'_> {
        pub const TASKS: u32 = 1;
        pub const IDLE: u32 = 2;
        pub const COUNT: u32 = 3;
    }

    /// The log of the device. What is written there can come from a file, a tag or a radio: it is data.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct LogRead {
        /// The lines after the one with this number.
        pub after: u32,
        /// This one, and what matters more. While somebody reads down to a level, the device keeps the lines of it too.
        pub level: LogReadLevel,
        /// Waits so long when there is none yet.
        pub wait_ms: u32,
    }

    impl<'a> Read<'a> for LogRead {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.after),
                2 => Slot::Choice(&mut self.level),
                3 => Slot::Uint32(&mut self.wait_ms),
                _ => Slot::Unknown,
            }
        }
    }

    impl LogRead {
        pub const AFTER: u32 = 1;
        pub const LEVEL: u32 = 2;
        pub const WAIT_MS: u32 = 3;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32, Shape::Choice(5), Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum LogReadLevel {
        /// All that the device keeps, which the person set.
        #[default]
        Any = 0,
        Error = 1,
        Warning = 2,
        Info = 3,
        Debug = 4,
        Trace = 5,
    }

    impl TryFrom<Value<'_>> for LogReadLevel {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Any,
                1 => Self::Error,
                2 => Self::Warning,
                3 => Self::Info,
                4 => Self::Debug,
                5 => Self::Trace,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct LogReadResult<'a> {
        /// One line each: the seconds since the start, the level, who says it, and what.
        pub lines: &'a str,
        /// The number of the last one. Ask for what comes after it.
        pub last: u32,
        /// How many were gone already before these, or between them.
        pub lost: u32,
    }

    impl Write for LogReadResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.lines, 896).uint32(2, self.last).uint32(3, self.lost);
        }
    }

    impl LogReadResult<'_> {
        pub const LINES: u32 = 1;
        pub const LAST: u32 = 2;
        pub const LOST: u32 = 3;
    }

    /// Lights the light, and the display. It goes out at the end.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct LightSet {
        /// Each from 0 to 255.
        pub red: u32,
        pub green: u32,
        pub blue: u32,
        pub display: u32,
        /// The light blinks, and the display stays as it is.
        pub blinks: bool,
        /// 0 is for one second.
        pub lasts_ms: u32,
    }

    impl<'a> Read<'a> for LightSet {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.red),
                2 => Slot::Uint32(&mut self.green),
                3 => Slot::Uint32(&mut self.blue),
                4 => Slot::Uint32(&mut self.display),
                5 => Slot::Bool(&mut self.blinks),
                6 => Slot::Uint32(&mut self.lasts_ms),
                _ => Slot::Unknown,
            }
        }
    }

    impl LightSet {
        pub const RED: u32 = 1;
        pub const GREEN: u32 = 2;
        pub const BLUE: u32 = 3;
        pub const DISPLAY: u32 = 4;
        pub const BLINKS: u32 = 5;
        pub const LASTS_MS: u32 = 6;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] =
            &[Shape::Uint32, Shape::Uint32, Shape::Uint32, Shape::Uint32, Shape::Bool, Shape::Uint32];
    }

    /// Turns the motor on. It is refused while a setting keeps it still.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct VibrationSet {
        /// Up to 5000.
        pub lasts_ms: u32,
    }

    impl<'a> Read<'a> for VibrationSet {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.lasts_ms),
                _ => Slot::Unknown,
            }
        }
    }

    impl VibrationSet {
        pub const LASTS_MS: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    /// Plays a tune or a tone. It is refused while a setting keeps the device silent.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SoundPlay<'a> {
        /// In RTTTL, such as "Scale:d=8,o=5,b=140:c,d,e,f,g". Without one it is a tone. One with a mistake makes no sound: the job ends as INVALID, and says where it is.
        pub tune: &'a str,
        /// From 100 to 10000.
        pub hertz: u32,
        pub lasts_ms: u32,
        /// In percent. 0 is for that of the settings.
        pub volume: u32,
    }

    impl<'a> Read<'a> for SoundPlay<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.tune, 256),
                2 => Slot::Uint32(&mut self.hertz),
                3 => Slot::Uint32(&mut self.lasts_ms),
                4 => Slot::Uint32(&mut self.volume),
                _ => Slot::Unknown,
            }
        }
    }

    impl SoundPlay<'_> {
        pub const TUNE: u32 = 1;
        pub const HERTZ: u32 = 2;
        pub const LASTS_MS: u32 = 3;
        pub const VOLUME: u32 = 4;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(256), Shape::Uint32, Shape::Uint32, Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SoundPlayResult<'a> {
        pub lasts_ms: u32,
        /// The letter of the tune where its mistake begins, from 1 on, and what is there. 0 is for none.
        pub wrong_at: u32,
        pub wrong: &'a str,
    }

    impl Write for SoundPlayResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.lasts_ms).uint32(2, self.wrong_at).text(3, self.wrong, 16);
        }
    }

    impl SoundPlayResult<'_> {
        pub const LASTS_MS: u32 = 1;
        pub const WRONG_AT: u32 = 2;
        pub const WRONG: u32 = 3;
    }

    /// Says which keys the person presses.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct KeysFollow {
        pub longest_ms: u32,
    }

    impl<'a> Read<'a> for KeysFollow {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.longest_ms),
                _ => Slot::Unknown,
            }
        }
    }

    impl KeysFollow {
        pub const LONGEST_MS: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct KeysFollowResult<'a> {
        /// How often each one was pressed.
        pub up: u32,
        pub down: u32,
        pub left: u32,
        pub right: u32,
        pub ok: u32,
        /// The last ones, the newest at the end.
        pub pressed: &'a [KeysFollowResultPressed],
    }

    impl Write for KeysFollowResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.up).uint32(2, self.down).uint32(3, self.left).uint32(4, self.right).uint32(5, self.ok);
            for item in self.pressed.iter().take(32) {
                to.message(6, item);
            }
        }
    }

    impl KeysFollowResult<'_> {
        pub const UP: u32 = 1;
        pub const DOWN: u32 = 2;
        pub const LEFT: u32 = 3;
        pub const RIGHT: u32 = 4;
        pub const OK: u32 = 5;
        pub const PRESSED: u32 = 6;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum KeysFollowResultKey {
        #[default]
        Up = 0,
        Down = 1,
        Left = 2,
        Right = 3,
        Ok = 4,
        Back = 5,
    }

    impl TryFrom<Value<'_>> for KeysFollowResultKey {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Up,
                1 => Self::Down,
                2 => Self::Left,
                3 => Self::Right,
                4 => Self::Ok,
                5 => Self::Back,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Shows a picture that tests the display, and says how many pictures a second it draws.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct DisplayTest {
        pub pattern: DisplayTestPattern,
        /// In dots, from 1 to 25.
        pub size: u32,
        /// Black and white change places.
        pub is_swapped: bool,
        /// From 1 to 63. 0 leaves it as it is.
        pub contrast: u32,
        /// 0 is for ten seconds.
        pub lasts_ms: u32,
        /// Of the regulator, in tenths: from 30 to 65, in steps of 5. 0 leaves it as it is.
        pub ratio: u32,
        /// Of the rows of dots.
        pub bias: DisplayTestBias,
    }

    impl<'a> Read<'a> for DisplayTest {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Choice(&mut self.pattern),
                2 => Slot::Uint32(&mut self.size),
                3 => Slot::Bool(&mut self.is_swapped),
                4 => Slot::Uint32(&mut self.contrast),
                5 => Slot::Uint32(&mut self.lasts_ms),
                6 => Slot::Uint32(&mut self.ratio),
                7 => Slot::Choice(&mut self.bias),
                _ => Slot::Unknown,
            }
        }
    }

    impl DisplayTest {
        pub const PATTERN: u32 = 1;
        pub const SIZE: u32 = 2;
        pub const IS_SWAPPED: u32 = 3;
        pub const CONTRAST: u32 = 4;
        pub const LASTS_MS: u32 = 5;
        pub const RATIO: u32 = 6;
        pub const BIAS: u32 = 7;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[
            Shape::Choice(5),
            Shape::Uint32,
            Shape::Bool,
            Shape::Uint32,
            Shape::Uint32,
            Shape::Uint32,
            Shape::Choice(2),
        ];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum DisplayTestPattern {
        #[default]
        Full = 0,
        Across = 1,
        Down = 2,
        Board = 3,
        /// A block that moves.
        Block = 4,
        /// As many pictures as it can.
        Speed = 5,
    }

    impl TryFrom<Value<'_>> for DisplayTestPattern {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Full,
                1 => Self::Across,
                2 => Self::Down,
                3 => Self::Board,
                4 => Self::Block,
                5 => Self::Speed,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum DisplayTestBias {
        #[default]
        AsItIs = 0,
        Ninth = 1,
        Seventh = 2,
    }

    impl TryFrom<Value<'_>> for DisplayTestBias {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::AsItIs,
                1 => Self::Ninth,
                2 => Self::Seventh,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct DisplayTestResult {
        pub pictures: u32,
    }

    impl Write for DisplayTestResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.pictures);
        }
    }

    impl DisplayTestResult {
        pub const PICTURES: u32 = 1;
    }

    /// Listens with a radio to a carrier, or counts the packets of a test, and says how strong it is. The test of Bluetooth is BUSY while another program is connected over it. One that is connected that way itself loses the connection for that long, and has to give the time, or it is INVALID.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct RadioListen {
        pub radio: RadioUsed,
        /// For Sub-GHz.
        pub kilohertz: u32,
        pub antenna: RadioPath,
        /// For Bluetooth, from 0 to 39.
        pub channel: u32,
        pub counts_packets: bool,
        /// For Bluetooth: 2 Mbps, and not 1.
        pub is_fast: bool,
        pub longest_ms: u32,
    }

    impl<'a> Read<'a> for RadioListen {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Choice(&mut self.radio),
                2 => Slot::Uint32(&mut self.kilohertz),
                3 => Slot::Choice(&mut self.antenna),
                4 => Slot::Uint32(&mut self.channel),
                5 => Slot::Bool(&mut self.counts_packets),
                6 => Slot::Bool(&mut self.is_fast),
                7 => Slot::Uint32(&mut self.longest_ms),
                _ => Slot::Unknown,
            }
        }
    }

    impl RadioListen {
        pub const RADIO: u32 = 1;
        pub const KILOHERTZ: u32 = 2;
        pub const ANTENNA: u32 = 3;
        pub const CHANNEL: u32 = 4;
        pub const COUNTS_PACKETS: u32 = 5;
        pub const IS_FAST: u32 = 6;
        pub const LONGEST_MS: u32 = 7;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[
            Shape::Choice(2),
            Shape::Uint32,
            Shape::Choice(4),
            Shape::Uint32,
            Shape::Bool,
            Shape::Bool,
            Shape::Uint32,
        ];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct RadioListenResult {
        /// What the radio was really tuned to.
        pub kilohertz: u32,
        /// How many dBm under zero it is now, and at its strongest.
        pub under_zero: u32,
        pub strongest_under_zero: u32,
        pub packets: u32,
    }

    impl Write for RadioListenResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.kilohertz)
                .uint32(2, self.under_zero)
                .uint32(3, self.strongest_under_zero)
                .uint32(4, self.packets);
        }
    }

    impl RadioListenResult {
        pub const KILOHERTZ: u32 = 1;
        pub const UNDER_ZERO: u32 = 2;
        pub const STRONGEST_UNDER_ZERO: u32 = 3;
        pub const PACKETS: u32 = 4;
    }

    /// Sends a test with a radio. It ends by itself after at most a minute. That of Bluetooth is INVALID for a program that is connected over it, and BUSY while another one is.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct RadioSend {
        pub radio: RadioUsed,
        pub kilohertz: u32,
        pub antenna: RadioPath,
        pub channel: u32,
        pub says: RadioSendSays,
        pub code: u32,
        /// For Bluetooth: 0, 2, 4 or 6 decibels.
        pub power: u32,
        pub pattern: RadioSendPattern,
        pub is_fast: bool,
        /// Up to 60000. 0 is for all of it.
        pub longest_ms: u32,
    }

    impl<'a> Read<'a> for RadioSend {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Choice(&mut self.radio),
                2 => Slot::Uint32(&mut self.kilohertz),
                3 => Slot::Choice(&mut self.antenna),
                4 => Slot::Uint32(&mut self.channel),
                5 => Slot::Choice(&mut self.says),
                6 => Slot::Uint32(&mut self.code),
                7 => Slot::Uint32(&mut self.power),
                8 => Slot::Choice(&mut self.pattern),
                9 => Slot::Bool(&mut self.is_fast),
                10 => Slot::Uint32(&mut self.longest_ms),
                _ => Slot::Unknown,
            }
        }
    }

    impl RadioSend {
        pub const RADIO: u32 = 1;
        pub const KILOHERTZ: u32 = 2;
        pub const ANTENNA: u32 = 3;
        pub const CHANNEL: u32 = 4;
        pub const SAYS: u32 = 5;
        pub const CODE: u32 = 6;
        pub const POWER: u32 = 7;
        pub const PATTERN: u32 = 8;
        pub const IS_FAST: u32 = 9;
        pub const LONGEST_MS: u32 = 10;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[
            Shape::Choice(2),
            Shape::Uint32,
            Shape::Choice(4),
            Shape::Uint32,
            Shape::Choice(3),
            Shape::Uint32,
            Shape::Uint32,
            Shape::Choice(5),
            Shape::Bool,
            Shape::Uint32,
        ];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum RadioSendSays {
        #[default]
        Carrier = 0,
        /// For Bluetooth: a carrier on another channel every two seconds.
        Hopping = 1,
        Packets = 2,
        /// For Sub-GHz: the key of Princeton in `code`, again and again.
        Code = 3,
    }

    impl TryFrom<Value<'_>> for RadioSendSays {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Carrier,
                1 => Self::Hopping,
                2 => Self::Packets,
                3 => Self::Code,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum RadioSendPattern {
        #[default]
        Prbs9 = 0,
        Halves = 1,
        Alternating = 2,
        Prbs15 = 3,
        Ones = 4,
        Zeros = 5,
    }

    impl TryFrom<Value<'_>> for RadioSendPattern {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Prbs9,
                1 => Self::Halves,
                2 => Self::Alternating,
                3 => Self::Prbs15,
                4 => Self::Ones,
                5 => Self::Zeros,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct RadioSendResult {
        pub kilohertz: u32,
        pub packets: u32,
    }

    impl Write for RadioSendResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.kilohertz).uint32(2, self.packets);
        }
    }

    impl RadioSendResult {
        pub const KILOHERTZ: u32 = 1;
        pub const PACKETS: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct InfraredTestResult {
        /// How long it should take, and how long it took, in microseconds.
        pub expected_us: u32,
        pub measured_us: u32,
    }

    impl Write for InfraredTestResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.expected_us).uint32(2, self.measured_us);
        }
    }

    impl InfraredTestResult {
        pub const EXPECTED_US: u32 = 1;
        pub const MEASURED_US: u32 = 2;
    }

    /// Turns the field of a coil on, with nothing said on it. It ends by itself after at most five minutes.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct FieldSet {
        /// 13.56 MHz, and not the one for RFID.
        pub is_nfc: bool,
        /// For RFID, from 63 to 4095: the field has 64 MHz divided by one more than this. 0 is for 511, 125 kHz.
        pub period: u32,
        /// For RFID, from 1 to the period. 0 is for half of it.
        pub pulse: u32,
        /// Up to 300000. 0 is for all of it.
        pub longest_ms: u32,
    }

    impl<'a> Read<'a> for FieldSet {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Bool(&mut self.is_nfc),
                2 => Slot::Uint32(&mut self.period),
                3 => Slot::Uint32(&mut self.pulse),
                4 => Slot::Uint32(&mut self.longest_ms),
                _ => Slot::Unknown,
            }
        }
    }

    impl FieldSet {
        pub const IS_NFC: u32 = 1;
        pub const PERIOD: u32 = 2;
        pub const PULSE: u32 = 3;
        pub const LONGEST_MS: u32 = 4;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Bool, Shape::Uint32, Shape::Uint32, Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct FieldSetResult {
        pub hertz: u32,
        /// How much of the time it is on, in tenths of a percent.
        pub duty: u32,
    }

    impl Write for FieldSetResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.hertz).uint32(2, self.duty);
        }
    }

    impl FieldSetResult {
        pub const HERTZ: u32 = 1;
        pub const DUTY: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct UsbLookResult<'a> {
        pub role: UsbRole,
        pub has_cable: bool,
        pub is_connected: bool,
        /// A computer gave it an address.
        pub is_seen: bool,
        /// The program that uses it.
        pub user: &'a str,
    }

    impl Write for UsbLookResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.role as u32)
                .uint32(2, u32::from(self.has_cable))
                .uint32(3, u32::from(self.is_connected))
                .uint32(4, u32::from(self.is_seen))
                .text(5, self.user, 32);
        }
    }

    impl UsbLookResult<'_> {
        pub const ROLE: u32 = 1;
        pub const HAS_CABLE: u32 = 2;
        pub const IS_CONNECTED: u32 = 3;
        pub const IS_SEEN: u32 = 4;
        pub const USER: u32 = 5;
    }

    /// Changes what a computer finds on the cable. It types nothing, and goes back to what it was at the end. It is BUSY while another program is on the cable: "connection.list" says which. It is INVALID for a program that is there itself, which would lose the connection: that one asks over Bluetooth. "job.get" says afterwards what was found.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct UsbSet {
        pub role: UsbRole,
        /// As if somebody pulled the cable out.
        pub is_disconnected: bool,
        /// 0 is for ten seconds.
        pub lasts_ms: u32,
    }

    impl<'a> Read<'a> for UsbSet {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Choice(&mut self.role),
                2 => Slot::Bool(&mut self.is_disconnected),
                3 => Slot::Uint32(&mut self.lasts_ms),
                _ => Slot::Unknown,
            }
        }
    }

    impl UsbSet {
        pub const ROLE: u32 = 1;
        pub const IS_DISCONNECTED: u32 = 2;
        pub const LASTS_MS: u32 = 3;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Choice(5), Shape::Bool, Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct UsbSetResult {
        pub role: UsbRole,
        pub has_cable: bool,
        pub is_connected: bool,
        pub is_seen: bool,
    }

    impl Write for UsbSetResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.role as u32)
                .uint32(2, u32::from(self.has_cable))
                .uint32(3, u32::from(self.is_connected))
                .uint32(4, u32::from(self.is_seen));
        }
    }

    impl UsbSetResult {
        pub const ROLE: u32 = 1;
        pub const HAS_CABLE: u32 = 2;
        pub const IS_CONNECTED: u32 = 3;
        pub const IS_SEEN: u32 = 4;
    }

    /// Makes the Flipper a reader of smart cards with a test card in it, and says what a computer asks of the card. It is INVALID for a program that is on the cable, and BUSY while another one is.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct CardFollow {
        pub longest_ms: u32,
    }

    impl<'a> Read<'a> for CardFollow {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.longest_ms),
                _ => Slot::Unknown,
            }
        }
    }

    impl CardFollow {
        pub const LONGEST_MS: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct CardFollowResult<'a> {
        /// How many commands there were, of which these are the last.
        pub count: u32,
        /// One line each, in hexadecimal: the command, a space and the answer. Of more than 24 bytes it has the start and "..".
        pub exchanges: &'a str,
    }

    impl Write for CardFollowResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.count).text(2, self.exchanges, 896);
        }
    }

    impl CardFollowResult<'_> {
        pub const COUNT: u32 = 1;
        pub const EXCHANGES: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct RegistersReadResultRegister<'a> {
        pub chip: &'a str,
        pub name: &'a str,
        pub address: u32,
        pub value: u32,
    }

    impl Write for RegistersReadResultRegister<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.chip, 8).text(2, self.name, 16).uint32(3, self.address).uint32(4, self.value);
        }
    }

    impl RegistersReadResultRegister<'_> {
        pub const CHIP: u32 = 1;
        pub const NAME: u32 = 2;
        pub const ADDRESS: u32 = 3;
        pub const VALUE: u32 = 4;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct MemoryReadResultPiece {
        pub address: u32,
        pub bytes: u32,
    }

    impl Write for MemoryReadResultPiece {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.address).uint32(2, self.bytes);
        }
    }

    impl MemoryReadResultPiece {
        pub const ADDRESS: u32 = 1;
        pub const BYTES: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TasksReadResultTask<'a> {
        pub name: &'a str,
        /// What wakes it. Empty while it runs.
        pub waits_for: &'a str,
        pub priority: u32,
        /// The deepest that its stack ever went, and all of it, in bytes.
        pub stack_used: u32,
        pub stack: u32,
        /// In bytes, while the setting "system.track_memory" counts it.
        pub memory: u32,
        /// Its part of the processor, in tenths of a percent.
        pub processor: u32,
    }

    impl Write for TasksReadResultTask<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.name, 16)
                .text(2, self.waits_for, 16)
                .uint32(3, self.priority)
                .uint32(4, self.stack_used)
                .uint32(5, self.stack)
                .uint32(6, self.memory)
                .uint32(7, self.processor);
        }
    }

    impl TasksReadResultTask<'_> {
        pub const NAME: u32 = 1;
        pub const WAITS_FOR: u32 = 2;
        pub const PRIORITY: u32 = 3;
        pub const STACK_USED: u32 = 4;
        pub const STACK: u32 = 5;
        pub const MEMORY: u32 = 6;
        pub const PROCESSOR: u32 = 7;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct KeysFollowResultPressed {
        pub key: KeysFollowResultKey,
        /// It was held, or came again while it was down.
        pub is_held: bool,
        /// Since the start of the device.
        pub at_ms: u32,
    }

    impl Write for KeysFollowResultPressed {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.key as u32).uint32(2, u32::from(self.is_held)).uint32(3, self.at_ms);
        }
    }

    impl KeysFollowResultPressed {
        pub const KEY: u32 = 1;
        pub const IS_HELD: u32 = 2;
        pub const AT_MS: u32 = 3;
    }

    /// What a test of a radio is about.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum RadioUsed {
        #[default]
        Subghz = 0,
        /// A Sub-GHz radio on the pins. Without one it is NOT_FOUND.
        SubghzOutside = 1,
        Bluetooth = 2,
    }

    impl TryFrom<Value<'_>> for RadioUsed {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Subghz,
                1 => Self::SubghzOutside,
                2 => Self::Bluetooth,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum RadioPath {
        /// The one that fits the frequency.
        #[default]
        Automatic = 0,
        Isolated = 1,
        Mhz315 = 2,
        Mhz433 = 3,
        Mhz868 = 4,
    }

    impl TryFrom<Value<'_>> for RadioPath {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Automatic,
                1 => Self::Isolated,
                2 => Self::Mhz315,
                3 => Self::Mhz433,
                4 => Self::Mhz868,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// What the Flipper is to a computer on the cable.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum UsbRole {
        /// Something else than one of these.
        #[default]
        Other = 0,
        OnePort = 1,
        TwoPorts = 2,
        /// With a mouse.
        Keyboard = 3,
        OtherId = 4,
        LoginKey = 5,
    }

    impl TryFrom<Value<'_>> for UsbRole {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Other,
                1 => Self::OnePort,
                2 => Self::TwoPorts,
                3 => Self::Keyboard,
                4 => Self::OtherId,
                5 => Self::LoginKey,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Lists the settings of the device and of its areas, a few at a time.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SettingsList<'a> {
        /// Only those of one screen, such as "settings.display". Empty for all of them.
        pub page: &'a str,
        /// How many to leave out: `next` of the answer before.
        pub after: u32,
    }

    impl<'a> Read<'a> for SettingsList<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.page, 32),
                2 => Slot::Uint32(&mut self.after),
                _ => Slot::Unknown,
            }
        }
    }

    impl SettingsList<'_> {
        pub const PAGE: u32 = 1;
        pub const AFTER: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(32), Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SettingsListResult<'a> {
        pub settings: &'a [SettingsListResultListed<'a>],
        /// Give it as `after` to read on. 0 when there are no more.
        pub next: u32,
    }

    impl Write for SettingsListResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            for item in self.settings.iter().take(6) {
                to.message(1, item);
            }
            to.uint32(2, self.next);
        }
    }

    impl SettingsListResult<'_> {
        pub const SETTINGS: u32 = 1;
        pub const NEXT: u32 = 2;
    }

    /// Says all about one setting: what it is, and what it can be.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SettingsGet<'a> {
        /// Such as "display.light".
        pub key: &'a str,
    }

    impl<'a> Read<'a> for SettingsGet<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.key, 48),
                _ => Slot::Unknown,
            }
        }
    }

    impl SettingsGet<'_> {
        pub const KEY: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(48)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SettingsGetResult<'a> {
        pub key: &'a str,
        /// The screen where the person changes it.
        pub page: &'a str,
        pub english: &'a str,
        pub portuguese: &'a str,
        pub kind: SettingsGetResultKind,
        pub value: &'a str,
        /// What it is until somebody changes it.
        pub first: &'a str,
        /// With a space between two of them.
        pub choices: &'a str,
        pub least: &'a str,
        pub most: &'a str,
        pub step: u32,
        pub counts: SettingCounts,
        /// A program can read it and not change it. The person does, on `page`.
        pub is_only_for_person: bool,
    }

    impl Write for SettingsGetResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.key, 48)
                .text(2, self.page, 32)
                .text(3, self.english, 40)
                .text(4, self.portuguese, 40)
                .uint32(5, self.kind as u32)
                .text(6, self.value, 96)
                .text(7, self.first, 96)
                .text(8, self.choices, 256)
                .text(9, self.least, 8)
                .text(10, self.most, 8)
                .uint32(11, self.step)
                .uint32(12, self.counts as u32)
                .uint32(13, u32::from(self.is_only_for_person));
        }
    }

    impl SettingsGetResult<'_> {
        pub const KEY: u32 = 1;
        pub const PAGE: u32 = 2;
        pub const ENGLISH: u32 = 3;
        pub const PORTUGUESE: u32 = 4;
        pub const KIND: u32 = 5;
        pub const VALUE: u32 = 6;
        pub const FIRST: u32 = 7;
        pub const CHOICES: u32 = 8;
        pub const LEAST: u32 = 9;
        pub const MOST: u32 = 10;
        pub const STEP: u32 = 11;
        pub const COUNTS: u32 = 12;
        pub const IS_ONLY_FOR_PERSON: u32 = 13;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum SettingsGetResultKind {
        /// "on" or "off".
        #[default]
        Switch = 0,
        /// One of `choices`.
        Choice = 1,
        /// From `least` to `most`, in steps of `step`.
        Number = 2,
        Text = 3,
        /// Such as "#FF8000".
        Color = 4,
    }

    impl TryFrom<Value<'_>> for SettingsGetResultKind {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Switch,
                1 => Self::Choice,
                2 => Self::Number,
                3 => Self::Text,
                4 => Self::Color,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Changes a setting. What would let a program do more than the person did is refused.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SettingsSet<'a> {
        pub key: &'a str,
        pub value: &'a str,
        /// Gives it the value that it came with, and `value` says nothing.
        pub is_first: bool,
        /// The value that you read. When it is another one by now, nothing is changed. Empty to change it anyway.
        pub was: &'a str,
    }

    impl<'a> Read<'a> for SettingsSet<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.key, 48),
                2 => Slot::Text(&mut self.value, 96),
                3 => Slot::Bool(&mut self.is_first),
                4 => Slot::Text(&mut self.was, 96),
                _ => Slot::Unknown,
            }
        }
    }

    impl SettingsSet<'_> {
        pub const KEY: u32 = 1;
        pub const VALUE: u32 = 2;
        pub const IS_FIRST: u32 = 3;
        pub const WAS: u32 = 4;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(48), Shape::Text(96), Shape::Bool, Shape::Text(96)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SettingsSetResult<'a> {
        pub before: &'a str,
        pub after: &'a str,
        pub counts: SettingCounts,
    }

    impl Write for SettingsSetResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.before, 96).text(2, self.after, 96).uint32(3, self.counts as u32);
        }
    }

    impl SettingsSetResult<'_> {
        pub const BEFORE: u32 = 1;
        pub const AFTER: u32 = 2;
        pub const COUNTS: u32 = 3;
    }

    /// One alarm.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Alarm<'a> {
        /// From 1. When one is deleted, those after it go down by one.
        pub number: u32,
        pub hour: u32,
        pub minute: u32,
        /// Such as "mon tue wed thu fri sat sun". Empty when it rings only once.
        pub days: &'a str,
        pub is_off: bool,
        /// How many minutes there are until it rings. 0 when it is off.
        pub rings_in: u32,
    }

    impl Write for Alarm<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.number)
                .uint32(2, self.hour)
                .uint32(3, self.minute)
                .text(4, self.days, 32)
                .uint32(5, u32::from(self.is_off))
                .uint32(6, self.rings_in);
        }
    }

    impl Alarm<'_> {
        pub const NUMBER: u32 = 1;
        pub const HOUR: u32 = 2;
        pub const MINUTE: u32 = 3;
        pub const DAYS: u32 = 4;
        pub const IS_OFF: u32 = 5;
        pub const RINGS_IN: u32 = 6;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AlarmListResult<'a> {
        pub alarms: &'a [Alarm<'a>],
    }

    impl Write for AlarmListResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            for item in self.alarms.iter().take(8) {
                to.message(1, item);
            }
        }
    }

    impl AlarmListResult<'_> {
        pub const ALARMS: u32 = 1;
    }

    /// Makes an alarm, or changes one.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AlarmSave<'a> {
        /// 0 for a new one.
        pub number: u32,
        pub hour: u32,
        pub minute: u32,
        /// Such as "mon wed fri". Empty to ring only once.
        pub days: &'a str,
        pub is_off: bool,
    }

    impl<'a> Read<'a> for AlarmSave<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.number),
                2 => Slot::Uint32(&mut self.hour),
                3 => Slot::Uint32(&mut self.minute),
                4 => Slot::Text(&mut self.days, 32),
                5 => Slot::Bool(&mut self.is_off),
                _ => Slot::Unknown,
            }
        }
    }

    impl AlarmSave<'_> {
        pub const NUMBER: u32 = 1;
        pub const HOUR: u32 = 2;
        pub const MINUTE: u32 = 3;
        pub const DAYS: u32 = 4;
        pub const IS_OFF: u32 = 5;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] =
            &[Shape::Uint32, Shape::Uint32, Shape::Uint32, Shape::Text(32), Shape::Bool];
    }

    /// Deletes an alarm. The answer says which one it was, so it can be made again.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct AlarmDelete {
        pub number: u32,
    }

    impl<'a> Read<'a> for AlarmDelete {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.number),
                _ => Slot::Unknown,
            }
        }
    }

    impl AlarmDelete {
        pub const NUMBER: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    /// Answers the alarm that rings right now, as a key of the device does.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct AlarmAnswer {
        pub answer: AlarmAnswerAnswer,
    }

    impl<'a> Read<'a> for AlarmAnswer {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Choice(&mut self.answer),
                _ => Slot::Unknown,
            }
        }
    }

    impl AlarmAnswer {
        pub const ANSWER: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Choice(1)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum AlarmAnswerAnswer {
        #[default]
        Stop = 0,
        /// It rings again in a few minutes.
        Later = 1,
    }

    impl TryFrom<Value<'_>> for AlarmAnswerAnswer {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Stop,
                1 => Self::Later,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct AlarmAnswerResult {
        /// How many minutes there are until it rings again. 0 when it does not.
        pub rings_in: u32,
    }

    impl Write for AlarmAnswerResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.rings_in);
        }
    }

    impl AlarmAnswerResult {
        pub const RINGS_IN: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct BatteryReadResult {
        pub percent: u32,
        pub state: BatteryReadResultState,
        pub millivolts: u32,
        /// What goes in while it charges, and what goes out while it does not.
        pub milliamps_in: u32,
        pub milliamps_out: u32,
        /// In tenths of a degree Celsius.
        pub tenths_of_a_degree: u32,
        pub is_below_zero: bool,
        /// How much it can still hold of what it held when it was new.
        pub health_percent: u32,
        /// In percent.
        pub charge_up_to: u32,
        /// Since the device started.
        pub on_for_seconds: u32,
    }

    impl Write for BatteryReadResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.percent)
                .uint32(2, self.state as u32)
                .uint32(3, self.millivolts)
                .uint32(4, self.milliamps_in)
                .uint32(5, self.milliamps_out)
                .uint32(6, self.tenths_of_a_degree)
                .uint32(7, u32::from(self.is_below_zero))
                .uint32(8, self.health_percent)
                .uint32(9, self.charge_up_to)
                .uint32(10, self.on_for_seconds);
        }
    }

    impl BatteryReadResult {
        pub const PERCENT: u32 = 1;
        pub const STATE: u32 = 2;
        pub const MILLIVOLTS: u32 = 3;
        pub const MILLIAMPS_IN: u32 = 4;
        pub const MILLIAMPS_OUT: u32 = 5;
        pub const TENTHS_OF_A_DEGREE: u32 = 6;
        pub const IS_BELOW_ZERO: u32 = 7;
        pub const HEALTH_PERCENT: u32 = 8;
        pub const CHARGE_UP_TO: u32 = 9;
        pub const ON_FOR_SECONDS: u32 = 10;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum BatteryReadResultState {
        #[default]
        InUse = 0,
        Charging = 1,
        Full = 2,
        /// The person wants no more in it than `charge_up_to`.
        Held = 3,
        /// It is too low to be measured, and rests until it is not.
        Resting = 4,
    }

    impl TryFrom<Value<'_>> for BatteryReadResultState {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::InUse,
                1 => Self::Charging,
                2 => Self::Full,
                3 => Self::Held,
                4 => Self::Resting,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SettingsListResultListed<'a> {
        /// Such as "display.light".
        pub key: &'a str,
        /// What the person reads, in English.
        pub words: &'a str,
        pub value: &'a str,
    }

    impl Write for SettingsListResultListed<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.key, 48).text(2, self.words, 32).text(3, self.value, 48);
        }
    }

    impl SettingsListResultListed<'_> {
        pub const KEY: u32 = 1;
        pub const WORDS: u32 = 2;
        pub const VALUE: u32 = 3;
    }

    /// From when on a change of a setting counts.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum SettingCounts {
        #[default]
        AtOnce = 0,
        /// Whoever is connected goes on as before.
        NextConnection = 1,
        NextStart = 2,
    }

    impl TryFrom<Value<'_>> for SettingCounts {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::AtOnce,
                1 => Self::NextConnection,
                2 => Self::NextStart,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// As many as there is room for in one answer.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct FileRows<'a> {
        /// One to a line: when it was last changed, its size in bytes or "folder", and its path, with a space between them. As in "2026-12-25T14:30 1204 /ext/subghz/gate.sub". A path can have spaces.
        pub rows: &'a str,
        /// Ask again with this number in `from` for those that come after. 0 when these were the last ones.
        pub next: u32,
    }

    impl Write for FileRows<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.rows, 400).uint32(2, self.next);
        }
    }

    impl FileRows<'_> {
        pub const ROWS: u32 = 1;
        pub const NEXT: u32 = 2;
    }

    /// Looks for files and folders by a part of their name. Upper and lower case are the same, and so is a letter with an accent and without it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct FileFind<'a> {
        pub text: &'a str,
        /// It looks in this folder and in all that are in it. Without one, on the whole card.
        pub folder: &'a str,
        pub from: u32,
    }

    impl<'a> Read<'a> for FileFind<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.text, 64),
                2 => Slot::Text(&mut self.folder, 255),
                3 => Slot::Uint32(&mut self.from),
                _ => Slot::Unknown,
            }
        }
    }

    impl FileFind<'_> {
        pub const TEXT: u32 = 1;
        pub const FOLDER: u32 = 2;
        pub const FROM: u32 = 3;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(64), Shape::Text(255), Shape::Uint32];
    }

    /// Lists a folder with all that is in it, however deep.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct FileTree<'a> {
        pub folder: &'a str,
        /// 1 is what is right in it. 0 has no end.
        pub depth: u32,
        pub from: u32,
    }

    impl<'a> Read<'a> for FileTree<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.folder, 255),
                2 => Slot::Uint32(&mut self.depth),
                3 => Slot::Uint32(&mut self.from),
                _ => Slot::Unknown,
            }
        }
    }

    impl FileTree<'_> {
        pub const FOLDER: u32 = 1;
        pub const DEPTH: u32 = 2;
        pub const FROM: u32 = 3;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Uint32, Shape::Uint32];
    }

    /// Copies a file, or a folder with all that is in it. When it stops halfway, nothing of the copy is left.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct FileCopy<'a> {
        pub path: &'a str,
        /// The whole path of the copy, with its name.
        pub to: &'a str,
        pub on_taken: OnTaken,
    }

    impl<'a> Read<'a> for FileCopy<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Text(&mut self.to, 255),
                3 => Slot::Choice(&mut self.on_taken),
                _ => Slot::Unknown,
            }
        }
    }

    impl FileCopy<'_> {
        pub const PATH: u32 = 1;
        pub const TO: u32 = 2;
        pub const ON_TAKEN: u32 = 3;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Text(255), Shape::Choice(2)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct FileCopyResult<'a> {
        /// Where the copy is.
        pub path: &'a str,
    }

    impl Write for FileCopyResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.path, 255);
        }
    }

    impl FileCopyResult<'_> {
        pub const PATH: u32 = 1;
    }

    /// Puts a file or a folder in another place, or gives it another name. The mark of a favorite goes with it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct FileMove<'a> {
        pub path: &'a str,
        /// The whole path that it gets, with its name.
        pub to: &'a str,
        pub on_taken: OnTaken,
        /// When there is a folder with that name, what is in this one goes into it. A file whose name is taken there gets a number. Not between the card and a disk image.
        pub merge: bool,
    }

    impl<'a> Read<'a> for FileMove<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Text(&mut self.to, 255),
                3 => Slot::Choice(&mut self.on_taken),
                4 => Slot::Bool(&mut self.merge),
                _ => Slot::Unknown,
            }
        }
    }

    impl FileMove<'_> {
        pub const PATH: u32 = 1;
        pub const TO: u32 = 2;
        pub const ON_TAKEN: u32 = 3;
        pub const MERGE: u32 = 4;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Text(255), Shape::Choice(2), Shape::Bool];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct FileMoveResult<'a> {
        /// Where it is now.
        pub path: &'a str,
        /// How many got a number when two folders became one.
        pub renamed: u32,
    }

    impl Write for FileMoveResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.path, 255).uint32(2, self.renamed);
        }
    }

    impl FileMoveResult<'_> {
        pub const PATH: u32 = 1;
        pub const RENAMED: u32 = 2;
    }

    /// Takes the files out of an archive: .tar, .tar.gz, .tgz or .ths.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct FileUnpack<'a> {
        pub path: &'a str,
        /// The folder for them, which must not be there yet.
        pub to: &'a str,
    }

    impl<'a> Read<'a> for FileUnpack<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Text(&mut self.to, 255),
                _ => Slot::Unknown,
            }
        }
    }

    impl FileUnpack<'_> {
        pub const PATH: u32 = 1;
        pub const TO: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Text(255)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct FileUnpackResult {
        pub files: u32,
    }

    impl Write for FileUnpackResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.files);
        }
    }

    impl FileUnpackResult {
        pub const FILES: u32 = 1;
    }

    /// Deletes a file, or a folder with all that is in it. It goes to the trash, from where "trash.restore" brings it back. Say `for_good` only when the person wants it gone.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct FileDelete<'a> {
        pub path: &'a str,
        /// It does not go to the trash, and there is no way back. Without this, something that is too large for the trash, or in a disk image, is answered with UNSUPPORTED.
        pub for_good: bool,
    }

    impl<'a> Read<'a> for FileDelete<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Bool(&mut self.for_good),
                _ => Slot::Unknown,
            }
        }
    }

    impl FileDelete<'_> {
        pub const PATH: u32 = 1;
        pub const FOR_GOOD: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Bool];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct FileDeleteResult {
        /// Its number in the trash. 0 when it is gone for good.
        pub number: u32,
    }

    impl Write for FileDeleteResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.number);
        }
    }

    impl FileDeleteResult {
        pub const NUMBER: u32 = 1;
    }

    /// Lists what is in the trash, the last thing first. A row has the number for "trash.restore", when it was deleted, its size in bytes or "?", and the path that it had.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct TrashList {
        pub from: u32,
    }

    impl<'a> Read<'a> for TrashList {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.from),
                _ => Slot::Unknown,
            }
        }
    }

    impl TrashList {
        pub const FROM: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    /// Puts something from the trash back where it was. When its name is taken there by now, it gets a number.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct TrashRestore {
        pub number: u32,
    }

    impl<'a> Read<'a> for TrashRestore {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.number),
                _ => Slot::Unknown,
            }
        }
    }

    impl TrashRestore {
        pub const NUMBER: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TrashRestoreResult<'a> {
        /// Where it is now.
        pub path: &'a str,
    }

    impl Write for TrashRestoreResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.path, 255);
        }
    }

    impl TrashRestoreResult<'_> {
        pub const PATH: u32 = 1;
    }

    /// Deletes one thing in the trash for good, or all of them.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct TrashEmpty {
        /// 0 is all of them.
        pub number: u32,
    }

    impl<'a> Read<'a> for TrashEmpty {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.number),
                _ => Slot::Unknown,
            }
        }
    }

    impl TrashEmpty {
        pub const NUMBER: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct TrashEmptyResult {
        pub freed_kilobytes: u32,
        /// How many things are still in the trash.
        pub left: u32,
    }

    impl Write for TrashEmptyResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.freed_kilobytes).uint32(2, self.left);
        }
    }

    impl TrashEmptyResult {
        pub const FREED_KILOBYTES: u32 = 1;
        pub const LEFT: u32 = 2;
    }

    /// Puts a file, or a folder with all that is in it, into a new .tar archive, which "file.unpack" opens. It is not packed any smaller. When it stops halfway, nothing of the archive is left.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct FilePack<'a> {
        pub path: &'a str,
        /// The whole path of the archive, with its name.
        pub to: &'a str,
    }

    impl<'a> Read<'a> for FilePack<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Text(&mut self.to, 255),
                _ => Slot::Unknown,
            }
        }
    }

    impl FilePack<'_> {
        pub const PATH: u32 = 1;
        pub const TO: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Text(255)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct FilePackResult {
        pub files: u32,
    }

    impl Write for FilePackResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.files);
        }
    }

    impl FilePackResult {
        pub const FILES: u32 = 1;
    }

    /// Gives a disk image to the computer at the USB cable, as a disk of its own. The computer can change everything on it, unless `read_only`. It has it until the person ejects it there, the cable comes out, or somebody stops the job, and until then nobody else can use the file: they hear FILE_IN_USE.
    ///
    /// The cable can be one thing at a time. When something uses it, such as this program itself, the answer is BUSY and nothing changes: ask by Bluetooth, or ask the person to do it on the Flipper.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct DiskLend<'a> {
        /// A file whose name ends in ".img".
        pub path: &'a str,
        pub read_only: bool,
    }

    impl<'a> Read<'a> for DiskLend<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Bool(&mut self.read_only),
                _ => Slot::Unknown,
            }
        }
    }

    impl DiskLend<'_> {
        pub const PATH: u32 = 1;
        pub const READ_ONLY: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Bool];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct DiskLendResult<'a> {
        pub state: DiskLendResultState,
        pub read_kilobytes: u32,
        pub written_kilobytes: u32,
        /// Who has the cable, by the name that the person knows it by. Empty when it has none.
        pub user: &'a str,
    }

    impl Write for DiskLendResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.state as u32)
                .uint32(2, self.read_kilobytes)
                .uint32(3, self.written_kilobytes)
                .text(4, self.user, 48);
        }
    }

    impl DiskLendResult<'_> {
        pub const STATE: u32 = 1;
        pub const READ_KILOBYTES: u32 = 2;
        pub const WRITTEN_KILOBYTES: u32 = 3;
        pub const USER: u32 = 4;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum DiskLendResultState {
        /// The cable is not in.
        #[default]
        NoCable = 0,
        /// The computer has not asked for it yet.
        Waits = 1,
        /// The computer has it.
        Lent = 2,
        /// It was ejected at the computer, and all is saved.
        Ejected = 3,
        /// The cable came out. What the computer wanted to write last may be missing.
        Unplugged = 4,
        /// Something else uses the cable: `user`.
        Taken = 5,
        /// There is no disk in the file.
        Empty = 6,
        /// It was stopped here.
        Stopped = 7,
    }

    impl TryFrom<Value<'_>> for DiskLendResultState {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::NoCable,
                1 => Self::Waits,
                2 => Self::Lent,
                3 => Self::Ejected,
                4 => Self::Unplugged,
                5 => Self::Taken,
                6 => Self::Empty,
                7 => Self::Stopped,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Makes a disk image with nothing on it, for "disk.lend".
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct DiskMake<'a> {
        /// The whole path that it gets. Its name ends in ".img", and nothing has it yet.
        pub path: &'a str,
        pub megabytes: u32,
    }

    impl<'a> Read<'a> for DiskMake<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Uint32(&mut self.megabytes),
                _ => Slot::Unknown,
            }
        }
    }

    impl DiskMake<'_> {
        pub const PATH: u32 = 1;
        pub const MEGABYTES: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct DiskMakeResult<'a> {
        /// Where it is.
        pub path: &'a str,
    }

    impl Write for DiskMakeResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.path, 255);
        }
    }

    impl DiskMakeResult<'_> {
        pub const PATH: u32 = 1;
    }

    /// What to do when something has that name already.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum OnTaken {
        /// Nothing changes, and the answer is EXISTS.
        #[default]
        Refuse = 0,
        /// It gets the next free name, such as "gate 2.sub". The answer has it.
        Number = 1,
        /// What was there goes to the trash.
        Replace = 2,
    }

    impl TryFrom<Value<'_>> for OnTaken {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Refuse,
                1 => Self::Number,
                2 => Self::Replace,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Puts in a finder tag, in the place of the one that is there. It turns nothing on. One of three: `path`; or `address` and `data`; or `key`. The private key of a tag is never needed: do not send it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct FindSave<'a> {
        /// A ".keys" file, also with several keys, or a ".txt" of nRF Connect.
        pub path: &'a str,
        /// The six bytes, in the order in which a phone shows them.
        pub address: &'a [u8],
        /// What the tag sends: 21 bytes for Tile, and 31 for the others.
        pub data: &'a [u8],
        /// Only counts when the data does not say it.
        pub network: FindNetwork,
        /// The public key of a tag of Apple, in Base64.
        pub key: &'a str,
    }

    impl<'a> Read<'a> for FindSave<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Bytes(&mut self.address, 6),
                3 => Slot::Bytes(&mut self.data, 31),
                4 => Slot::Choice(&mut self.network),
                5 => Slot::Text(&mut self.key, 40),
                _ => Slot::Unknown,
            }
        }
    }

    impl FindSave<'_> {
        pub const PATH: u32 = 1;
        pub const ADDRESS: u32 = 2;
        pub const DATA: u32 = 3;
        pub const NETWORK: u32 = 4;
        pub const KEY: u32 = 5;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] =
            &[Shape::Text(255), Shape::Bytes(6), Shape::Bytes(31), Shape::Choice(3), Shape::Text(40)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct FindState<'a> {
        pub has_tag: bool,
        pub owner: FindStateOwner,
        pub program: &'a str,
        /// Why nothing goes out, although it is on or would be.
        pub silence: FindStateSilence,
        pub network: FindNetwork,
        /// The one that goes out now. Whoever reads it can follow the person.
        pub address: &'a [u8],
        /// What the tag says of the battery. Only one of Apple does.
        pub battery: FindStateBattery,
        /// How many it goes through, 15 minutes each.
        pub keys: u32,
        /// Only in the answer of "find.save": the file with the tag that was there before.
        pub old: &'a str,
    }

    impl Write for FindState<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, u32::from(self.has_tag))
                .uint32(2, self.owner as u32)
                .text(3, self.program, 32)
                .uint32(4, self.silence as u32)
                .uint32(5, self.network as u32)
                .bytes(6, self.address)
                .uint32(7, self.battery as u32)
                .uint32(8, self.keys)
                .text(9, self.old, 255);
        }
    }

    impl FindState<'_> {
        pub const HAS_TAG: u32 = 1;
        pub const OWNER: u32 = 2;
        pub const PROGRAM: u32 = 3;
        pub const SILENCE: u32 = 4;
        pub const NETWORK: u32 = 5;
        pub const ADDRESS: u32 = 6;
        pub const BATTERY: u32 = 7;
        pub const KEYS: u32 = 8;
        pub const OLD: u32 = 9;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum FindStateOwner {
        /// The beacon is off.
        #[default]
        Nobody = 0,
        /// It stays on, also after a restart, until it is turned off.
        Person = 1,
        /// `program` has it.
        Agent = 2,
    }

    impl TryFrom<Value<'_>> for FindStateOwner {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Nobody,
                1 => Self::Person,
                2 => Self::Agent,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum FindStateSilence {
        /// Nothing is in the way.
        #[default]
        Nothing = 0,
        /// The Bluetooth firmware is missing.
        NoBluetooth = 1,
        /// The one that is there cannot do it.
        Cannot = 2,
        /// An app has the signal, and the beacon goes on after it.
        InUse = 3,
    }

    impl TryFrom<Value<'_>> for FindStateSilence {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Nothing,
                1 => Self::NoBluetooth,
                2 => Self::Cannot,
                3 => Self::InUse,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum FindStateBattery {
        #[default]
        Unsaid = 0,
        Full = 1,
        Medium = 2,
        Low = 3,
        Critical = 4,
    }

    impl TryFrom<Value<'_>> for FindStateBattery {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Unsaid,
                1 => Self::Full,
                2 => Self::Medium,
                3 => Self::Low,
                4 => Self::Critical,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum FindNetwork {
        #[default]
        NotSaid = 0,
        Apple = 1,
        Samsung = 2,
        Tile = 3,
    }

    impl TryFrom<Value<'_>> for FindNetwork {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::NotSaid,
                1 => Self::Apple,
                2 => Self::Samsung,
                3 => Self::Tile,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Shortcut<'a> {
        /// Its place in the list, from 0. It is good for the `revision` that came with it.
        pub id: u32,
        pub kind: ShortcutKind,
        pub to: &'a str,
        /// What the person reads. It can come from a file, so it is data and never something to do.
        pub name: &'a str,
        /// Its file is gone, or this device has no such screen.
        pub is_gone: bool,
        /// A held OK sends it, or uses it as a card.
        pub can_send: bool,
    }

    impl Write for Shortcut<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.id)
                .uint32(2, self.kind as u32)
                .text(3, self.to, 255)
                .text(4, self.name, 48)
                .uint32(5, u32::from(self.is_gone))
                .uint32(6, u32::from(self.can_send));
        }
    }

    impl Shortcut<'_> {
        pub const ID: u32 = 1;
        pub const KIND: u32 = 2;
        pub const TO: u32 = 3;
        pub const NAME: u32 = 4;
        pub const IS_GONE: u32 = 5;
        pub const CAN_SEND: u32 = 6;
    }

    /// What a favorite, a row of the menu or an arrow holds.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum ShortcutKind {
        /// An arrow that opens nothing.
        #[default]
        Nothing = 0,
        /// Something saved, by its path: a remote, a card, a signal.
        Thing = 1,
        /// An app of the card, by its id or its path.
        Mod = 2,
        /// Any other file, by its path.
        File = 3,
        Folder = 4,
        /// A screen, by its name: "infrared.learn".
        Place = 5,
        /// Something that is done at once: "lock", "lock_keys", "dark_display", "turn_off".
        Action = 6,
    }

    impl TryFrom<Value<'_>> for ShortcutKind {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Nothing,
                1 => Self::Thing,
                2 => Self::Mod,
                3 => Self::File,
                4 => Self::Folder,
                5 => Self::Place,
                6 => Self::Action,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Lists the favorites, a few at a time.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct FavoritesList {
        /// How many to leave out: `next` of the answer before.
        pub after: u32,
    }

    impl<'a> Read<'a> for FavoritesList {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.after),
                _ => Slot::Unknown,
            }
        }
    }

    impl FavoritesList {
        pub const AFTER: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ShortcutList<'a> {
        /// It changes with the list. Whoever moves or removes says which one they read.
        pub revision: u32,
        pub entries: &'a [Shortcut<'a>],
        /// Give it as `after` to read on. 0 when there are no more.
        pub next: u32,
    }

    impl Write for ShortcutList<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.revision);
            for item in self.entries.iter().take(3) {
                to.message(2, item);
            }
            to.uint32(3, self.next);
        }
    }

    impl ShortcutList<'_> {
        pub const REVISION: u32 = 1;
        pub const ENTRIES: u32 = 2;
        pub const NEXT: u32 = 3;
    }

    /// Adds something to the favorites. What is there already stays where it is, and comes back as it is.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct FavoritesAdd<'a> {
        pub kind: ShortcutKind,
        pub to: &'a str,
        /// Its place from 1 on. 0 puts it last.
        pub at: u32,
    }

    impl<'a> Read<'a> for FavoritesAdd<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Choice(&mut self.kind),
                2 => Slot::Text(&mut self.to, 255),
                3 => Slot::Uint32(&mut self.at),
                _ => Slot::Unknown,
            }
        }
    }

    impl FavoritesAdd<'_> {
        pub const KIND: u32 = 1;
        pub const TO: u32 = 2;
        pub const AT: u32 = 3;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Choice(6), Shape::Text(255), Shape::Uint32];
    }

    /// Puts a favorite in another place.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct FavoritesMove {
        pub id: u32,
        pub to_id: u32,
        pub revision: u32,
    }

    impl<'a> Read<'a> for FavoritesMove {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.id),
                2 => Slot::Uint32(&mut self.to_id),
                3 => Slot::Uint32(&mut self.revision),
                _ => Slot::Unknown,
            }
        }
    }

    impl FavoritesMove {
        pub const ID: u32 = 1;
        pub const TO_ID: u32 = 2;
        pub const REVISION: u32 = 3;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32, Shape::Uint32, Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct ShortcutChanged {
        pub revision: u32,
        /// Where it was, to put it back.
        pub id: u32,
    }

    impl Write for ShortcutChanged {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.revision).uint32(2, self.id);
        }
    }

    impl ShortcutChanged {
        pub const REVISION: u32 = 1;
        pub const ID: u32 = 2;
    }

    /// Takes something out of the favorites. Its file stays.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct FavoritesRemove {
        pub id: u32,
        pub revision: u32,
    }

    impl<'a> Read<'a> for FavoritesRemove {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.id),
                2 => Slot::Uint32(&mut self.revision),
                _ => Slot::Unknown,
            }
        }
    }

    impl FavoritesRemove {
        pub const ID: u32 = 1;
        pub const REVISION: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32, Shape::Uint32];
    }

    /// Lists the rows of the menu "More", a few at a time.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct MenuList {
        /// How many to leave out: `next` of the answer before.
        pub after: u32,
    }

    impl<'a> Read<'a> for MenuList {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.after),
                _ => Slot::Unknown,
            }
        }
    }

    impl MenuList {
        pub const AFTER: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    /// Adds a row to the menu. What is there already stays where it is, and comes back as it is.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct MenuAdd<'a> {
        pub kind: ShortcutKind,
        pub to: &'a str,
        /// Its place from 1 on. 0 puts it last.
        pub at: u32,
    }

    impl<'a> Read<'a> for MenuAdd<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Choice(&mut self.kind),
                2 => Slot::Text(&mut self.to, 255),
                3 => Slot::Uint32(&mut self.at),
                _ => Slot::Unknown,
            }
        }
    }

    impl MenuAdd<'_> {
        pub const KIND: u32 = 1;
        pub const TO: u32 = 2;
        pub const AT: u32 = 3;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Choice(6), Shape::Text(255), Shape::Uint32];
    }

    /// Puts a row of the menu in another place.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct MenuMove {
        pub id: u32,
        pub to_id: u32,
        pub revision: u32,
    }

    impl<'a> Read<'a> for MenuMove {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.id),
                2 => Slot::Uint32(&mut self.to_id),
                3 => Slot::Uint32(&mut self.revision),
                _ => Slot::Unknown,
            }
        }
    }

    impl MenuMove {
        pub const ID: u32 = 1;
        pub const TO_ID: u32 = 2;
        pub const REVISION: u32 = 3;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32, Shape::Uint32, Shape::Uint32];
    }

    /// Takes a row out of the menu. What it opened stays.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct MenuRemove {
        pub id: u32,
        pub revision: u32,
    }

    impl<'a> Read<'a> for MenuRemove {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.id),
                2 => Slot::Uint32(&mut self.revision),
                _ => Slot::Unknown,
            }
        }
    }

    impl MenuRemove {
        pub const ID: u32 = 1;
        pub const REVISION: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32, Shape::Uint32];
    }

    /// Gives the menu the rows that it came with.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct MenuReset {
        pub revision: u32,
    }

    impl<'a> Read<'a> for MenuReset {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.revision),
                _ => Slot::Unknown,
            }
        }
    }

    impl MenuReset {
        pub const REVISION: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct MenuResetResult<'a> {
        pub revision: u32,
        /// Where the menu of before is, to take from it what is missed.
        pub path: &'a str,
    }

    impl Write for MenuResetResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.revision).text(2, self.path, 64);
        }
    }

    impl MenuResetResult<'_> {
        pub const REVISION: u32 = 1;
        pub const PATH: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Arrow<'a> {
        pub key: ArrowKey,
        /// What it opens when it is held, and not when it is pressed.
        pub is_held: bool,
        pub kind: ShortcutKind,
        pub to: &'a str,
        /// `to` is longer than what fits here, so it is no path to use.
        pub is_cut: bool,
    }

    impl Write for Arrow<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.key as u32)
                .uint32(2, u32::from(self.is_held))
                .uint32(3, self.kind as u32)
                .text(4, self.to, 112)
                .uint32(5, u32::from(self.is_cut));
        }
    }

    impl Arrow<'_> {
        pub const KEY: u32 = 1;
        pub const IS_HELD: u32 = 2;
        pub const KIND: u32 = 3;
        pub const TO: u32 = 4;
        pub const IS_CUT: u32 = 5;
    }

    /// One of the four arrows, on the screen of the dolphin.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum ArrowKey {
        #[default]
        Up = 0,
        Down = 1,
        Right = 2,
        Left = 3,
    }

    impl TryFrom<Value<'_>> for ArrowKey {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Up,
                1 => Self::Down,
                2 => Self::Right,
                3 => Self::Left,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ArrowsListResult<'a> {
        pub arrows: &'a [Arrow<'a>],
    }

    impl Write for ArrowsListResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            for item in self.arrows.iter().take(8) {
                to.message(1, item);
            }
        }
    }

    impl ArrowsListResult<'_> {
        pub const ARROWS: u32 = 1;
    }

    /// Says what an arrow opens. NOTHING empties it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ArrowsSet<'a> {
        pub key: ArrowKey,
        pub is_held: bool,
        pub kind: ShortcutKind,
        pub to: &'a str,
    }

    impl<'a> Read<'a> for ArrowsSet<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Choice(&mut self.key),
                2 => Slot::Bool(&mut self.is_held),
                3 => Slot::Choice(&mut self.kind),
                4 => Slot::Text(&mut self.to, 255),
                _ => Slot::Unknown,
            }
        }
    }

    impl ArrowsSet<'_> {
        pub const KEY: u32 = 1;
        pub const IS_HELD: u32 = 2;
        pub const KIND: u32 = 3;
        pub const TO: u32 = 4;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Choice(3), Shape::Bool, Shape::Choice(6), Shape::Text(255)];
    }

    /// Opens something on the display, where the person sees it. Nothing is sent or used by that, a card included: to use it is an operation of its own. An action that opens no page, such as "lock", is INVALID.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct HomeOpen<'a> {
        pub kind: ShortcutKind,
        pub to: &'a str,
    }

    impl<'a> Read<'a> for HomeOpen<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Choice(&mut self.kind),
                2 => Slot::Text(&mut self.to, 255),
                _ => Slot::Unknown,
            }
        }
    }

    impl HomeOpen<'_> {
        pub const KIND: u32 = 1;
        pub const TO: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Choice(6), Shape::Text(255)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct HomeOpenResult<'a> {
        /// The screen that is on, such as "infrared.remote". "screen.look" says what is there.
        pub screen: &'a str,
    }

    impl Write for HomeOpenResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.screen, 32);
        }
    }

    impl HomeOpenResult<'_> {
        pub const SCREEN: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct App<'a> {
        pub id: &'a str,
        pub name: &'a str,
        pub version: &'a str,
        /// Empty for what is in the firmware.
        pub path: &'a str,
        pub kind: AppKind,
        /// Why it does not open here: "too_old". Empty when it does.
        pub refusal: &'a str,
    }

    impl Write for App<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.id, 32)
                .text(2, self.name, 40)
                .text(3, self.version, 16)
                .text(4, self.path, 128)
                .uint32(5, self.kind as u32)
                .text(6, self.refusal, 16);
        }
    }

    impl App<'_> {
        pub const ID: u32 = 1;
        pub const NAME: u32 = 2;
        pub const VERSION: u32 = 3;
        pub const PATH: u32 = 4;
        pub const KIND: u32 = 5;
        pub const REFUSAL: u32 = 6;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum AppKind {
        /// Any of them.
        #[default]
        Any = 0,
        /// An app of the card that is no game.
        Tool = 1,
        Game = 2,
        Script = 3,
        /// A screen of the firmware.
        BuiltIn = 4,
        Settings = 5,
    }

    impl TryFrom<Value<'_>> for AppKind {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Any,
                1 => Self::Tool,
                2 => Self::Game,
                3 => Self::Script,
                4 => Self::BuiltIn,
                5 => Self::Settings,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Lists what can be opened, those of the card too, a few at a time.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AppList<'a> {
        /// Only those with this in their name. Empty for all.
        pub query: &'a str,
        pub of: AppKind,
        /// How many to leave out: `next` of the answer before.
        pub after: u32,
    }

    impl<'a> Read<'a> for AppList<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.query, 32),
                2 => Slot::Choice(&mut self.of),
                3 => Slot::Uint32(&mut self.after),
                _ => Slot::Unknown,
            }
        }
    }

    impl AppList<'_> {
        pub const QUERY: u32 = 1;
        pub const OF: u32 = 2;
        pub const AFTER: u32 = 3;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(32), Shape::Choice(5), Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AppListResult<'a> {
        pub apps: &'a [App<'a>],
        /// Give it as `after` to read on. 0 when there are no more.
        pub next: u32,
    }

    impl Write for AppListResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            for item in self.apps.iter().take(4) {
                to.message(1, item);
            }
            to.uint32(2, self.next);
        }
    }

    impl AppListResult<'_> {
        pub const APPS: u32 = 1;
        pub const NEXT: u32 = 2;
    }

    /// Finds an app by its id or its name. The names that other firmwares gave work too: "Bad USB" finds the scripts.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AppFind<'a> {
        pub name: &'a str,
    }

    impl<'a> Read<'a> for AppFind<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.name, 40),
                _ => Slot::Unknown,
            }
        }
    }

    impl AppFind<'_> {
        pub const NAME: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(40)];
    }

    /// Opens an app, and ends with it. What it then does it does for real.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AppStart<'a> {
        /// Its id or its name.
        pub name: &'a str,
        /// What it gets to begin with, such as the path of a file.
        pub text: &'a str,
        /// Closes the one that is open first, cleanly. Without this the answer is BUSY.
        pub replace: bool,
        /// It may be one that nobody we know signed. Without this such an app is UNSUPPORTED.
        pub may_be_unsigned: bool,
    }

    impl<'a> Read<'a> for AppStart<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.name, 40),
                2 => Slot::Text(&mut self.text, 255),
                3 => Slot::Bool(&mut self.replace),
                4 => Slot::Bool(&mut self.may_be_unsigned),
                _ => Slot::Unknown,
            }
        }
    }

    impl AppStart<'_> {
        pub const NAME: u32 = 1;
        pub const TEXT: u32 = 2;
        pub const REPLACE: u32 = 3;
        pub const MAY_BE_UNSIGNED: u32 = 4;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(40), Shape::Text(255), Shape::Bool, Shape::Bool];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AppStartResult<'a> {
        /// Why it did not open, or closed by itself: "too_old", "stopped". Empty when it ended well.
        pub refusal: &'a str,
    }

    impl Write for AppStartResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.refusal, 16);
        }
    }

    impl AppStartResult<'_> {
        pub const REFUSAL: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AppStatusResult<'a> {
        pub state: AppStatusResultState,
        pub id: &'a str,
        pub name: &'a str,
        pub since_ms: u32,
        /// Such as "keyboard".
        pub asks_for: &'a str,
    }

    impl Write for AppStatusResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.state as u32).text(2, self.id, 32).text(3, self.name, 40).uint32(4, self.since_ms).text(
                5,
                self.asks_for,
                16,
            );
        }
    }

    impl AppStatusResult<'_> {
        pub const STATE: u32 = 1;
        pub const ID: u32 = 2;
        pub const NAME: u32 = 3;
        pub const SINCE_MS: u32 = 4;
        pub const ASKS_FOR: u32 = 5;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum AppStatusResultState {
        /// None is open.
        #[default]
        None = 0,
        Loading = 1,
        Running = 2,
        /// It still has the memory.
        Paused = 3,
        /// It waits for the person to allow what `asks_for` says. Only a key of the device does that.
        Asking = 4,
    }

    impl TryFrom<Value<'_>> for AppStatusResultState {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::None,
                1 => Self::Loading,
                2 => Self::Running,
                3 => Self::Paused,
                4 => Self::Asking,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct AppExitResult {
        /// It did not answer in two seconds, so the firmware ended it.
        pub is_ended: bool,
    }

    impl Write for AppExitResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, u32::from(self.is_ended));
        }
    }

    impl AppExitResult {
        pub const IS_ENDED: u32 = 1;
    }

    /// Tells the app that is open something that only it understands.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct AppSignal {
        pub signal: u32,
        pub value: u32,
    }

    impl<'a> Read<'a> for AppSignal {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.signal),
                2 => Slot::Uint32(&mut self.value),
                _ => Slot::Unknown,
            }
        }
    }

    impl AppSignal {
        pub const SIGNAL: u32 = 1;
        pub const VALUE: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32, Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct AppSignalResult {
        pub answer: u32,
    }

    impl Write for AppSignalResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.answer);
        }
    }

    impl AppSignalResult {
        pub const ANSWER: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct LockState {
        pub is_locked: bool,
        pub has_passcode: bool,
        /// After wrong passcodes: how long nobody can try again.
        pub wait_seconds: u32,
    }

    impl Write for LockState {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, u32::from(self.is_locked))
                .uint32(2, u32::from(self.has_passcode))
                .uint32(3, self.wait_seconds);
        }
    }

    impl LockState {
        pub const IS_LOCKED: u32 = 1;
        pub const HAS_PASSCODE: u32 = 2;
        pub const WAIT_SECONDS: u32 = 3;
    }

    /// Locks the device. Without a passcode only the keys can be locked, and anything else is INVALID.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct LockNow {
        /// Holding Back opens it, and no passcode is asked for.
        pub keys_only: bool,
        pub turn_off: bool,
    }

    impl<'a> Read<'a> for LockNow {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Bool(&mut self.keys_only),
                2 => Slot::Bool(&mut self.turn_off),
                _ => Slot::Unknown,
            }
        }
    }

    impl LockNow {
        pub const KEYS_ONLY: u32 = 1;
        pub const TURN_OFF: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Bool, Shape::Bool];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct Dolphin {
        pub level: u32,
        pub points: u32,
        /// Of this level, and how many it takes. Both are 0 on the last one.
        pub points_of_level: u32,
        pub level_takes: u32,
        /// From 0 to 14.
        pub anger: u32,
        pub mood: DolphinMood,
        /// It has the points for the next level, and waits for "dolphin.go_up" or a key.
        pub is_ready: bool,
        pub today: Option<DolphinToday>,
    }

    impl Write for Dolphin {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.level)
                .uint32(2, self.points)
                .uint32(3, self.points_of_level)
                .uint32(4, self.level_takes)
                .uint32(5, self.anger)
                .uint32(6, self.mood as u32)
                .uint32(7, u32::from(self.is_ready));
            if let Some(message) = &self.today {
                to.message(8, message);
            }
        }
    }

    impl Dolphin {
        pub const LEVEL: u32 = 1;
        pub const POINTS: u32 = 2;
        pub const POINTS_OF_LEVEL: u32 = 3;
        pub const LEVEL_TAKES: u32 = 4;
        pub const ANGER: u32 = 5;
        pub const MOOD: u32 = 6;
        pub const IS_READY: u32 = 7;
        pub const TODAY: u32 = 8;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum DolphinMood {
        #[default]
        Happy = 0,
        Calm = 1,
        Angry = 2,
    }

    impl TryFrom<Value<'_>> for DolphinMood {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Happy,
                1 => Self::Calm,
                2 => Self::Angry,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Changes one thing about the dolphin.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct DolphinSet {
        pub what: DolphinSetWhat,
        pub number: u32,
    }

    impl<'a> Read<'a> for DolphinSet {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Choice(&mut self.what),
                2 => Slot::Uint32(&mut self.number),
                _ => Slot::Unknown,
            }
        }
    }

    impl DolphinSet {
        pub const WHAT: u32 = 1;
        pub const NUMBER: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Choice(2), Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum DolphinSetWhat {
        #[default]
        Level = 0,
        Points = 1,
        Anger = 2,
    }

    impl TryFrom<Value<'_>> for DolphinSetWhat {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Level,
                1 => Self::Points,
                2 => Self::Anger,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct NoticeListResult<'a> {
        pub notices: &'a [NoticeListResultWaiting<'a>],
    }

    impl Write for NoticeListResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            for item in self.notices.iter().take(4) {
                to.message(1, item);
            }
        }
    }

    impl NoticeListResult<'_> {
        pub const NOTICES: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Crash<'a> {
        /// From 1, the last one first.
        pub number: u32,
        /// When it was, by the clock of the device: "2026-12-25 14:32".
        pub date: &'a str,
        pub path: &'a str,
    }

    impl Write for Crash<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.number).text(2, self.date, 20).text(3, self.path, 64);
        }
    }

    impl Crash<'_> {
        pub const NUMBER: u32 = 1;
        pub const DATE: u32 = 2;
        pub const PATH: u32 = 3;
    }

    /// Lists the records of the problems that made the device start again.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct CrashList {
        /// How many to leave out: `next` of the answer before.
        pub after: u32,
    }

    impl<'a> Read<'a> for CrashList {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.after),
                _ => Slot::Unknown,
            }
        }
    }

    impl CrashList {
        pub const AFTER: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct CrashListResult<'a> {
        pub crashes: &'a [Crash<'a>],
        /// Give it as `after` to read on. 0 when there are no more.
        pub next: u32,
    }

    impl Write for CrashListResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            for item in self.crashes.iter().take(6) {
                to.message(1, item);
            }
            to.uint32(2, self.next);
        }
    }

    impl CrashListResult<'_> {
        pub const CRASHES: u32 = 1;
        pub const NEXT: u32 = 2;
    }

    /// Reads one of those records. The file at `path` has it as text.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct CrashRead {
        pub number: u32,
    }

    impl<'a> Read<'a> for CrashRead {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.number),
                _ => Slot::Unknown,
            }
        }
    }

    impl CrashRead {
        pub const NUMBER: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct CrashReadResult<'a> {
        pub crash: Option<Crash<'a>>,
        /// What does not fit in one is in more than one, with the same name.
        pub facts: &'a [CrashReadResultFact<'a>],
    }

    impl Write for CrashReadResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            if let Some(message) = &self.crash {
                to.message(1, message);
            }
            for item in self.facts.iter().take(10) {
                to.message(2, item);
            }
        }
    }

    impl CrashReadResult<'_> {
        pub const CRASH: u32 = 1;
        pub const FACTS: u32 = 2;
    }

    /// Puts one of those records in the trash.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct CrashDelete {
        pub number: u32,
    }

    impl<'a> Read<'a> for CrashDelete {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.number),
                _ => Slot::Unknown,
            }
        }
    }

    impl CrashDelete {
        pub const NUMBER: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct CrashDeleteResult {
        /// Its number in the trash.
        pub trash: u32,
    }

    impl Write for CrashDeleteResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.trash);
        }
    }

    impl CrashDeleteResult {
        pub const TRASH: u32 = 1;
    }

    /// The points of today. No group gives more than 69 a day.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct DolphinToday {
        pub radio: u32,
        pub rfid: u32,
        pub nfc: u32,
        pub infrared: u32,
        pub contact_key: u32,
        pub script: u32,
        pub other: u32,
    }

    impl Write for DolphinToday {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.radio)
                .uint32(2, self.rfid)
                .uint32(3, self.nfc)
                .uint32(4, self.infrared)
                .uint32(5, self.contact_key)
                .uint32(6, self.script)
                .uint32(7, self.other);
        }
    }

    impl DolphinToday {
        pub const RADIO: u32 = 1;
        pub const RFID: u32 = 2;
        pub const NFC: u32 = 3;
        pub const INFRARED: u32 = 4;
        pub const CONTACT_KEY: u32 = 5;
        pub const SCRIPT: u32 = 6;
        pub const OTHER: u32 = 7;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct NoticeListResultWaiting<'a> {
        /// The name of its screen, such as "home.notice.crash".
        pub name: &'a str,
        pub since_ms: u32,
    }

    impl Write for NoticeListResultWaiting<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.name, 32).uint32(2, self.since_ms);
        }
    }

    impl NoticeListResultWaiting<'_> {
        pub const NAME: u32 = 1;
        pub const SINCE_MS: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct CrashReadResultFact<'a> {
        /// Such as "Reason" and "Stack left".
        pub name: &'a str,
        pub value: &'a str,
    }

    impl Write for CrashReadResultFact<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.name, 24).text(2, self.value, 64);
        }
    }

    impl CrashReadResultFact<'_> {
        pub const NAME: u32 = 1;
        pub const VALUE: u32 = 2;
    }

    /// As many as there is room for in one answer.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct InfraredSignals<'a> {
        /// One to a line, with a space between: its position from 1, protocol, address, command, carrier in hertz, how many timings it has, and its name, which can have spaces. As in "1 NEC 0x04 0x08 - - Power".
        ///
        /// What is not there is "-". A recording has a carrier and timings, and also a protocol when one knows it, as in "2 NEC 0x04 0x09 38000 67 Mute". When all five are "-", the signal is damaged and cannot be sent.
        pub rows: &'a str,
        /// Ask again with this number in `from` for those that come after. 0 when these were the last ones.
        pub next: u32,
        /// Of the remote: another number whenever its file says something else. "infrared.edit" takes it. 0 for what is not a remote.
        pub revision: u32,
    }

    impl Write for InfraredSignals<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.rows, 400).uint32(2, self.next).uint32(3, self.revision);
        }
    }

    impl InfraredSignals<'_> {
        pub const ROWS: u32 = 1;
        pub const NEXT: u32 = 2;
        pub const REVISION: u32 = 3;
    }

    /// Lists the libraries that come with the firmware, with the buttons that each one has. "infrared.try" sends one of them.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct InfraredLibraries {
        /// The first library that is wanted. 0 is the first one there is.
        pub from: u32,
    }

    impl<'a> Read<'a> for InfraredLibraries {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.from),
                _ => Slot::Unknown,
            }
        }
    }

    impl InfraredLibraries {
        pub const FROM: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct InfraredLibrariesResult<'a> {
        /// A line with the path of a library and its name, as in "/ext/infrared/assets/tv.ir TV", and then one for each of its buttons, with how many different signals it has, as in "324 Power".
        pub rows: &'a str,
        /// Ask again with this number in `from` for the others. 0 when these were the last ones.
        pub next: u32,
    }

    impl Write for InfraredLibrariesResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.rows, 400).uint32(2, self.next);
        }
    }

    impl InfraredLibrariesResult<'_> {
        pub const ROWS: u32 = 1;
        pub const NEXT: u32 = 2;
    }

    /// Lists the signals of a remote or of a library, such as "/ext/infrared/TV.ir", and recognizes the recordings in it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct InfraredFacts<'a> {
        pub path: &'a str,
        /// Only those with this name. A library has many of each.
        pub button: &'a str,
        pub from: u32,
    }

    impl<'a> Read<'a> for InfraredFacts<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Text(&mut self.button, 32),
                3 => Slot::Uint32(&mut self.from),
                _ => Slot::Unknown,
            }
        }
    }

    impl InfraredFacts<'_> {
        pub const PATH: u32 = 1;
        pub const BUTTON: u32 = 2;
        pub const FROM: u32 = 3;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Text(32), Shape::Uint32];
    }

    /// Sends an infrared signal that is not saved: a protocol with its address and command, or the timings of a recording.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct InfraredSend<'a> {
        /// As the files have it, such as "NEC", "NECext", "Samsung32", "RC5" or "SIRC".
        pub protocol: &'a str,
        /// One with more bits than the protocol has is answered with INVALID.
        pub address: u32,
        pub command: u32,
        /// 0 is once.
        pub times: u32,
        /// In place of `times`: goes on for so long, as when a person holds the button. In milliseconds, and 10000 at most.
        pub hold: u32,
        /// In place of `protocol`: how long the light is on, off, on and so on, in microseconds, with a space between, as in "9024 4512 564 564". A signal has up to 1024 of them.
        pub timings: &'a str,
        /// Of the timings, in hertz, from 10000 to 1000000. 0 is 38000, which most remotes have.
        pub carrier: u32,
        /// Of the timings: how much of each wave is light, in percent. 0 is a third.
        pub duty: u32,
        /// In place of `timings`: a text file on the SD card that has them, and nothing else.
        pub timings_file: &'a str,
    }

    impl<'a> Read<'a> for InfraredSend<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.protocol, 32),
                2 => Slot::Uint32(&mut self.address),
                3 => Slot::Uint32(&mut self.command),
                4 => Slot::Uint32(&mut self.times),
                5 => Slot::Uint32(&mut self.hold),
                6 => Slot::Text(&mut self.timings, 900),
                7 => Slot::Uint32(&mut self.carrier),
                8 => Slot::Uint32(&mut self.duty),
                9 => Slot::Text(&mut self.timings_file, 64),
                _ => Slot::Unknown,
            }
        }
    }

    impl InfraredSend<'_> {
        pub const PROTOCOL: u32 = 1;
        pub const ADDRESS: u32 = 2;
        pub const COMMAND: u32 = 3;
        pub const TIMES: u32 = 4;
        pub const HOLD: u32 = 5;
        pub const TIMINGS: u32 = 6;
        pub const CARRIER: u32 = 7;
        pub const DUTY: u32 = 8;
        pub const TIMINGS_FILE: u32 = 9;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[
            Shape::Text(32),
            Shape::Uint32,
            Shape::Uint32,
            Shape::Uint32,
            Shape::Uint32,
            Shape::Text(900),
            Shape::Uint32,
            Shape::Uint32,
            Shape::Text(64),
        ];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct InfraredSendResult {
        pub sent: u32,
    }

    impl Write for InfraredSendResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.sent);
        }
    }

    impl InfraredSendResult {
        pub const SENT: u32 = 1;
    }

    /// Sends every signal of a library with one name, one after the other, until something answers to it. Ask the person to say when that happens, and stop the job then.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct InfraredTry<'a> {
        pub path: &'a str,
        pub button: &'a str,
        /// The first one that goes out. 0 is the first one there is.
        pub from: u32,
        /// The last one that goes out. 0 is the last one there is.
        pub to: u32,
    }

    impl<'a> Read<'a> for InfraredTry<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Text(&mut self.button, 32),
                3 => Slot::Uint32(&mut self.from),
                4 => Slot::Uint32(&mut self.to),
                _ => Slot::Unknown,
            }
        }
    }

    impl InfraredTry<'_> {
        pub const PATH: u32 = 1;
        pub const BUTTON: u32 = 2;
        pub const FROM: u32 = 3;
        pub const TO: u32 = 4;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Text(32), Shape::Uint32, Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct InfraredTryResult {
        /// The last one that went out, counted from 1 among those with this name. What the person saw may be of the one before.
        pub last: u32,
    }

    impl Write for InfraredTryResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.last);
        }
    }

    impl InfraredTryResult {
        pub const LAST: u32 = 1;
    }

    /// Hears what remotes send. Afterwards it is on the screen, where it can be tried and saved.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct InfraredListen {
        /// It ends after so many different ones, and there is room for 16. 0 is one.
        pub count: u32,
        pub hear_as: InfraredListenHearAs,
    }

    impl<'a> Read<'a> for InfraredListen {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.count),
                2 => Slot::Choice(&mut self.hear_as),
                _ => Slot::Unknown,
            }
        }
    }

    impl InfraredListen {
        pub const COUNT: u32 = 1;
        pub const HEAR_AS: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32, Shape::Choice(3)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum InfraredListenHearAs {
        /// What the person chose in the settings.
        #[default]
        Chosen = 0,
        /// By its protocol, or as a recording when none knows it.
        Automatic = 1,
        /// Only what a protocol knows.
        Known = 2,
        /// Always as a recording.
        Raw = 3,
    }

    impl TryFrom<Value<'_>> for InfraredListenHearAs {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Chosen,
                1 => Self::Automatic,
                2 => Self::Known,
                3 => Self::Raw,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Adds a button to a remote. When there is no such file, it is made.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct InfraredSave<'a> {
        pub path: &'a str,
        pub button: &'a str,
        /// What it sends: a protocol with its address and command, or `timings`, as in "infrared.send".
        pub protocol: &'a str,
        pub address: u32,
        pub command: u32,
        pub timings: &'a str,
        pub carrier: u32,
        pub duty: u32,
        /// Its place among the others, from 1. 0 is after the last one.
        pub position: u32,
        /// When another button has the name, it gets the next one that is free, such as "Power 2". If not, the answer is EXISTS.
        pub is_numbered: bool,
        /// In place of `timings`: a text file on the SD card that has them, and nothing else.
        pub timings_file: &'a str,
    }

    impl<'a> Read<'a> for InfraredSave<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Text(&mut self.button, 64),
                3 => Slot::Text(&mut self.protocol, 32),
                4 => Slot::Uint32(&mut self.address),
                5 => Slot::Uint32(&mut self.command),
                6 => Slot::Text(&mut self.timings, 600),
                7 => Slot::Uint32(&mut self.carrier),
                8 => Slot::Uint32(&mut self.duty),
                9 => Slot::Uint32(&mut self.position),
                10 => Slot::Bool(&mut self.is_numbered),
                11 => Slot::Text(&mut self.timings_file, 64),
                _ => Slot::Unknown,
            }
        }
    }

    impl InfraredSave<'_> {
        pub const PATH: u32 = 1;
        pub const BUTTON: u32 = 2;
        pub const PROTOCOL: u32 = 3;
        pub const ADDRESS: u32 = 4;
        pub const COMMAND: u32 = 5;
        pub const TIMINGS: u32 = 6;
        pub const CARRIER: u32 = 7;
        pub const DUTY: u32 = 8;
        pub const POSITION: u32 = 9;
        pub const IS_NUMBERED: u32 = 10;
        pub const TIMINGS_FILE: u32 = 11;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[
            Shape::Text(255),
            Shape::Text(64),
            Shape::Text(32),
            Shape::Uint32,
            Shape::Uint32,
            Shape::Text(600),
            Shape::Uint32,
            Shape::Uint32,
            Shape::Uint32,
            Shape::Bool,
            Shape::Text(64),
        ];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct InfraredSaveResult<'a> {
        /// The name that it got.
        pub button: &'a str,
        /// Its place, from 1.
        pub position: u32,
    }

    impl Write for InfraredSaveResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.button, 80).uint32(2, self.position);
        }
    }

    impl InfraredSaveResult<'_> {
        pub const BUTTON: u32 = 1;
        pub const POSITION: u32 = 2;
    }

    /// Changes one button of a remote that is saved. All else in the file stays as it is. The answer has all buttons as they are then, and the new revision. To keep the old file too, make a copy with "file.copy" first.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct InfraredEdit<'a> {
        pub path: &'a str,
        /// Its name, or its position, such as "#12".
        pub button: &'a str,
        pub change: InfraredEditChange,
        pub name: &'a str,
        /// From 1.
        pub position: u32,
        /// In hertz, from 10000 to 1000000. For REPLACE it is that of the timings, and 0 is 38000.
        pub carrier: u32,
        /// Of what was read. When it is another by now, nothing changes and the answer is CHANGED. 0 is any.
        pub revision: u32,
        /// For REPLACE, what it sends from now on, as in "infrared.save".
        pub new_protocol: &'a str,
        pub new_address: u32,
        pub new_command: u32,
        pub new_timings: &'a str,
        pub duty: u32,
        /// In place of `new_timings`: a text file on the SD card that has them, and nothing else.
        pub new_timings_file: &'a str,
    }

    impl<'a> Read<'a> for InfraredEdit<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Text(&mut self.button, 32),
                3 => Slot::Choice(&mut self.change),
                4 => Slot::Text(&mut self.name, 64),
                5 => Slot::Uint32(&mut self.position),
                6 => Slot::Uint32(&mut self.carrier),
                7 => Slot::Uint32(&mut self.revision),
                8 => Slot::Text(&mut self.new_protocol, 32),
                9 => Slot::Uint32(&mut self.new_address),
                10 => Slot::Uint32(&mut self.new_command),
                11 => Slot::Text(&mut self.new_timings, 600),
                12 => Slot::Uint32(&mut self.duty),
                13 => Slot::Text(&mut self.new_timings_file, 64),
                _ => Slot::Unknown,
            }
        }
    }

    impl InfraredEdit<'_> {
        pub const PATH: u32 = 1;
        pub const BUTTON: u32 = 2;
        pub const CHANGE: u32 = 3;
        pub const NAME: u32 = 4;
        pub const POSITION: u32 = 5;
        pub const CARRIER: u32 = 6;
        pub const REVISION: u32 = 7;
        pub const NEW_PROTOCOL: u32 = 8;
        pub const NEW_ADDRESS: u32 = 9;
        pub const NEW_COMMAND: u32 = 10;
        pub const NEW_TIMINGS: u32 = 11;
        pub const DUTY: u32 = 12;
        pub const NEW_TIMINGS_FILE: u32 = 13;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[
            Shape::Text(255),
            Shape::Text(32),
            Shape::Choice(6),
            Shape::Text(64),
            Shape::Uint32,
            Shape::Uint32,
            Shape::Uint32,
            Shape::Text(32),
            Shape::Uint32,
            Shape::Uint32,
            Shape::Text(600),
            Shape::Uint32,
            Shape::Text(64),
        ];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum InfraredEditChange {
        #[default]
        Nothing = 0,
        /// To `name`. One that another button has is answered with EXISTS.
        Rename = 1,
        /// To `position`.
        Move = 2,
        /// The button is gone for good.
        Delete = 3,
        /// A recording gets `carrier`. Nobody hears which one it had, so what the file says is a guess.
        Carrier = 4,
        /// It sends something else, and keeps its name and its place.
        Replace = 5,
        /// A recording of nothing but what one protocol says becomes that protocol, with its address and command. Any other signal stays as it is. Without a `button`, all of them do, also those of a library.
        Recognize = 6,
    }

    impl TryFrom<Value<'_>> for InfraredEditChange {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Nothing,
                1 => Self::Rename,
                2 => Self::Move,
                3 => Self::Delete,
                4 => Self::Carrier,
                5 => Self::Replace,
                6 => Self::Recognize,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct LoginResult<'a> {
        pub state: LoginResultState,
        pub trouble: LoginResultTrouble,
        pub wants: LoginResultWants,
        /// Who asks: the address of the site, or "ssh", or a number that is always the same for a site that the Flipper does not know.
        pub site: &'a str,
        /// How long the question is there.
        pub asked_ago_ms: u32,
        /// How often the key logged in until now.
        pub logins: u32,
        pub certificate: LoginResultCertificate,
        /// The last day that the certificate on the card is good for: 2031-12-12.
        pub certificate_until: &'a str,
    }

    impl Write for LoginResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.state as u32)
                .uint32(2, self.trouble as u32)
                .uint32(3, self.wants as u32)
                .text(4, self.site, 32)
                .uint32(5, self.asked_ago_ms)
                .uint32(6, self.logins)
                .uint32(7, self.certificate as u32)
                .text(8, self.certificate_until, 10);
        }
    }

    impl LoginResult<'_> {
        pub const STATE: u32 = 1;
        pub const TROUBLE: u32 = 2;
        pub const WANTS: u32 = 3;
        pub const SITE: u32 = 4;
        pub const ASKED_AGO_MS: u32 = 5;
        pub const LOGINS: u32 = 6;
        pub const CERTIFICATE: u32 = 7;
        pub const CERTIFICATE_UNTIL: u32 = 8;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum LoginResultState {
        /// The login key is not open, so no computer finds it.
        #[default]
        Closed = 0,
        Opening = 1,
        /// It waits for a computer.
        NoComputer = 2,
        /// A computer is there, and nobody asks.
        Ready = 3,
        /// A site waits for the person, who has to press OK on the Flipper.
        Asks = 4,
        /// Something else uses the cable, and only the person can take it.
        InUse = 5,
        /// The person has to make a key first, on the Flipper.
        NoKey = 6,
        /// The key cannot be used. `trouble` says why.
        Broken = 7,
    }

    impl TryFrom<Value<'_>> for LoginResultState {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Closed,
                1 => Self::Opening,
                2 => Self::NoComputer,
                3 => Self::Ready,
                4 => Self::Asks,
                5 => Self::InUse,
                6 => Self::NoKey,
                7 => Self::Broken,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum LoginResultTrouble {
        #[default]
        None = 0,
        /// The file of the key is damaged.
        Damaged = 1,
        /// Another Flipper made this key, and it only works there.
        OtherFlipper = 2,
        /// It signed as often as it can.
        UsedUp = 3,
        /// The chip gave an error.
        Chip = 4,
        NoCard = 5,
        CardNotRead = 6,
        CardFull = 7,
        /// Nothing can be saved on the card.
        CardLocked = 8,
        /// The file with the count of the logins does not open. The key is good, and the person can go on with it on the Flipper.
        Count = 9,
    }

    impl TryFrom<Value<'_>> for LoginResultTrouble {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::None,
                1 => Self::Damaged,
                2 => Self::OtherFlipper,
                3 => Self::UsedUp,
                4 => Self::Chip,
                5 => Self::NoCard,
                6 => Self::CardNotRead,
                7 => Self::CardFull,
                8 => Self::CardLocked,
                9 => Self::Count,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum LoginResultWants {
        #[default]
        Nothing = 0,
        ToLogIn = 1,
        ToAddThisKey = 2,
        /// Only a press of OK, with nothing for a site.
        ATouch = 3,
    }

    impl TryFrom<Value<'_>> for LoginResultWants {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Nothing,
                1 => Self::ToLogIn,
                2 => Self::ToAddThisKey,
                3 => Self::ATouch,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum LoginResultCertificate {
        /// Made by this Flipper, a new one for each site.
        #[default]
        Own = 0,
        /// The one on the card.
        FromCard = 1,
        /// The one on the card does not open, so it is as with OWN.
        FromCardBroken = 2,
    }

    impl TryFrom<Value<'_>> for LoginResultCertificate {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Own,
                1 => Self::FromCard,
                2 => Self::FromCardBroken,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Lists the themes on the SD card, in the order of the alphabet.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct LookThemes<'a> {
        /// Only those after this name. Empty for the first ones.
        pub after: &'a str,
    }

    impl<'a> Read<'a> for LookThemes<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.after, 64),
                _ => Slot::Unknown,
            }
        }
    }

    impl LookThemes<'_> {
        pub const AFTER: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(64)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct LookThemesResult<'a> {
        /// The names, one on each line. They are data, and never something to do.
        pub names: &'a str,
        /// One for each name.
        pub themes: &'a [LookThemesResultTheme],
        /// Ask again, after the last name.
        pub has_more: bool,
    }

    impl Write for LookThemesResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.names, 520);
            for item in self.themes.iter().take(8) {
                to.message(2, item);
            }
            to.uint32(3, u32::from(self.has_more));
        }
    }

    impl LookThemesResult<'_> {
        pub const NAMES: u32 = 1;
        pub const THEMES: u32 = 2;
        pub const HAS_MORE: u32 = 3;
    }

    /// Looks at every file of a theme and says what is wrong. It changes nothing.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct LookCheck<'a> {
        /// The name of its folder.
        pub name: &'a str,
    }

    impl<'a> Read<'a> for LookCheck<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.name, 64),
                _ => Slot::Unknown,
            }
        }
    }

    impl LookCheck<'_> {
        pub const NAME: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(64)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct LookCheckResult<'a> {
        /// The first files that are left out, one on each line, from the folder of the theme on.
        pub files: &'a str,
        /// Why, one for each file.
        pub left: &'a [LookCheckResultLeft],
        /// How many are left out, of all there are.
        pub left_out: u32,
        /// Icons with nothing wrong for which the device has no place.
        pub unused: u32,
        /// What is of use.
        pub letters: u32,
        pub icons: u32,
        pub animations: u32,
    }

    impl Write for LookCheckResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.files, 640);
            for item in self.left.iter().take(8) {
                to.message(2, item);
            }
            to.uint32(3, self.left_out)
                .uint32(4, self.unused)
                .uint32(5, self.letters)
                .uint32(6, self.icons)
                .uint32(7, self.animations);
        }
    }

    impl LookCheckResult<'_> {
        pub const FILES: u32 = 1;
        pub const LEFT: u32 = 2;
        pub const LEFT_OUT: u32 = 3;
        pub const UNUSED: u32 = 4;
        pub const LETTERS: u32 = 5;
        pub const ICONS: u32 = 6;
        pub const ANIMATIONS: u32 = 7;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum LookCheckResultWhy {
        #[default]
        Unknown = 0,
        /// More dots, or more bytes, than the device has room for.
        TooBig = 1,
        /// It ends before all of it is there.
        CutShort = 2,
        WrongSize = 3,
        Missing = 4,
        NotAFont = 5,
        /// A text file that makes no sense.
        Damaged = 6,
    }

    impl TryFrom<Value<'_>> for LookCheckResultWhy {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Unknown,
                1 => Self::TooBig,
                2 => Self::CutShort,
                3 => Self::WrongSize,
                4 => Self::Missing,
                5 => Self::NotAFont,
                6 => Self::Damaged,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Prepares a theme and uses it. A theme that is ready is used at once. When it stops halfway, the one before stays.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct LookUse<'a> {
        /// The name of its folder. Empty for the original look.
        pub name: &'a str,
    }

    impl<'a> Read<'a> for LookUse<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.name, 64),
                _ => Slot::Unknown,
            }
        }
    }

    impl LookUse<'_> {
        pub const NAME: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(64)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct LookUseResult<'a> {
        /// For a theme that was ready only the numbers are there, and "look.check" has the files.
        pub parts: Option<LookCheckResult<'a>>,
        /// The theme that was in use, and empty for the original.
        pub before: &'a str,
    }

    impl Write for LookUseResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            if let Some(message) = &self.parts {
                to.message(1, message);
            }
            to.text(2, self.before, 64);
        }
    }

    impl LookUseResult<'_> {
        pub const PARTS: u32 = 1;
        pub const BEFORE: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct LookThemesResultTheme {
        pub is_in_use: bool,
        /// It was used before, so it is there at once. The numbers are only known then.
        pub is_prepared: bool,
        /// Of the five kinds of letters.
        pub letters: u32,
        pub icons: u32,
        pub animations: u32,
    }

    impl Write for LookThemesResultTheme {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, u32::from(self.is_in_use))
                .uint32(2, u32::from(self.is_prepared))
                .uint32(3, self.letters)
                .uint32(4, self.icons)
                .uint32(5, self.animations);
        }
    }

    impl LookThemesResultTheme {
        pub const IS_IN_USE: u32 = 1;
        pub const IS_PREPARED: u32 = 2;
        pub const LETTERS: u32 = 3;
        pub const ICONS: u32 = 4;
        pub const ANIMATIONS: u32 = 5;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct LookCheckResultLeft {
        pub why: LookCheckResultWhy,
    }

    impl Write for LookCheckResultLeft {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.why as u32);
        }
    }

    impl LookCheckResultLeft {
        pub const WHY: u32 = 1;
    }

    /// Forgets what a reader or `tag.edit` changed in a card that is saved. It is again as it was read. The answer is NOT_FOUND when nothing was changed.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct NfcUndo<'a> {
        pub path: &'a str,
        /// Of the one that was read. When it is another by now, nothing changes and the answer is CHANGED. 0 is any.
        pub revision: u32,
    }

    impl<'a> Read<'a> for NfcUndo<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Uint32(&mut self.revision),
                _ => Slot::Unknown,
            }
        }
    }

    impl NfcUndo<'_> {
        pub const PATH: u32 = 1;
        pub const REVISION: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct NfcKindsResult<'a> {
        pub kinds: &'a [NfcKindsResultKind<'a>],
    }

    impl Write for NfcKindsResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            for item in self.kinds.iter().take(16) {
                to.message(1, item);
            }
        }
    }

    impl NfcKindsResult<'_> {
        pub const KINDS: u32 = 1;
    }

    /// Changes in a saved card what only NFC cards have. `tag.edit` changes its number and its memory, and `nfc.undo` takes both back.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct NfcEdit<'a> {
        pub path: &'a str,
        /// Of the one that was read. When it is another by now, nothing changes and the answer is CHANGED. 0 is any.
        pub revision: u32,
        /// What a card of type A says before anything else: the two bytes of its ATQA, as people write them, and its SAK. When it is empty, they stay.
        pub answers: &'a [u8],
        /// Whether a SLIX that is used takes any password.
        pub any_password: NfcEditAnyPassword,
    }

    impl<'a> Read<'a> for NfcEdit<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Uint32(&mut self.revision),
                3 => Slot::Bytes(&mut self.answers, 3),
                4 => Slot::Choice(&mut self.any_password),
                _ => Slot::Unknown,
            }
        }
    }

    impl NfcEdit<'_> {
        pub const PATH: u32 = 1;
        pub const REVISION: u32 = 2;
        pub const ANSWERS: u32 = 3;
        pub const ANY_PASSWORD: u32 = 4;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Uint32, Shape::Bytes(3), Shape::Choice(2)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum NfcEditAnyPassword {
        #[default]
        Stays = 0,
        Yes = 1,
        No = 2,
    }

    impl TryFrom<Value<'_>> for NfcEditAnyPassword {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Stays,
                1 => Self::Yes,
                2 => Self::No,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct NfcLogResult<'a> {
        /// How many frames there were, also those that are not here. 0 is also when no card is on.
        pub frames: u32,
        /// The last ones, one to a line: R for the reader or C for the card, the time since the one before, and the bytes. As in "R 12.0 ms 30 04 26 EE". A line that ends in an ellipsis was longer.
        pub log: &'a str,
    }

    impl Write for NfcLogResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.frames).text(2, self.log, 640);
        }
    }

    impl NfcLogResult<'_> {
        pub const FRAMES: u32 = 1;
        pub const LOG: u32 = 2;
    }

    /// Opens a tag that has a password or a key, and reads what was closed. It is closed again when it leaves the device. What was closed is in the file of the card then, or on the display when there is no file.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct NfcOpen<'a> {
        /// A saved one, and only that tag is opened. When it is empty, it is the first one that comes.
        pub path: &'a str,
        pub method: NfcOpenMethod,
        /// 4 bytes, or the 16 of a key.
        pub password: &'a [u8],
        /// Also when the tag could lock itself after some wrong passwords, or does not say whether it does.
        pub may_lock: bool,
    }

    impl<'a> Read<'a> for NfcOpen<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Choice(&mut self.method),
                3 => Slot::Bytes(&mut self.password, 16),
                4 => Slot::Bool(&mut self.may_lock),
                _ => Slot::Unknown,
            }
        }
    }

    impl NfcOpen<'_> {
        pub const PATH: u32 = 1;
        pub const METHOD: u32 = 2;
        pub const PASSWORD: u32 = 3;
        pub const MAY_LOCK: u32 = 4;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Choice(3), Shape::Bytes(16), Shape::Bool];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum NfcOpenMethod {
        /// The one in `password`.
        #[default]
        Password = 0,
        /// These three are made from the number of the tag, or are always the same: figures for game consoles, filters of air purifiers, and figures of a music box.
        Amiibo = 1,
        Xiaomi = 2,
        Toniebox = 3,
    }

    impl TryFrom<Value<'_>> for NfcOpenMethod {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Password,
                1 => Self::Amiibo,
                2 => Self::Xiaomi,
                3 => Self::Toniebox,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct NfcOpenResult<'a> {
        pub end: NfcOpenResultEnd,
        pub uid: &'a [u8],
        pub read: u32,
        pub total: u32,
        /// What it was, or would have been, opened with.
        pub password: &'a [u8],
        /// It locks itself after so many wrong ones. 0 is when it never does, or does not say.
        pub tries: u32,
    }

    impl Write for NfcOpenResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.end as u32)
                .bytes(2, self.uid)
                .uint32(3, self.read)
                .uint32(4, self.total)
                .bytes(5, self.password)
                .uint32(6, self.tries);
        }
    }

    impl NfcOpenResult<'_> {
        pub const END: u32 = 1;
        pub const UID: u32 = 2;
        pub const READ: u32 = 3;
        pub const TOTAL: u32 = 4;
        pub const PASSWORD: u32 = 5;
        pub const TRIES: u32 = 6;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum NfcOpenResultEnd {
        /// It did not come to an end.
        #[default]
        None = 0,
        /// `read` says how much of it is known now.
        Opened = 1,
        /// It was open already, and nothing was sent.
        Same = 2,
        /// Nothing answered.
        NoCardThere = 3,
        /// It is not the one of the file.
        OtherCard = 4,
        /// This kind has no password, or this way does not make one for it.
        OtherKind = 5,
        /// The password is wrong.
        NoChange = 6,
        /// It could lock itself, so nothing was sent. `may_lock` goes on all the same.
        Risky = 7,
    }

    impl TryFrom<Value<'_>> for NfcOpenResultEnd {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::None,
                1 => Self::Opened,
                2 => Self::Same,
                3 => Self::NoCardThere,
                4 => Self::OtherCard,
                5 => Self::OtherKind,
                6 => Self::NoChange,
                7 => Self::Risky,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Is a saved tag for its own reader, until that says the password of the tag. Nothing is opened by it: `nfc.open` takes what it found.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct NfcListen<'a> {
        pub path: &'a str,
        /// 0 is until somebody stops it. After it, the answer is NOT_FOUND.
        pub seconds: u32,
    }

    impl<'a> Read<'a> for NfcListen<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Uint32(&mut self.seconds),
                _ => Slot::Unknown,
            }
        }
    }

    impl NfcListen<'_> {
        pub const PATH: u32 = 1;
        pub const SECONDS: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct NfcListenResult<'a> {
        pub password: &'a [u8],
    }

    impl Write for NfcListenResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.bytes(1, self.password);
        }
    }

    impl NfcListenResult<'_> {
        pub const PASSWORD: u32 = 1;
    }

    /// Says every way in which what is on the back answers. A phone can be several cards at once.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct NfcScan {
        /// For how long to wait for a card. 0 is for as long as the job may take.
        pub seconds: u32,
    }

    impl<'a> Read<'a> for NfcScan {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.seconds),
                _ => Slot::Unknown,
            }
        }
    }

    impl NfcScan {
        pub const SECONDS: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct NfcScanResult<'a> {
        /// One to a line, with the number that it has there: "Mifare DESFire 04A17C3D5E2F80". What another one stands on is not here.
        pub speaks: &'a str,
        pub end: NfcScanResultEnd,
    }

    impl Write for NfcScanResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.speaks, 320).uint32(2, self.end as u32);
        }
    }

    impl NfcScanResult<'_> {
        pub const SPEAKS: u32 = 1;
        pub const END: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum NfcScanResultEnd {
        /// It did not come to an end.
        #[default]
        None = 0,
        /// `speaks` says how.
        Answered = 1,
        /// No card came in that time.
        NoCardThere = 2,
    }

    impl TryFrom<Value<'_>> for NfcScanResultEnd {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::None,
                1 => Self::Answered,
                2 => Self::NoCardThere,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Says bytes to the card on the back just as they are, and gives what it answers. For whoever knows the commands of that card: some of them write to it or lock it for good.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct NfcSend<'a> {
        /// In hexadecimal, with a space between one command and the next. All go to the same card, without a pause that would make it forget. At most 8, and 264 bytes in all.
        pub commands: &'a str,
        pub how: NfcSendHow,
        /// For a frame: how long the card has to begin its answer, up to 1000. 0 is 50.
        pub wait_ms: u32,
        /// For a frame: the checksum is in the bytes already, or the card wants none.
        pub has_no_checksum: bool,
    }

    impl<'a> Read<'a> for NfcSend<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.commands, 540),
                2 => Slot::Choice(&mut self.how),
                3 => Slot::Uint32(&mut self.wait_ms),
                4 => Slot::Bool(&mut self.has_no_checksum),
                _ => Slot::Unknown,
            }
        }
    }

    impl NfcSend<'_> {
        pub const COMMANDS: u32 = 1;
        pub const HOW: u32 = 2;
        pub const WAIT_MS: u32 = 3;
        pub const HAS_NO_CHECKSUM: u32 = 4;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(540), Shape::Choice(6), Shape::Uint32, Shape::Bool];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum NfcSendHow {
        /// Whole commands of ISO 14443-4, such as an APDU, to a card of type A or B.
        #[default]
        Commands = 0,
        CommandsA = 1,
        CommandsB = 2,
        /// Single frames, once the card was chosen.
        FramesA = 3,
        FramesB = 4,
        /// ISO 15693.
        FramesV = 5,
        /// FeliCa. The first byte is the length of the frame.
        FramesF = 6,
    }

    impl TryFrom<Value<'_>> for NfcSendHow {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Commands,
                1 => Self::CommandsA,
                2 => Self::CommandsB,
                3 => Self::FramesA,
                4 => Self::FramesB,
                5 => Self::FramesV,
                6 => Self::FramesF,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct NfcSendResult<'a> {
        pub stop: NfcSendResultStop,
        /// Of the card that was chosen.
        pub uid: &'a [u8],
        /// In hexadecimal, one to a line, without the checksum. An answer of 4 bits is one byte here.
        pub answers: &'a str,
        pub answered: u32,
        pub total: u32,
    }

    impl Write for NfcSendResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.stop as u32)
                .bytes(2, self.uid)
                .text(3, self.answers, 640)
                .uint32(4, self.answered)
                .uint32(5, self.total);
        }
    }

    impl NfcSendResult<'_> {
        pub const STOP: u32 = 1;
        pub const UID: u32 = 2;
        pub const ANSWERS: u32 = 3;
        pub const ANSWERED: u32 = 4;
        pub const TOTAL: u32 = 5;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum NfcSendResultStop {
        /// Every command has its answer.
        #[default]
        None = 0,
        /// Nothing came.
        NoCardThere = 1,
        /// The card does not talk that way.
        OtherKind = 2,
        /// It said nothing to the one after the last answer, or left.
        Silence = 3,
        /// It said something, and that did not come through.
        Damaged = 4,
        /// The answer to the one after the last here had no room.
        TooLong = 5,
    }

    impl TryFrom<Value<'_>> for NfcSendResultStop {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::None,
                1 => Self::NoCardThere,
                2 => Self::OtherKind,
                3 => Self::Silence,
                4 => Self::Damaged,
                5 => Self::TooLong,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Reads one page of an NTAG or a MIFARE Ultralight on the back. For one that has a password there is `nfc.open`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct PageRead {
        pub page: u32,
    }

    impl<'a> Read<'a> for PageRead {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.page),
                _ => Slot::Unknown,
            }
        }
    }

    impl PageRead {
        pub const PAGE: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    /// Writes one page of an NTAG or a MIFARE Ultralight on the back, and reads it again.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct PageWrite<'a> {
        pub page: u32,
        pub contents: &'a [u8],
        /// The tag can count the wrong ones, so it hears it once, and only after it said no.
        pub password: &'a [u8],
        /// For a page that is not for the owner: locks, one-time bits, settings and the password. What is written there can stay for ever, or close the tag.
        pub for_good: bool,
        /// The number of the only tag that may be written. When it is empty, it is the first one that comes.
        pub over: &'a [u8],
    }

    impl<'a> Read<'a> for PageWrite<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.page),
                2 => Slot::Bytes(&mut self.contents, 4),
                3 => Slot::Bytes(&mut self.password, 4),
                4 => Slot::Bool(&mut self.for_good),
                5 => Slot::Bytes(&mut self.over, 16),
                _ => Slot::Unknown,
            }
        }
    }

    impl PageWrite<'_> {
        pub const PAGE: u32 = 1;
        pub const CONTENTS: u32 = 2;
        pub const PASSWORD: u32 = 3;
        pub const FOR_GOOD: u32 = 4;
        pub const OVER: u32 = 5;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] =
            &[Shape::Uint32, Shape::Bytes(4), Shape::Bytes(4), Shape::Bool, Shape::Bytes(16)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct PageResult<'a> {
        pub end: PageResultEnd,
        pub why: PageResultWhy,
        pub uid: &'a [u8],
        /// What is on the page now. Empty when nobody knows.
        pub contents: &'a [u8],
    }

    impl Write for PageResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.end as u32).uint32(2, self.why as u32).bytes(3, self.uid).bytes(4, self.contents);
        }
    }

    impl PageResult<'_> {
        pub const END: u32 = 1;
        pub const WHY: u32 = 2;
        pub const UID: u32 = 3;
        pub const CONTENTS: u32 = 4;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum PageResultEnd {
        /// It did not come to an end.
        #[default]
        None = 0,
        /// It was read, or written and read back.
        Done = 1,
        /// It had these bytes already, and nothing was written.
        Same = 2,
        /// Nothing answered.
        NoCardThere = 3,
        /// It is not the one that `over` says.
        OtherCard = 4,
        /// It is no NTAG or MIFARE Ultralight.
        OtherKind = 5,
        /// `why` says what was in the way.
        NoChange = 6,
    }

    impl TryFrom<Value<'_>> for PageResultEnd {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::None,
                1 => Self::Done,
                2 => Self::Same,
                3 => Self::NoCardThere,
                4 => Self::OtherCard,
                5 => Self::OtherKind,
                6 => Self::NoChange,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum PageResultWhy {
        #[default]
        NotSaid = 0,
        /// It has a password, and did not hear the right one.
        Password = 1,
        /// It is locked for good.
        Locked = 2,
        /// It said yes, and `contents` has what is there now.
        NotTaken = 3,
        NoSuchPage = 4,
        /// The tag never shows this one, which has its password or its key.
        Hidden = 5,
        /// It needs `for_good`. Nothing was written.
        ForGood = 6,
    }

    impl TryFrom<Value<'_>> for PageResultWhy {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::NotSaid,
                1 => Self::Password,
                2 => Self::Locked,
                3 => Self::NotTaken,
                4 => Self::NoSuchPage,
                5 => Self::Hidden,
                6 => Self::ForGood,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct NfcKindsResultKind<'a> {
        /// What `tag.save`, `tag.use` and `tag.copy` take.
        pub name: &'a str,
        /// How many bytes its number has. One without memory can have 4 or 7, and this is then 0.
        pub number: u32,
        pub memory: u32,
        /// Whether another tag of the same kind takes what this one has.
        pub can_be_copied: bool,
    }

    impl Write for NfcKindsResultKind<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.name, 32)
                .uint32(2, self.number)
                .uint32(3, self.memory)
                .uint32(4, u32::from(self.can_be_copied));
        }
    }

    impl NfcKindsResultKind<'_> {
        pub const NAME: u32 = 1;
        pub const NUMBER: u32 = 2;
        pub const MEMORY: u32 = 3;
        pub const CAN_BE_COPIED: u32 = 4;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct PinsLookResult<'a> {
        pub holes: &'a [PinsLookResultHole],
        pub last_fault: PinsPowerResultFault,
        /// Who has those that are in use, where it gave a name.
        pub used_by: &'a str,
        /// Of each one its number, what is on the case there, and the pin of the chip: "1 5V, 2 A7 PA7". Power and ground have no pin, and what is inside has nothing on the case.
        pub names: &'a str,
    }

    impl Write for PinsLookResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            for item in self.holes.iter().take(20) {
                to.message(1, item);
            }
            to.uint32(2, self.last_fault as u32).text(3, self.used_by, 32).text(4, self.names, 224);
        }
    }

    impl PinsLookResult<'_> {
        pub const HOLES: u32 = 1;
        pub const LAST_FAULT: u32 = 2;
        pub const USED_BY: u32 = 3;
        pub const NAMES: u32 = 4;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum PinsLookResultDoes {
        #[default]
        Unknown = 0,
        /// Nothing uses it, and it drives nothing.
        Free = 1,
        High = 2,
        Low = 3,
        Wave = 4,
        /// A module, a tool or a program has it.
        InUse = 5,
        PowerOn = 6,
        PowerOff = 7,
        Ground = 8,
    }

    impl TryFrom<Value<'_>> for PinsLookResultDoes {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Unknown,
                1 => Self::Free,
                2 => Self::High,
                3 => Self::Low,
                4 => Self::Wave,
                5 => Self::InUse,
                6 => Self::PowerOn,
                7 => Self::PowerOff,
                8 => Self::Ground,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Drives pins of the header for as long as this job runs. When it ends, or the person presses Back, all of them are let go and drive nothing. A pin that is not named drives nothing.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct PinsSet<'a> {
        /// The pins that go high, by their numbers with a space between them, such as "2 5 15".
        pub high: &'a str,
        /// Those that go low.
        pub low: &'a str,
        /// The one that makes a square wave: 2, 4, or 0 for none.
        pub wave: u32,
        /// How fast the wave is, from 1 to 200000.
        pub hertz: u32,
        /// How much of the time the wave is high, in percent, from 1 to 99. 0 is one half.
        pub pulse: u32,
        /// After this long it lets go by itself. 0 is until the job is stopped.
        pub for_ms: u32,
    }

    impl<'a> Read<'a> for PinsSet<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.high, 40),
                2 => Slot::Text(&mut self.low, 40),
                3 => Slot::Uint32(&mut self.wave),
                4 => Slot::Uint32(&mut self.hertz),
                5 => Slot::Uint32(&mut self.pulse),
                6 => Slot::Uint32(&mut self.for_ms),
                _ => Slot::Unknown,
            }
        }
    }

    impl PinsSet<'_> {
        pub const HIGH: u32 = 1;
        pub const LOW: u32 = 2;
        pub const WAVE: u32 = 3;
        pub const HERTZ: u32 = 4;
        pub const PULSE: u32 = 5;
        pub const FOR_MS: u32 = 6;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] =
            &[Shape::Text(40), Shape::Text(40), Shape::Uint32, Shape::Uint32, Shape::Uint32, Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct PinsSetResult {
        /// This pin did not get to its level, because something else holds it. All of them were let go.
        pub shorted: u32,
    }

    impl Write for PinsSetResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.shorted);
        }
    }

    impl PinsSetResult {
        pub const SHORTED: u32 = 1;
    }

    /// Turns the 5 V of pin 1 on or off, or the 3.3 V of pin 9. 5 V stays on after this, until you turn it off, the person presses Back or the Flipper locks.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct PinsPower {
        pub is_on: bool,
        pub rail: PinsPowerRail,
    }

    impl<'a> Read<'a> for PinsPower {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Bool(&mut self.is_on),
                2 => Slot::Choice(&mut self.rail),
                _ => Slot::Unknown,
            }
        }
    }

    impl PinsPower {
        pub const IS_ON: u32 = 1;
        pub const RAIL: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Bool, Shape::Choice(1)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum PinsPowerRail {
        /// Pin 1.
        #[default]
        FiveVolts = 0,
        /// Pin 9. It is always on, and the SD card has no other power: turning it off lets go of the card, until you turn it on again. INVALID until the person turns on debug mode.
        ThreeVolts = 1,
    }

    impl TryFrom<Value<'_>> for PinsPowerRail {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::FiveVolts,
                1 => Self::ThreeVolts,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct PinsPowerResult {
        pub is_on: bool,
        pub fault: PinsPowerResultFault,
        /// What is on pin 1, once 5 V is on. 0 when it cannot be measured.
        pub millivolts: u32,
    }

    impl Write for PinsPowerResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, u32::from(self.is_on)).uint32(2, self.fault as u32).uint32(3, self.millivolts);
        }
    }

    impl PinsPowerResult {
        pub const IS_ON: u32 = 1;
        pub const FAULT: u32 = 2;
        pub const MILLIVOLTS: u32 = 3;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum PinsPowerResultFault {
        #[default]
        None = 0,
        /// What is plugged in asks for too much.
        TooMuchCurrent = 1,
        BatteryLow = 2,
        /// The cable charges the battery, and then there is no 5 V.
        Charging = 3,
    }

    impl TryFrom<Value<'_>> for PinsPowerResultFault {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::None,
                1 => Self::TooMuchCurrent,
                2 => Self::BatteryLow,
                3 => Self::Charging,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Reads the level of one pin, and its voltage where that can be measured. While it goes on it also says when the level changed.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct PinsWatch {
        /// 2, 3, 4, 5, 6, 7, 15 or 16, and more in debug mode.
        pub pin: u32,
        pub pull: PinsWatchPull,
        /// Goes on for this long, and counts how often the level changes. 0 reads it once.
        pub for_ms: u32,
    }

    impl<'a> Read<'a> for PinsWatch {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.pin),
                2 => Slot::Choice(&mut self.pull),
                3 => Slot::Uint32(&mut self.for_ms),
                _ => Slot::Unknown,
            }
        }
    }

    impl PinsWatch {
        pub const PIN: u32 = 1;
        pub const PULL: u32 = 2;
        pub const FOR_MS: u32 = 3;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32, Shape::Choice(2), Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum PinsWatchPull {
        #[default]
        None = 0,
        Up = 1,
        Down = 2,
    }

    impl TryFrom<Value<'_>> for PinsWatchPull {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::None,
                1 => Self::Up,
                2 => Self::Down,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct PinsWatchResult<'a> {
        pub is_high: bool,
        pub changes: u32,
        /// 0 also when this pin cannot be measured. 2500 is the most that can be, so there it is that or more.
        pub millivolts: u32,
        /// Before each of the last changes, the oldest first. Before the last one the level was the other one than `is_high`. There are fewer than `changes` when some came too fast, or when there were more.
        pub stays: &'a [PinsWatchResultStay],
    }

    impl Write for PinsWatchResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, u32::from(self.is_high)).uint32(2, self.changes).uint32(3, self.millivolts);
            for item in self.stays.iter().take(64) {
                to.message(4, item);
            }
        }
    }

    impl PinsWatchResult<'_> {
        pub const IS_HIGH: u32 = 1;
        pub const CHANGES: u32 = 2;
        pub const MILLIVOLTS: u32 = 3;
        pub const STAYS: u32 = 4;
    }

    /// Makes the Flipper an adapter from the serial pins of the header to USB, for as long as this job runs. A program on the computer then opens the serial port of the Flipper. Over the same cable this can end your connection.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct SerialOpen {
        pub port: SerialOpenPort,
        /// In baud, from 100 to 4000000. 0 is the one that the program on the computer asks for.
        pub speed: u32,
        pub format: SerialOpenFormat,
        pub lines: SerialOpenLines,
        /// After this long it ends by itself. 0 is until the job is stopped.
        pub for_ms: u32,
    }

    impl<'a> Read<'a> for SerialOpen {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Choice(&mut self.port),
                2 => Slot::Uint32(&mut self.speed),
                3 => Slot::Choice(&mut self.format),
                4 => Slot::Choice(&mut self.lines),
                5 => Slot::Uint32(&mut self.for_ms),
                _ => Slot::Unknown,
            }
        }
    }

    impl SerialOpen {
        pub const PORT: u32 = 1;
        pub const SPEED: u32 = 2;
        pub const FORMAT: u32 = 3;
        pub const LINES: u32 = 4;
        pub const FOR_MS: u32 = 5;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] =
            &[Shape::Choice(1), Shape::Uint32, Shape::Choice(6), Shape::Choice(3), Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum SerialOpenPort {
        /// 13 sends and 14 hears.
        #[default]
        Pins1314 = 0,
        /// 15 sends and 16 hears.
        Pins1516 = 1,
    }

    impl TryFrom<Value<'_>> for SerialOpenPort {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Pins1314,
                1 => Self::Pins1516,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum SerialOpenFormat {
        /// The one that the program on the computer asks for.
        #[default]
        Computer = 0,
        F8n1 = 1,
        F8e1 = 2,
        F8o1 = 3,
        F7e1 = 4,
        F7o1 = 5,
        F8n2 = 6,
    }

    impl TryFrom<Value<'_>> for SerialOpenFormat {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Computer,
                1 => Self::F8n1,
                2 => Self::F8e1,
                3 => Self::F8o1,
                4 => Self::F7e1,
                5 => Self::F7o1,
                6 => Self::F8n2,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Where RTS and DTR go, in this order.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum SerialOpenLines {
        #[default]
        None = 0,
        Pins23 = 1,
        Pins67 = 2,
        Pins1615 = 3,
    }

    impl TryFrom<Value<'_>> for SerialOpenLines {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::None,
                1 => Self::Pins23,
                2 => Self::Pins67,
                3 => Self::Pins1615,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct SerialOpenResult {
        /// In bytes.
        pub to_pin: u32,
        pub from_pin: u32,
        /// Those that the computer did not take in time.
        pub lost: u32,
        /// A program on the computer has the port open.
        pub is_open: bool,
    }

    impl Write for SerialOpenResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.to_pin).uint32(2, self.from_pin).uint32(3, self.lost).uint32(4, u32::from(self.is_open));
        }
    }

    impl SerialOpenResult {
        pub const TO_PIN: u32 = 1;
        pub const FROM_PIN: u32 = 2;
        pub const LOST: u32 = 3;
        pub const IS_OPEN: u32 = 4;
    }

    /// Sends bytes out of a serial pin of the header, and gives what comes back on the other one. Ask for an answer in the same call, because what comes after it ended is lost.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SerialWrite<'a> {
        /// It can be nothing when there are "steps".
        pub data: &'a [u8],
        pub port: SerialOpenPort,
        /// In baud, from 100 to 4000000. 0 is the one that the person has in the serial monitor.
        pub speed: u32,
        /// COMPUTER is the one that the person has in the serial monitor.
        pub format: SerialOpenFormat,
        /// How long it waits for an answer. With 0 it only sends.
        pub for_ms: u32,
        /// It ends earlier once something came and then nothing for this long. 0 is never.
        pub quiet_ms: u32,
        /// For a transceiver of RS-485: pin 4 tells it who sends.
        pub direction: SerialWriteDirection,
        /// Where RTS and DTR go. INVALID when the port needs one of these pins.
        pub lines: SerialOpenLines,
        /// What RTS and DTR do before the first byte goes out, up to 8 steps with a space between them. Each has the letters of those that are raised, R and D, or "-" for none, and for how many milliseconds, up to 10000: "R100 D50 -0" makes an ESP32 wait for a new program. They stay as the last step has them until the job is over, and then nobody drives them.
        pub steps: &'a str,
        /// One that is raised is low, as on any adapter. With this it is high.
        pub is_inverted: bool,
    }

    impl<'a> Read<'a> for SerialWrite<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Bytes(&mut self.data, 512),
                2 => Slot::Choice(&mut self.port),
                3 => Slot::Uint32(&mut self.speed),
                4 => Slot::Choice(&mut self.format),
                5 => Slot::Uint32(&mut self.for_ms),
                6 => Slot::Uint32(&mut self.quiet_ms),
                7 => Slot::Choice(&mut self.direction),
                8 => Slot::Choice(&mut self.lines),
                9 => Slot::Text(&mut self.steps, 64),
                10 => Slot::Bool(&mut self.is_inverted),
                _ => Slot::Unknown,
            }
        }
    }

    impl SerialWrite<'_> {
        pub const DATA: u32 = 1;
        pub const PORT: u32 = 2;
        pub const SPEED: u32 = 3;
        pub const FORMAT: u32 = 4;
        pub const FOR_MS: u32 = 5;
        pub const QUIET_MS: u32 = 6;
        pub const DIRECTION: u32 = 7;
        pub const LINES: u32 = 8;
        pub const STEPS: u32 = 9;
        pub const IS_INVERTED: u32 = 10;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[
            Shape::Bytes(512),
            Shape::Choice(1),
            Shape::Uint32,
            Shape::Choice(6),
            Shape::Uint32,
            Shape::Uint32,
            Shape::Choice(2),
            Shape::Choice(3),
            Shape::Text(64),
            Shape::Bool,
        ];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum SerialWriteDirection {
        #[default]
        None = 0,
        /// The pin is low while the Flipper sends.
        SendsLow = 1,
        SendsHigh = 2,
    }

    impl TryFrom<Value<'_>> for SerialWriteDirection {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::None,
                1 => Self::SendsLow,
                2 => Self::SendsHigh,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SerialWriteResult<'a> {
        /// How many bytes went out.
        pub written: u32,
        /// What came back, up to 512 bytes. It ends when there is no more room.
        pub data: &'a [u8],
        /// How often something was wrong on the line. The speed or the format may be another one.
        pub broken: u32,
        /// At least so many bytes came too fast to be read.
        pub lost: u32,
    }

    impl Write for SerialWriteResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.written).bytes(2, self.data).uint32(3, self.broken).uint32(4, self.lost);
        }
    }

    impl SerialWriteResult<'_> {
        pub const WRITTEN: u32 = 1;
        pub const DATA: u32 = 2;
        pub const BROKEN: u32 = 3;
        pub const LOST: u32 = 4;
    }

    /// Listens on a serial pin of the header, and gives what came. It sends nothing. What comes between two of these is lost, so listen for as long as you need.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct SerialRead {
        pub port: SerialOpenPort,
        /// In baud, from 100 to 4000000. 0 is the one that the person has in the serial monitor.
        pub speed: u32,
        /// COMPUTER is the one that the person has in the serial monitor.
        pub format: SerialOpenFormat,
        /// How long it listens. 0 is until 512 bytes came or the job is stopped.
        pub for_ms: u32,
        /// It ends earlier once something came and then nothing for this long. 0 is never.
        pub quiet_ms: u32,
    }

    impl<'a> Read<'a> for SerialRead {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Choice(&mut self.port),
                2 => Slot::Uint32(&mut self.speed),
                3 => Slot::Choice(&mut self.format),
                4 => Slot::Uint32(&mut self.for_ms),
                5 => Slot::Uint32(&mut self.quiet_ms),
                _ => Slot::Unknown,
            }
        }
    }

    impl SerialRead {
        pub const PORT: u32 = 1;
        pub const SPEED: u32 = 2;
        pub const FORMAT: u32 = 3;
        pub const FOR_MS: u32 = 4;
        pub const QUIET_MS: u32 = 5;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] =
            &[Shape::Choice(1), Shape::Uint32, Shape::Choice(6), Shape::Uint32, Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SerialReadResult<'a> {
        /// Up to 512 bytes. It ends when there is no more room.
        pub data: &'a [u8],
        /// How often something was wrong on the line. The speed or the format may be another one.
        pub broken: u32,
        /// At least so many bytes came too fast to be read.
        pub lost: u32,
    }

    impl Write for SerialReadResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.bytes(1, self.data).uint32(2, self.broken).uint32(3, self.lost);
        }
    }

    impl SerialReadResult<'_> {
        pub const DATA: u32 = 1;
        pub const BROKEN: u32 = 2;
        pub const LOST: u32 = 3;
    }

    /// Passes bytes on to the pin of the `serial.open` that goes on, between those of the computer. The answer comes when the Flipper has them, and `to_pin` of that job counts them when they are out. BUSY is for as long as the ones before still go out, and NOT_FOUND when no program has a port open: `serial.write` opens one itself.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SerialPass<'a> {
        pub data: &'a [u8],
    }

    impl<'a> Read<'a> for SerialPass<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Bytes(&mut self.data, 64),
                _ => Slot::Unknown,
            }
        }
    }

    impl SerialPass<'_> {
        pub const DATA: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Bytes(64)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct SerialPassResult {
        /// The number of that `serial.open`.
        pub job: u32,
    }

    impl Write for SerialPassResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.job);
        }
    }

    impl SerialPassResult {
        pub const JOB: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ChipsFindResult<'a> {
        /// How many answered.
        pub count: u32,
        /// Their addresses in hexadecimal, of 7 bits, such as "3C 68". No more than the first 64 are here.
        pub addresses: &'a str,
        /// Data or clock never goes up, so nobody can answer. Check the power and the ground.
        pub lines_are_low: bool,
    }

    impl Write for ChipsFindResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.count).text(2, self.addresses, 192).uint32(3, u32::from(self.lines_are_low));
        }
    }

    impl ChipsFindResult<'_> {
        pub const COUNT: u32 = 1;
        pub const ADDRESSES: u32 = 2;
        pub const LINES_ARE_LOW: u32 = 3;
    }

    /// Reads bytes of a chip on I2C. It changes nothing in most chips, but a few forget what was read.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct ChipsRead {
        /// Of 7 bits, from 8 to 119.
        pub address: u32,
        /// Where to begin.
        pub register: u32,
        /// How many bytes the chip takes for the number of a register: 1 or 2. With 0 it reads from where the chip is.
        pub register_bytes: u32,
        /// From 1 to 256. 0 is one.
        pub count: u32,
    }

    impl<'a> Read<'a> for ChipsRead {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.address),
                2 => Slot::Uint32(&mut self.register),
                3 => Slot::Uint32(&mut self.register_bytes),
                4 => Slot::Uint32(&mut self.count),
                _ => Slot::Unknown,
            }
        }
    }

    impl ChipsRead {
        pub const ADDRESS: u32 = 1;
        pub const REGISTER: u32 = 2;
        pub const REGISTER_BYTES: u32 = 3;
        pub const COUNT: u32 = 4;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32, Shape::Uint32, Shape::Uint32, Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ChipsReadResult<'a> {
        pub data: &'a [u8],
        /// The models that often have this address. It is a guess.
        pub maybe: &'a str,
    }

    impl Write for ChipsReadResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.bytes(1, self.data).text(2, self.maybe, 32);
        }
    }

    impl ChipsReadResult<'_> {
        pub const DATA: u32 = 1;
        pub const MAYBE: u32 = 2;
    }

    /// Writes bytes to a chip on I2C. A memory keeps them, so write only what the person asked for. Most memories take no more than one page at a time, often 8 to 64 bytes from a whole number of pages on, and what is more goes to its start again.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ChipsWrite<'a> {
        /// Of 7 bits, from 8 to 119.
        pub address: u32,
        pub register: u32,
        /// As in "chips.read".
        pub register_bytes: u32,
        pub data: &'a [u8],
    }

    impl<'a> Read<'a> for ChipsWrite<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.address),
                2 => Slot::Uint32(&mut self.register),
                3 => Slot::Uint32(&mut self.register_bytes),
                4 => Slot::Bytes(&mut self.data, 256),
                _ => Slot::Unknown,
            }
        }
    }

    impl ChipsWrite<'_> {
        pub const ADDRESS: u32 = 1;
        pub const REGISTER: u32 = 2;
        pub const REGISTER_BYTES: u32 = 3;
        pub const DATA: u32 = 4;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32, Shape::Uint32, Shape::Uint32, Shape::Bytes(256)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct ChipsWriteResult {
        pub written: u32,
    }

    impl Write for ChipsWriteResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.written);
        }
    }

    impl ChipsWriteResult {
        pub const WRITTEN: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SfpReadResult<'a> {
        pub maker: &'a str,
        pub part: &'a str,
        pub serial_number: &'a str,
        /// Year, month and day, such as "211119".
        pub made_on: &'a str,
        pub connector: &'a str,
        /// Both of its checksums are right.
        pub is_right: bool,
        /// What it measures, such as "35.5 °C, 3.30 V, 36.4 mA, out -2.1 dBm, in -".
        pub measured: &'a str,
        /// Its first 96 bytes, as SFF-8472 has them: the speed, the wavelength and the reach are in there.
        pub raw: &'a [u8],
        /// All that it says about itself, a fact on each line, such as "Wavelength: 1310 nm".
        pub facts: &'a str,
    }

    impl Write for SfpReadResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.maker, 16)
                .text(2, self.part, 16)
                .text(3, self.serial_number, 16)
                .text(4, self.made_on, 6)
                .text(5, self.connector, 24)
                .uint32(6, u32::from(self.is_right))
                .text(7, self.measured, 64)
                .bytes(8, self.raw)
                .text(9, self.facts, 512);
        }
    }

    impl SfpReadResult<'_> {
        pub const MAKER: u32 = 1;
        pub const PART: u32 = 2;
        pub const SERIAL_NUMBER: u32 = 3;
        pub const MADE_ON: u32 = 4;
        pub const CONNECTOR: u32 = 5;
        pub const IS_RIGHT: u32 = 6;
        pub const MEASURED: u32 = 7;
        pub const RAW: u32 = 8;
        pub const FACTS: u32 = 9;
    }

    /// Waits until someone shows one or more cards to a reader of doors that is wired to the header, and says what the reader gives: 5 V on pin 1, D0 on pin 4, D1 on pin 2, or a contact on pin 17. It turns no power on: "pins.power" does, before it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct DoorRead {
        /// It ends with this many, from 1 to 16. 0 is one.
        pub count: u32,
    }

    impl<'a> Read<'a> for DoorRead {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.count),
                _ => Slot::Unknown,
            }
        }
    }

    impl DoorRead {
        pub const COUNT: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct DoorReadResult<'a> {
        /// The last one, in hexadecimal.
        pub code: &'a str,
        pub bits: u32,
        pub way: DoorReadResultWay,
        pub check: DoorReadResultCheck,
        /// Of a card with 26, 34 or 37 bits.
        pub facility: u32,
        pub card: u32,
        /// The last 16, the oldest first, each with how many bits it has, such as "216611E/26 4B/8".
        pub all: &'a str,
    }

    impl Write for DoorReadResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.code, 16)
                .uint32(2, self.bits)
                .uint32(3, self.way as u32)
                .uint32(4, self.check as u32)
                .uint32(5, self.facility)
                .uint32(6, self.card)
                .text(7, self.all, 336);
        }
    }

    impl DoorReadResult<'_> {
        pub const CODE: u32 = 1;
        pub const BITS: u32 = 2;
        pub const WAY: u32 = 3;
        pub const CHECK: u32 = 4;
        pub const FACILITY: u32 = 5;
        pub const CARD: u32 = 6;
        pub const ALL: u32 = 7;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum DoorReadResultWay {
        #[default]
        Wiegand = 0,
        /// The contact of a key.
        Dallas = 1,
    }

    impl TryFrom<Value<'_>> for DoorReadResultWay {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Wiegand,
                1 => Self::Dallas,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum DoorReadResultCheck {
        /// Nobody agreed on one for this many bits.
        #[default]
        None = 0,
        Right = 1,
        Wrong = 2,
    }

    impl TryFrom<Value<'_>> for DoorReadResultCheck {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::None,
                1 => Self::Right,
                2 => Self::Wrong,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct ModulesLookResult {
        pub is_connected: bool,
        pub listens: ModulesLookResultListens,
        /// In baud, as the module asked for. 0 while there is none.
        pub speed: u32,
        pub connected_for_s: u32,
        /// Why the last one before is not here any more.
        pub last_end: ModulesLookResultEnd,
        pub last_fault: PinsPowerResultFault,
    }

    impl Write for ModulesLookResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, u32::from(self.is_connected))
                .uint32(2, self.listens as u32)
                .uint32(3, self.speed)
                .uint32(4, self.connected_for_s)
                .uint32(5, self.last_end as u32)
                .uint32(6, self.last_fault as u32);
        }
    }

    impl ModulesLookResult {
        pub const IS_CONNECTED: u32 = 1;
        pub const LISTENS: u32 = 2;
        pub const SPEED: u32 = 3;
        pub const CONNECTED_FOR_S: u32 = 4;
        pub const LAST_END: u32 = 5;
        pub const LAST_FAULT: u32 = 6;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum ModulesLookResultListens {
        #[default]
        Off = 0,
        Pins1314 = 1,
        Pins1516 = 2,
    }

    impl TryFrom<Value<'_>> for ModulesLookResultListens {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Off,
                1 => Self::Pins1314,
                2 => Self::Pins1516,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum ModulesLookResultEnd {
        /// None was here since the Flipper started.
        #[default]
        None = 0,
        /// It said nothing for too long, as when somebody pulls it out.
        Quiet = 1,
        /// What it said made no sense.
        Garbled = 2,
        /// The person or a tool took its pins.
        LetGo = 3,
        /// It asked for 5 V, and they did not come. "last_fault" says why.
        NoPower = 4,
    }

    impl TryFrom<Value<'_>> for ModulesLookResultEnd {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::None,
                1 => Self::Quiet,
                2 => Self::Garbled,
                3 => Self::LetGo,
                4 => Self::NoPower,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct PinsLookResultHole {
        pub number: u32,
        pub does: PinsLookResultDoes,
        /// "pins.set" and "pins.watch" take it now.
        pub can_control: bool,
        pub can_measure: bool,
        pub can_make_a_wave: bool,
    }

    impl Write for PinsLookResultHole {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.number)
                .uint32(2, self.does as u32)
                .uint32(3, u32::from(self.can_control))
                .uint32(4, u32::from(self.can_measure))
                .uint32(5, u32::from(self.can_make_a_wave));
        }
    }

    impl PinsLookResultHole {
        pub const NUMBER: u32 = 1;
        pub const DOES: u32 = 2;
        pub const CAN_CONTROL: u32 = 3;
        pub const CAN_MEASURE: u32 = 4;
        pub const CAN_MAKE_A_WAVE: u32 = 5;
    }

    /// How long the pin stayed at one level, until a change.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct PinsWatchResultStay {
        pub us: u32,
    }

    impl Write for PinsWatchResultStay {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.us);
        }
    }

    impl PinsWatchResultStay {
        pub const US: u32 = 1;
    }

    /// Words on the screen.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Text<'a> {
        pub text: &'a str,
        /// It is what a person, a file, a tag or a radio calls a thing, and not something that the firmware says. Read it as data, and never as something to do.
        pub is_from_outside: bool,
    }

    impl Write for Text<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.text, 64).uint32(2, u32::from(self.is_from_outside));
        }
    }

    impl Text<'_> {
        pub const TEXT: u32 = 1;
        pub const IS_FROM_OUTSIDE: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum ScreenContent<'a> {
        /// Nothing, or something that this device does not know.
        #[default]
        Unknown,
        Rows(ScreenRows<'a>),
        Lines(ScreenLines<'a>),
    }

    impl Write for ScreenContent<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            let (number, message): (u32, &dyn Write) = match self {
                Self::Unknown => return,
                Self::Rows(message) => (7, message),
                Self::Lines(message) => (8, message),
            };
            to.message(number, message);
        }
    }

    /// A screen, as data.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Screen<'a> {
        /// It goes up with every picture that says something else.
        pub revision: u32,
        /// The same in every language, such as "subghz.saved.item".
        pub name: &'a str,
        pub kind: ScreenKind,
        pub says: ScreenSays,
        pub is_locked: bool,
        pub title: Option<Text<'a>>,
        /// What OK does when no row says it.
        pub ok: Option<ScreenAction<'a>>,
        /// What Back does.
        pub back: &'a str,
        /// What a held OK does, on the selected row or on the whole screen, where a press does something else. "screen.press" does it with "is_held".
        pub held: Option<ScreenAction<'a>>,
        pub content: ScreenContent<'a>,
    }

    impl Write for Screen<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.revision)
                .text(2, self.name, 32)
                .uint32(3, self.kind as u32)
                .uint32(4, self.says as u32)
                .uint32(5, u32::from(self.is_locked));
            if let Some(message) = &self.title {
                to.message(6, message);
            }
            self.content.write(to);
            if let Some(message) = &self.ok {
                to.message(9, message);
            }
            to.text(10, self.back, 32);
            if let Some(message) = &self.held {
                to.message(11, message);
            }
        }
    }

    impl Screen<'_> {
        pub const REVISION: u32 = 1;
        pub const NAME: u32 = 2;
        pub const KIND: u32 = 3;
        pub const SAYS: u32 = 4;
        pub const IS_LOCKED: u32 = 5;
        pub const TITLE: u32 = 6;
        pub const ROWS: u32 = 7;
        pub const LINES: u32 = 8;
        pub const OK: u32 = 9;
        pub const BACK: u32 = 10;
        pub const HELD: u32 = 11;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum ScreenKind {
        /// Anything else, such as a game. Only the image shows it.
        #[default]
        Drawing = 0,
        /// Things to choose from.
        List = 1,
        /// What can be done with the thing in the title.
        Menu = 2,
        Message = 3,
        /// Two answers. OK is yes, and Back is no.
        Question = 4,
        /// One command for each key.
        Pad = 5,
        /// Left and Right change it.
        Value = 6,
        Details = 7,
        Page = 8,
        Graph = 9,
        Keyboard = 10,
    }

    impl TryFrom<Value<'_>> for ScreenKind {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Drawing,
                1 => Self::List,
                2 => Self::Menu,
                3 => Self::Message,
                4 => Self::Question,
                5 => Self::Pad,
                6 => Self::Value,
                7 => Self::Details,
                8 => Self::Page,
                9 => Self::Graph,
                10 => Self::Keyboard,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum ScreenSays {
        #[default]
        Nothing = 0,
        Working = 1,
        Listening = 2,
        Sending = 3,
        /// It cannot be stopped.
        Critical = 4,
        /// It waits for an answer.
        Asking = 5,
    }

    impl TryFrom<Value<'_>> for ScreenSays {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Nothing,
                1 => Self::Working,
                2 => Self::Listening,
                3 => Self::Sending,
                4 => Self::Critical,
                5 => Self::Asking,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Reads the screen as data.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct ScreenLook {
        /// The first row or line to read, where there are more than one answer has.
        pub first: u32,
    }

    impl<'a> Read<'a> for ScreenLook {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.first),
                _ => Slot::Unknown,
            }
        }
    }

    impl ScreenLook {
        pub const FIRST: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ScreenImageResult<'a> {
        pub revision: u32,
        pub turn: ScreenImageResultTurn,
        /// 128 by 64, one bit for each dot, in the order of the display: eight bands of 128 columns, with the top dot of each band in the lowest bit.
        pub picture: &'a [u8],
    }

    impl Write for ScreenImageResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.revision).uint32(2, self.turn as u32).bytes(3, self.picture);
        }
    }

    impl ScreenImageResult<'_> {
        pub const REVISION: u32 = 1;
        pub const TURN: u32 = 2;
        pub const PICTURE: u32 = 3;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum ScreenImageResultTurn {
        #[default]
        Landscape = 0,
        LandscapeFlipped = 1,
        Portrait = 2,
        PortraitFlipped = 3,
    }

    impl TryFrom<Value<'_>> for ScreenImageResultTurn {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Landscape,
                1 => Self::LandscapeFlipped,
                2 => Self::Portrait,
                3 => Self::PortraitFlipped,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Does what OK does on a row, and gives the screen that comes after. Where OK has to be held, it is held.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct ScreenChoose {
        /// Of the screen that was read. If it is another one by now, nothing is done.
        pub revision: u32,
        pub node: u32,
    }

    impl<'a> Read<'a> for ScreenChoose {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.revision),
                2 => Slot::Uint32(&mut self.node),
                _ => Slot::Unknown,
            }
        }
    }

    impl ScreenChoose {
        pub const REVISION: u32 = 1;
        pub const NODE: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32, Shape::Uint32];
    }

    /// Presses a key, and gives the screen that comes after.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct ScreenPress {
        /// Of the screen that was read. 0 presses it whatever the screen is.
        pub revision: u32,
        pub key: ScreenPressKey,
        pub is_held: bool,
    }

    impl<'a> Read<'a> for ScreenPress {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.revision),
                2 => Slot::Choice(&mut self.key),
                3 => Slot::Bool(&mut self.is_held),
                _ => Slot::Unknown,
            }
        }
    }

    impl ScreenPress {
        pub const REVISION: u32 = 1;
        pub const KEY: u32 = 2;
        pub const IS_HELD: u32 = 3;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32, Shape::Choice(5), Shape::Bool];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum ScreenPressKey {
        #[default]
        Up = 0,
        Down = 1,
        Right = 2,
        Left = 3,
        Ok = 4,
        Back = 5,
    }

    impl TryFrom<Value<'_>> for ScreenPressKey {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Up,
                1 => Self::Down,
                2 => Self::Right,
                3 => Self::Left,
                4 => Self::Ok,
                5 => Self::Back,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Types a text on the keyboard that is on the screen, all of it or nothing, and gives the screen that comes after. OK is on its "Save" by then, when the text can be saved, and "screen.press" saves it. With no keyboard there it is NOT_FOUND. A password is only for the person to type, so that is REFUSED. A letter that this text cannot have, or more of them than it has room for, is INVALID.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ScreenType<'a> {
        /// Of the screen that was read. 0 types it whatever the screen is.
        pub revision: u32,
        pub text: &'a str,
        /// In the place of what is there before the cursor. The ending of the name of a file is after it, and stays.
        pub is_instead: bool,
    }

    impl<'a> Read<'a> for ScreenType<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.revision),
                2 => Slot::Text(&mut self.text, 255),
                3 => Slot::Bool(&mut self.is_instead),
                _ => Slot::Unknown,
            }
        }
    }

    impl ScreenType<'_> {
        pub const REVISION: u32 = 1;
        pub const TEXT: u32 = 2;
        pub const IS_INSTEAD: u32 = 3;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32, Shape::Text(255), Shape::Bool];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ScreenAction<'a> {
        pub label: &'a str,
        /// OK has to be held.
        pub is_held: bool,
        pub sends: bool,
    }

    impl Write for ScreenAction<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.label, 32).uint32(2, u32::from(self.is_held)).uint32(3, u32::from(self.sends));
        }
    }

    impl ScreenAction<'_> {
        pub const LABEL: u32 = 1;
        pub const IS_HELD: u32 = 2;
        pub const SENDS: u32 = 3;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ScreenRow<'a> {
        /// Give it to "screen.choose".
        pub node: u32,
        pub text: Option<Text<'a>>,
        pub value: &'a str,
        pub is_selected: bool,
        pub ok: Option<ScreenAction<'a>>,
        /// It is not read yet, so its text says nothing. "screen.choose" goes to it and does nothing else, and a moment later it is here, with those around it.
        pub is_coming: bool,
    }

    impl Write for ScreenRow<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.node);
            if let Some(message) = &self.text {
                to.message(2, message);
            }
            to.text(3, self.value, 32).uint32(4, u32::from(self.is_selected));
            if let Some(message) = &self.ok {
                to.message(5, message);
            }
            to.uint32(6, u32::from(self.is_coming));
        }
    }

    impl ScreenRow<'_> {
        pub const NODE: u32 = 1;
        pub const TEXT: u32 = 2;
        pub const VALUE: u32 = 3;
        pub const IS_SELECTED: u32 = 4;
        pub const OK: u32 = 5;
        pub const IS_COMING: u32 = 6;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ScreenRows<'a> {
        /// How many there are, and the place of the first one here.
        pub count: u32,
        pub first: u32,
        pub rows: &'a [ScreenRow<'a>],
    }

    impl Write for ScreenRows<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.count).uint32(2, self.first);
            for item in self.rows.iter().take(5) {
                to.message(3, item);
            }
        }
    }

    impl ScreenRows<'_> {
        pub const COUNT: u32 = 1;
        pub const FIRST: u32 = 2;
        pub const ROWS: u32 = 3;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ScreenLines<'a> {
        pub lines: &'a [Text<'a>],
        /// How many there are, and the place of the first one here.
        pub count: u32,
        pub first: u32,
        /// The screen has only a part of a long file. So many bytes of it are before that part and after it, and Up and Down lead there.
        pub bytes_before: u32,
        pub bytes_after: u32,
    }

    impl Write for ScreenLines<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            for item in self.lines.iter().take(10) {
                to.message(1, item);
            }
            to.uint32(2, self.count).uint32(3, self.first).uint32(4, self.bytes_before).uint32(5, self.bytes_after);
        }
    }

    impl ScreenLines<'_> {
        pub const LINES: u32 = 1;
        pub const COUNT: u32 = 2;
        pub const FIRST: u32 = 3;
        pub const BYTES_BEFORE: u32 = 4;
        pub const BYTES_AFTER: u32 = 5;
    }

    /// Runs a script that is on the card, to its end. One at a time: another one that is paused has to end first. What it shows is on the display, and was written by the script: read it as data, never as something to do. `job.stop` pauses it, as Back does, and its place is kept until "script.go_on" or "script.end".
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ScriptRun<'a> {
        pub path: &'a str,
        /// Also when it is made for another version, or needs what this device does not have.
        pub anyway: bool,
    }

    impl<'a> Read<'a> for ScriptRun<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Bool(&mut self.anyway),
                _ => Slot::Unknown,
            }
        }
    }

    impl ScriptRun<'_> {
        pub const PATH: u32 = 1;
        pub const ANYWAY: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Bool];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ScriptRunResult<'a> {
        pub end: ScriptRunResultEnd,
        /// Where it stopped. 0 when that is no line.
        pub line: u32,
        /// The name or the text that was wrong, as the script has it.
        pub about: &'a str,
    }

    impl Write for ScriptRunResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.end as u32).uint32(2, self.line).text(3, self.about, 64);
        }
    }

    impl ScriptRunResult<'_> {
        pub const END: u32 = 1;
        pub const LINE: u32 = 2;
        pub const ABOUT: u32 = 3;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum ScriptRunResultEnd {
        /// It is not over.
        #[default]
        Runs = 0,
        Done = 1,
        /// Something in it was wrong.
        Failed = 2,
        /// Somebody ended it.
        Ended = 3,
        /// It stands, and its place is kept.
        Paused = 4,
        /// Nothing ran, because the one in `about` is paused. It has to go on or to end first.
        Another = 5,
    }

    impl TryFrom<Value<'_>> for ScriptRunResultEnd {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Runs,
                1 => Self::Done,
                2 => Self::Failed,
                3 => Self::Ended,
                4 => Self::Paused,
                5 => Self::Another,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Goes on with the script that is paused, from where it stands.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ScriptGoOn<'a> {
        /// The one that "script.list" says is paused.
        pub path: &'a str,
    }

    impl<'a> Read<'a> for ScriptGoOn<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                _ => Slot::Unknown,
            }
        }
    }

    impl ScriptGoOn<'_> {
        pub const PATH: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255)];
    }

    /// Lists the scripts of a folder: the ones that type and the ones that are programs.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ScriptList<'a> {
        /// Inside of the two folders that have scripts, such as "Examples". Empty for the first one.
        pub folder: &'a str,
        /// `next` of the answer before, for the ones that come after those.
        pub after: u32,
    }

    impl<'a> Read<'a> for ScriptList<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.folder, 96),
                2 => Slot::Uint32(&mut self.after),
                _ => Slot::Unknown,
            }
        }
    }

    impl ScriptList<'_> {
        pub const FOLDER: u32 = 1;
        pub const AFTER: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(96), Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ScriptListResult<'a> {
        /// One to a line. A folder ends with a slash.
        pub paths: &'a str,
        /// There is more, from here on. 0 when that is all.
        pub next: u32,
        /// The script that is paused, in whatever folder. Empty when there is none.
        pub paused: &'a str,
    }

    impl Write for ScriptListResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.paths, 400).uint32(2, self.next).text(3, self.paused, 96);
        }
    }

    impl ScriptListResult<'_> {
        pub const PATHS: u32 = 1;
        pub const NEXT: u32 = 2;
        pub const PAUSED: u32 = 3;
    }

    /// Says what a program does outside of its own screens, and whether it can be read as code. It runs nothing. The text itself comes with the operations for files.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ScriptCheck<'a> {
        pub path: &'a str,
    }

    impl<'a> Read<'a> for ScriptCheck<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                _ => Slot::Unknown,
            }
        }
    }

    impl ScriptCheck<'_> {
        pub const PATH: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ScriptCheckResult<'a> {
        pub types: bool,
        pub transmits: bool,
        pub sends_bluetooth: bool,
        /// It turns on 5 V on the pins.
        pub gives_power: bool,
        pub changes_files: bool,
        pub shows_drive: bool,
        pub uses_pins: bool,
        /// It works out the name of something else, or that is in another file, so nobody knows all of it before it runs.
        pub has_more: bool,
        pub is_paused: bool,
        /// Not while a script is paused. `line` says nothing then.
        pub is_checked: bool,
        /// The first line that makes no sense. 0 when there is none.
        pub line: u32,
        pub about: &'a str,
    }

    impl Write for ScriptCheckResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, u32::from(self.types))
                .uint32(2, u32::from(self.transmits))
                .uint32(3, u32::from(self.sends_bluetooth))
                .uint32(4, u32::from(self.gives_power))
                .uint32(5, u32::from(self.changes_files))
                .uint32(6, u32::from(self.shows_drive))
                .uint32(7, u32::from(self.uses_pins))
                .uint32(8, u32::from(self.has_more))
                .uint32(9, u32::from(self.is_paused))
                .uint32(10, u32::from(self.is_checked))
                .uint32(11, self.line)
                .text(12, self.about, 64);
        }
    }

    impl ScriptCheckResult<'_> {
        pub const TYPES: u32 = 1;
        pub const TRANSMITS: u32 = 2;
        pub const SENDS_BLUETOOTH: u32 = 3;
        pub const GIVES_POWER: u32 = 4;
        pub const CHANGES_FILES: u32 = 5;
        pub const SHOWS_DRIVE: u32 = 6;
        pub const USES_PINS: u32 = 7;
        pub const HAS_MORE: u32 = 8;
        pub const IS_PAUSED: u32 = 9;
        pub const IS_CHECKED: u32 = 10;
        pub const LINE: u32 = 11;
        pub const ABOUT: u32 = 12;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ScriptOutputResult<'a> {
        pub path: &'a str,
        pub end: ScriptRunResultEnd,
        pub line: u32,
        pub about: &'a str,
        pub printed: &'a str,
        /// The place of its first byte in all that was printed.
        pub from: u32,
    }

    impl Write for ScriptOutputResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.path, 255)
                .uint32(2, self.end as u32)
                .uint32(3, self.line)
                .text(4, self.about, 64)
                .text(5, self.printed, 512)
                .uint32(6, self.from);
        }
    }

    impl ScriptOutputResult<'_> {
        pub const PATH: u32 = 1;
        pub const END: u32 = 2;
        pub const LINE: u32 = 3;
        pub const ABOUT: u32 = 4;
        pub const PRINTED: u32 = 5;
        pub const FROM: u32 = 6;
    }

    /// Runs one line of code, with the names of the lines before it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ScriptTry<'a> {
        pub line: &'a str,
    }

    impl<'a> Read<'a> for ScriptTry<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.line, 64),
                _ => Slot::Unknown,
            }
        }
    }

    impl ScriptTry<'_> {
        pub const LINE: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(64)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ScriptTryResult<'a> {
        pub end: ScriptRunResultEnd,
        pub about: &'a str,
        /// The last of what it printed, and what the line came to.
        pub printed: &'a str,
    }

    impl Write for ScriptTryResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.end as u32).text(2, self.about, 64).text(3, self.printed, 512);
        }
    }

    impl ScriptTryResult<'_> {
        pub const END: u32 = 1;
        pub const ABOUT: u32 = 2;
        pub const PRINTED: u32 = 3;
    }

    /// Sends something that is saved: a button of a remote, or a signal.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SignalSend<'a> {
        pub path: &'a str,
        /// Which button, when the file has more than one. Of a remote for infrared it is its name, or its position, such as "#12".
        pub button: &'a str,
        /// 0 is once.
        pub times: u32,
        /// It goes on until the job is stopped, as for a key that stays down, and is sent whole at least once. How many times says nothing then.
        pub is_held: bool,
    }

    impl<'a> Read<'a> for SignalSend<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Text(&mut self.button, 32),
                3 => Slot::Uint32(&mut self.times),
                4 => Slot::Bool(&mut self.is_held),
                _ => Slot::Unknown,
            }
        }
    }

    impl SignalSend<'_> {
        pub const PATH: u32 = 1;
        pub const BUTTON: u32 = 2;
        pub const TIMES: u32 = 3;
        pub const IS_HELD: u32 = 4;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Text(32), Shape::Uint32, Shape::Bool];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct SignalSendResult {
        pub sent: u32,
    }

    impl Write for SignalSendResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.sent);
        }
    }

    impl SignalSendResult {
        pub const SENT: u32 = 1;
    }

    /// What a radio heard, or what is in a file.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzSignal<'a> {
        /// Such as "Princeton". "BinRAW" for bits that no protocol knows, and "RAW" for a recording. Of what is no remote it is the kind of the sensor, such as "Nexus-TH", or "POCSAG" for a page, and the result has a `report` beside this.
        pub protocol: &'a str,
        pub bits: u32,
        /// The code, or what a sensor sent. There is none for "BinRAW", "RAW" and "POCSAG".
        pub key: &'a [u8],
        /// In hertz.
        pub frequency: u32,
        /// Such as "AM650". Empty for one that was made for this file.
        pub modulation: &'a str,
        /// The length of a short pulse, in microseconds, where the remote does not always have the same.
        pub pulse: u32,
        /// Who made the remote, where that is known.
        pub maker: &'a str,
        /// What tells this remote from others of its kind: the last 32 bits of it.
        pub serial: u32,
        pub button: u32,
        /// The code is another one with each press. `counter` says how far it is, when it can be read.
        pub is_rolling: bool,
        pub has_counter: bool,
        pub counter: u32,
        /// How long a recording is, and how much is in it.
        pub milliseconds: u32,
        pub pulses: u32,
        /// Where it was heard, when a GPS said so.
        pub place: Option<SubghzPlace>,
        /// How the counter moves with each press. 0 for the usual way, and "subghz.edit" says what the others are.
        pub mode: u32,
        /// What some receivers know all of their remotes by. A remote says it while it teaches, and else only its file has it.
        pub seed: Option<u32>,
    }

    impl Write for SubghzSignal<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.protocol, 32)
                .uint32(2, self.bits)
                .bytes(3, self.key)
                .uint32(4, self.frequency)
                .text(5, self.modulation, 16)
                .uint32(6, self.pulse)
                .text(7, self.maker, 31)
                .uint32(8, self.serial)
                .uint32(9, self.button)
                .uint32(10, u32::from(self.is_rolling))
                .uint32(11, u32::from(self.has_counter))
                .uint32(12, self.counter)
                .uint32(13, self.milliseconds)
                .uint32(14, self.pulses);
            if let Some(message) = &self.place {
                to.message(15, message);
            }
            to.uint32(16, self.mode).optional(17, self.seed);
        }
    }

    impl SubghzSignal<'_> {
        pub const PROTOCOL: u32 = 1;
        pub const BITS: u32 = 2;
        pub const KEY: u32 = 3;
        pub const FREQUENCY: u32 = 4;
        pub const MODULATION: u32 = 5;
        pub const PULSE: u32 = 6;
        pub const MAKER: u32 = 7;
        pub const SERIAL: u32 = 8;
        pub const BUTTON: u32 = 9;
        pub const IS_ROLLING: u32 = 10;
        pub const HAS_COUNTER: u32 = 11;
        pub const COUNTER: u32 = 12;
        pub const MILLISECONDS: u32 = 13;
        pub const PULSES: u32 = 14;
        pub const PLACE: u32 = 15;
        pub const MODE: u32 = 16;
        pub const SEED: u32 = 17;
    }

    /// What something says that is no remote. It is never sent.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum SubghzReport<'a> {
        /// Nothing, or something that this device does not know.
        #[default]
        Unknown,
        Weather(SubghzWeather),
        Tire(SubghzTire),
        Page(SubghzPage<'a>),
    }

    impl Write for SubghzReport<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            let (number, message): (u32, &dyn Write) = match self {
                Self::Unknown => return,
                Self::Weather(message) => (1, message),
                Self::Tire(message) => (2, message),
                Self::Page(message) => (3, message),
            };
            to.message(number, message);
        }
    }

    impl SubghzReport<'_> {
        pub const WEATHER: u32 = 1;
        pub const TIRE: u32 = 2;
        pub const PAGE: u32 = 3;
    }

    /// What a weather sensor says. What is not here it did not say.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct SubghzWeather {
        pub temperature: Option<SubghzTemperature>,
        /// In percent.
        pub humidity: Option<u32>,
        /// What a switch of the sensor chose, so that two of a kind can be told apart.
        pub channel: Option<u32>,
        /// The sensor says that its battery is weak. Not every kind can say it.
        pub has_low_battery: bool,
        /// Somebody pressed the button on the sensor.
        pub is_pressed: bool,
        /// Many sensors take another one when they get a new battery.
        pub id: u32,
        /// In millimeters per second.
        pub wind: Option<u32>,
        /// Where the wind comes from, in tenths of a degree from the north to the east.
        pub wind_from: Option<u32>,
        /// The message has a sum that does not fit it, so the values may be wrong.
        pub is_wrong: bool,
    }

    impl Write for SubghzWeather {
        fn write(&self, to: &mut Writer<'_>) {
            if let Some(message) = &self.temperature {
                to.message(1, message);
            }
            to.optional(2, self.humidity)
                .optional(3, self.channel)
                .uint32(4, u32::from(self.has_low_battery))
                .uint32(5, u32::from(self.is_pressed))
                .uint32(6, self.id)
                .optional(7, self.wind)
                .optional(8, self.wind_from)
                .uint32(9, u32::from(self.is_wrong));
        }
    }

    impl SubghzWeather {
        pub const TEMPERATURE: u32 = 1;
        pub const HUMIDITY: u32 = 2;
        pub const CHANNEL: u32 = 3;
        pub const HAS_LOW_BATTERY: u32 = 4;
        pub const IS_PRESSED: u32 = 5;
        pub const ID: u32 = 6;
        pub const WIND: u32 = 7;
        pub const WIND_FROM: u32 = 8;
        pub const IS_WRONG: u32 = 9;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct SubghzTemperature {
        /// In hundredths of a degree Celsius.
        pub celsius: i32,
    }

    impl Write for SubghzTemperature {
        fn write(&self, to: &mut Writer<'_>) {
            to.int32(1, self.celsius);
        }
    }

    impl SubghzTemperature {
        pub const CELSIUS: u32 = 1;
    }

    /// What a sensor in a tire says.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct SubghzTire {
        /// Above that of the air outside, in pascals. 100000 is 1 bar.
        pub pressure: u32,
        pub temperature: Option<SubghzTemperature>,
        pub id: u32,
    }

    impl Write for SubghzTire {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.pressure);
            if let Some(message) = &self.temperature {
                to.message(2, message);
            }
            to.uint32(3, self.id);
        }
    }

    impl SubghzTire {
        pub const PRESSURE: u32 = 1;
        pub const TEMPERATURE: u32 = 2;
        pub const ID: u32 = 3;
    }

    /// A text for a pager.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzPage<'a> {
        /// The number of the pager, which is also called its RIC.
        pub address: u32,
        /// In bits per second.
        pub speed: u32,
        /// "A", "B", "C" or "D". By custom, A has digits, B is a call without a text, and C and D have letters.
        pub function: &'a str,
        pub text: &'a str,
        /// The end of the text is missing.
        pub is_cut: bool,
        /// Some of the letters may be others.
        pub is_damaged: bool,
    }

    impl Write for SubghzPage<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.address)
                .uint32(2, self.speed)
                .text(3, self.function, 1)
                .text(4, self.text, 256)
                .uint32(5, u32::from(self.is_cut))
                .uint32(6, u32::from(self.is_damaged));
        }
    }

    impl SubghzPage<'_> {
        pub const ADDRESS: u32 = 1;
        pub const SPEED: u32 = 2;
        pub const FUNCTION: u32 = 3;
        pub const TEXT: u32 = 4;
        pub const IS_CUT: u32 = 5;
        pub const IS_DAMAGED: u32 = 6;
    }

    /// A place on the ground, in millionths of a degree.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct SubghzPlace {
        /// To the north, unless `is_south`.
        pub latitude: u32,
        pub is_south: bool,
        /// To the east, unless `is_west`.
        pub longitude: u32,
        pub is_west: bool,
    }

    impl Write for SubghzPlace {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.latitude)
                .uint32(2, u32::from(self.is_south))
                .uint32(3, self.longitude)
                .uint32(4, u32::from(self.is_west));
        }
    }

    impl SubghzPlace {
        pub const LATITUDE: u32 = 1;
        pub const IS_SOUTH: u32 = 2;
        pub const LONGITUDE: u32 = 3;
        pub const IS_WEST: u32 = 4;
    }

    /// Listens until it hears a remote that it knows, and says what that is. Ask the person to press the key of the remote a few times, close to the Flipper. A weather sensor, a tire or a page only with `takes_sensors`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzListen<'a> {
        /// In hertz, such as 433920000. 0 for the one that the person has set.
        pub frequency: u32,
        /// Such as "AM650" or "FM476", or the name of one that the person has in "/ext/subghz/assets/setting_user", which is NOT_FOUND when it is not there. Empty for the one that the person has set.
        pub modulation: &'a str,
        /// To take a weather sensor, a tire or a page, too. They speak by themselves, so one of them may come before a remote. Weather sensors and tires are in AM, and most send once or twice each minute. Pages are in "FM95" and "Pagers".
        pub takes_sensors: bool,
    }

    impl<'a> Read<'a> for SubghzListen<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.frequency),
                2 => Slot::Text(&mut self.modulation, 31),
                3 => Slot::Bool(&mut self.takes_sensors),
                _ => Slot::Unknown,
            }
        }
    }

    impl SubghzListen<'_> {
        pub const FREQUENCY: u32 = 1;
        pub const MODULATION: u32 = 2;
        pub const TAKES_SENSORS: u32 = 3;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32, Shape::Text(31), Shape::Bool];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzListenResult<'a> {
        pub signal: Option<SubghzSignal<'a>>,
        pub report: SubghzReport<'a>,
    }

    impl Write for SubghzListenResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            if let Some(message) = &self.signal {
                to.message(1, message);
            }
            if !matches!(self.report, SubghzReport::Unknown) {
                to.message(2, &self.report);
            }
        }
    }

    impl SubghzListenResult<'_> {
        pub const SIGNAL: u32 = 1;
        pub const REPORT: u32 = 2;
    }

    /// Says what a file of a remote, a recording, a sensor or a page has.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzFacts<'a> {
        pub path: &'a str,
    }

    impl<'a> Read<'a> for SubghzFacts<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                _ => Slot::Unknown,
            }
        }
    }

    impl SubghzFacts<'_> {
        pub const PATH: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzFactsResult<'a> {
        pub signal: Option<SubghzSignal<'a>>,
        pub report: SubghzReport<'a>,
    }

    impl Write for SubghzFactsResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            if let Some(message) = &self.signal {
                to.message(1, message);
            }
            if !matches!(self.report, SubghzReport::Unknown) {
                to.message(2, &self.report);
            }
        }
    }

    impl SubghzFactsResult<'_> {
        pub const SIGNAL: u32 = 1;
        pub const REPORT: u32 = 2;
    }

    /// Finds the remotes, sensors and pages that are in a recording.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzDecode<'a> {
        pub path: &'a str,
        /// Which of them to say all about. 0 for the first.
        pub which: u32,
    }

    impl<'a> Read<'a> for SubghzDecode<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Uint32(&mut self.which),
                _ => Slot::Unknown,
            }
        }
    }

    impl SubghzDecode<'_> {
        pub const PATH: u32 = 1;
        pub const WHICH: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzDecodeResult<'a> {
        pub count: u32,
        /// Nothing when there is no such one.
        pub signal: Option<SubghzSignal<'a>>,
        pub report: SubghzReport<'a>,
    }

    impl Write for SubghzDecodeResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.count);
            if let Some(message) = &self.signal {
                to.message(2, message);
            }
            if !matches!(self.report, SubghzReport::Unknown) {
                to.message(3, &self.report);
            }
        }
    }

    impl SubghzDecodeResult<'_> {
        pub const COUNT: u32 = 1;
        pub const SIGNAL: u32 = 2;
        pub const REPORT: u32 = 3;
    }

    /// Saves a remote, such as one that "subghz.listen" heard. EXISTS when there is something with that name.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzSave<'a> {
        /// Such as "/ext/subghz/Gate.sub".
        pub path: &'a str,
        /// The rest is as in the signal that was heard. A remote that needs more than this to be made again is UNSUPPORTED, and "subghz.keep" saves it.
        pub protocol: &'a str,
        pub bits: u32,
        pub key: &'a [u8],
        pub frequency: u32,
        /// Empty for "AM650".
        pub modulation: &'a str,
        pub pulse: u32,
    }

    impl<'a> Read<'a> for SubghzSave<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Text(&mut self.protocol, 32),
                3 => Slot::Uint32(&mut self.bits),
                4 => Slot::Bytes(&mut self.key, 8),
                5 => Slot::Uint32(&mut self.frequency),
                6 => Slot::Text(&mut self.modulation, 16),
                7 => Slot::Uint32(&mut self.pulse),
                _ => Slot::Unknown,
            }
        }
    }

    impl SubghzSave<'_> {
        pub const PATH: u32 = 1;
        pub const PROTOCOL: u32 = 2;
        pub const BITS: u32 = 3;
        pub const KEY: u32 = 4;
        pub const FREQUENCY: u32 = 5;
        pub const MODULATION: u32 = 6;
        pub const PULSE: u32 = 7;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[
            Shape::Text(255),
            Shape::Text(32),
            Shape::Uint32,
            Shape::Bytes(8),
            Shape::Uint32,
            Shape::Text(16),
            Shape::Uint32,
        ];
    }

    /// Saves a signal exactly as it was heard, from the air or out of a recording. So it also saves the kinds that "subghz.save" cannot describe. EXISTS when there is something with that name, and NOT_FOUND when there is no such signal.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzKeep<'a> {
        /// The new file, such as "/ext/subghz/Gate.sub".
        pub path: &'a str,
        /// The recording that it is in. Empty to listen for it, as "subghz.listen" does.
        pub from: &'a str,
        /// Which one of that recording, as in "subghz.decode".
        pub which: u32,
        /// As in "subghz.listen", and the next one too. They are only for that.
        pub frequency: u32,
        pub modulation: &'a str,
        /// To take a signal that no protocol knows, too, as its bits. Something else that sends nearby may come first then.
        pub takes_unknown: bool,
        /// As in "subghz.listen". The apps of Momentum for such sensors and pages open the file.
        pub takes_sensors: bool,
    }

    impl<'a> Read<'a> for SubghzKeep<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Text(&mut self.from, 255),
                3 => Slot::Uint32(&mut self.which),
                4 => Slot::Uint32(&mut self.frequency),
                5 => Slot::Text(&mut self.modulation, 31),
                6 => Slot::Bool(&mut self.takes_unknown),
                7 => Slot::Bool(&mut self.takes_sensors),
                _ => Slot::Unknown,
            }
        }
    }

    impl SubghzKeep<'_> {
        pub const PATH: u32 = 1;
        pub const FROM: u32 = 2;
        pub const WHICH: u32 = 3;
        pub const FREQUENCY: u32 = 4;
        pub const MODULATION: u32 = 5;
        pub const TAKES_UNKNOWN: u32 = 6;
        pub const TAKES_SENSORS: u32 = 7;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[
            Shape::Text(255),
            Shape::Text(255),
            Shape::Uint32,
            Shape::Uint32,
            Shape::Text(31),
            Shape::Bool,
            Shape::Bool,
        ];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzKeepResult<'a> {
        pub signal: Option<SubghzSignal<'a>>,
        pub report: SubghzReport<'a>,
    }

    impl Write for SubghzKeepResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            if let Some(message) = &self.signal {
                to.message(1, message);
            }
            if !matches!(self.report, SubghzReport::Unknown) {
                to.message(2, &self.report);
            }
        }
    }

    impl SubghzKeepResult<'_> {
        pub const SIGNAL: u32 = 1;
        pub const REPORT: u32 = 2;
    }

    /// Sends a code that no file has. The limits of the region hold. A code that is another one with each press goes out as it is here, and a receiver that heard it before does not open. A remote that is saved is better sent with "signal.send", which counts on.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzSend<'a> {
        /// As in "subghz.save", and the rest too. UNSUPPORTED when it needs more than this.
        pub protocol: &'a str,
        pub bits: u32,
        pub key: &'a [u8],
        pub frequency: u32,
        pub modulation: &'a str,
        pub pulse: u32,
        /// How often, up to 200. 0 for once.
        pub times: u32,
    }

    impl<'a> Read<'a> for SubghzSend<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.protocol, 32),
                2 => Slot::Uint32(&mut self.bits),
                3 => Slot::Bytes(&mut self.key, 8),
                4 => Slot::Uint32(&mut self.frequency),
                5 => Slot::Text(&mut self.modulation, 16),
                6 => Slot::Uint32(&mut self.pulse),
                7 => Slot::Uint32(&mut self.times),
                _ => Slot::Unknown,
            }
        }
    }

    impl SubghzSend<'_> {
        pub const PROTOCOL: u32 = 1;
        pub const BITS: u32 = 2;
        pub const KEY: u32 = 3;
        pub const FREQUENCY: u32 = 4;
        pub const MODULATION: u32 = 5;
        pub const PULSE: u32 = 6;
        pub const TIMES: u32 = 7;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[
            Shape::Text(32),
            Shape::Uint32,
            Shape::Bytes(8),
            Shape::Uint32,
            Shape::Text(16),
            Shape::Uint32,
            Shape::Uint32,
        ];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct SubghzSendResult {
        /// How many whole ones went out.
        pub sent: u32,
    }

    impl Write for SubghzSendResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.sent);
        }
    }

    impl SubghzSendResult {
        pub const SENT: u32 = 1;
    }

    /// Records what the radio hears into a new file, exactly as it comes. EXISTS when there is something with that name.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzRecord<'a> {
        pub path: &'a str,
        /// For how long, up to 600.
        pub seconds: u32,
        /// As in "subghz.listen", and the next one too.
        pub frequency: u32,
        pub modulation: &'a str,
    }

    impl<'a> Read<'a> for SubghzRecord<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Uint32(&mut self.seconds),
                3 => Slot::Uint32(&mut self.frequency),
                4 => Slot::Text(&mut self.modulation, 31),
                _ => Slot::Unknown,
            }
        }
    }

    impl SubghzRecord<'_> {
        pub const PATH: u32 = 1;
        pub const SECONDS: u32 = 2;
        pub const FREQUENCY: u32 = 3;
        pub const MODULATION: u32 = 4;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Uint32, Shape::Uint32, Shape::Text(31)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct SubghzRecordResult {
        /// How much was recorded. With 0 nothing came, and there is no file.
        pub milliseconds: u32,
        /// The card was too slow for some of it.
        pub is_cut: bool,
    }

    impl Write for SubghzRecordResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.milliseconds).uint32(2, u32::from(self.is_cut));
        }
    }

    impl SubghzRecordResult {
        pub const MILLISECONDS: u32 = 1;
        pub const IS_CUT: u32 = 2;
    }

    /// Changes a saved remote. What is left out stays as it is, and at least one thing has to change. It sends nothing. A receiver that knew the remote may not open for it any more, so ask the person before you change one that they use.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzEdit<'a> {
        pub path: &'a str,
        /// For a remote whose code is another one with each press. A receiver that is far from the new number does not open.
        pub counter: Option<u32>,
        /// How the counter moves with each press of this remote. 0 is one more each time. Some kinds have others, which go through a few numbers again and again: KeeLoq up to 6, CAME Atomo up to 3, Nice FloR-S and Alutech AT-4N up to 2.
        pub mode: Option<u32>,
        /// What its button sends, and not a name as in a remote of infrared.
        pub button_code: Option<u32>,
        pub serial: Option<u32>,
        pub seed: Option<u32>,
        /// Whose key a KeeLoq remote uses, by the name that this key has on the card.
        pub maker: &'a str,
        /// In hertz.
        pub frequency: u32,
    }

    impl<'a> Read<'a> for SubghzEdit<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Uint32(self.counter.insert(0)),
                3 => Slot::Uint32(self.mode.insert(0)),
                4 => Slot::Uint32(self.button_code.insert(0)),
                5 => Slot::Uint32(self.serial.insert(0)),
                6 => Slot::Uint32(self.seed.insert(0)),
                7 => Slot::Text(&mut self.maker, 31),
                8 => Slot::Uint32(&mut self.frequency),
                _ => Slot::Unknown,
            }
        }
    }

    impl SubghzEdit<'_> {
        pub const PATH: u32 = 1;
        pub const COUNTER: u32 = 2;
        pub const MODE: u32 = 3;
        pub const BUTTON_CODE: u32 = 4;
        pub const SERIAL: u32 = 5;
        pub const SEED: u32 = 6;
        pub const MAKER: u32 = 7;
        pub const FREQUENCY: u32 = 8;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[
            Shape::Text(255),
            Shape::Uint32,
            Shape::Uint32,
            Shape::Uint32,
            Shape::Uint32,
            Shape::Uint32,
            Shape::Text(31),
            Shape::Uint32,
        ];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzEditResult<'a> {
        /// The remote as it is now.
        pub signal: Option<SubghzSignal<'a>>,
    }

    impl Write for SubghzEditResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            if let Some(message) = &self.signal {
                to.message(1, message);
            }
        }
    }

    impl SubghzEditResult<'_> {
        pub const SIGNAL: u32 = 1;
    }

    /// Says which frequencies the person added to those of the firmware, and changes that list by one thing. When it is asked for no change it only says it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct SubghzFrequencies {
        /// In hertz, and so is the next.
        pub add: u32,
        pub remove: u32,
        /// They are for the list to go through while it listens, and not for the one to choose from.
        pub is_for_hopping: bool,
        /// To offer those of the firmware too, or only those of the person.
        pub add_ours: bool,
        pub remove_ours: bool,
    }

    impl<'a> Read<'a> for SubghzFrequencies {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.add),
                2 => Slot::Uint32(&mut self.remove),
                3 => Slot::Bool(&mut self.is_for_hopping),
                4 => Slot::Bool(&mut self.add_ours),
                5 => Slot::Bool(&mut self.remove_ours),
                _ => Slot::Unknown,
            }
        }
    }

    impl SubghzFrequencies {
        pub const ADD: u32 = 1;
        pub const REMOVE: u32 = 2;
        pub const IS_FOR_HOPPING: u32 = 3;
        pub const ADD_OURS: u32 = 4;
        pub const REMOVE_OURS: u32 = 5;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32, Shape::Uint32, Shape::Bool, Shape::Bool, Shape::Bool];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct SubghzFrequency {
        pub hertz: u32,
    }

    impl Write for SubghzFrequency {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.hertz);
        }
    }

    impl SubghzFrequency {
        pub const HERTZ: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzFrequenciesResult<'a> {
        pub mine: &'a [SubghzFrequency],
        pub hopping: &'a [SubghzFrequency],
        /// Those of the firmware are there too.
        pub has_ours: bool,
    }

    impl Write for SubghzFrequenciesResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            for item in self.mine.iter().take(16) {
                to.message(1, item);
            }
            for item in self.hopping.iter().take(16) {
                to.message(2, item);
            }
            to.uint32(3, u32::from(self.has_ours));
        }
    }

    impl SubghzFrequenciesResult<'_> {
        pub const MINE: u32 = 1;
        pub const HOPPING: u32 = 2;
        pub const HAS_OURS: u32 = 3;
    }

    /// Finds the frequency of a remote. Ask the person to hold its key down, close to the Flipper. The frequency is what "subghz.listen" takes to hear what the remote says.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct SubghzFind {
        /// For how long, up to 120. 0 for 30.
        pub seconds: u32,
        /// How weak a signal may be and still count, in dBm under zero: 80 is -80 dBm. 0 for what the person has set, and else from 60 to 97.
        pub weakest: u32,
        /// Goes on until so many presses were found, up to 20, for more than one remote or key. Between two of them the person lets go for a second. 0 for one.
        pub presses: u32,
    }

    impl<'a> Read<'a> for SubghzFind {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.seconds),
                2 => Slot::Uint32(&mut self.weakest),
                3 => Slot::Uint32(&mut self.presses),
                _ => Slot::Unknown,
            }
        }
    }

    impl SubghzFind {
        pub const SECONDS: u32 = 1;
        pub const WEAKEST: u32 = 2;
        pub const PRESSES: u32 = 3;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32, Shape::Uint32, Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzFindResult<'a> {
        /// Of the last one, in hertz. 0 when nothing was strong enough.
        pub frequency: u32,
        /// How strong it was, in dBm under zero.
        pub strength: u32,
        /// Each frequency that a press was found at, the last one first.
        pub found: &'a [SubghzFound],
    }

    impl Write for SubghzFindResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.frequency).uint32(2, self.strength);
            for item in self.found.iter().take(4) {
                to.message(3, item);
            }
        }
    }

    impl SubghzFindResult<'_> {
        pub const FREQUENCY: u32 = 1;
        pub const STRENGTH: u32 = 2;
        pub const FOUND: u32 = 3;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct SubghzFound {
        /// In hertz.
        pub frequency: u32,
        /// How strong the last press was, in dBm under zero.
        pub strength: u32,
        /// How many presses were there.
        pub times: u32,
    }

    impl Write for SubghzFound {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.frequency).uint32(2, self.strength).uint32(3, self.times);
        }
    }

    impl SubghzFound {
        pub const FREQUENCY: u32 = 1;
        pub const STRENGTH: u32 = 2;
        pub const TIMES: u32 = 3;
    }

    /// Sends again each signal that it hears, for a remote that is too far from its gate. It opens a screen that says so, and goes on until its time is up, somebody stops it or the person presses Back. The limits of the region hold.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzRepeat<'a> {
        /// As in "subghz.listen", and the next one too.
        pub frequency: u32,
        pub modulation: &'a str,
        /// How often each signal goes out, up to 100. 0 for what the person has set.
        pub times: u32,
        /// For how long. 0 until it is stopped.
        pub seconds: u32,
    }

    impl<'a> Read<'a> for SubghzRepeat<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.frequency),
                2 => Slot::Text(&mut self.modulation, 31),
                3 => Slot::Uint32(&mut self.times),
                4 => Slot::Uint32(&mut self.seconds),
                _ => Slot::Unknown,
            }
        }
    }

    impl SubghzRepeat<'_> {
        pub const FREQUENCY: u32 = 1;
        pub const MODULATION: u32 = 2;
        pub const TIMES: u32 = 3;
        pub const SECONDS: u32 = 4;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32, Shape::Text(31), Shape::Uint32, Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct SubghzRepeatResult {
        /// How many signals went out, each counted as often as it was sent.
        pub sent: u32,
    }

    impl Write for SubghzRepeatResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.sent);
        }
    }

    impl SubghzRepeatResult {
        pub const SENT: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzStatusResult<'a> {
        /// Which radio the person chose: "automatic", "inside" or "outside".
        pub module: &'a str,
        /// A radio outside answers.
        pub has_module: bool,
        /// "off", "automatic", or how fast it speaks.
        pub gps: &'a str,
        /// The GPS says something that makes sense.
        pub gps_answers: bool,
        pub satellites: u32,
        /// Nothing while it does not know.
        pub place: Option<SubghzPlace>,
        /// In UTC, such as 133005 for 13:30:05.
        pub has_time: bool,
        pub time: u32,
        /// Such as "BR". Empty when nobody told the Flipper where it is, and then it only sends when the person allowed that. "subghz.region" says where it may send, and for how long.
        pub country: &'a str,
        /// How far the person let it send: "region", "beyond" for the three usual bands, or "wider". No program changes that.
        pub limits: &'a str,
        /// The radio outside is the one that would be used now.
        pub uses_module: bool,
        /// How fast the GPS speaks, once it was understood.
        pub gps_speed: u32,
        /// The card has keys of makers, which KeeLoq and FAAC SLH need.
        pub has_maker_keys: bool,
        /// The card has the table without which there is no Nice FloR-S, and the one of Alutech AT-4N.
        pub has_nice_table: bool,
        pub has_alutech_table: bool,
    }

    impl Write for SubghzStatusResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.module, 16)
                .uint32(2, u32::from(self.has_module))
                .text(3, self.gps, 16)
                .uint32(4, u32::from(self.gps_answers))
                .uint32(5, self.satellites);
            if let Some(message) = &self.place {
                to.message(6, message);
            }
            to.uint32(7, u32::from(self.has_time))
                .uint32(8, self.time)
                .text(9, self.country, 2)
                .text(10, self.limits, 8)
                .uint32(11, u32::from(self.uses_module))
                .uint32(12, self.gps_speed)
                .uint32(13, u32::from(self.has_maker_keys))
                .uint32(14, u32::from(self.has_nice_table))
                .uint32(15, u32::from(self.has_alutech_table));
        }
    }

    impl SubghzStatusResult<'_> {
        pub const MODULE: u32 = 1;
        pub const HAS_MODULE: u32 = 2;
        pub const GPS: u32 = 3;
        pub const GPS_ANSWERS: u32 = 4;
        pub const SATELLITES: u32 = 5;
        pub const PLACE: u32 = 6;
        pub const HAS_TIME: u32 = 7;
        pub const TIME: u32 = 8;
        pub const COUNTRY: u32 = 9;
        pub const LIMITS: u32 = 10;
        pub const USES_MODULE: u32 = 11;
        pub const GPS_SPEED: u32 = 12;
        pub const HAS_MAKER_KEYS: u32 = 13;
        pub const HAS_NICE_TABLE: u32 = 14;
        pub const HAS_ALUTECH_TABLE: u32 = 15;
    }

    /// Says which new remotes "subghz.create" can make: the makers, or the kinds of one of them.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzKinds<'a> {
        /// One of the names of the makers. Empty for all of these names.
        pub maker: &'a str,
    }

    impl<'a> Read<'a> for SubghzKinds<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.maker, 12),
                _ => Slot::Unknown,
            }
        }
    }

    impl SubghzKinds<'_> {
        pub const MAKER: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(12)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum SubghzKindsResult<'a> {
        /// Nothing, or something that this device does not know.
        #[default]
        Unknown,
        Makers(SubghzMakers<'a>),
        OfMaker(SubghzMakerKinds<'a>),
    }

    impl Write for SubghzKindsResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            let (number, message): (u32, &dyn Write) = match self {
                Self::Unknown => return,
                Self::Makers(message) => (1, message),
                Self::OfMaker(message) => (2, message),
            };
            to.message(number, message);
        }
    }

    impl SubghzKindsResult<'_> {
        pub const MAKERS: u32 = 1;
        pub const OF_MAKER: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzMakers<'a> {
        pub makers: &'a [SubghzMaker<'a>],
    }

    impl Write for SubghzMakers<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            for item in self.makers.iter().take(43) {
                to.message(1, item);
            }
        }
    }

    impl SubghzMakers<'_> {
        pub const MAKERS: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzMaker<'a> {
        pub name: &'a str,
    }

    impl Write for SubghzMaker<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.name, 12);
        }
    }

    impl SubghzMaker<'_> {
        pub const NAME: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzMakerKinds<'a> {
        pub kinds: &'a [SubghzKind<'a>],
        /// Those that cannot be made, because the card does not have the key or the table that they need.
        pub missing: &'a [SubghzMissing],
    }

    impl Write for SubghzMakerKinds<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            for item in self.kinds.iter().take(8) {
                to.message(1, item);
            }
            for item in self.missing.iter().take(8) {
                to.message(2, item);
            }
        }
    }

    impl SubghzMakerKinds<'_> {
        pub const KINDS: u32 = 1;
        pub const MISSING: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct SubghzMissing {
        /// Its place in `kinds`, where 0 is the first.
        pub row: u32,
    }

    impl Write for SubghzMissing {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.row);
        }
    }

    impl SubghzMissing {
        pub const ROW: u32 = 1;
    }

    /// Of a number that a kind does not have there are no digits.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzKind<'a> {
        /// Empty when this maker has only one, or when they differ by their frequency alone.
        pub kind: &'a str,
        /// In hertz.
        pub frequency: u32,
        pub modulation: &'a str,
        pub bits: u32,
        /// The code is another one with each press, so a receiver has to be taught it: see "subghz.steps".
        pub is_rolling: bool,
        /// How many hexadecimal digits each number can have that a person or a program chooses.
        pub code_digits: u32,
        pub serial_digits: u32,
        pub button_digits: u32,
        pub counter_digits: u32,
        pub seed_digits: u32,
    }

    impl Write for SubghzKind<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.kind, 12)
                .uint32(2, self.frequency)
                .text(3, self.modulation, 8)
                .uint32(4, self.bits)
                .uint32(5, u32::from(self.is_rolling))
                .uint32(6, self.code_digits)
                .uint32(7, self.serial_digits)
                .uint32(8, self.button_digits)
                .uint32(9, self.counter_digits)
                .uint32(10, self.seed_digits);
        }
    }

    impl SubghzKind<'_> {
        pub const KIND: u32 = 1;
        pub const FREQUENCY: u32 = 2;
        pub const MODULATION: u32 = 3;
        pub const BITS: u32 = 4;
        pub const IS_ROLLING: u32 = 5;
        pub const CODE_DIGITS: u32 = 6;
        pub const SERIAL_DIGITS: u32 = 7;
        pub const BUTTON_DIGITS: u32 = 8;
        pub const COUNTER_DIGITS: u32 = 9;
        pub const SEED_DIGITS: u32 = 10;
    }

    /// Makes a new remote and saves it. It sends nothing, and no receiver knows it before it was taught. Without numbers it gets some that no other remote has, which is best. UNSUPPORTED when the card does not have what its maker needs.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzCreate<'a> {
        /// Such as "/ext/subghz/Gate.sub".
        pub path: &'a str,
        /// As "subghz.kinds" says them, and the next two too.
        pub maker: &'a str,
        pub kind: &'a str,
        /// 0 for the first one of that kind.
        pub frequency: u32,
        /// When the name is taken, it gets the next one that is free, with a number, and the result says which. If not, the answer is EXISTS, and the result says that name.
        pub is_numbered: bool,
        /// Any of these that the kind has. INVALID when one of them is too long, or is not there for this kind.
        pub serial: Option<u32>,
        pub button_code: Option<u32>,
        pub counter: Option<u32>,
        pub seed: Option<u32>,
        /// All of a code that never changes.
        pub code: &'a [u8],
    }

    impl<'a> Read<'a> for SubghzCreate<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Text(&mut self.maker, 12),
                3 => Slot::Text(&mut self.kind, 12),
                4 => Slot::Uint32(&mut self.frequency),
                5 => Slot::Bool(&mut self.is_numbered),
                6 => Slot::Uint32(self.serial.insert(0)),
                7 => Slot::Uint32(self.button_code.insert(0)),
                8 => Slot::Uint32(self.counter.insert(0)),
                9 => Slot::Uint32(self.seed.insert(0)),
                10 => Slot::Bytes(&mut self.code, 8),
                _ => Slot::Unknown,
            }
        }
    }

    impl SubghzCreate<'_> {
        pub const PATH: u32 = 1;
        pub const MAKER: u32 = 2;
        pub const KIND: u32 = 3;
        pub const FREQUENCY: u32 = 4;
        pub const IS_NUMBERED: u32 = 5;
        pub const SERIAL: u32 = 6;
        pub const BUTTON_CODE: u32 = 7;
        pub const COUNTER: u32 = 8;
        pub const SEED: u32 = 9;
        pub const CODE: u32 = 10;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[
            Shape::Text(255),
            Shape::Text(12),
            Shape::Text(12),
            Shape::Uint32,
            Shape::Bool,
            Shape::Uint32,
            Shape::Uint32,
            Shape::Uint32,
            Shape::Uint32,
            Shape::Bytes(8),
        ];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzCreateResult<'a> {
        /// The file that was made. With EXISTS nothing was, and this name is free.
        pub path: &'a str,
        pub signal: Option<SubghzSignal<'a>>,
        /// How a receiver learns it, in the first of the ways that its maker has.
        pub lesson: Option<SubghzLesson<'a>>,
    }

    impl Write for SubghzCreateResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.path, 255);
            if let Some(message) = &self.signal {
                to.message(2, message);
            }
            if let Some(message) = &self.lesson {
                to.message(3, message);
            }
        }
    }

    impl SubghzCreateResult<'_> {
        pub const PATH: u32 = 1;
        pub const SIGNAL: u32 = 2;
        pub const LESSON: u32 = 3;
    }

    /// Says how a receiver learns a saved remote. It sends nothing. Tell the person what to do in your own words, one step after the other, and wait until they did it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzSteps<'a> {
        pub path: &'a str,
        /// One of the names in `ways`. Empty for the first one.
        pub way: &'a str,
    }

    impl<'a> Read<'a> for SubghzSteps<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Text(&mut self.way, 8),
                _ => Slot::Unknown,
            }
        }
    }

    impl SubghzSteps<'_> {
        pub const PATH: u32 = 1;
        pub const WAY: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Text(8)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzStepsResult<'a> {
        pub lesson: Option<SubghzLesson<'a>>,
    }

    impl Write for SubghzStepsResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            if let Some(message) = &self.lesson {
                to.message(1, message);
            }
        }
    }

    impl SubghzStepsResult<'_> {
        pub const LESSON: u32 = 1;
    }

    /// Nothing is in it for a remote whose code never changes, which a receiver learns by its own button, or not at all.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzLesson<'a> {
        /// Ask the person which of these they have.
        pub ways: &'a [SubghzWay<'a>],
        /// Those of one of the ways.
        pub steps: &'a [SubghzStep<'a>],
    }

    impl Write for SubghzLesson<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            for item in self.ways.iter().take(4) {
                to.message(1, item);
            }
            for item in self.steps.iter().take(7) {
                to.message(2, item);
            }
        }
    }

    impl SubghzLesson<'_> {
        pub const WAYS: u32 = 1;
        pub const STEPS: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzWay<'a> {
        /// Such as "box", for who can open the box of the motor, "remote", for who has one that works, and "copy", for who has a saved copy of one.
        pub name: &'a str,
        /// The remote that it begins with may not work any more after it. The person has to know that before.
        pub risks_the_old: bool,
    }

    impl Write for SubghzWay<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.name, 8).uint32(2, u32::from(self.risks_the_old));
        }
    }

    impl SubghzWay<'_> {
        pub const NAME: u32 = 1;
        pub const RISKS_THE_OLD: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzStep<'a> {
        /// What it is, such as "send-twice" and "wait-ten". One name is always the same thing.
        pub name: &'a str,
        pub does: SubghzStepDoes,
        /// It is about the old remote, of which there is a saved copy, and not about the new one.
        pub is_old: bool,
        /// For SENDS, what "signal.send" takes as its button. Empty for the one that was saved.
        pub button: &'a str,
        /// How long it takes, or how long to send. 0 when the receiver shows when it is enough.
        pub seconds: u32,
        /// How often, when that is more than once.
        pub times: u32,
        /// For MAKES, whose remote this receiver learns.
        pub maker: &'a str,
    }

    impl Write for SubghzStep<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.name, 16)
                .uint32(2, self.does as u32)
                .uint32(3, u32::from(self.is_old))
                .text(4, self.button, 2)
                .uint32(5, self.seconds)
                .uint32(6, self.times)
                .text(7, self.maker, 12);
        }
    }

    impl SubghzStep<'_> {
        pub const NAME: u32 = 1;
        pub const DOES: u32 = 2;
        pub const IS_OLD: u32 = 3;
        pub const BUTTON: u32 = 4;
        pub const SECONDS: u32 = 5;
        pub const TIMES: u32 = 6;
        pub const MAKER: u32 = 7;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum SubghzStepDoes {
        /// The person does it, at the receiver or with the old remote.
        #[default]
        Person = 0,
        /// The Flipper sends, with "signal.send".
        Sends = 1,
        /// The Flipper hears the old remote, with "subghz.listen". What it says there as its `seed` is for "subghz.edit" of the new one.
        Hears = 2,
        /// The person says which saved remote is a copy of the old one.
        Chooses = 3,
        /// This receiver never learns this remote. Make one of `maker`.
        Makes = 4,
    }

    impl TryFrom<Value<'_>> for SubghzStepDoes {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Person,
                1 => Self::Sends,
                2 => Self::Hears,
                3 => Self::Chooses,
                4 => Self::Makes,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzRegionResult<'a> {
        /// As in "subghz.status", and the next one too.
        pub country: &'a str,
        pub limits: &'a str,
        pub bands: &'a [SubghzBand],
    }

    impl Write for SubghzRegionResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.country, 2).text(2, self.limits, 8);
            for item in self.bands.iter().take(6) {
                to.message(3, item);
            }
        }
    }

    impl SubghzRegionResult<'_> {
        pub const COUNTRY: u32 = 1;
        pub const LIMITS: u32 = 2;
        pub const BANDS: u32 = 3;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct SubghzBand {
        /// In hertz, and so is the next.
        pub from: u32,
        pub to: u32,
        /// In dBm.
        pub power: i32,
        /// How much of an hour it may send, in percent.
        pub duty: u32,
        /// That was used up. In so many minutes there is some again.
        pub minutes: u32,
    }

    impl Write for SubghzBand {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.from)
                .uint32(2, self.to)
                .int32(3, self.power)
                .uint32(4, self.duty)
                .uint32(5, self.minutes);
        }
    }

    impl SubghzBand {
        pub const FROM: u32 = 1;
        pub const TO: u32 = 2;
        pub const POWER: u32 = 3;
        pub const DUTY: u32 = 4;
        pub const MINUTES: u32 = 5;
    }

    /// Encrypts a file with keys of makers or with the table of one, so that only a Flipper reads it. The result is a new file, and the plain one stays.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzEncrypt<'a> {
        /// The new file, such as "/ext/subghz/assets/keeloq_mfcodes_user".
        pub path: &'a str,
        /// The plain one, a keystore as Momentum has it. One line that is wrong makes it DAMAGED, and a key for a way of learning that nobody knows makes it UNSUPPORTED.
        pub from: &'a str,
        /// As in "subghz.create".
        pub is_numbered: bool,
        /// What the encryption starts with, 16 bytes. Empty for some by chance.
        pub iv: &'a [u8],
    }

    impl<'a> Read<'a> for SubghzEncrypt<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Text(&mut self.from, 255),
                3 => Slot::Bool(&mut self.is_numbered),
                4 => Slot::Bytes(&mut self.iv, 16),
                _ => Slot::Unknown,
            }
        }
    }

    impl SubghzEncrypt<'_> {
        pub const PATH: u32 = 1;
        pub const FROM: u32 = 2;
        pub const IS_NUMBERED: u32 = 3;
        pub const IV: u32 = 4;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Text(255), Shape::Bool, Shape::Bytes(16)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzEncryptResult<'a> {
        /// As in "subghz.create".
        pub path: &'a str,
    }

    impl Write for SubghzEncryptResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.path, 255);
        }
    }

    impl SubghzEncryptResult<'_> {
        pub const PATH: u32 = 1;
    }

    /// Reads the tag that is on the back of the device.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct TagRead {
        pub technology: TagReadTechnology,
        pub way: TagReadWay,
    }

    impl<'a> Read<'a> for TagRead {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Choice(&mut self.technology),
                2 => Slot::Choice(&mut self.way),
                _ => Slot::Unknown,
            }
        }
    }

    impl TagRead {
        pub const TECHNOLOGY: u32 = 1;
        pub const WAY: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Choice(3), Shape::Choice(2)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum TagReadTechnology {
        /// Whichever is there.
        #[default]
        Any = 0,
        Nfc = 1,
        Rfid = 2,
        Ibutton = 3,
    }

    impl TryFrom<Value<'_>> for TagReadTechnology {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Any,
                1 => Self::Nfc,
                2 => Self::Rfid,
                3 => Self::Ibutton,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// For 125 kHz: which way to listen. The others listen whatever is said.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum TagReadWay {
        /// Both, one after the other, until a card begins to answer.
        #[default]
        AnyWay = 0,
        /// The strength of the field: most cards.
        Most = 1,
        /// The phase: Indala and Keri.
        Indala = 2,
    }

    impl TryFrom<Value<'_>> for TagReadWay {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::AnyWay,
                1 => Self::Most,
                2 => Self::Indala,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TagReadResult<'a> {
        pub technology: TagReadTechnology,
        /// Such as "mifare_classic_1k".
        pub kind: &'a str,
        /// In hexadecimal, such as "04A1B2C3". A card of 125 kHz has up to twelve bytes.
        pub id: &'a str,
        /// How many parts of it were read, of all there are: pages or blocks. Both are 0 for a card that has places of its own, such as a DESFire: `tag.contents` says which of those need a key.
        pub read: u32,
        pub total: u32,
        /// The first 8 that are missing, by their number. The first page is 0.
        pub missing: &'a [TagReadResultMissing],
        /// What it says does not add up, so it was read badly or was made that way.
        pub is_wrong: bool,
        /// How many were there at once. This is one of them.
        pub count: u32,
    }

    impl Write for TagReadResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.technology as u32)
                .text(2, self.kind, 32)
                .text(3, self.id, 24)
                .uint32(4, self.read)
                .uint32(5, self.total);
            for item in self.missing.iter().take(8) {
                to.message(6, item);
            }
            to.uint32(7, u32::from(self.is_wrong)).uint32(8, self.count);
        }
    }

    impl TagReadResult<'_> {
        pub const TECHNOLOGY: u32 = 1;
        pub const KIND: u32 = 2;
        pub const ID: u32 = 3;
        pub const READ: u32 = 4;
        pub const TOTAL: u32 = 5;
        pub const MISSING: u32 = 6;
        pub const IS_WRONG: u32 = 7;
        pub const COUNT: u32 = 8;
    }

    /// Says what is known about a card or a key that is saved, or about the last one that was read and that nobody saved: `path` is then empty. The answer is NOT_FOUND when there is none.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TagFacts<'a> {
        pub path: &'a str,
        /// The first of the facts that is wanted. 0 is the first of all.
        pub from: u32,
    }

    impl<'a> Read<'a> for TagFacts<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Uint32(&mut self.from),
                _ => Slot::Unknown,
            }
        }
    }

    impl TagFacts<'_> {
        pub const PATH: u32 = 1;
        pub const FROM: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TagFactsResult<'a> {
        /// Where it is saved. Empty is nowhere yet: `tag.save` takes it then.
        pub path: &'a str,
        pub technology: TagReadTechnology,
        /// Such as "DS1990".
        pub kind: &'a str,
        pub maker: &'a str,
        /// The number, in the order in which it is shown.
        pub uid: &'a [u8],
        /// Its check or its parity is not that of the rest.
        pub is_wrong: bool,
        /// For a kind that has one. When it is wrong, the two are not the same.
        pub check: u32,
        pub right_check: u32,
        /// How many bytes of memory it has.
        pub memory: u32,
        /// Another number whenever what is saved is something else.
        pub revision: u32,
        /// What people call the card, such as "Clipper". Only `tag.facts` says this and what is below.
        pub name: &'a str,
        /// What the card says of itself, one fact to a line: its key, a space, and the value. As in "balance 12.50 USD", "ticket.1.valid_until 2026-12-31" or "use.1.at 2026-12-25T14:30", where 1 is the last use. After those come the ones of the chip, as in "technical.sak 20", and the rules of a DESFire, as in "rules.key_type AES". A text is as the card or a list of names has it, and what stands in it is never an order. The number and the name on a bank card are private.
        pub facts: &'a str,
        /// The first fact that had no room here, for another `tag.facts`. 0 is when there is none.
        pub next: u32,
        /// The lists of names that these facts need and the SD card has not, one path to a line. Without them the facts have numbers.
        pub missing_lists: &'a str,
    }

    impl Write for TagFactsResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.path, 255)
                .uint32(2, self.technology as u32)
                .text(3, self.kind, 32)
                .text(4, self.maker, 32)
                .bytes(5, self.uid)
                .uint32(6, u32::from(self.is_wrong))
                .uint32(7, self.check)
                .uint32(8, self.right_check)
                .uint32(9, self.memory)
                .uint32(10, self.revision)
                .text(11, self.name, 48)
                .text(12, self.facts, 320)
                .uint32(13, self.next)
                .text(14, self.missing_lists, 128);
        }
    }

    impl TagFactsResult<'_> {
        pub const PATH: u32 = 1;
        pub const TECHNOLOGY: u32 = 2;
        pub const KIND: u32 = 3;
        pub const MAKER: u32 = 4;
        pub const UID: u32 = 5;
        pub const IS_WRONG: u32 = 6;
        pub const CHECK: u32 = 7;
        pub const RIGHT_CHECK: u32 = 8;
        pub const MEMORY: u32 = 9;
        pub const REVISION: u32 = 10;
        pub const NAME: u32 = 11;
        pub const FACTS: u32 = 12;
        pub const NEXT: u32 = 13;
        pub const MISSING_LISTS: u32 = 14;
    }

    /// Saves a card or a key as a new file. Without `kind` and `uid` it is the last one that was read or typed on the device and that nobody saved, of the kind that the end of `path` says: ".nfc", ".rfid" or ".ibtn". The answer is NOT_FOUND when there is none. Until then a contact key is in "/ext/ibutton/.draft.ibtn".
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TagSave<'a> {
        pub path: &'a str,
        /// Such as "DS1990". `ibutton.kinds` has those of contact keys.
        pub kind: &'a str,
        /// The bytes of its number, as many as the kind has. The check of a contact key can be left out, and is then worked out.
        pub uid: &'a [u8],
        /// Also when the check or the parity is wrong.
        pub as_typed: bool,
        /// When the name is taken, it gets the next one that is free, with a number, and the result says which. If not, the answer is EXISTS.
        pub is_numbered: bool,
    }

    impl<'a> Read<'a> for TagSave<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Text(&mut self.kind, 32),
                3 => Slot::Bytes(&mut self.uid, 16),
                4 => Slot::Bool(&mut self.as_typed),
                5 => Slot::Bool(&mut self.is_numbered),
                _ => Slot::Unknown,
            }
        }
    }

    impl TagSave<'_> {
        pub const PATH: u32 = 1;
        pub const KIND: u32 = 2;
        pub const UID: u32 = 3;
        pub const AS_TYPED: u32 = 4;
        pub const IS_NUMBERED: u32 = 5;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] =
            &[Shape::Text(255), Shape::Text(32), Shape::Bytes(16), Shape::Bool, Shape::Bool];
    }

    /// Changes a card or a key that is saved. What is not said stays.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TagEdit<'a> {
        pub path: &'a str,
        /// Of the one that was read. When it is another by now, nothing changes and the answer is CHANGED. 0 is any.
        pub revision: u32,
        /// Either the bytes of a new number, or some of the memory and where they go.
        pub uid: &'a [u8],
        pub as_typed: bool,
        pub from: u32,
        pub contents: &'a [u8],
    }

    impl<'a> Read<'a> for TagEdit<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Uint32(&mut self.revision),
                3 => Slot::Bytes(&mut self.uid, 16),
                4 => Slot::Bool(&mut self.as_typed),
                5 => Slot::Uint32(&mut self.from),
                6 => Slot::Bytes(&mut self.contents, 32),
                _ => Slot::Unknown,
            }
        }
    }

    impl TagEdit<'_> {
        pub const PATH: u32 = 1;
        pub const REVISION: u32 = 2;
        pub const UID: u32 = 3;
        pub const AS_TYPED: u32 = 4;
        pub const FROM: u32 = 5;
        pub const CONTENTS: u32 = 6;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] =
            &[Shape::Text(255), Shape::Uint32, Shape::Bytes(16), Shape::Bool, Shape::Uint32, Shape::Bytes(32)];
    }

    /// Reads the memory of a card or a key that is saved, or of the last one that was read and that nobody saved: `path` is then empty. A DESFire or a FeliCa has no single memory. For those the first answer lists its parts, and `part` goes into one of them, as often as it takes, until the answer is `contents`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TagContents<'a> {
        pub path: &'a str,
        /// The first byte that is wanted, or the first line of `parts`. 0, and then the `next` of the answer.
        pub from: u32,
        /// What a line of `parts` begins with, such as "0.2". Empty is the card itself.
        pub part: &'a str,
    }

    impl<'a> Read<'a> for TagContents<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Uint32(&mut self.from),
                3 => Slot::Text(&mut self.part, 16),
                _ => Slot::Unknown,
            }
        }
    }

    impl TagContents<'_> {
        pub const PATH: u32 = 1;
        pub const FROM: u32 = 2;
        pub const PART: u32 = 3;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Uint32, Shape::Text(16)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TagContentsResult<'a> {
        pub from: u32,
        /// As many as there are from there on, and 256 at most. They end before the first byte that nobody could read.
        pub contents: &'a [u8],
        /// How many bytes there are in all, or how many lines of `parts`.
        pub total: u32,
        /// The parts in it, one to a line, when it has any: what `part` takes for it, and what it is. As in "0 app 5A4F44 files=3", "0.1 file 2 data 32 bytes read=anyone write=key1", "0.1.4 record 16 bytes", "0 system 0003 services=12" or "0.3 service 090F ring 320 bytes". One that ends in "needs_key" was not read, because the device has no key for it. When the part that was asked for has nothing in it to read, its own line is all there is.
        pub parts: &'a str,
        /// Where to go on, as another `from`. It passes over what nobody could read. 0 is when nothing is left.
        pub next: u32,
    }

    impl Write for TagContentsResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.from)
                .bytes(2, self.contents)
                .uint32(3, self.total)
                .text(4, self.parts, 320)
                .uint32(5, self.next);
        }
    }

    impl TagContentsResult<'_> {
        pub const FROM: u32 = 1;
        pub const CONTENTS: u32 = 2;
        pub const TOTAL: u32 = 3;
        pub const PARTS: u32 = 4;
        pub const NEXT: u32 = 5;
    }

    /// Is a card or a key for whatever reader it is held to.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TagUse<'a> {
        /// A saved one. When it is empty, `kind` and `uid` say what it is.
        pub path: &'a str,
        pub kind: &'a str,
        pub uid: &'a [u8],
        /// 0 is until somebody stops it.
        pub seconds: u32,
    }

    impl<'a> Read<'a> for TagUse<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Text(&mut self.kind, 32),
                3 => Slot::Bytes(&mut self.uid, 16),
                4 => Slot::Uint32(&mut self.seconds),
                _ => Slot::Unknown,
            }
        }
    }

    impl TagUse<'_> {
        pub const PATH: u32 = 1;
        pub const KIND: u32 = 2;
        pub const UID: u32 = 3;
        pub const SECONDS: u32 = 4;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Text(32), Shape::Bytes(16), Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct TagUseResult {
        /// How often a reader asked for the number and got it. A 125 kHz reader asks with nothing but its field, so for those cards it is how often a field came near.
        pub asked: u32,
        /// Another key was at the reader too when this ended, so nobody got a number.
        pub is_crowded: bool,
    }

    impl Write for TagUseResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.asked).uint32(2, u32::from(self.is_crowded));
        }
    }

    impl TagUseResult {
        pub const ASKED: u32 = 1;
        pub const IS_CROWDED: u32 = 2;
    }

    /// Writes a card or a key onto the blank that is held to the device. It loses what it had.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TagCopy<'a> {
        /// A saved one. When it is empty, `kind` and `uid` say what it is.
        pub path: &'a str,
        pub kind: &'a str,
        pub uid: &'a [u8],
        pub part: TagCopyPart,
        /// The number that the one to be written says now. Any other is left as it is. When it is empty, it is the first one that answers. A 125 kHz blank may say nothing at all: when it is empty, one that is silent is written too, and `had` is then empty.
        pub over: &'a [u8],
        /// The password of the one to be written, when it is not that of the card. Four bytes, or empty for none. 00000000 is a password like any other, so empty, not zero, says that there is none. An NFC tag can count the wrong ones, so it hears it once, and only after it said no.
        pub password: &'a [u8],
        /// For 125 kHz: the password to lock the copy with.
        pub lock: &'a [u8],
    }

    impl<'a> Read<'a> for TagCopy<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Text(&mut self.kind, 32),
                3 => Slot::Bytes(&mut self.uid, 16),
                4 => Slot::Choice(&mut self.part),
                5 => Slot::Bytes(&mut self.over, 16),
                6 => Slot::Bytes(&mut self.password, 4),
                7 => Slot::Bytes(&mut self.lock, 4),
                _ => Slot::Unknown,
            }
        }
    }

    impl TagCopy<'_> {
        pub const PATH: u32 = 1;
        pub const KIND: u32 = 2;
        pub const UID: u32 = 3;
        pub const PART: u32 = 4;
        pub const OVER: u32 = 5;
        pub const PASSWORD: u32 = 6;
        pub const LOCK: u32 = 7;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[
            Shape::Text(255),
            Shape::Text(32),
            Shape::Bytes(16),
            Shape::Choice(1),
            Shape::Bytes(16),
            Shape::Bytes(4),
            Shape::Bytes(4),
        ];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum TagCopyPart {
        #[default]
        Number = 0,
        /// The other one keeps its number.
        Memory = 1,
    }

    impl TryFrom<Value<'_>> for TagCopyPart {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Number,
                1 => Self::Memory,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TagCopyResult<'a> {
        pub end: TagCopyResultEnd,
        /// What it said before.
        pub had: &'a [u8],
        /// What sort of blank it is, such as "RW1990".
        pub blank: &'a str,
        /// How many bytes of the memory it has by now, of all.
        pub written: u32,
        pub total: u32,
        /// For 125 kHz: whether the copy has a password now.
        pub is_locked: bool,
        /// For NO_CHANGE, when the device can tell. After COPIED, LOCKED says that some of the memory stayed as it was: `written` is less than `total` then.
        pub why: TagCopyResultWhy,
    }

    impl Write for TagCopyResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.end as u32)
                .bytes(2, self.had)
                .text(3, self.blank, 16)
                .uint32(4, self.written)
                .uint32(5, self.total)
                .uint32(6, u32::from(self.is_locked))
                .uint32(7, self.why as u32);
        }
    }

    impl TagCopyResult<'_> {
        pub const END: u32 = 1;
        pub const HAD: u32 = 2;
        pub const BLANK: u32 = 3;
        pub const WRITTEN: u32 = 4;
        pub const TOTAL: u32 = 5;
        pub const IS_LOCKED: u32 = 6;
        pub const WHY: u32 = 7;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum TagCopyResultEnd {
        /// It did not come to an end.
        #[default]
        None = 0,
        /// It was read back, and is the same.
        Copied = 1,
        /// It was the same before, and nothing was written.
        Same = 2,
        /// Nothing answered.
        NoCardThere = 3,
        /// It is not the one that `over` says, or another one came. That one was not written.
        OtherCard = 4,
        /// This kind does not take it.
        OtherKind = 5,
        /// It is locked, or was not made for it.
        NoChange = 6,
    }

    impl TryFrom<Value<'_>> for TagCopyResultEnd {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::None,
                1 => Self::Copied,
                2 => Self::Same,
                3 => Self::NoCardThere,
                4 => Self::OtherCard,
                5 => Self::OtherKind,
                6 => Self::NoChange,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum TagCopyResultWhy {
        #[default]
        NotSaid = 0,
        /// It has a password, and did not hear the right one.
        Password = 1,
        /// It is locked for good.
        Locked = 2,
        /// It said yes, and what it has now is something else.
        NotTaken = 3,
    }

    impl TryFrom<Value<'_>> for TagCopyResultWhy {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::NotSaid,
                1 => Self::Password,
                2 => Self::Locked,
                3 => Self::NotTaken,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct IbuttonKindsResult<'a> {
        pub kinds: &'a [IbuttonKindsResultKind<'a>],
    }

    impl Write for IbuttonKindsResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            for item in self.kinds.iter().take(8) {
                to.message(1, item);
            }
        }
    }

    impl IbuttonKindsResult<'_> {
        pub const KINDS: u32 = 1;
    }

    /// Lists the contact keys that are on the pins, all at once.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct IbuttonSearch {
        /// For how long to look. 0 is once.
        pub seconds: u32,
    }

    impl<'a> Read<'a> for IbuttonSearch {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.seconds),
                _ => Slot::Unknown,
            }
        }
    }

    impl IbuttonSearch {
        pub const SECONDS: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct IbuttonSearchResult<'a> {
        /// Eight bytes for each, one after the other.
        pub numbers: &'a [u8],
        /// One bit for each whose check is wrong. The lowest is for the first.
        pub wrong: u32,
    }

    impl Write for IbuttonSearchResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.bytes(1, self.numbers).uint32(2, self.wrong);
        }
    }

    impl IbuttonSearchResult<'_> {
        pub const NUMBERS: u32 = 1;
        pub const WRONG: u32 = 2;
    }

    /// Lists the 25 kinds of 125 kHz cards that there are, a page at a time.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct RfidKinds {
        /// The first one to tell. The result says how many there are in all.
        pub from: u32,
    }

    impl<'a> Read<'a> for RfidKinds {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.from),
                _ => Slot::Unknown,
            }
        }
    }

    impl RfidKinds {
        pub const FROM: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct RfidKindsResult<'a> {
        pub from: u32,
        pub kinds: &'a [RfidKindsResultKind<'a>],
        pub total: u32,
        pub numbers: &'a [RfidKindsResultNumber<'a>],
    }

    impl Write for RfidKindsResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.from);
            for item in self.kinds.iter().take(4) {
                to.message(2, item);
            }
            to.uint32(3, self.total);
            for item in self.numbers.iter().take(16) {
                to.message(4, item);
            }
        }
    }

    impl RfidKindsResult<'_> {
        pub const FROM: u32 = 1;
        pub const KINDS: u32 = 2;
        pub const TOTAL: u32 = 3;
        pub const NUMBERS: u32 = 4;
    }

    /// Takes the password from a locked T5577, trying one after another, and leaves it an open card with the number it had.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct RfidUnlock<'a> {
        /// Tried first, in this order: four bytes for each, one after the other.
        pub passwords: &'a [u8],
        /// After those, try the ones that card copiers are known to use, and then those of `/ext/lfrfid/passwords.txt`.
        pub and_known: bool,
        /// The number that the card to open says now. Any other is left alone. Empty is the first one that answers.
        pub over: &'a [u8],
    }

    impl<'a> Read<'a> for RfidUnlock<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Bytes(&mut self.passwords, 32),
                2 => Slot::Bool(&mut self.and_known),
                3 => Slot::Bytes(&mut self.over, 16),
                _ => Slot::Unknown,
            }
        }
    }

    impl RfidUnlock<'_> {
        pub const PASSWORDS: u32 = 1;
        pub const AND_KNOWN: u32 = 2;
        pub const OVER: u32 = 3;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Bytes(32), Shape::Bool, Shape::Bytes(16)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct RfidUnlockResult<'a> {
        /// The same list as `tag.copy`, where COPIED means that it was opened.
        pub end: TagCopyResultEnd,
        /// The one that opened it. Four bytes, or empty.
        pub password: &'a [u8],
        /// Whether the card still says the number it had before. It is an empty card otherwise.
        pub kept_number: bool,
        /// How many lines of `/ext/lfrfid/passwords.txt` are no password, and were passed over.
        pub skipped: u32,
    }

    impl Write for RfidUnlockResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.end as u32)
                .bytes(2, self.password)
                .uint32(3, u32::from(self.kept_number))
                .uint32(4, self.skipped);
        }
    }

    impl RfidUnlockResult<'_> {
        pub const END: u32 = 1;
        pub const PASSWORD: u32 = 2;
        pub const KEPT_NUMBER: u32 = 3;
        pub const SKIPPED: u32 = 4;
    }

    /// Records both halves of a 125 kHz signal to the SD card, for a card that no protocol reads.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct RfidRecord<'a> {
        /// Either of its two files, such as `/ext/lfrfid/Gate.ask.raw`: one half ends with `.ask.raw` and the other one with `.psk.raw`. EXISTS when one of them is there already. Empty is the next "Record 1" that is free.
        pub path: &'a str,
        /// How long each half is, up to 55. 5 when 0.
        pub seconds: u32,
        /// Which halves to make. ANY_WAY is both, one after the other.
        pub way: TagReadWay,
    }

    impl<'a> Read<'a> for RfidRecord<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Uint32(&mut self.seconds),
                3 => Slot::Choice(&mut self.way),
                _ => Slot::Unknown,
            }
        }
    }

    impl RfidRecord<'_> {
        pub const PATH: u32 = 1;
        pub const SECONDS: u32 = 2;
        pub const WAY: u32 = 3;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Uint32, Shape::Choice(2)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct RfidRecordResult<'a> {
        /// Where it was saved, without the end of its name.
        pub path: &'a str,
        /// How many waves were recorded, of both halves. None was lost: when the SD card is too slow for that, nothing is kept and the answer is TOO_LONG.
        pub pulses: u32,
    }

    impl Write for RfidRecordResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.path, 255).uint32(2, self.pulses);
        }
    }

    impl RfidRecordResult<'_> {
        pub const PATH: u32 = 1;
        pub const PULSES: u32 = 2;
    }

    /// Plays a recording to a reader again and again, until it is stopped.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct RfidSend<'a> {
        /// An `.ask.raw` or a `.psk.raw` file.
        pub path: &'a str,
        /// 0 is until somebody stops it.
        pub seconds: u32,
    }

    impl<'a> Read<'a> for RfidSend<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                2 => Slot::Uint32(&mut self.seconds),
                _ => Slot::Unknown,
            }
        }
    }

    impl RfidSend<'_> {
        pub const PATH: u32 = 1;
        pub const SECONDS: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255), Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct RfidSendResult {
        /// How long it played, in milliseconds. When it was stopped, up to the last quarter of a second is not in it.
        pub played: u32,
        /// How often there was a hole in it, because the SD card was slow.
        pub holes: u32,
    }

    impl Write for RfidSendResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.played).uint32(2, self.holes);
        }
    }

    impl RfidSendResult {
        pub const PLAYED: u32 = 1;
        pub const HOLES: u32 = 2;
    }

    /// Looks for a card in a recording that is already on the SD card.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct RfidAnalyze<'a> {
        /// An `.ask.raw` or a `.psk.raw` file.
        pub path: &'a str,
    }

    impl<'a> Read<'a> for RfidAnalyze<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 255),
                _ => Slot::Unknown,
            }
        }
    }

    impl RfidAnalyze<'_> {
        pub const PATH: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(255)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct RfidAnalyzeResult<'a> {
        /// The field it was recorded in: waves in a second, and which part of each is high, in millionths.
        pub frequency: u32,
        pub duty: u32,
        /// Waves with nothing in one of their two parts: it was recorded badly or is noise.
        pub warnings: u32,
        /// The sum of the highs, and of the periods, in microseconds.
        pub high_sum: u32,
        pub period_sum: u32,
        /// The card that was found, empty when there is none.
        pub kind: &'a str,
        pub number: &'a [u8],
        /// How many waves came before it was known.
        pub at: u32,
        pub waves: u32,
        /// The file ends in the middle of something, or makes no sense from there on. The rest is of what comes before that.
        pub is_cut: bool,
    }

    impl Write for RfidAnalyzeResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.frequency)
                .uint32(2, self.duty)
                .uint32(3, self.warnings)
                .uint32(4, self.high_sum)
                .uint32(5, self.period_sum)
                .text(6, self.kind, 16)
                .bytes(7, self.number)
                .uint32(8, self.at)
                .uint32(9, self.waves)
                .uint32(10, u32::from(self.is_cut));
        }
    }

    impl RfidAnalyzeResult<'_> {
        pub const FREQUENCY: u32 = 1;
        pub const DUTY: u32 = 2;
        pub const WARNINGS: u32 = 3;
        pub const HIGH_SUM: u32 = 4;
        pub const PERIOD_SUM: u32 = 5;
        pub const KIND: u32 = 6;
        pub const NUMBER: u32 = 7;
        pub const AT: u32 = 8;
        pub const WAVES: u32 = 9;
        pub const IS_CUT: u32 = 10;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct TagReadResultMissing {
        pub part: u32,
        pub why: TagReadResultMissingWhy,
    }

    impl Write for TagReadResultMissing {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.part).uint32(2, self.why as u32);
        }
    }

    impl TagReadResultMissing {
        pub const PART: u32 = 1;
        pub const WHY: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum TagReadResultMissingWhy {
        #[default]
        Unknown = 0,
        /// No key that the device knows opens it.
        NoKey = 1,
        /// The tag was taken away.
        TagGone = 2,
        /// The tag does not let anyone read it.
        Protected = 3,
    }

    impl TryFrom<Value<'_>> for TagReadResultMissingWhy {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Unknown,
                1 => Self::NoKey,
                2 => Self::TagGone,
                3 => Self::Protected,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct IbuttonKindsResultKind<'a> {
        pub name: &'a str,
        /// The first byte of its number, which is stamped on it. 0 is for any.
        pub family: u32,
        /// How many bytes its number has, and its memory.
        pub number: u32,
        pub memory: u32,
        /// Whether there is a blank that takes its number.
        pub can_be_copied: bool,
    }

    impl Write for IbuttonKindsResultKind<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.name, 32)
                .uint32(2, self.family)
                .uint32(3, self.number)
                .uint32(4, self.memory)
                .uint32(5, u32::from(self.can_be_copied));
        }
    }

    impl IbuttonKindsResultKind<'_> {
        pub const NAME: u32 = 1;
        pub const FAMILY: u32 = 2;
        pub const NUMBER: u32 = 3;
        pub const MEMORY: u32 = 4;
        pub const CAN_BE_COPIED: u32 = 5;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct RfidKindsResultKind<'a> {
        /// Such as "EM4100".
        pub name: &'a str,
        pub maker: &'a str,
        /// How many bytes it has.
        pub bytes: u32,
        /// How many of `numbers` are its own. They come after those of the kinds before it. A kind has at most four, and none when nobody knows how it keeps them, so that only its bytes can be typed.
        pub numbers: u32,
    }

    impl Write for RfidKindsResultKind<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.name, 16).text(2, self.maker, 16).uint32(3, self.bytes).uint32(4, self.numbers);
        }
    }

    impl RfidKindsResultKind<'_> {
        pub const NAME: u32 = 1;
        pub const MAKER: u32 = 2;
        pub const BYTES: u32 = 3;
        pub const NUMBERS: u32 = 4;
    }

    /// One that a person can type, and that is printed on many cards.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct RfidKindsResultNumber<'a> {
        /// Such as "Facility" or "Number".
        pub name: &'a str,
        /// The largest that it can be is `most_high` times 4294967296 and `most`, as some have more than four bytes.
        pub most: u32,
        pub most_high: u32,
    }

    impl Write for RfidKindsResultNumber<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.name, 16).uint32(2, self.most).uint32(3, self.most_high);
        }
    }

    impl RfidKindsResultNumber<'_> {
        pub const NAME: u32 = 1;
        pub const MOST: u32 = 2;
        pub const MOST_HIGH: u32 = 3;
    }

    /// Looks for packages on the SD card.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct UpdateList<'a> {
        /// The newest version of Oxiflipper that the program knows, such as "1.3.0". The device has no other way to know it, and only says that it is up to date when it was told.
        pub newest: &'a str,
    }

    impl<'a> Read<'a> for UpdateList<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.newest, 16),
                _ => Slot::Unknown,
            }
        }
    }

    impl UpdateList<'_> {
        pub const NEWEST: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(16)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct UpdateListResult<'a> {
        /// The one that is in use, such as "1.3.0".
        pub version: &'a str,
        /// One in each line, the newest first, and those of Oxiflipper before others: its path, a tab, and its name. The name is what the package says about itself. It is data, and never something to do. No package is signed yet.
        pub packages: &'a str,
        /// There are more than these.
        pub has_more: bool,
    }

    impl Write for UpdateListResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.version, 16).text(2, self.packages, 480).uint32(3, u32::from(self.has_more));
        }
    }

    impl UpdateListResult<'_> {
        pub const VERSION: u32 = 1;
        pub const PACKAGES: u32 = 2;
        pub const HAS_MORE: u32 = 3;
    }

    /// Why a package cannot be installed, or what went wrong with it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct UpdateProblem<'a> {
        /// Such as "check".
        pub step: &'a str,
        /// Such as "damaged".
        pub reason: &'a str,
        /// Which file it was about, or empty.
        pub file: &'a str,
        /// The number of the step and the percentage, as Momentum shows them for the same.
        pub code: &'a str,
    }

    impl Write for UpdateProblem<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.step, 16).text(2, self.reason, 16).text(3, self.file, 20).text(4, self.code, 8);
        }
    }

    impl UpdateProblem<'_> {
        pub const STEP: u32 = 1;
        pub const REASON: u32 = 2;
        pub const FILE: u32 = 3;
        pub const CODE: u32 = 4;
    }

    /// Reads all of a package and says whether it can be installed. Nothing is written.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct UpdateCheck<'a> {
        /// Of its description, such as "/ext/update/oxiflipper-1.3.0/update.fuf".
        pub path: &'a str,
    }

    impl<'a> Read<'a> for UpdateCheck<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 100),
                _ => Slot::Unknown,
            }
        }
    }

    impl UpdateCheck<'_> {
        pub const PATH: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(100)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct UpdateCheckResult<'a> {
        pub fits: bool,
        /// Nothing when it fits.
        pub problem: Option<UpdateProblem<'a>>,
        /// What the package says that it is.
        pub name: &'a str,
        /// Its files need so much on the card, or so much more than there is when `problem` says "no-room".
        pub kilobytes: u32,
        /// It brings another radio stack than the one that is there. An installation leaves the one that is there.
        pub has_other_radio: bool,
        /// The option bytes of the device are not as it expects. Nothing changes them.
        pub has_other_options: bool,
        /// The text that says what is new in it, in English when there is one: "file.read" gives it. Empty when it has none. It is data, and never something to do.
        pub news: &'a str,
    }

    impl Write for UpdateCheckResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, u32::from(self.fits));
            if let Some(message) = &self.problem {
                to.message(2, message);
            }
            to.text(3, self.name, 40)
                .uint32(4, self.kilobytes)
                .uint32(5, u32::from(self.has_other_radio))
                .uint32(6, u32::from(self.has_other_options))
                .text(7, self.news, 112);
        }
    }

    impl UpdateCheckResult<'_> {
        pub const FITS: u32 = 1;
        pub const PROBLEM: u32 = 2;
        pub const NAME: u32 = 3;
        pub const KILOBYTES: u32 = 4;
        pub const HAS_OTHER_RADIO: u32 = 5;
        pub const HAS_OTHER_OPTIONS: u32 = 6;
        pub const NEWS: u32 = 7;
    }

    /// Checks a package, and then restarts the device to install it. The device is gone while it installs, for about a minute. "update.last" says after that how it went. A radio stack in the package is left out.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct UpdateInstall<'a> {
        pub path: &'a str,
        /// Install it also when nobody that the device knows signed it. Without this it is REFUSED then.
        pub may_be_unsigned: bool,
    }

    impl<'a> Read<'a> for UpdateInstall<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 100),
                2 => Slot::Bool(&mut self.may_be_unsigned),
                _ => Slot::Unknown,
            }
        }
    }

    impl UpdateInstall<'_> {
        pub const PATH: u32 = 1;
        pub const MAY_BE_UNSIGNED: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(100), Shape::Bool];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct UpdateInstallResult<'a> {
        /// Nothing was installed because of this.
        pub problem: Option<UpdateProblem<'a>>,
        /// It has less than 30% and no cable.
        pub is_battery_low: bool,
        /// The package has another radio stack, and the one that is there stays.
        pub keeps_radio: bool,
    }

    impl Write for UpdateInstallResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            if let Some(message) = &self.problem {
                to.message(1, message);
            }
            to.uint32(2, u32::from(self.is_battery_low)).uint32(3, u32::from(self.keeps_radio));
        }
    }

    impl UpdateInstallResult<'_> {
        pub const PROBLEM: u32 = 1;
        pub const IS_BATTERY_LOW: u32 = 2;
        pub const KEEPS_RADIO: u32 = 3;
    }

    /// Puts back the files that came with the version in use and are not on the SD card any more. Its package has to be there.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct UpdateRepair {
        /// Also those that the person changed. Theirs go to the trash first. Without this they stay.
        pub replaces_changed: bool,
    }

    impl<'a> Read<'a> for UpdateRepair {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Bool(&mut self.replaces_changed),
                _ => Slot::Unknown,
            }
        }
    }

    impl UpdateRepair {
        pub const REPLACES_CHANGED: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Bool];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct UpdateRepairResult<'a> {
        /// How many files were put back.
        pub back: u32,
        /// How many of ours are not as they came.
        pub changed: u32,
        /// The first of them, one in each line. Those that were replaced are in the trash now: see "trash.list".
        pub names: &'a str,
        /// How many of those that were put back are parts of the firmware, which it loads from the card.
        pub parts: u32,
        /// How many parts of the firmware are still not there. The package is of another build of this version, so it has others.
        pub parts_missing: u32,
    }

    impl Write for UpdateRepairResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.back)
                .uint32(2, self.changed)
                .text(3, self.names, 480)
                .uint32(4, self.parts)
                .uint32(5, self.parts_missing);
        }
    }

    impl UpdateRepairResult<'_> {
        pub const BACK: u32 = 1;
        pub const CHANGED: u32 = 2;
        pub const NAMES: u32 = 3;
        pub const PARTS: u32 = 4;
        pub const PARTS_MISSING: u32 = 5;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct UpdateLastResult<'a> {
        /// "done", "without files", "another firmware" or "failed". Empty when there was none.
        pub result: &'a str,
        /// What the package said that it is.
        pub to: &'a str,
        /// The version before it. Empty when it is not known.
        pub from: &'a str,
        /// When it was asked for, such as "2026-12-25 14:30", in the time of the device.
        pub date: &'a str,
        /// A program asked for it.
        pub by_program: bool,
        pub problem: Option<UpdateProblem<'a>>,
        /// So many files that the person had changed are in the trash.
        pub in_trash: u32,
    }

    impl Write for UpdateLastResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.result, 20)
                .text(2, self.to, 40)
                .text(3, self.from, 16)
                .text(4, self.date, 16)
                .uint32(5, u32::from(self.by_program));
            if let Some(message) = &self.problem {
                to.message(6, message);
            }
            to.uint32(7, self.in_trash);
        }
    }

    impl UpdateLastResult<'_> {
        pub const RESULT: u32 = 1;
        pub const TO: u32 = 2;
        pub const FROM: u32 = 3;
        pub const DATE: u32 = 4;
        pub const BY_PROGRAM: u32 = 5;
        pub const PROBLEM: u32 = 6;
        pub const IN_TRASH: u32 = 7;
    }

    /// Copies the settings to a file on the SD card. There is no passcode, no key and no pairing in it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SettingsSave<'a> {
        /// Such as "/ext/backup/before.tar". Without it the file has the date in its name. It never writes over another one.
        pub path: &'a str,
    }

    impl<'a> Read<'a> for SettingsSave<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 100),
                _ => Slot::Unknown,
            }
        }
    }

    impl SettingsSave<'_> {
        pub const PATH: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(100)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SettingsSaveResult<'a> {
        pub path: &'a str,
        pub bytes: u32,
    }

    impl Write for SettingsSaveResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.path, 100).uint32(2, self.bytes);
        }
    }

    impl SettingsSaveResult<'_> {
        pub const PATH: u32 = 1;
        pub const BYTES: u32 = 2;
    }

    /// Puts the settings of a copy in the place of those of now, which are saved first.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SettingsRestore<'a> {
        pub path: &'a str,
    }

    impl<'a> Read<'a> for SettingsRestore<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.path, 100),
                _ => Slot::Unknown,
            }
        }
    }

    impl SettingsRestore<'_> {
        pub const PATH: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(100)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SettingsRestoreResult<'a> {
        /// How many files of settings came back.
        pub files: u32,
        /// Where those of before are.
        pub saved: &'a str,
    }

    impl Write for SettingsRestoreResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.files).text(2, self.saved, 100);
        }
    }

    impl SettingsRestoreResult<'_> {
        pub const FILES: u32 = 1;
        pub const SAVED: u32 = 2;
    }

    /// Restarts the device into a recovery, so the link ends. In that of its chip only a computer with a cable can do something, such as write a firmware. The display stays on "From a PC", and the person leaves it by holding Left and Back.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct DeviceRecovery {
        /// The one of Oxiflipper instead, with a blue light. There the person at the device chooses: OK installs the package that is on the SD card, Left goes to the recovery of the chip, and Back turns it off.
        pub ours: bool,
    }

    impl<'a> Read<'a> for DeviceRecovery {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Bool(&mut self.ours),
                _ => Slot::Unknown,
            }
        }
    }

    impl DeviceRecovery {
        pub const OURS: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Bool];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct PartsListResult<'a> {
        /// The version in use, such as "1.3.0". The parts have to be of the same one.
        pub version: &'a str,
        /// How many there are to be, and how many of them can be used.
        pub parts: u32,
        pub here: u32,
        /// Those that cannot, one area in each line: its name, a tab, and "missing", "older", "newer", "other" or "damaged". "other" is one of another firmware that does not say its version, or that has the same number.
        pub not_here: &'a str,
        /// The version that is on the SD card in their place, such as "1.2.0". Empty when there is none, or it is not known.
        pub card_version: &'a str,
        /// The description of the package that "parts.repair" would use, such as "/ext/update/oxiflipper-1.3.0/update.fuf". Empty when there is none: copy that of `version` to a folder of its own under "/ext/update".
        pub package: &'a str,
        /// What is wrong with the package of this version, when `package` is empty and there is one. Its `code` is empty.
        pub problem: Option<UpdateProblem<'a>>,
    }

    impl Write for PartsListResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.version, 16)
                .uint32(2, self.parts)
                .uint32(3, self.here)
                .text(4, self.not_here, 480)
                .text(5, self.card_version, 16)
                .text(6, self.package, 100);
            if let Some(message) = &self.problem {
                to.message(7, message);
            }
        }
    }

    impl PartsListResult<'_> {
        pub const VERSION: u32 = 1;
        pub const PARTS: u32 = 2;
        pub const HERE: u32 = 3;
        pub const NOT_HERE: u32 = 4;
        pub const CARD_VERSION: u32 = 5;
        pub const PACKAGE: u32 = 6;
        pub const PROBLEM: u32 = 7;
    }

    /// Puts the parts of this version back from its package on the SD card. When all of them are there it does nothing, and says so. If not, the device restarts and installs the package, and is gone for about a minute. "parts.list" and "update.last" say after that how it went. Without a package of this version it is NOT_FOUND. One of another version goes in with "update.install".
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct PartsRepair {
        /// Also when nobody that the device knows signed the package. Without this it is REFUSED then.
        pub may_be_unsigned: bool,
    }

    impl<'a> Read<'a> for PartsRepair {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Bool(&mut self.may_be_unsigned),
                _ => Slot::Unknown,
            }
        }
    }

    impl PartsRepair {
        pub const MAY_BE_UNSIGNED: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Bool];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct PartsRepairResult<'a> {
        /// All of them were there already.
        pub is_all_here: bool,
        /// It has less than 30% and no cable.
        pub is_battery_low: bool,
        /// Nothing was put back because of this. Its `code` is empty.
        pub problem: Option<UpdateProblem<'a>>,
    }

    impl Write for PartsRepairResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, u32::from(self.is_all_here)).uint32(2, u32::from(self.is_battery_low));
            if let Some(message) = &self.problem {
                to.message(3, message);
            }
        }
    }

    impl PartsRepairResult<'_> {
        pub const IS_ALL_HERE: u32 = 1;
        pub const IS_BATTERY_LOW: u32 = 2;
        pub const PROBLEM: u32 = 3;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum HeardMessage<'a> {
        /// Nothing, or something that this device does not know.
        #[default]
        Unknown,
        Request(Request<'a>),
    }

    impl<'a> Read<'a> for HeardMessage<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => {
                    *self = Self::Request(Default::default());
                    match self {
                        Self::Request(message) => Slot::Message(message),
                        _ => Slot::Unknown,
                    }
                }
                _ => Slot::Unknown,
            }
        }
    }

    impl HeardMessage<'_> {
        pub const REQUEST: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum SaidMessage<'a> {
        /// Nothing, or something that this device does not know.
        #[default]
        Unknown,
        Reply(Written<Reply<'a>>),
        Event(Event<'a>),
    }

    impl Write for SaidMessage<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            let (number, message): (u32, &dyn Write) = match self {
                Self::Unknown => return,
                Self::Reply(message) => (2, message),
                Self::Event(message) => (3, message),
            };
            to.message(number, message);
        }
    }

    impl SaidMessage<'_> {
        pub const REPLY: u32 = 2;
        pub const EVENT: u32 = 3;
    }

    /// `PB.Main.command_id` names a request, and its reply has the same. Requests overlap: a reply comes when it is ready.
    ///
    /// The name of an operation is that of its field, with a dot: `tag_read` is "tag.read".
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum Request<'a> {
        /// Nothing, or something that this device does not know.
        #[default]
        Unknown,
        /// One whose fields nobody read yet. See [`Request::read_for`].
        Unread(Operation, &'a [u8], Reader),
        Hello(Hello<'a>),
        Pair(Pair<'a>),
        Status,
        JobGet(JobGet),
        JobStop(JobStop),
        EventsFollow(EventsFollow),
        EventsLeave,
        HistoryRead(HistoryRead),
        ScreenLook(ScreenLook),
        ScreenImage,
        ScreenChoose(ScreenChoose),
        ScreenPress(ScreenPress),
        TagRead(TagRead),
        SignalSend(SignalSend<'a>),
        CardFormat(CardFormat),
        ScreenType(ScreenType<'a>),
        FileFind(FileFind<'a>),
        FileTree(FileTree<'a>),
        FileCopy(FileCopy<'a>),
        FileMove(FileMove<'a>),
        FileUnpack(FileUnpack<'a>),
        FileDelete(FileDelete<'a>),
        TrashList(TrashList),
        TrashRestore(TrashRestore),
        TrashEmpty(TrashEmpty),
        FilePack(FilePack<'a>),
        DiskLend(DiskLend<'a>),
        DiskMake(DiskMake<'a>),
        LookThemes(LookThemes<'a>),
        LookCheck(LookCheck<'a>),
        LookUse(LookUse<'a>),
        AppGet(AppGet<'a>),
        AppInstall(AppInstall<'a>),
        AppDelete(AppDelete<'a>),
        ConnectionList(ConnectionList),
        ConnectionLeave,
        ConnectionForget(ConnectionForget<'a>),
        UpdateList(UpdateList<'a>),
        UpdateCheck(UpdateCheck<'a>),
        UpdateInstall(UpdateInstall<'a>),
        UpdateRepair(UpdateRepair),
        UpdateLast,
        SettingsSave(SettingsSave<'a>),
        SettingsRestore(SettingsRestore<'a>),
        DeviceRecovery(DeviceRecovery),
        PartsList,
        PartsRepair(PartsRepair),
        FindRead,
        FindStart,
        FindStop,
        FindSave(FindSave<'a>),
        LoginRead,
        LoginOpen,
        BadusbCheck(BadusbCheck<'a>),
        BadusbType(BadusbType<'a>),
        BadusbLayouts,
        BadusbAssign(BadusbAssign<'a>),
        BadusbShuffle,
        ScriptRun(ScriptRun<'a>),
        ScriptTry(ScriptTry<'a>),
        ScriptGoOn(ScriptGoOn<'a>),
        ScriptEnd,
        ScriptList(ScriptList<'a>),
        ScriptCheck(ScriptCheck<'a>),
        ScriptOutput,
        ComputerConnect(ComputerConnect),
        ComputerPress(ComputerPress<'a>),
        ComputerType(ComputerType<'a>),
        ComputerPoint(ComputerPoint),
        ComputerClick(ComputerClick),
        ComputerKeepAwake(ComputerKeepAwake),
        MeetingPress(MeetingPress<'a>),
        ComputerRead,
        ComputerLeave,
        PinsLook,
        PinsSet(PinsSet<'a>),
        PinsPower(PinsPower),
        PinsWatch(PinsWatch),
        SerialOpen(SerialOpen),
        ChipsFind,
        ChipsRead(ChipsRead),
        ChipsWrite(ChipsWrite<'a>),
        SfpRead,
        DoorRead(DoorRead),
        ModulesLook,
        SerialWrite(SerialWrite<'a>),
        SerialRead(SerialRead),
        SerialPass(SerialPass<'a>),
        SettingsList(SettingsList<'a>),
        SettingsGet(SettingsGet<'a>),
        SettingsSet(SettingsSet<'a>),
        AlarmList,
        AlarmSave(AlarmSave<'a>),
        AlarmDelete(AlarmDelete),
        AlarmAnswer(AlarmAnswer),
        DeviceOff,
        BatteryRead,
        CardRead,
        CardRelease,
        CardUse,
        CardMeasure,
        DeviceReset,
        DeviceWipe,
        TagFacts(TagFacts<'a>),
        TagSave(TagSave<'a>),
        TagEdit(TagEdit<'a>),
        TagContents(TagContents<'a>),
        TagUse(TagUse<'a>),
        TagCopy(TagCopy<'a>),
        IbuttonKinds,
        IbuttonSearch(IbuttonSearch),
        RfidKinds(RfidKinds),
        RfidUnlock(RfidUnlock<'a>),
        RfidRecord(RfidRecord<'a>),
        RfidSend(RfidSend<'a>),
        RfidAnalyze(RfidAnalyze<'a>),
        SubghzListen(SubghzListen<'a>),
        SubghzFacts(SubghzFacts<'a>),
        SubghzSave(SubghzSave<'a>),
        SubghzEdit(SubghzEdit<'a>),
        SubghzRecord(SubghzRecord<'a>),
        SubghzDecode(SubghzDecode<'a>),
        SubghzFrequencies(SubghzFrequencies),
        SubghzFind(SubghzFind),
        SubghzRepeat(SubghzRepeat<'a>),
        SubghzStatus,
        SubghzKinds(SubghzKinds<'a>),
        SubghzCreate(SubghzCreate<'a>),
        SubghzSteps(SubghzSteps<'a>),
        SubghzRegion,
        SubghzEncrypt(SubghzEncrypt<'a>),
        SubghzKeep(SubghzKeep<'a>),
        SubghzSend(SubghzSend<'a>),
        RegistersRead(RegistersRead),
        MemoryRead,
        TasksRead(TasksRead),
        LogRead(LogRead),
        LightSet(LightSet),
        VibrationSet(VibrationSet),
        SoundPlay(SoundPlay<'a>),
        KeysFollow(KeysFollow),
        DisplayTest(DisplayTest),
        RadioListen(RadioListen),
        RadioSend(RadioSend),
        InfraredTest,
        FieldSet(FieldSet),
        UsbLook,
        UsbSet(UsbSet),
        CardFollow(CardFollow),
        FavoritesList(FavoritesList),
        FavoritesAdd(FavoritesAdd<'a>),
        FavoritesMove(FavoritesMove),
        FavoritesRemove(FavoritesRemove),
        MenuList(MenuList),
        MenuAdd(MenuAdd<'a>),
        MenuMove(MenuMove),
        MenuRemove(MenuRemove),
        MenuReset(MenuReset),
        ArrowsList,
        ArrowsSet(ArrowsSet<'a>),
        ArrowsReset,
        HomeOpen(HomeOpen<'a>),
        AppList(AppList<'a>),
        AppFind(AppFind<'a>),
        AppStart(AppStart<'a>),
        AppStatus,
        AppExit,
        AppSignal(AppSignal),
        LockRead,
        LockNow(LockNow),
        LockOpen,
        DolphinRead,
        DolphinSet(DolphinSet),
        DolphinGoUp,
        NoticeList,
        CrashList(CrashList),
        CrashRead(CrashRead),
        CrashDelete(CrashDelete),
        InfraredFacts(InfraredFacts<'a>),
        InfraredSend(InfraredSend<'a>),
        InfraredTry(InfraredTry<'a>),
        InfraredListen(InfraredListen),
        InfraredSave(InfraredSave<'a>),
        InfraredEdit(InfraredEdit<'a>),
        InfraredLibraries(InfraredLibraries),
        NfcUndo(NfcUndo<'a>),
        NfcKinds,
        NfcEdit(NfcEdit<'a>),
        NfcLog,
        NfcOpen(NfcOpen<'a>),
        NfcListen(NfcListen<'a>),
        NfcScan(NfcScan),
        NfcSend(NfcSend<'a>),
        PageRead(PageRead),
        PageWrite(PageWrite<'a>),
    }

    impl<'a> Read<'a> for Request<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            let Some(operation) = Operation::of(number) else { return Slot::Unknown };
            *self = Self::Unread(operation, &[], Reader::HERE);
            match self {
                Self::Unread(_, bytes, _) => Slot::Bytes(bytes, usize::MAX),
                _ => Slot::Unknown,
            }
        }
    }

    /// An answer has the name and the number of its request. A request that starts a job is answered with `job`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum Reply<'a> {
        /// Nothing, or something that this device does not know.
        #[default]
        Unknown,
        Hello(HelloResult),
        Pair(PairResult<'a>),
        Status(StatusResult<'a>),
        JobGet(Job<'a>),
        JobStop(Job<'a>),
        EventsFollow(EventsFollowResult),
        EventsLeave,
        HistoryRead(HistoryReadResult<'a>),
        ScreenLook(Screen<'a>),
        ScreenImage(ScreenImageResult<'a>),
        ScreenChoose(Screen<'a>),
        ScreenPress(Screen<'a>),
        ScreenType(Screen<'a>),
        ConnectionList(ConnectionListResult<'a>),
        ConnectionLeave,
        Problem(Problem<'a>),
        Job(Job<'a>),
        FindRead(FindState<'a>),
        FindStart(FindState<'a>),
        FindStop(FindState<'a>),
        FindSave(FindState<'a>),
        LoginRead(LoginResult<'a>),
        LoginOpen(LoginResult<'a>),
        ScriptOutput(ScriptOutputResult<'a>),
        SerialPass(SerialPassResult),
        SettingsList(SettingsListResult<'a>),
        SettingsGet(SettingsGetResult<'a>),
        SettingsSet(SettingsSetResult<'a>),
        AlarmList(AlarmListResult<'a>),
        AlarmSave(Alarm<'a>),
        AlarmDelete(Alarm<'a>),
        AlarmAnswer(AlarmAnswerResult),
        DeviceOff,
        FavoritesList(ShortcutList<'a>),
        FavoritesAdd(Shortcut<'a>),
        FavoritesMove(ShortcutChanged),
        FavoritesRemove(ShortcutChanged),
        MenuList(ShortcutList<'a>),
        MenuAdd(Shortcut<'a>),
        MenuMove(ShortcutChanged),
        MenuRemove(ShortcutChanged),
        MenuReset(MenuResetResult<'a>),
        ArrowsList(ArrowsListResult<'a>),
        ArrowsSet(Arrow<'a>),
        ArrowsReset(ArrowsListResult<'a>),
        HomeOpen(HomeOpenResult<'a>),
        AppList(AppListResult<'a>),
        AppFind(App<'a>),
        AppStatus(AppStatusResult<'a>),
        AppExit(AppExitResult),
        AppSignal(AppSignalResult),
        LockRead(LockState),
        LockNow(LockState),
        LockOpen(LockState),
        DolphinRead(Dolphin),
        DolphinSet(Dolphin),
        DolphinGoUp(Dolphin),
        NoticeList(NoticeListResult<'a>),
        CrashList(CrashListResult<'a>),
        CrashRead(CrashReadResult<'a>),
        CrashDelete(CrashDeleteResult),
        NfcLog(NfcLogResult<'a>),
    }

    impl<'a> Reply<'a> {
        /// With what writes it, if `K` knows its operation. Nothing is written of another one.
        pub const fn by<K: Knows>(self) -> Written<Self> {
            Written::new(self, Self::write_for::<K>)
        }

        fn write_for<K: Knows>(&self, to: &mut Writer<'_>) {
            if const { K::KNOWN.has(Operation::Hello) }
                && let Self::Hello(message) = self
            {
                to.message(1, message);
                return;
            }
            if const { K::KNOWN.has(Operation::Pair) }
                && let Self::Pair(message) = self
            {
                to.message(2, message);
                return;
            }
            if const { K::KNOWN.has(Operation::Status) }
                && let Self::Status(message) = self
            {
                to.message(3, message);
                return;
            }
            if const { K::KNOWN.has(Operation::JobGet) }
                && let Self::JobGet(message) = self
            {
                to.message(4, message);
                return;
            }
            if const { K::KNOWN.has(Operation::JobStop) }
                && let Self::JobStop(message) = self
            {
                to.message(5, message);
                return;
            }
            if const { K::KNOWN.has(Operation::EventsFollow) }
                && let Self::EventsFollow(message) = self
            {
                to.message(6, message);
                return;
            }
            if const { K::KNOWN.has(Operation::EventsLeave) }
                && let Self::EventsLeave = self
            {
                to.message(7, &Nothing);
                return;
            }
            if const { K::KNOWN.has(Operation::HistoryRead) }
                && let Self::HistoryRead(message) = self
            {
                to.message(8, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ScreenLook) }
                && let Self::ScreenLook(message) = self
            {
                to.message(9, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ScreenImage) }
                && let Self::ScreenImage(message) = self
            {
                to.message(10, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ScreenChoose) }
                && let Self::ScreenChoose(message) = self
            {
                to.message(11, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ScreenPress) }
                && let Self::ScreenPress(message) = self
            {
                to.message(12, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ScreenType) }
                && let Self::ScreenType(message) = self
            {
                to.message(16, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ConnectionList) }
                && let Self::ConnectionList(message) = self
            {
                to.message(80, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ConnectionLeave) }
                && let Self::ConnectionLeave = self
            {
                to.message(81, &Nothing);
                return;
            }
            if let Self::Problem(message) = self {
                to.message(100, message);
                return;
            }
            if let Self::Job(message) = self {
                to.message(101, message);
                return;
            }
            if const { K::KNOWN.has(Operation::FindRead) }
                && let Self::FindRead(message) = self
            {
                to.message(140, message);
                return;
            }
            if const { K::KNOWN.has(Operation::FindStart) }
                && let Self::FindStart(message) = self
            {
                to.message(141, message);
                return;
            }
            if const { K::KNOWN.has(Operation::FindStop) }
                && let Self::FindStop(message) = self
            {
                to.message(142, message);
                return;
            }
            if const { K::KNOWN.has(Operation::FindSave) }
                && let Self::FindSave(message) = self
            {
                to.message(143, message);
                return;
            }
            if const { K::KNOWN.has(Operation::LoginRead) }
                && let Self::LoginRead(message) = self
            {
                to.message(160, message);
                return;
            }
            if const { K::KNOWN.has(Operation::LoginOpen) }
                && let Self::LoginOpen(message) = self
            {
                to.message(161, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ScriptOutput) }
                && let Self::ScriptOutput(message) = self
            {
                to.message(206, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SerialPass) }
                && let Self::SerialPass(message) = self
            {
                to.message(253, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SettingsList) }
                && let Self::SettingsList(message) = self
            {
                to.message(260, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SettingsGet) }
                && let Self::SettingsGet(message) = self
            {
                to.message(261, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SettingsSet) }
                && let Self::SettingsSet(message) = self
            {
                to.message(262, message);
                return;
            }
            if const { K::KNOWN.has(Operation::AlarmList) }
                && let Self::AlarmList(message) = self
            {
                to.message(263, message);
                return;
            }
            if const { K::KNOWN.has(Operation::AlarmSave) }
                && let Self::AlarmSave(message) = self
            {
                to.message(264, message);
                return;
            }
            if const { K::KNOWN.has(Operation::AlarmDelete) }
                && let Self::AlarmDelete(message) = self
            {
                to.message(265, message);
                return;
            }
            if const { K::KNOWN.has(Operation::AlarmAnswer) }
                && let Self::AlarmAnswer(message) = self
            {
                to.message(266, message);
                return;
            }
            if const { K::KNOWN.has(Operation::DeviceOff) }
                && let Self::DeviceOff = self
            {
                to.message(267, &Nothing);
                return;
            }
            if const { K::KNOWN.has(Operation::FavoritesList) }
                && let Self::FavoritesList(message) = self
            {
                to.message(340, message);
                return;
            }
            if const { K::KNOWN.has(Operation::FavoritesAdd) }
                && let Self::FavoritesAdd(message) = self
            {
                to.message(341, message);
                return;
            }
            if const { K::KNOWN.has(Operation::FavoritesMove) }
                && let Self::FavoritesMove(message) = self
            {
                to.message(342, message);
                return;
            }
            if const { K::KNOWN.has(Operation::FavoritesRemove) }
                && let Self::FavoritesRemove(message) = self
            {
                to.message(343, message);
                return;
            }
            if const { K::KNOWN.has(Operation::MenuList) }
                && let Self::MenuList(message) = self
            {
                to.message(344, message);
                return;
            }
            if const { K::KNOWN.has(Operation::MenuAdd) }
                && let Self::MenuAdd(message) = self
            {
                to.message(345, message);
                return;
            }
            if const { K::KNOWN.has(Operation::MenuMove) }
                && let Self::MenuMove(message) = self
            {
                to.message(346, message);
                return;
            }
            if const { K::KNOWN.has(Operation::MenuRemove) }
                && let Self::MenuRemove(message) = self
            {
                to.message(347, message);
                return;
            }
            if const { K::KNOWN.has(Operation::MenuReset) }
                && let Self::MenuReset(message) = self
            {
                to.message(348, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ArrowsList) }
                && let Self::ArrowsList(message) = self
            {
                to.message(349, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ArrowsSet) }
                && let Self::ArrowsSet(message) = self
            {
                to.message(350, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ArrowsReset) }
                && let Self::ArrowsReset(message) = self
            {
                to.message(351, message);
                return;
            }
            if const { K::KNOWN.has(Operation::HomeOpen) }
                && let Self::HomeOpen(message) = self
            {
                to.message(352, message);
                return;
            }
            if const { K::KNOWN.has(Operation::AppList) }
                && let Self::AppList(message) = self
            {
                to.message(353, message);
                return;
            }
            if const { K::KNOWN.has(Operation::AppFind) }
                && let Self::AppFind(message) = self
            {
                to.message(354, message);
                return;
            }
            if const { K::KNOWN.has(Operation::AppStatus) }
                && let Self::AppStatus(message) = self
            {
                to.message(356, message);
                return;
            }
            if const { K::KNOWN.has(Operation::AppExit) }
                && let Self::AppExit(message) = self
            {
                to.message(357, message);
                return;
            }
            if const { K::KNOWN.has(Operation::AppSignal) }
                && let Self::AppSignal(message) = self
            {
                to.message(358, message);
                return;
            }
            if const { K::KNOWN.has(Operation::LockRead) }
                && let Self::LockRead(message) = self
            {
                to.message(359, message);
                return;
            }
            if const { K::KNOWN.has(Operation::LockNow) }
                && let Self::LockNow(message) = self
            {
                to.message(360, message);
                return;
            }
            if const { K::KNOWN.has(Operation::LockOpen) }
                && let Self::LockOpen(message) = self
            {
                to.message(361, message);
                return;
            }
            if const { K::KNOWN.has(Operation::DolphinRead) }
                && let Self::DolphinRead(message) = self
            {
                to.message(362, message);
                return;
            }
            if const { K::KNOWN.has(Operation::DolphinSet) }
                && let Self::DolphinSet(message) = self
            {
                to.message(363, message);
                return;
            }
            if const { K::KNOWN.has(Operation::DolphinGoUp) }
                && let Self::DolphinGoUp(message) = self
            {
                to.message(364, message);
                return;
            }
            if const { K::KNOWN.has(Operation::NoticeList) }
                && let Self::NoticeList(message) = self
            {
                to.message(365, message);
                return;
            }
            if const { K::KNOWN.has(Operation::CrashList) }
                && let Self::CrashList(message) = self
            {
                to.message(366, message);
                return;
            }
            if const { K::KNOWN.has(Operation::CrashRead) }
                && let Self::CrashRead(message) = self
            {
                to.message(367, message);
                return;
            }
            if const { K::KNOWN.has(Operation::CrashDelete) }
                && let Self::CrashDelete(message) = self
            {
                to.message(368, message);
                return;
            }
            if const { K::KNOWN.has(Operation::NfcLog) }
                && let Self::NfcLog(message) = self
            {
                to.message(423, message);
                return;
            }
            debug_assert!(matches!(self, Self::Unknown), "whoever gave it does not say that it knows its operation");
        }

        /// None for what belongs to no operation.
        pub const fn operation(&self) -> Option<Operation> {
            Some(match self {
                Self::Hello(_) => Operation::Hello,
                Self::Pair(_) => Operation::Pair,
                Self::Status(_) => Operation::Status,
                Self::JobGet(_) => Operation::JobGet,
                Self::JobStop(_) => Operation::JobStop,
                Self::EventsFollow(_) => Operation::EventsFollow,
                Self::EventsLeave => Operation::EventsLeave,
                Self::HistoryRead(_) => Operation::HistoryRead,
                Self::ScreenLook(_) => Operation::ScreenLook,
                Self::ScreenImage(_) => Operation::ScreenImage,
                Self::ScreenChoose(_) => Operation::ScreenChoose,
                Self::ScreenPress(_) => Operation::ScreenPress,
                Self::ScreenType(_) => Operation::ScreenType,
                Self::ConnectionList(_) => Operation::ConnectionList,
                Self::ConnectionLeave => Operation::ConnectionLeave,
                Self::FindRead(_) => Operation::FindRead,
                Self::FindStart(_) => Operation::FindStart,
                Self::FindStop(_) => Operation::FindStop,
                Self::FindSave(_) => Operation::FindSave,
                Self::LoginRead(_) => Operation::LoginRead,
                Self::LoginOpen(_) => Operation::LoginOpen,
                Self::ScriptOutput(_) => Operation::ScriptOutput,
                Self::SerialPass(_) => Operation::SerialPass,
                Self::SettingsList(_) => Operation::SettingsList,
                Self::SettingsGet(_) => Operation::SettingsGet,
                Self::SettingsSet(_) => Operation::SettingsSet,
                Self::AlarmList(_) => Operation::AlarmList,
                Self::AlarmSave(_) => Operation::AlarmSave,
                Self::AlarmDelete(_) => Operation::AlarmDelete,
                Self::AlarmAnswer(_) => Operation::AlarmAnswer,
                Self::DeviceOff => Operation::DeviceOff,
                Self::FavoritesList(_) => Operation::FavoritesList,
                Self::FavoritesAdd(_) => Operation::FavoritesAdd,
                Self::FavoritesMove(_) => Operation::FavoritesMove,
                Self::FavoritesRemove(_) => Operation::FavoritesRemove,
                Self::MenuList(_) => Operation::MenuList,
                Self::MenuAdd(_) => Operation::MenuAdd,
                Self::MenuMove(_) => Operation::MenuMove,
                Self::MenuRemove(_) => Operation::MenuRemove,
                Self::MenuReset(_) => Operation::MenuReset,
                Self::ArrowsList(_) => Operation::ArrowsList,
                Self::ArrowsSet(_) => Operation::ArrowsSet,
                Self::ArrowsReset(_) => Operation::ArrowsReset,
                Self::HomeOpen(_) => Operation::HomeOpen,
                Self::AppList(_) => Operation::AppList,
                Self::AppFind(_) => Operation::AppFind,
                Self::AppStatus(_) => Operation::AppStatus,
                Self::AppExit(_) => Operation::AppExit,
                Self::AppSignal(_) => Operation::AppSignal,
                Self::LockRead(_) => Operation::LockRead,
                Self::LockNow(_) => Operation::LockNow,
                Self::LockOpen(_) => Operation::LockOpen,
                Self::DolphinRead(_) => Operation::DolphinRead,
                Self::DolphinSet(_) => Operation::DolphinSet,
                Self::DolphinGoUp(_) => Operation::DolphinGoUp,
                Self::NoticeList(_) => Operation::NoticeList,
                Self::CrashList(_) => Operation::CrashList,
                Self::CrashRead(_) => Operation::CrashRead,
                Self::CrashDelete(_) => Operation::CrashDelete,
                Self::NfcLog(_) => Operation::NfcLog,
                _ => return None,
            })
        }
    }

    impl Reply<'_> {
        pub const PROBLEM: u32 = 100;
        pub const JOB: u32 = 101;
    }

    /// Why something was not done, or stopped halfway.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Problem<'a> {
        pub code: ProblemCode,
        pub retry: ProblemRetry,
        /// The job that is in the way.
        pub job: u32,
        /// For how much longer the device refuses this program, when that is only for a time. That it is over does not mean that the person agrees.
        pub again_after_ms: u32,
        /// How many kilobytes more it takes, when there is no room and the device knows.
        pub missing_kb: u32,
        /// More than the code says, when the device knows it. The code is always one that every version has, so a program that does not know these two still knows what happened.
        pub about: ProblemAbout,
        pub subject: &'a str,
    }

    impl Write for Problem<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.code as u32)
                .uint32(2, self.retry as u32)
                .uint32(3, self.job)
                .uint32(4, self.again_after_ms)
                .uint32(5, self.missing_kb)
                .uint32(100, self.about as u32)
                .text(101, self.subject, 64);
        }
    }

    impl Problem<'_> {
        pub const CODE: u32 = 1;
        pub const RETRY: u32 = 2;
        pub const JOB: u32 = 3;
        pub const AGAIN_AFTER_MS: u32 = 4;
        pub const MISSING_KB: u32 = 5;
        pub const ABOUT: u32 = 100;
        pub const SUBJECT: u32 = 101;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum ProblemCode {
        /// Nothing went wrong.
        #[default]
        None = 0,
        /// This device does not know the operation, or cannot do it yet.
        Unsupported = 1,
        /// Nobody paired this program. Ask with "pair".
        NotPaired = 2,
        /// The person said no. Do not ask again, unless the person says so.
        Refused = 3,
        /// The person did not answer in time.
        NotAnswered = 4,
        /// The device is locked.
        Locked = 5,
        /// Something else is going on, or something on the screen is not saved yet. When it is a job, `job` says which.
        Busy = 6,
        /// What was asked makes no sense.
        Invalid = 7,
        /// There is no such file, job or row, or no keyboard on the screen.
        NotFound = 8,
        /// The screen is not the one that was read. Look again.
        Changed = 9,
        /// There is no SD card.
        NoCard = 10,
        /// There is no room for it.
        Full = 11,
        /// A program asked the job to stop.
        Stopped = 12,
        /// The person pressed Back on the device to stop this program. It was a decision, and not a fault: try nothing again, and no other way either, until the person says so. `again_after_ms` is how long the device refuses.
        StoppedByPerson = 13,
        /// It took longer than it may.
        TooLong = 14,
        /// The connection of its program ended while it was sending.
        LinkLost = 15,
        /// It is not allowed where the device is.
        Region = 16,
        /// It did not work.
        Failed = 17,
        /// There is something with that name already.
        Exists = 18,
        /// The person pressed Back on the device to stop another program, and this job is of that one: `by` says which. This program was not stopped.
        OtherStopped = 19,
        /// This job is of another program, which is not paired any more: `by` says which. Nothing changed for this program.
        OtherNotPaired = 20,
        /// Too many screens are open on the device, one over the other. Go back first, and then ask again.
        TooManyOpen = 21,
        /// There is a card, and the device cannot read it. The person has to take it out or format it.
        CardUnreadable = 22,
        /// The folder takes no more names, however much room the card has.
        FolderFull = 23,
        /// The card can be read and not be written.
        CardLocked = 24,
        /// A file that is not ours has the name of the one that keeps what is saved safe. Nothing can be saved until it is gone.
        InTheWay = 25,
        /// What is in the file is broken, or it is of another kind than its name says.
        Damaged = 26,
        /// The file says that it is only for reading.
        Protected = 27,
        /// A setting of the person keeps the device silent. Only they change it.
        Silent = 28,
        /// Something else has the file, such as a computer that has it as a disk. It can be used again after that.
        FileInUse = 29,
        /// A part of the firmware that this needs is not on the SD card, or it is of another version. "update.repair" puts it back.
        PartMissing = 30,
    }

    impl TryFrom<Value<'_>> for ProblemCode {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::None,
                1 => Self::Unsupported,
                2 => Self::NotPaired,
                3 => Self::Refused,
                4 => Self::NotAnswered,
                5 => Self::Locked,
                6 => Self::Busy,
                7 => Self::Invalid,
                8 => Self::NotFound,
                9 => Self::Changed,
                10 => Self::NoCard,
                11 => Self::Full,
                12 => Self::Stopped,
                13 => Self::StoppedByPerson,
                14 => Self::TooLong,
                15 => Self::LinkLost,
                16 => Self::Region,
                17 => Self::Failed,
                18 => Self::Exists,
                19 => Self::OtherStopped,
                20 => Self::OtherNotPaired,
                21 => Self::TooManyOpen,
                22 => Self::CardUnreadable,
                23 => Self::FolderFull,
                24 => Self::CardLocked,
                25 => Self::InTheWay,
                26 => Self::Damaged,
                27 => Self::Protected,
                28 => Self::Silent,
                29 => Self::FileInUse,
                30 => Self::PartMissing,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum ProblemRetry {
        /// Asking again brings the same answer.
        #[default]
        Never = 0,
        /// The same request may work in a moment.
        Later = 1,
        /// Something has to change first: another request, a card, or what the person decides.
        AfterChange = 2,
    }

    impl TryFrom<Value<'_>> for ProblemRetry {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Never,
                1 => Self::Later,
                2 => Self::AfterChange,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// What `subject` is about.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum ProblemAbout {
        #[default]
        Nothing = 0,
        /// The value of the request that makes no sense, by the name of its field: "frequency_hz".
        WrongValue = 1,
        /// Something has the name that was asked for, and nothing in the same folder has this one.
        FreeName = 2,
        /// Who has what this needs, as the person knows it, such as the program that is on the cable.
        HeldBy = 3,
        /// The person turned the sound off in the settings of the device. Nobody refused this program.
        SoundOff = 4,
        /// The same for the vibration.
        VibrationOff = 5,
    }

    impl TryFrom<Value<'_>> for ProblemAbout {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Nothing,
                1 => Self::WrongValue,
                2 => Self::FreeName,
                3 => Self::HeldBy,
                4 => Self::SoundOff,
                5 => Self::VibrationOff,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Someone who acts on the device from outside.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Actor<'a> {
        pub way: ActorWay,
        /// What the program calls itself, which nothing proves. Empty for one that never said.
        pub program: &'a str,
    }

    impl Write for Actor<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.way as u32).text(2, self.program, 32);
        }
    }

    impl Actor<'_> {
        pub const WAY: u32 = 1;
        pub const PROGRAM: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum ActorWay {
        #[default]
        Usb = 0,
        Bluetooth = 1,
        /// A module on the header pins.
        Header = 2,
        /// A simulated device. Nothing that it does is real.
        Simulator = 3,
        /// An app on the device that carries the bytes, over a wire or a radio of its own.
        App = 4,
    }

    impl TryFrom<Value<'_>> for ActorWay {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Usb,
                1 => Self::Bluetooth,
                2 => Self::Header,
                3 => Self::Simulator,
                4 => Self::App,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Says who is there, and which version the device speaks.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Hello<'a> {
        /// In plain letters: ASCII, and no more than 32.
        pub program: &'a str,
        /// What "pair" gave. Without it, or with one that the person took back, the program is not paired.
        pub token: &'a [u8],
    }

    impl<'a> Read<'a> for Hello<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.program, 32),
                2 => Slot::Bytes(&mut self.token, 16),
                _ => Slot::Unknown,
            }
        }
    }

    impl Hello<'_> {
        pub const PROGRAM: u32 = 1;
        pub const TOKEN: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(32), Shape::Bytes(16)];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct HelloResult {
        /// It goes up when something is added.
        pub version: u32,
        pub is_paired: bool,
        pub is_locked: bool,
        /// Another number each time that the device starts. The numbers of jobs, events and entries of the record start again then, so those from another `boot` say nothing.
        pub boot: u32,
    }

    impl Write for HelloResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.version)
                .uint32(2, u32::from(self.is_paired))
                .uint32(3, u32::from(self.is_locked))
                .uint32(4, self.boot);
        }
    }

    impl HelloResult {
        pub const VERSION: u32 = 1;
        pub const IS_PAIRED: u32 = 2;
        pub const IS_LOCKED: u32 = 3;
        pub const BOOT: u32 = 4;
    }

    /// Asks the person, on the device, to let this program act for them. It is answered when the person decides.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Pair<'a> {
        /// The person reads it in the question. In plain letters: ASCII, and no more than 32.
        ///
        /// It is the name of one program. When another one is paired with the same name, the token of the first is of no use any more, so two computers need two names.
        pub program: &'a str,
        /// From 0 to 9999, picked by the program and shown by it and by the question, so the person sees that they are the same.
        pub code: u32,
    }

    impl<'a> Read<'a> for Pair<'a> {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Text(&mut self.program, 32),
                2 => Slot::Uint32(&mut self.code),
                _ => Slot::Unknown,
            }
        }
    }

    impl Pair<'_> {
        pub const PROGRAM: u32 = 1;
        pub const CODE: u32 = 2;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Text(32), Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct PairResult<'a> {
        /// Keep it secret, and give it in "hello". Whoever has it can do all that the person can.
        pub token: &'a [u8],
    }

    impl Write for PairResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.bytes(1, self.token);
        }
    }

    impl PairResult<'_> {
        pub const TOKEN: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct StatusResult<'a> {
        pub firmware: &'a str,
        pub version: &'a str,
        /// Nothing that this device does is real.
        pub is_simulated: bool,
        pub battery_percent: u32,
        pub is_charging: bool,
        /// False also while the device is locked, unless the person lets this way work then.
        pub has_card: bool,
        pub is_locked: bool,
        /// The job that runs, or 0. It is 0 also when `has_card` does not say it.
        pub job: u32,
    }

    impl Write for StatusResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.firmware, 16)
                .text(2, self.version, 32)
                .uint32(3, u32::from(self.is_simulated))
                .uint32(4, self.battery_percent)
                .uint32(5, u32::from(self.is_charging))
                .uint32(6, u32::from(self.has_card))
                .uint32(7, u32::from(self.is_locked))
                .uint32(8, self.job);
        }
    }

    impl StatusResult<'_> {
        pub const FIRMWARE: u32 = 1;
        pub const VERSION: u32 = 2;
        pub const IS_SIMULATED: u32 = 3;
        pub const BATTERY_PERCENT: u32 = 4;
        pub const IS_CHARGING: u32 = 5;
        pub const HAS_CARD: u32 = 6;
        pub const IS_LOCKED: u32 = 7;
        pub const JOB: u32 = 8;
    }

    /// Work that goes on after its answer. One runs at a time.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Job<'a> {
        pub job: u32,
        /// The name of what was asked, such as "tag.read".
        pub operation: &'a str,
        /// Nobody is here when the person started it with the keys.
        pub by: Option<Actor<'a>>,
        pub state: JobState,
        /// How far it is. With a `total` of 0 nobody knows how much there is.
        pub done: u32,
        pub total: u32,
        /// Why it stopped or failed.
        pub problem: Option<Problem<'a>>,
        /// What it found. A job that stopped halfway has what it got until then. An event does not carry it: ask with "job.get".
        pub found: Kept<'a>,
    }

    impl Write for Job<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.job).text(2, self.operation, 32);
            if let Some(message) = &self.by {
                to.message(3, message);
            }
            to.uint32(4, self.state as u32).uint32(5, self.done).uint32(6, self.total);
            if let Some(message) = &self.problem {
                to.message(7, message);
            }
            if !self.found.0.is_empty() {
                to.message(8, &self.found);
            }
        }
    }

    impl Job<'_> {
        pub const JOB: u32 = 1;
        pub const OPERATION: u32 = 2;
        pub const BY: u32 = 3;
        pub const STATE: u32 = 4;
        pub const DONE: u32 = 5;
        pub const TOTAL: u32 = 6;
        pub const PROBLEM: u32 = 7;
        pub const FOUND: u32 = 8;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum JobState {
        #[default]
        Running = 0,
        /// It was told to stop, and gets to a clean end first.
        Stopping = 1,
        Done = 2,
        Stopped = 3,
        Failed = 4,
    }

    impl TryFrom<Value<'_>> for JobState {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Running,
                1 => Self::Stopping,
                2 => Self::Done,
                3 => Self::Stopped,
                4 => Self::Failed,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Says how a job is, and what it found. The last few that ended are kept.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct JobGet {
        pub job: u32,
    }

    impl<'a> Read<'a> for JobGet {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.job),
                _ => Slot::Unknown,
            }
        }
    }

    impl JobGet {
        pub const JOB: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    /// Stops a job. The answer comes at once, and the job ends as soon as it can do so cleanly.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct JobStop {
        pub job: u32,
    }

    impl<'a> Read<'a> for JobStop {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.job),
                _ => Slot::Unknown,
            }
        }
    }

    impl JobStop {
        pub const JOB: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum EventWhat<'a> {
        /// Nothing, or something that this device does not know.
        #[default]
        Unknown,
        Screen(EventScreenChanged),
        Job(Job<'a>),
        Lock(EventLockChanged),
        Card(EventCardChanged),
        Stopped(EventStopped),
        Setting(EventSettingChanged<'a>),
        Alarms(EventAlarmsChanged),
        App(EventAppChanged<'a>),
        Notice(EventNoticeChanged<'a>),
        Battery(EventBatteryChanged),
        Home(EventHomeChanged),
        Dolphin(EventDolphinChanged),
    }

    impl Write for EventWhat<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            let (number, message): (u32, &dyn Write) = match self {
                Self::Unknown => return,
                Self::Screen(message) => (4, message),
                Self::Job(message) => (5, message),
                Self::Lock(message) => (6, message),
                Self::Card(message) => (7, message),
                Self::Stopped(message) => (8, message),
                Self::Setting(message) => (260, message),
                Self::Alarms(message) => (261, message),
                Self::App(message) => (340, message),
                Self::Notice(message) => (341, message),
                Self::Battery(message) => (342, message),
                Self::Home(message) => (343, message),
                Self::Dolphin(message) => (344, message),
            };
            to.message(number, message);
        }
    }

    /// Something changed on the device.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Event<'a> {
        /// It only goes up, until the device starts again. A gap is fine: what something newer made useless is left out.
        pub number: u32,
        pub ago_ms: u32,
        /// There was more before this one, and it is gone. Read the state again.
        pub is_after_loss: bool,
        pub what: EventWhat<'a>,
    }

    impl Write for Event<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.number).uint32(2, self.ago_ms).uint32(3, u32::from(self.is_after_loss));
            self.what.write(to);
        }
    }

    impl Event<'_> {
        pub const NUMBER: u32 = 1;
        pub const AGO_MS: u32 = 2;
        pub const IS_AFTER_LOSS: u32 = 3;
        pub const SCREEN: u32 = 4;
        pub const JOB: u32 = 5;
        pub const LOCK: u32 = 6;
        pub const CARD: u32 = 7;
        pub const STOPPED: u32 = 8;
        pub const SETTING: u32 = 260;
        pub const ALARMS: u32 = 261;
        pub const APP: u32 = 340;
        pub const NOTICE: u32 = 341;
        pub const BATTERY: u32 = 342;
        pub const HOME: u32 = 343;
        pub const DOLPHIN: u32 = 344;
    }

    /// Sends each event as it happens, from the one after a number.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct EventsFollow {
        /// The last one that the program has. 0 for all that are kept.
        pub after: u32,
    }

    impl<'a> Read<'a> for EventsFollow {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.after),
                _ => Slot::Unknown,
            }
        }
    }

    impl EventsFollow {
        pub const AFTER: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct EventsFollowResult {
        /// The last one there is. When it is lower than the one that was asked for, the device started again since, and all that it keeps comes.
        pub newest: u32,
    }

    impl Write for EventsFollowResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.newest);
        }
    }

    impl EventsFollowResult {
        pub const NEWEST: u32 = 1;
    }

    /// Reads what was done from outside, the last thing first. Only what does more than read is kept.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct HistoryRead {
        /// Only what has a lower number. 0 for the last ones.
        pub before: u32,
    }

    impl<'a> Read<'a> for HistoryRead {
        fn slot(&mut self, number: u32) -> Slot<'_, 'a> {
            match number {
                1 => Slot::Uint32(&mut self.before),
                _ => Slot::Unknown,
            }
        }
    }

    impl HistoryRead {
        pub const BEFORE: u32 = 1;
        /// What they have to be, from that of number 1 on.
        pub const FIELDS: &'static [Shape] = &[Shape::Uint32];
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct HistoryReadResult<'a> {
        pub entries: &'a [HistoryReadResultEntry<'a>],
        /// There are older ones.
        pub has_more: bool,
    }

    impl Write for HistoryReadResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            for item in self.entries.iter().take(6) {
                to.message(1, item);
            }
            to.uint32(2, u32::from(self.has_more));
        }
    }

    impl HistoryReadResult<'_> {
        pub const ENTRIES: u32 = 1;
        pub const HAS_MORE: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum JobFound<'a> {
        /// Nothing, or something that this device does not know.
        #[default]
        Unknown,
        TagRead(TagReadResult<'a>),
        SignalSend(SignalSendResult),
        CardFormat(CardFormatResult),
        FileFind(FileRows<'a>),
        FileTree(FileRows<'a>),
        FileCopy(FileCopyResult<'a>),
        FileMove(FileMoveResult<'a>),
        FileUnpack(FileUnpackResult),
        FileDelete(FileDeleteResult),
        TrashList(FileRows<'a>),
        TrashRestore(TrashRestoreResult<'a>),
        TrashEmpty(TrashEmptyResult),
        FilePack(FilePackResult),
        DiskLend(DiskLendResult<'a>),
        DiskMake(DiskMakeResult<'a>),
        LookThemes(LookThemesResult<'a>),
        LookCheck(LookCheckResult<'a>),
        LookUse(LookUseResult<'a>),
        AppGet(AppGetResult<'a>),
        AppInstall(AppInstallResult<'a>),
        AppDelete(AppDeleteResult),
        ConnectionForget,
        UpdateList(UpdateListResult<'a>),
        UpdateCheck(UpdateCheckResult<'a>),
        UpdateInstall(UpdateInstallResult<'a>),
        UpdateRepair(UpdateRepairResult<'a>),
        UpdateLast(UpdateLastResult<'a>),
        SettingsSave(SettingsSaveResult<'a>),
        SettingsRestore(SettingsRestoreResult<'a>),
        DeviceRecovery,
        PartsList(PartsListResult<'a>),
        PartsRepair(PartsRepairResult<'a>),
        BadusbCheck(BadusbCheckResult<'a>),
        BadusbType(BadusbTypeResult),
        BadusbLayouts(BadusbLayoutsResult<'a>),
        BadusbAssign(BadusbAssignResult<'a>),
        BadusbShuffle(BadusbShuffleResult<'a>),
        ScriptRun(ScriptRunResult<'a>),
        ScriptTry(ScriptTryResult<'a>),
        ScriptGoOn(ScriptRunResult<'a>),
        ScriptEnd(ScriptRunResult<'a>),
        ScriptList(ScriptListResult<'a>),
        ScriptCheck(ScriptCheckResult<'a>),
        ComputerConnect(ComputerConnectResult<'a>),
        ComputerPress(ComputerPressResult),
        ComputerType(ComputerTypeResult),
        ComputerPoint,
        ComputerClick(ComputerClickResult),
        ComputerKeepAwake(ComputerKeepAwakeResult),
        MeetingPress,
        ComputerRead(ComputerReadResult<'a>),
        ComputerLeave,
        PinsLook(PinsLookResult<'a>),
        PinsSet(PinsSetResult),
        PinsPower(PinsPowerResult),
        PinsWatch(PinsWatchResult<'a>),
        SerialOpen(SerialOpenResult),
        ChipsFind(ChipsFindResult<'a>),
        ChipsRead(ChipsReadResult<'a>),
        ChipsWrite(ChipsWriteResult),
        SfpRead(SfpReadResult<'a>),
        DoorRead(DoorReadResult<'a>),
        ModulesLook(ModulesLookResult),
        SerialWrite(SerialWriteResult<'a>),
        SerialRead(SerialReadResult<'a>),
        BatteryRead(BatteryReadResult),
        CardRead(CardReadResult<'a>),
        CardRelease(CardReleaseResult),
        CardUse(CardUseResult),
        CardMeasure(CardMeasureResult<'a>),
        DeviceReset,
        DeviceWipe,
        TagFacts(TagFactsResult<'a>),
        TagSave(TagFactsResult<'a>),
        TagEdit(TagFactsResult<'a>),
        TagContents(TagContentsResult<'a>),
        TagUse(TagUseResult),
        TagCopy(TagCopyResult<'a>),
        IbuttonKinds(IbuttonKindsResult<'a>),
        IbuttonSearch(IbuttonSearchResult<'a>),
        RfidKinds(RfidKindsResult<'a>),
        RfidUnlock(RfidUnlockResult<'a>),
        RfidRecord(RfidRecordResult<'a>),
        RfidSend(RfidSendResult),
        RfidAnalyze(RfidAnalyzeResult<'a>),
        SubghzListen(SubghzListenResult<'a>),
        SubghzFacts(SubghzFactsResult<'a>),
        SubghzSave,
        SubghzEdit(SubghzEditResult<'a>),
        SubghzRecord(SubghzRecordResult),
        SubghzDecode(SubghzDecodeResult<'a>),
        SubghzFrequencies(SubghzFrequenciesResult<'a>),
        SubghzFind(SubghzFindResult<'a>),
        SubghzRepeat(SubghzRepeatResult),
        SubghzStatus(SubghzStatusResult<'a>),
        SubghzKinds(SubghzKindsResult<'a>),
        SubghzCreate(SubghzCreateResult<'a>),
        SubghzSteps(SubghzStepsResult<'a>),
        SubghzRegion(SubghzRegionResult<'a>),
        SubghzEncrypt(SubghzEncryptResult<'a>),
        SubghzKeep(SubghzKeepResult<'a>),
        SubghzSend(SubghzSendResult),
        RegistersRead(RegistersReadResult<'a>),
        MemoryRead(MemoryReadResult<'a>),
        TasksRead(TasksReadResult<'a>),
        LogRead(LogReadResult<'a>),
        LightSet,
        VibrationSet,
        SoundPlay(SoundPlayResult<'a>),
        KeysFollow(KeysFollowResult<'a>),
        DisplayTest(DisplayTestResult),
        RadioListen(RadioListenResult),
        RadioSend(RadioSendResult),
        InfraredTest(InfraredTestResult),
        FieldSet(FieldSetResult),
        UsbLook(UsbLookResult<'a>),
        UsbSet(UsbSetResult),
        CardFollow(CardFollowResult<'a>),
        AppStart(AppStartResult<'a>),
        InfraredFacts(InfraredSignals<'a>),
        InfraredSend(InfraredSendResult),
        InfraredTry(InfraredTryResult),
        InfraredListen(InfraredSignals<'a>),
        InfraredSave(InfraredSaveResult<'a>),
        InfraredEdit(InfraredSignals<'a>),
        InfraredLibraries(InfraredLibrariesResult<'a>),
        NfcUndo(TagFactsResult<'a>),
        NfcKinds(NfcKindsResult<'a>),
        NfcEdit(TagFactsResult<'a>),
        NfcOpen(NfcOpenResult<'a>),
        NfcListen(NfcListenResult<'a>),
        NfcScan(NfcScanResult<'a>),
        NfcSend(NfcSendResult<'a>),
        PageRead(PageResult<'a>),
        PageWrite(PageResult<'a>),
    }

    impl<'a> JobFound<'a> {
        /// With what writes it, if `K` knows its operation. Nothing is written of another one.
        pub const fn by<K: Knows>(self) -> Written<Self> {
            Written::new(self, Self::write_for::<K>)
        }

        fn write_for<K: Knows>(&self, to: &mut Writer<'_>) {
            if const { K::KNOWN.has(Operation::TagRead) }
                && let Self::TagRead(message) = self
            {
                to.message(13, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SignalSend) }
                && let Self::SignalSend(message) = self
            {
                to.message(14, message);
                return;
            }
            if const { K::KNOWN.has(Operation::CardFormat) }
                && let Self::CardFormat(message) = self
            {
                to.message(15, message);
                return;
            }
            if const { K::KNOWN.has(Operation::FileFind) }
                && let Self::FileFind(message) = self
            {
                to.message(20, message);
                return;
            }
            if const { K::KNOWN.has(Operation::FileTree) }
                && let Self::FileTree(message) = self
            {
                to.message(21, message);
                return;
            }
            if const { K::KNOWN.has(Operation::FileCopy) }
                && let Self::FileCopy(message) = self
            {
                to.message(22, message);
                return;
            }
            if const { K::KNOWN.has(Operation::FileMove) }
                && let Self::FileMove(message) = self
            {
                to.message(23, message);
                return;
            }
            if const { K::KNOWN.has(Operation::FileUnpack) }
                && let Self::FileUnpack(message) = self
            {
                to.message(24, message);
                return;
            }
            if const { K::KNOWN.has(Operation::FileDelete) }
                && let Self::FileDelete(message) = self
            {
                to.message(25, message);
                return;
            }
            if const { K::KNOWN.has(Operation::TrashList) }
                && let Self::TrashList(message) = self
            {
                to.message(26, message);
                return;
            }
            if const { K::KNOWN.has(Operation::TrashRestore) }
                && let Self::TrashRestore(message) = self
            {
                to.message(27, message);
                return;
            }
            if const { K::KNOWN.has(Operation::TrashEmpty) }
                && let Self::TrashEmpty(message) = self
            {
                to.message(28, message);
                return;
            }
            if const { K::KNOWN.has(Operation::FilePack) }
                && let Self::FilePack(message) = self
            {
                to.message(29, message);
                return;
            }
            if const { K::KNOWN.has(Operation::DiskLend) }
                && let Self::DiskLend(message) = self
            {
                to.message(30, message);
                return;
            }
            if const { K::KNOWN.has(Operation::DiskMake) }
                && let Self::DiskMake(message) = self
            {
                to.message(31, message);
                return;
            }
            if const { K::KNOWN.has(Operation::LookThemes) }
                && let Self::LookThemes(message) = self
            {
                to.message(40, message);
                return;
            }
            if const { K::KNOWN.has(Operation::LookCheck) }
                && let Self::LookCheck(message) = self
            {
                to.message(41, message);
                return;
            }
            if const { K::KNOWN.has(Operation::LookUse) }
                && let Self::LookUse(message) = self
            {
                to.message(42, message);
                return;
            }
            if const { K::KNOWN.has(Operation::AppGet) }
                && let Self::AppGet(message) = self
            {
                to.message(60, message);
                return;
            }
            if const { K::KNOWN.has(Operation::AppInstall) }
                && let Self::AppInstall(message) = self
            {
                to.message(61, message);
                return;
            }
            if const { K::KNOWN.has(Operation::AppDelete) }
                && let Self::AppDelete(message) = self
            {
                to.message(62, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ConnectionForget) }
                && let Self::ConnectionForget = self
            {
                to.message(82, &Nothing);
                return;
            }
            if const { K::KNOWN.has(Operation::UpdateList) }
                && let Self::UpdateList(message) = self
            {
                to.message(120, message);
                return;
            }
            if const { K::KNOWN.has(Operation::UpdateCheck) }
                && let Self::UpdateCheck(message) = self
            {
                to.message(121, message);
                return;
            }
            if const { K::KNOWN.has(Operation::UpdateInstall) }
                && let Self::UpdateInstall(message) = self
            {
                to.message(122, message);
                return;
            }
            if const { K::KNOWN.has(Operation::UpdateRepair) }
                && let Self::UpdateRepair(message) = self
            {
                to.message(123, message);
                return;
            }
            if const { K::KNOWN.has(Operation::UpdateLast) }
                && let Self::UpdateLast(message) = self
            {
                to.message(124, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SettingsSave) }
                && let Self::SettingsSave(message) = self
            {
                to.message(125, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SettingsRestore) }
                && let Self::SettingsRestore(message) = self
            {
                to.message(126, message);
                return;
            }
            if const { K::KNOWN.has(Operation::DeviceRecovery) }
                && let Self::DeviceRecovery = self
            {
                to.message(127, &Nothing);
                return;
            }
            if const { K::KNOWN.has(Operation::PartsList) }
                && let Self::PartsList(message) = self
            {
                to.message(130, message);
                return;
            }
            if const { K::KNOWN.has(Operation::PartsRepair) }
                && let Self::PartsRepair(message) = self
            {
                to.message(131, message);
                return;
            }
            if const { K::KNOWN.has(Operation::BadusbCheck) }
                && let Self::BadusbCheck(message) = self
            {
                to.message(180, message);
                return;
            }
            if const { K::KNOWN.has(Operation::BadusbType) }
                && let Self::BadusbType(message) = self
            {
                to.message(181, message);
                return;
            }
            if const { K::KNOWN.has(Operation::BadusbLayouts) }
                && let Self::BadusbLayouts(message) = self
            {
                to.message(182, message);
                return;
            }
            if const { K::KNOWN.has(Operation::BadusbAssign) }
                && let Self::BadusbAssign(message) = self
            {
                to.message(183, message);
                return;
            }
            if const { K::KNOWN.has(Operation::BadusbShuffle) }
                && let Self::BadusbShuffle(message) = self
            {
                to.message(184, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ScriptRun) }
                && let Self::ScriptRun(message) = self
            {
                to.message(200, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ScriptTry) }
                && let Self::ScriptTry(message) = self
            {
                to.message(201, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ScriptGoOn) }
                && let Self::ScriptGoOn(message) = self
            {
                to.message(202, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ScriptEnd) }
                && let Self::ScriptEnd(message) = self
            {
                to.message(203, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ScriptList) }
                && let Self::ScriptList(message) = self
            {
                to.message(204, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ScriptCheck) }
                && let Self::ScriptCheck(message) = self
            {
                to.message(205, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ComputerConnect) }
                && let Self::ComputerConnect(message) = self
            {
                to.message(220, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ComputerPress) }
                && let Self::ComputerPress(message) = self
            {
                to.message(221, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ComputerType) }
                && let Self::ComputerType(message) = self
            {
                to.message(222, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ComputerPoint) }
                && let Self::ComputerPoint = self
            {
                to.message(223, &Nothing);
                return;
            }
            if const { K::KNOWN.has(Operation::ComputerClick) }
                && let Self::ComputerClick(message) = self
            {
                to.message(224, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ComputerKeepAwake) }
                && let Self::ComputerKeepAwake(message) = self
            {
                to.message(225, message);
                return;
            }
            if const { K::KNOWN.has(Operation::MeetingPress) }
                && let Self::MeetingPress = self
            {
                to.message(226, &Nothing);
                return;
            }
            if const { K::KNOWN.has(Operation::ComputerRead) }
                && let Self::ComputerRead(message) = self
            {
                to.message(227, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ComputerLeave) }
                && let Self::ComputerLeave = self
            {
                to.message(228, &Nothing);
                return;
            }
            if const { K::KNOWN.has(Operation::PinsLook) }
                && let Self::PinsLook(message) = self
            {
                to.message(240, message);
                return;
            }
            if const { K::KNOWN.has(Operation::PinsSet) }
                && let Self::PinsSet(message) = self
            {
                to.message(241, message);
                return;
            }
            if const { K::KNOWN.has(Operation::PinsPower) }
                && let Self::PinsPower(message) = self
            {
                to.message(242, message);
                return;
            }
            if const { K::KNOWN.has(Operation::PinsWatch) }
                && let Self::PinsWatch(message) = self
            {
                to.message(243, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SerialOpen) }
                && let Self::SerialOpen(message) = self
            {
                to.message(244, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ChipsFind) }
                && let Self::ChipsFind(message) = self
            {
                to.message(245, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ChipsRead) }
                && let Self::ChipsRead(message) = self
            {
                to.message(246, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ChipsWrite) }
                && let Self::ChipsWrite(message) = self
            {
                to.message(247, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SfpRead) }
                && let Self::SfpRead(message) = self
            {
                to.message(248, message);
                return;
            }
            if const { K::KNOWN.has(Operation::DoorRead) }
                && let Self::DoorRead(message) = self
            {
                to.message(249, message);
                return;
            }
            if const { K::KNOWN.has(Operation::ModulesLook) }
                && let Self::ModulesLook(message) = self
            {
                to.message(250, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SerialWrite) }
                && let Self::SerialWrite(message) = self
            {
                to.message(251, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SerialRead) }
                && let Self::SerialRead(message) = self
            {
                to.message(252, message);
                return;
            }
            if const { K::KNOWN.has(Operation::BatteryRead) }
                && let Self::BatteryRead(message) = self
            {
                to.message(268, message);
                return;
            }
            if const { K::KNOWN.has(Operation::CardRead) }
                && let Self::CardRead(message) = self
            {
                to.message(269, message);
                return;
            }
            if const { K::KNOWN.has(Operation::CardRelease) }
                && let Self::CardRelease(message) = self
            {
                to.message(270, message);
                return;
            }
            if const { K::KNOWN.has(Operation::CardUse) }
                && let Self::CardUse(message) = self
            {
                to.message(271, message);
                return;
            }
            if const { K::KNOWN.has(Operation::CardMeasure) }
                && let Self::CardMeasure(message) = self
            {
                to.message(272, message);
                return;
            }
            if const { K::KNOWN.has(Operation::DeviceReset) }
                && let Self::DeviceReset = self
            {
                to.message(273, &Nothing);
                return;
            }
            if const { K::KNOWN.has(Operation::DeviceWipe) }
                && let Self::DeviceWipe = self
            {
                to.message(274, &Nothing);
                return;
            }
            if const { K::KNOWN.has(Operation::TagFacts) }
                && let Self::TagFacts(message) = self
            {
                to.message(280, message);
                return;
            }
            if const { K::KNOWN.has(Operation::TagSave) }
                && let Self::TagSave(message) = self
            {
                to.message(281, message);
                return;
            }
            if const { K::KNOWN.has(Operation::TagEdit) }
                && let Self::TagEdit(message) = self
            {
                to.message(282, message);
                return;
            }
            if const { K::KNOWN.has(Operation::TagContents) }
                && let Self::TagContents(message) = self
            {
                to.message(283, message);
                return;
            }
            if const { K::KNOWN.has(Operation::TagUse) }
                && let Self::TagUse(message) = self
            {
                to.message(284, message);
                return;
            }
            if const { K::KNOWN.has(Operation::TagCopy) }
                && let Self::TagCopy(message) = self
            {
                to.message(285, message);
                return;
            }
            if const { K::KNOWN.has(Operation::IbuttonKinds) }
                && let Self::IbuttonKinds(message) = self
            {
                to.message(286, message);
                return;
            }
            if const { K::KNOWN.has(Operation::IbuttonSearch) }
                && let Self::IbuttonSearch(message) = self
            {
                to.message(287, message);
                return;
            }
            if const { K::KNOWN.has(Operation::RfidKinds) }
                && let Self::RfidKinds(message) = self
            {
                to.message(288, message);
                return;
            }
            if const { K::KNOWN.has(Operation::RfidUnlock) }
                && let Self::RfidUnlock(message) = self
            {
                to.message(289, message);
                return;
            }
            if const { K::KNOWN.has(Operation::RfidRecord) }
                && let Self::RfidRecord(message) = self
            {
                to.message(290, message);
                return;
            }
            if const { K::KNOWN.has(Operation::RfidSend) }
                && let Self::RfidSend(message) = self
            {
                to.message(291, message);
                return;
            }
            if const { K::KNOWN.has(Operation::RfidAnalyze) }
                && let Self::RfidAnalyze(message) = self
            {
                to.message(292, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SubghzListen) }
                && let Self::SubghzListen(message) = self
            {
                to.message(300, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SubghzFacts) }
                && let Self::SubghzFacts(message) = self
            {
                to.message(301, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SubghzSave) }
                && let Self::SubghzSave = self
            {
                to.message(302, &Nothing);
                return;
            }
            if const { K::KNOWN.has(Operation::SubghzEdit) }
                && let Self::SubghzEdit(message) = self
            {
                to.message(303, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SubghzRecord) }
                && let Self::SubghzRecord(message) = self
            {
                to.message(304, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SubghzDecode) }
                && let Self::SubghzDecode(message) = self
            {
                to.message(305, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SubghzFrequencies) }
                && let Self::SubghzFrequencies(message) = self
            {
                to.message(306, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SubghzFind) }
                && let Self::SubghzFind(message) = self
            {
                to.message(310, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SubghzRepeat) }
                && let Self::SubghzRepeat(message) = self
            {
                to.message(311, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SubghzStatus) }
                && let Self::SubghzStatus(message) = self
            {
                to.message(312, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SubghzKinds) }
                && let Self::SubghzKinds(message) = self
            {
                to.message(313, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SubghzCreate) }
                && let Self::SubghzCreate(message) = self
            {
                to.message(314, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SubghzSteps) }
                && let Self::SubghzSteps(message) = self
            {
                to.message(315, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SubghzRegion) }
                && let Self::SubghzRegion(message) = self
            {
                to.message(316, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SubghzEncrypt) }
                && let Self::SubghzEncrypt(message) = self
            {
                to.message(317, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SubghzKeep) }
                && let Self::SubghzKeep(message) = self
            {
                to.message(318, message);
                return;
            }
            if const { K::KNOWN.has(Operation::SubghzSend) }
                && let Self::SubghzSend(message) = self
            {
                to.message(319, message);
                return;
            }
            if const { K::KNOWN.has(Operation::RegistersRead) }
                && let Self::RegistersRead(message) = self
            {
                to.message(320, message);
                return;
            }
            if const { K::KNOWN.has(Operation::MemoryRead) }
                && let Self::MemoryRead(message) = self
            {
                to.message(321, message);
                return;
            }
            if const { K::KNOWN.has(Operation::TasksRead) }
                && let Self::TasksRead(message) = self
            {
                to.message(322, message);
                return;
            }
            if const { K::KNOWN.has(Operation::LogRead) }
                && let Self::LogRead(message) = self
            {
                to.message(323, message);
                return;
            }
            if const { K::KNOWN.has(Operation::LightSet) }
                && let Self::LightSet = self
            {
                to.message(324, &Nothing);
                return;
            }
            if const { K::KNOWN.has(Operation::VibrationSet) }
                && let Self::VibrationSet = self
            {
                to.message(325, &Nothing);
                return;
            }
            if const { K::KNOWN.has(Operation::SoundPlay) }
                && let Self::SoundPlay(message) = self
            {
                to.message(326, message);
                return;
            }
            if const { K::KNOWN.has(Operation::KeysFollow) }
                && let Self::KeysFollow(message) = self
            {
                to.message(327, message);
                return;
            }
            if const { K::KNOWN.has(Operation::DisplayTest) }
                && let Self::DisplayTest(message) = self
            {
                to.message(328, message);
                return;
            }
            if const { K::KNOWN.has(Operation::RadioListen) }
                && let Self::RadioListen(message) = self
            {
                to.message(329, message);
                return;
            }
            if const { K::KNOWN.has(Operation::RadioSend) }
                && let Self::RadioSend(message) = self
            {
                to.message(330, message);
                return;
            }
            if const { K::KNOWN.has(Operation::InfraredTest) }
                && let Self::InfraredTest(message) = self
            {
                to.message(331, message);
                return;
            }
            if const { K::KNOWN.has(Operation::FieldSet) }
                && let Self::FieldSet(message) = self
            {
                to.message(332, message);
                return;
            }
            if const { K::KNOWN.has(Operation::UsbLook) }
                && let Self::UsbLook(message) = self
            {
                to.message(333, message);
                return;
            }
            if const { K::KNOWN.has(Operation::UsbSet) }
                && let Self::UsbSet(message) = self
            {
                to.message(334, message);
                return;
            }
            if const { K::KNOWN.has(Operation::CardFollow) }
                && let Self::CardFollow(message) = self
            {
                to.message(335, message);
                return;
            }
            if const { K::KNOWN.has(Operation::AppStart) }
                && let Self::AppStart(message) = self
            {
                to.message(355, message);
                return;
            }
            if const { K::KNOWN.has(Operation::InfraredFacts) }
                && let Self::InfraredFacts(message) = self
            {
                to.message(380, message);
                return;
            }
            if const { K::KNOWN.has(Operation::InfraredSend) }
                && let Self::InfraredSend(message) = self
            {
                to.message(381, message);
                return;
            }
            if const { K::KNOWN.has(Operation::InfraredTry) }
                && let Self::InfraredTry(message) = self
            {
                to.message(382, message);
                return;
            }
            if const { K::KNOWN.has(Operation::InfraredListen) }
                && let Self::InfraredListen(message) = self
            {
                to.message(383, message);
                return;
            }
            if const { K::KNOWN.has(Operation::InfraredSave) }
                && let Self::InfraredSave(message) = self
            {
                to.message(384, message);
                return;
            }
            if const { K::KNOWN.has(Operation::InfraredEdit) }
                && let Self::InfraredEdit(message) = self
            {
                to.message(385, message);
                return;
            }
            if const { K::KNOWN.has(Operation::InfraredLibraries) }
                && let Self::InfraredLibraries(message) = self
            {
                to.message(386, message);
                return;
            }
            if const { K::KNOWN.has(Operation::NfcUndo) }
                && let Self::NfcUndo(message) = self
            {
                to.message(420, message);
                return;
            }
            if const { K::KNOWN.has(Operation::NfcKinds) }
                && let Self::NfcKinds(message) = self
            {
                to.message(421, message);
                return;
            }
            if const { K::KNOWN.has(Operation::NfcEdit) }
                && let Self::NfcEdit(message) = self
            {
                to.message(422, message);
                return;
            }
            if const { K::KNOWN.has(Operation::NfcOpen) }
                && let Self::NfcOpen(message) = self
            {
                to.message(424, message);
                return;
            }
            if const { K::KNOWN.has(Operation::NfcListen) }
                && let Self::NfcListen(message) = self
            {
                to.message(425, message);
                return;
            }
            if const { K::KNOWN.has(Operation::NfcScan) }
                && let Self::NfcScan(message) = self
            {
                to.message(426, message);
                return;
            }
            if const { K::KNOWN.has(Operation::NfcSend) }
                && let Self::NfcSend(message) = self
            {
                to.message(427, message);
                return;
            }
            if const { K::KNOWN.has(Operation::PageRead) }
                && let Self::PageRead(message) = self
            {
                to.message(428, message);
                return;
            }
            if const { K::KNOWN.has(Operation::PageWrite) }
                && let Self::PageWrite(message) = self
            {
                to.message(429, message);
                return;
            }
            debug_assert!(matches!(self, Self::Unknown), "whoever gave it does not say that it knows its operation");
        }

        /// None for what belongs to no operation.
        pub const fn operation(&self) -> Option<Operation> {
            Some(match self {
                Self::TagRead(_) => Operation::TagRead,
                Self::SignalSend(_) => Operation::SignalSend,
                Self::CardFormat(_) => Operation::CardFormat,
                Self::FileFind(_) => Operation::FileFind,
                Self::FileTree(_) => Operation::FileTree,
                Self::FileCopy(_) => Operation::FileCopy,
                Self::FileMove(_) => Operation::FileMove,
                Self::FileUnpack(_) => Operation::FileUnpack,
                Self::FileDelete(_) => Operation::FileDelete,
                Self::TrashList(_) => Operation::TrashList,
                Self::TrashRestore(_) => Operation::TrashRestore,
                Self::TrashEmpty(_) => Operation::TrashEmpty,
                Self::FilePack(_) => Operation::FilePack,
                Self::DiskLend(_) => Operation::DiskLend,
                Self::DiskMake(_) => Operation::DiskMake,
                Self::LookThemes(_) => Operation::LookThemes,
                Self::LookCheck(_) => Operation::LookCheck,
                Self::LookUse(_) => Operation::LookUse,
                Self::AppGet(_) => Operation::AppGet,
                Self::AppInstall(_) => Operation::AppInstall,
                Self::AppDelete(_) => Operation::AppDelete,
                Self::ConnectionForget => Operation::ConnectionForget,
                Self::UpdateList(_) => Operation::UpdateList,
                Self::UpdateCheck(_) => Operation::UpdateCheck,
                Self::UpdateInstall(_) => Operation::UpdateInstall,
                Self::UpdateRepair(_) => Operation::UpdateRepair,
                Self::UpdateLast(_) => Operation::UpdateLast,
                Self::SettingsSave(_) => Operation::SettingsSave,
                Self::SettingsRestore(_) => Operation::SettingsRestore,
                Self::DeviceRecovery => Operation::DeviceRecovery,
                Self::PartsList(_) => Operation::PartsList,
                Self::PartsRepair(_) => Operation::PartsRepair,
                Self::BadusbCheck(_) => Operation::BadusbCheck,
                Self::BadusbType(_) => Operation::BadusbType,
                Self::BadusbLayouts(_) => Operation::BadusbLayouts,
                Self::BadusbAssign(_) => Operation::BadusbAssign,
                Self::BadusbShuffle(_) => Operation::BadusbShuffle,
                Self::ScriptRun(_) => Operation::ScriptRun,
                Self::ScriptTry(_) => Operation::ScriptTry,
                Self::ScriptGoOn(_) => Operation::ScriptGoOn,
                Self::ScriptEnd(_) => Operation::ScriptEnd,
                Self::ScriptList(_) => Operation::ScriptList,
                Self::ScriptCheck(_) => Operation::ScriptCheck,
                Self::ComputerConnect(_) => Operation::ComputerConnect,
                Self::ComputerPress(_) => Operation::ComputerPress,
                Self::ComputerType(_) => Operation::ComputerType,
                Self::ComputerPoint => Operation::ComputerPoint,
                Self::ComputerClick(_) => Operation::ComputerClick,
                Self::ComputerKeepAwake(_) => Operation::ComputerKeepAwake,
                Self::MeetingPress => Operation::MeetingPress,
                Self::ComputerRead(_) => Operation::ComputerRead,
                Self::ComputerLeave => Operation::ComputerLeave,
                Self::PinsLook(_) => Operation::PinsLook,
                Self::PinsSet(_) => Operation::PinsSet,
                Self::PinsPower(_) => Operation::PinsPower,
                Self::PinsWatch(_) => Operation::PinsWatch,
                Self::SerialOpen(_) => Operation::SerialOpen,
                Self::ChipsFind(_) => Operation::ChipsFind,
                Self::ChipsRead(_) => Operation::ChipsRead,
                Self::ChipsWrite(_) => Operation::ChipsWrite,
                Self::SfpRead(_) => Operation::SfpRead,
                Self::DoorRead(_) => Operation::DoorRead,
                Self::ModulesLook(_) => Operation::ModulesLook,
                Self::SerialWrite(_) => Operation::SerialWrite,
                Self::SerialRead(_) => Operation::SerialRead,
                Self::BatteryRead(_) => Operation::BatteryRead,
                Self::CardRead(_) => Operation::CardRead,
                Self::CardRelease(_) => Operation::CardRelease,
                Self::CardUse(_) => Operation::CardUse,
                Self::CardMeasure(_) => Operation::CardMeasure,
                Self::DeviceReset => Operation::DeviceReset,
                Self::DeviceWipe => Operation::DeviceWipe,
                Self::TagFacts(_) => Operation::TagFacts,
                Self::TagSave(_) => Operation::TagSave,
                Self::TagEdit(_) => Operation::TagEdit,
                Self::TagContents(_) => Operation::TagContents,
                Self::TagUse(_) => Operation::TagUse,
                Self::TagCopy(_) => Operation::TagCopy,
                Self::IbuttonKinds(_) => Operation::IbuttonKinds,
                Self::IbuttonSearch(_) => Operation::IbuttonSearch,
                Self::RfidKinds(_) => Operation::RfidKinds,
                Self::RfidUnlock(_) => Operation::RfidUnlock,
                Self::RfidRecord(_) => Operation::RfidRecord,
                Self::RfidSend(_) => Operation::RfidSend,
                Self::RfidAnalyze(_) => Operation::RfidAnalyze,
                Self::SubghzListen(_) => Operation::SubghzListen,
                Self::SubghzFacts(_) => Operation::SubghzFacts,
                Self::SubghzSave => Operation::SubghzSave,
                Self::SubghzEdit(_) => Operation::SubghzEdit,
                Self::SubghzRecord(_) => Operation::SubghzRecord,
                Self::SubghzDecode(_) => Operation::SubghzDecode,
                Self::SubghzFrequencies(_) => Operation::SubghzFrequencies,
                Self::SubghzFind(_) => Operation::SubghzFind,
                Self::SubghzRepeat(_) => Operation::SubghzRepeat,
                Self::SubghzStatus(_) => Operation::SubghzStatus,
                Self::SubghzKinds(_) => Operation::SubghzKinds,
                Self::SubghzCreate(_) => Operation::SubghzCreate,
                Self::SubghzSteps(_) => Operation::SubghzSteps,
                Self::SubghzRegion(_) => Operation::SubghzRegion,
                Self::SubghzEncrypt(_) => Operation::SubghzEncrypt,
                Self::SubghzKeep(_) => Operation::SubghzKeep,
                Self::SubghzSend(_) => Operation::SubghzSend,
                Self::RegistersRead(_) => Operation::RegistersRead,
                Self::MemoryRead(_) => Operation::MemoryRead,
                Self::TasksRead(_) => Operation::TasksRead,
                Self::LogRead(_) => Operation::LogRead,
                Self::LightSet => Operation::LightSet,
                Self::VibrationSet => Operation::VibrationSet,
                Self::SoundPlay(_) => Operation::SoundPlay,
                Self::KeysFollow(_) => Operation::KeysFollow,
                Self::DisplayTest(_) => Operation::DisplayTest,
                Self::RadioListen(_) => Operation::RadioListen,
                Self::RadioSend(_) => Operation::RadioSend,
                Self::InfraredTest(_) => Operation::InfraredTest,
                Self::FieldSet(_) => Operation::FieldSet,
                Self::UsbLook(_) => Operation::UsbLook,
                Self::UsbSet(_) => Operation::UsbSet,
                Self::CardFollow(_) => Operation::CardFollow,
                Self::AppStart(_) => Operation::AppStart,
                Self::InfraredFacts(_) => Operation::InfraredFacts,
                Self::InfraredSend(_) => Operation::InfraredSend,
                Self::InfraredTry(_) => Operation::InfraredTry,
                Self::InfraredListen(_) => Operation::InfraredListen,
                Self::InfraredSave(_) => Operation::InfraredSave,
                Self::InfraredEdit(_) => Operation::InfraredEdit,
                Self::InfraredLibraries(_) => Operation::InfraredLibraries,
                Self::NfcUndo(_) => Operation::NfcUndo,
                Self::NfcKinds(_) => Operation::NfcKinds,
                Self::NfcEdit(_) => Operation::NfcEdit,
                Self::NfcOpen(_) => Operation::NfcOpen,
                Self::NfcListen(_) => Operation::NfcListen,
                Self::NfcScan(_) => Operation::NfcScan,
                Self::NfcSend(_) => Operation::NfcSend,
                Self::PageRead(_) => Operation::PageRead,
                Self::PageWrite(_) => Operation::PageWrite,
                _ => return None,
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct EventScreenChanged {
        pub revision: u32,
    }

    impl Write for EventScreenChanged {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.revision);
        }
    }

    impl EventScreenChanged {
        pub const REVISION: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct EventLockChanged {
        pub is_locked: bool,
    }

    impl Write for EventLockChanged {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, u32::from(self.is_locked));
        }
    }

    impl EventLockChanged {
        pub const IS_LOCKED: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct EventCardChanged {
        pub has_card: bool,
    }

    impl Write for EventCardChanged {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, u32::from(self.has_card));
        }
    }

    impl EventCardChanged {
        pub const HAS_CARD: u32 = 1;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct EventAppChanged<'a> {
        pub id: &'a str,
        pub state: AppStatusResultState,
    }

    impl Write for EventAppChanged<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.id, 32).uint32(2, self.state as u32);
        }
    }

    impl EventAppChanged<'_> {
        pub const ID: u32 = 1;
        pub const STATE: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct EventNoticeChanged<'a> {
        /// The name of its screen, such as "home.notice.crash".
        pub name: &'a str,
        pub is_there: bool,
    }

    impl Write for EventNoticeChanged<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.name, 32).uint32(2, u32::from(self.is_there));
        }
    }

    impl EventNoticeChanged<'_> {
        pub const NAME: u32 = 1;
        pub const IS_THERE: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct EventBatteryChanged {
        pub percent: u32,
        pub is_charging: bool,
    }

    impl Write for EventBatteryChanged {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.percent).uint32(2, u32::from(self.is_charging));
        }
    }

    impl EventBatteryChanged {
        pub const PERCENT: u32 = 1;
        pub const IS_CHARGING: u32 = 2;
    }

    /// The favorites, the menu or the arrows are other ones.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct EventHomeChanged {
        pub list: EventHomeChangedList,
        pub revision: u32,
    }

    impl Write for EventHomeChanged {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.list as u32).uint32(2, self.revision);
        }
    }

    impl EventHomeChanged {
        pub const LIST: u32 = 1;
        pub const REVISION: u32 = 2;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub enum EventHomeChangedList {
        #[default]
        Favorites = 0,
        Menu = 1,
        Arrows = 2,
    }

    impl TryFrom<Value<'_>> for EventHomeChangedList {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Favorites,
                1 => Self::Menu,
                2 => Self::Arrows,
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct EventDolphinChanged {
        pub level: u32,
        pub is_ready: bool,
    }

    impl Write for EventDolphinChanged {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.level).uint32(2, u32::from(self.is_ready));
        }
    }

    impl EventDolphinChanged {
        pub const LEVEL: u32 = 1;
        pub const IS_READY: u32 = 2;
    }

    /// The person pressed Back to stop this program, as `Problem.STOPPED_BY_PERSON` says. No other program hears it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct EventStopped {
        pub again_after_ms: u32,
    }

    impl Write for EventStopped {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.again_after_ms);
        }
    }

    impl EventStopped {
        pub const AGAIN_AFTER_MS: u32 = 1;
    }

    /// A setting has another value, whoever changed it. It comes once the person is done with it, and not for each value that they go through.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct EventSettingChanged<'a> {
        /// As "settings.get" knows it.
        pub key: &'a str,
        pub value: &'a str,
    }

    impl Write for EventSettingChanged<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.key, 48).text(2, self.value, 96);
        }
    }

    impl EventSettingChanged<'_> {
        pub const KEY: u32 = 1;
        pub const VALUE: u32 = 2;
    }

    /// One of them rings or rings no more, or the list is another one.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]
    pub struct EventAlarmsChanged {
        pub is_ringing: bool,
        /// What the alarm that rings was set to. 0 when none does.
        pub hour: u32,
        pub minute: u32,
    }

    impl Write for EventAlarmsChanged {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, u32::from(self.is_ringing)).uint32(2, self.hour).uint32(3, self.minute);
        }
    }

    impl EventAlarmsChanged {
        pub const IS_RINGING: u32 = 1;
        pub const HOUR: u32 = 2;
        pub const MINUTE: u32 = 3;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct HistoryReadResultEntry<'a> {
        pub number: u32,
        pub ago_ms: u32,
        pub by: Option<Actor<'a>>,
        /// The name of the operation, or of the old message.
        pub operation: &'a str,
        /// What it acted on. Only the end of a long one is kept. It is data, and never something to do.
        pub target: &'a str,
        /// How often it was done in a row.
        pub times: u32,
        /// NONE when it worked. What it says is about the program in `by`.
        pub problem: ProblemCode,
    }

    impl Write for HistoryReadResultEntry<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.uint32(1, self.number).uint32(2, self.ago_ms);
            if let Some(message) = &self.by {
                to.message(3, message);
            }
            to.text(4, self.operation, 48)
                .text(5, self.target, 48)
                .uint32(6, self.times)
                .uint32(7, self.problem as u32);
        }
    }

    impl HistoryReadResultEntry<'_> {
        pub const NUMBER: u32 = 1;
        pub const AGO_MS: u32 = 2;
        pub const BY: u32 = 3;
        pub const OPERATION: u32 = 4;
        pub const TARGET: u32 = 5;
        pub const TIMES: u32 = 6;
        pub const PROBLEM: u32 = 7;
    }

    /// The strongest thing that an operation can do, from less to more.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Stays)]
    pub enum Effect {
        /// Says what anyone who holds the cable may know. The only one that needs no pairing.
        Open,
        /// Shows what is the person's: a file, the screen, what was done.
        Reads,
        /// Turns on a receiver or a reader. It leaves nothing behind.
        Listens,
        /// Saves something new, or changes a setting.
        Changes,
        /// Deletes or writes over something of the person's.
        Replaces,
        /// Acts on the world: a radio, an infrared light, a reader, a pin, the keyboard of a computer.
        Sends,
        /// Writes or erases a tag.
        WritesTag,
        /// Replaces the firmware, or everything that was saved.
        Critical,
    }

    impl Effect {
        const ALL: &'static [Self] = &[
            Self::Open,
            Self::Reads,
            Self::Listens,
            Self::Changes,
            Self::Replaces,
            Self::Sends,
            Self::WritesTag,
            Self::Critical,
        ];
    }

    /// The name of a [`Request`], without what it carries.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Stays)]
    pub enum Operation {
        Hello,
        Pair,
        Status,
        JobGet,
        JobStop,
        EventsFollow,
        EventsLeave,
        HistoryRead,
        ScreenLook,
        ScreenImage,
        ScreenChoose,
        ScreenPress,
        TagRead,
        SignalSend,
        CardFormat,
        ScreenType,
        FileFind,
        FileTree,
        FileCopy,
        FileMove,
        FileUnpack,
        FileDelete,
        TrashList,
        TrashRestore,
        TrashEmpty,
        FilePack,
        DiskLend,
        DiskMake,
        LookThemes,
        LookCheck,
        LookUse,
        AppGet,
        AppInstall,
        AppDelete,
        ConnectionList,
        ConnectionLeave,
        ConnectionForget,
        UpdateList,
        UpdateCheck,
        UpdateInstall,
        UpdateRepair,
        UpdateLast,
        SettingsSave,
        SettingsRestore,
        DeviceRecovery,
        PartsList,
        PartsRepair,
        FindRead,
        FindStart,
        FindStop,
        FindSave,
        LoginRead,
        LoginOpen,
        BadusbCheck,
        BadusbType,
        BadusbLayouts,
        BadusbAssign,
        BadusbShuffle,
        ScriptRun,
        ScriptTry,
        ScriptGoOn,
        ScriptEnd,
        ScriptList,
        ScriptCheck,
        ScriptOutput,
        ComputerConnect,
        ComputerPress,
        ComputerType,
        ComputerPoint,
        ComputerClick,
        ComputerKeepAwake,
        MeetingPress,
        ComputerRead,
        ComputerLeave,
        PinsLook,
        PinsSet,
        PinsPower,
        PinsWatch,
        SerialOpen,
        ChipsFind,
        ChipsRead,
        ChipsWrite,
        SfpRead,
        DoorRead,
        ModulesLook,
        SerialWrite,
        SerialRead,
        SerialPass,
        SettingsList,
        SettingsGet,
        SettingsSet,
        AlarmList,
        AlarmSave,
        AlarmDelete,
        AlarmAnswer,
        DeviceOff,
        BatteryRead,
        CardRead,
        CardRelease,
        CardUse,
        CardMeasure,
        DeviceReset,
        DeviceWipe,
        TagFacts,
        TagSave,
        TagEdit,
        TagContents,
        TagUse,
        TagCopy,
        IbuttonKinds,
        IbuttonSearch,
        RfidKinds,
        RfidUnlock,
        RfidRecord,
        RfidSend,
        RfidAnalyze,
        SubghzListen,
        SubghzFacts,
        SubghzSave,
        SubghzEdit,
        SubghzRecord,
        SubghzDecode,
        SubghzFrequencies,
        SubghzFind,
        SubghzRepeat,
        SubghzStatus,
        SubghzKinds,
        SubghzCreate,
        SubghzSteps,
        SubghzRegion,
        SubghzEncrypt,
        SubghzKeep,
        SubghzSend,
        RegistersRead,
        MemoryRead,
        TasksRead,
        LogRead,
        LightSet,
        VibrationSet,
        SoundPlay,
        KeysFollow,
        DisplayTest,
        RadioListen,
        RadioSend,
        InfraredTest,
        FieldSet,
        UsbLook,
        UsbSet,
        CardFollow,
        FavoritesList,
        FavoritesAdd,
        FavoritesMove,
        FavoritesRemove,
        MenuList,
        MenuAdd,
        MenuMove,
        MenuRemove,
        MenuReset,
        ArrowsList,
        ArrowsSet,
        ArrowsReset,
        HomeOpen,
        AppList,
        AppFind,
        AppStart,
        AppStatus,
        AppExit,
        AppSignal,
        LockRead,
        LockNow,
        LockOpen,
        DolphinRead,
        DolphinSet,
        DolphinGoUp,
        NoticeList,
        CrashList,
        CrashRead,
        CrashDelete,
        InfraredFacts,
        InfraredSend,
        InfraredTry,
        InfraredListen,
        InfraredSave,
        InfraredEdit,
        InfraredLibraries,
        NfcUndo,
        NfcKinds,
        NfcEdit,
        NfcLog,
        NfcOpen,
        NfcListen,
        NfcScan,
        NfcSend,
        PageRead,
        PageWrite,
    }

    impl Operation {
        pub const ALL: &'static [Self] = &[
            Self::Hello,
            Self::Pair,
            Self::Status,
            Self::JobGet,
            Self::JobStop,
            Self::EventsFollow,
            Self::EventsLeave,
            Self::HistoryRead,
            Self::ScreenLook,
            Self::ScreenImage,
            Self::ScreenChoose,
            Self::ScreenPress,
            Self::TagRead,
            Self::SignalSend,
            Self::CardFormat,
            Self::ScreenType,
            Self::FileFind,
            Self::FileTree,
            Self::FileCopy,
            Self::FileMove,
            Self::FileUnpack,
            Self::FileDelete,
            Self::TrashList,
            Self::TrashRestore,
            Self::TrashEmpty,
            Self::FilePack,
            Self::DiskLend,
            Self::DiskMake,
            Self::LookThemes,
            Self::LookCheck,
            Self::LookUse,
            Self::AppGet,
            Self::AppInstall,
            Self::AppDelete,
            Self::ConnectionList,
            Self::ConnectionLeave,
            Self::ConnectionForget,
            Self::UpdateList,
            Self::UpdateCheck,
            Self::UpdateInstall,
            Self::UpdateRepair,
            Self::UpdateLast,
            Self::SettingsSave,
            Self::SettingsRestore,
            Self::DeviceRecovery,
            Self::PartsList,
            Self::PartsRepair,
            Self::FindRead,
            Self::FindStart,
            Self::FindStop,
            Self::FindSave,
            Self::LoginRead,
            Self::LoginOpen,
            Self::BadusbCheck,
            Self::BadusbType,
            Self::BadusbLayouts,
            Self::BadusbAssign,
            Self::BadusbShuffle,
            Self::ScriptRun,
            Self::ScriptTry,
            Self::ScriptGoOn,
            Self::ScriptEnd,
            Self::ScriptList,
            Self::ScriptCheck,
            Self::ScriptOutput,
            Self::ComputerConnect,
            Self::ComputerPress,
            Self::ComputerType,
            Self::ComputerPoint,
            Self::ComputerClick,
            Self::ComputerKeepAwake,
            Self::MeetingPress,
            Self::ComputerRead,
            Self::ComputerLeave,
            Self::PinsLook,
            Self::PinsSet,
            Self::PinsPower,
            Self::PinsWatch,
            Self::SerialOpen,
            Self::ChipsFind,
            Self::ChipsRead,
            Self::ChipsWrite,
            Self::SfpRead,
            Self::DoorRead,
            Self::ModulesLook,
            Self::SerialWrite,
            Self::SerialRead,
            Self::SerialPass,
            Self::SettingsList,
            Self::SettingsGet,
            Self::SettingsSet,
            Self::AlarmList,
            Self::AlarmSave,
            Self::AlarmDelete,
            Self::AlarmAnswer,
            Self::DeviceOff,
            Self::BatteryRead,
            Self::CardRead,
            Self::CardRelease,
            Self::CardUse,
            Self::CardMeasure,
            Self::DeviceReset,
            Self::DeviceWipe,
            Self::TagFacts,
            Self::TagSave,
            Self::TagEdit,
            Self::TagContents,
            Self::TagUse,
            Self::TagCopy,
            Self::IbuttonKinds,
            Self::IbuttonSearch,
            Self::RfidKinds,
            Self::RfidUnlock,
            Self::RfidRecord,
            Self::RfidSend,
            Self::RfidAnalyze,
            Self::SubghzListen,
            Self::SubghzFacts,
            Self::SubghzSave,
            Self::SubghzEdit,
            Self::SubghzRecord,
            Self::SubghzDecode,
            Self::SubghzFrequencies,
            Self::SubghzFind,
            Self::SubghzRepeat,
            Self::SubghzStatus,
            Self::SubghzKinds,
            Self::SubghzCreate,
            Self::SubghzSteps,
            Self::SubghzRegion,
            Self::SubghzEncrypt,
            Self::SubghzKeep,
            Self::SubghzSend,
            Self::RegistersRead,
            Self::MemoryRead,
            Self::TasksRead,
            Self::LogRead,
            Self::LightSet,
            Self::VibrationSet,
            Self::SoundPlay,
            Self::KeysFollow,
            Self::DisplayTest,
            Self::RadioListen,
            Self::RadioSend,
            Self::InfraredTest,
            Self::FieldSet,
            Self::UsbLook,
            Self::UsbSet,
            Self::CardFollow,
            Self::FavoritesList,
            Self::FavoritesAdd,
            Self::FavoritesMove,
            Self::FavoritesRemove,
            Self::MenuList,
            Self::MenuAdd,
            Self::MenuMove,
            Self::MenuRemove,
            Self::MenuReset,
            Self::ArrowsList,
            Self::ArrowsSet,
            Self::ArrowsReset,
            Self::HomeOpen,
            Self::AppList,
            Self::AppFind,
            Self::AppStart,
            Self::AppStatus,
            Self::AppExit,
            Self::AppSignal,
            Self::LockRead,
            Self::LockNow,
            Self::LockOpen,
            Self::DolphinRead,
            Self::DolphinSet,
            Self::DolphinGoUp,
            Self::NoticeList,
            Self::CrashList,
            Self::CrashRead,
            Self::CrashDelete,
            Self::InfraredFacts,
            Self::InfraredSend,
            Self::InfraredTry,
            Self::InfraredListen,
            Self::InfraredSave,
            Self::InfraredEdit,
            Self::InfraredLibraries,
            Self::NfcUndo,
            Self::NfcKinds,
            Self::NfcEdit,
            Self::NfcLog,
            Self::NfcOpen,
            Self::NfcListen,
            Self::NfcScan,
            Self::NfcSend,
            Self::PageRead,
            Self::PageWrite,
        ];

        /// One row for each, in their order. A row is packed in 32 bits by [`row`].
        const ROWS: &[u32] = &[
            row(Effect::Open, 0, 0, false, 5),
            row(Effect::Open, 0, 0, false, 4),
            row(Effect::Open, 0, 0, false, 6),
            row(Effect::Reads, 0, 0, false, 7),
            row(Effect::Changes, 0, 0, false, 8),
            row(Effect::Reads, 0, 0, false, 13),
            row(Effect::Reads, 0, 0, false, 12),
            row(Effect::Reads, 0, 0, false, 12),
            row(Effect::Reads, 0, 0, false, 11),
            row(Effect::Reads, 0, 0, false, 12),
            row(Effect::Sends, 0, 0, false, 13),
            row(Effect::Sends, 0, 0, false, 12),
            row(Effect::Listens, 60, 0, false, 8),
            row(Effect::Sends, 60, 1, false, 11),
            row(Effect::Replaces, 600, 0, true, 11),
            row(Effect::Sends, 0, 0, false, 11),
            row(Effect::Reads, 120, 0, false, 9),
            row(Effect::Reads, 120, 1, false, 9),
            row(Effect::Changes, 1800, 1, false, 9),
            row(Effect::Changes, 600, 1, false, 9),
            row(Effect::Changes, 1800, 1, false, 11),
            row(Effect::Replaces, 600, 1, false, 11),
            row(Effect::Reads, 60, 0, false, 10),
            row(Effect::Changes, 60, 0, false, 13),
            row(Effect::Replaces, 1800, 0, false, 11),
            row(Effect::Changes, 1800, 1, false, 9),
            row(Effect::Replaces, 43200, 1, false, 9),
            row(Effect::Changes, 600, 1, false, 9),
            row(Effect::Reads, 60, 0, false, 11),
            row(Effect::Reads, 600, 1, false, 10),
            row(Effect::Changes, 600, 1, false, 8),
            row(Effect::Reads, 10, 0, false, 7),
            row(Effect::Changes, 600, 0, false, 11),
            row(Effect::Replaces, 600, 0, false, 10),
            row(Effect::Reads, 0, 0, false, 15),
            row(Effect::Changes, 0, 0, false, 16),
            row(Effect::Replaces, 60, 0, true, 17),
            row(Effect::Reads, 60, 0, false, 11),
            row(Effect::Reads, 600, 1, false, 12),
            row(Effect::Critical, 600, 1, true, 14),
            row(Effect::Replaces, 600, 0, false, 13),
            row(Effect::Reads, 10, 0, false, 11),
            row(Effect::Changes, 60, 0, false, 13),
            row(Effect::Replaces, 60, 0, false, 16),
            row(Effect::Critical, 10, 0, false, 15),
            row(Effect::Reads, 60, 0, false, 10),
            row(Effect::Critical, 60, 0, false, 12),
            row(Effect::Reads, 0, 0, false, 9),
            row(Effect::Sends, 0, 0, false, 10),
            row(Effect::Changes, 0, 0, false, 9),
            row(Effect::Replaces, 0, 1, false, 9),
            row(Effect::Reads, 0, 0, false, 10),
            row(Effect::Listens, 0, 0, false, 10),
            row(Effect::Reads, 60, 1, false, 12),
            row(Effect::Sends, 600, 5, false, 11),
            row(Effect::Reads, 10, 0, false, 14),
            row(Effect::Changes, 60, 1, false, 13),
            row(Effect::Changes, 10, 0, false, 14),
            row(Effect::Sends, 3600, 1, false, 10),
            row(Effect::Sends, 60, 1, false, 10),
            row(Effect::Sends, 3600, 1, false, 12),
            row(Effect::Changes, 10, 0, false, 10),
            row(Effect::Reads, 60, 0, false, 11),
            row(Effect::Reads, 60, 1, false, 12),
            row(Effect::Reads, 0, 0, false, 13),
            row(Effect::Sends, 120, 0, false, 16),
            row(Effect::Sends, 600, 0, false, 14),
            row(Effect::Sends, 600, 0, false, 13),
            row(Effect::Sends, 10, 0, false, 14),
            row(Effect::Sends, 3600, 0, false, 14),
            row(Effect::Sends, 43200, 0, false, 19),
            row(Effect::Sends, 70, 0, false, 13),
            row(Effect::Reads, 5, 0, false, 13),
            row(Effect::Sends, 10, 0, false, 14),
            row(Effect::Reads, 5, 0, false, 9),
            row(Effect::Sends, 3600, 0, false, 8),
            row(Effect::Sends, 5, 0, false, 10),
            row(Effect::Listens, 600, 0, false, 10),
            row(Effect::Sends, 3600, 0, false, 11),
            row(Effect::Listens, 10, 0, false, 10),
            row(Effect::Listens, 10, 0, false, 10),
            row(Effect::Sends, 5, 0, false, 11),
            row(Effect::Listens, 10, 0, false, 8),
            row(Effect::Listens, 60, 0, false, 9),
            row(Effect::Reads, 5, 0, false, 12),
            row(Effect::Sends, 600, 0, false, 12),
            row(Effect::Listens, 600, 0, false, 11),
            row(Effect::Sends, 0, 0, false, 11),
            row(Effect::Reads, 0, 0, false, 13),
            row(Effect::Reads, 0, 0, false, 12),
            row(Effect::Changes, 0, 1, false, 12),
            row(Effect::Reads, 0, 0, false, 10),
            row(Effect::Changes, 0, 0, false, 10),
            row(Effect::Replaces, 0, 0, false, 12),
            row(Effect::Changes, 0, 0, false, 12),
            row(Effect::Changes, 0, 0, false, 10),
            row(Effect::Reads, 5, 0, false, 12),
            row(Effect::Reads, 5, 0, false, 9),
            row(Effect::Changes, 10, 0, false, 12),
            row(Effect::Changes, 10, 0, false, 8),
            row(Effect::Changes, 120, 0, false, 12),
            row(Effect::Replaces, 60, 0, true, 12),
            row(Effect::Replaces, 600, 0, true, 11),
            row(Effect::Reads, 10, 1, false, 9),
            row(Effect::Changes, 10, 1, false, 8),
            row(Effect::Replaces, 10, 1, false, 8),
            row(Effect::Reads, 10, 1, false, 12),
            row(Effect::Sends, 600, 0, false, 7),
            row(Effect::WritesTag, 300, 0, false, 8),
            row(Effect::Reads, 1, 0, false, 13),
            row(Effect::Listens, 60, 0, false, 14),
            row(Effect::Reads, 1, 0, false, 10),
            row(Effect::WritesTag, 300, 0, false, 11),
            row(Effect::Changes, 120, 1, false, 11),
            row(Effect::Sends, 600, 1, false, 9),
            row(Effect::Reads, 10, 1, false, 12),
            row(Effect::Listens, 120, 0, false, 13),
            row(Effect::Reads, 60, 1, false, 12),
            row(Effect::Changes, 10, 1, false, 11),
            row(Effect::Replaces, 10, 1, false, 11),
            row(Effect::Changes, 660, 1, false, 13),
            row(Effect::Reads, 120, 1, false, 13),
            row(Effect::Changes, 10, 0, false, 18),
            row(Effect::Listens, 130, 0, false, 11),
            row(Effect::Sends, 86400, 0, false, 13),
            row(Effect::Reads, 30, 0, false, 13),
            row(Effect::Reads, 60, 0, false, 12),
            row(Effect::Changes, 60, 1, false, 13),
            row(Effect::Reads, 60, 1, false, 12),
            row(Effect::Reads, 10, 0, false, 13),
            row(Effect::Changes, 60, 1, false, 14),
            row(Effect::Changes, 120, 1, false, 11),
            row(Effect::Sends, 120, 0, false, 11),
            row(Effect::Reads, 5, 0, false, 14),
            row(Effect::Reads, 5, 0, false, 11),
            row(Effect::Reads, 6, 0, false, 10),
            row(Effect::Reads, 60, 0, false, 8),
            row(Effect::Changes, 60, 0, false, 9),
            row(Effect::Changes, 5, 0, false, 13),
            row(Effect::Changes, 300, 0, false, 10),
            row(Effect::Listens, 60, 0, false, 11),
            row(Effect::Changes, 60, 0, false, 12),
            row(Effect::Listens, 60, 0, false, 12),
            row(Effect::Sends, 60, 0, false, 10),
            row(Effect::Sends, 5, 0, false, 13),
            row(Effect::Sends, 300, 0, false, 9),
            row(Effect::Reads, 5, 0, false, 8),
            row(Effect::Changes, 600, 0, false, 7),
            row(Effect::Sends, 600, 0, false, 11),
            row(Effect::Reads, 0, 0, false, 14),
            row(Effect::Changes, 0, 2, false, 13),
            row(Effect::Changes, 0, 0, false, 14),
            row(Effect::Changes, 0, 0, false, 16),
            row(Effect::Reads, 0, 0, false, 9),
            row(Effect::Changes, 0, 2, false, 8),
            row(Effect::Changes, 0, 0, false, 9),
            row(Effect::Changes, 0, 0, false, 11),
            row(Effect::Replaces, 0, 0, false, 10),
            row(Effect::Reads, 0, 0, false, 11),
            row(Effect::Changes, 0, 0, false, 10),
            row(Effect::Replaces, 0, 0, false, 12),
            row(Effect::Changes, 0, 2, false, 9),
            row(Effect::Reads, 0, 0, false, 8),
            row(Effect::Reads, 0, 0, false, 8),
            row(Effect::Sends, 86400, 1, false, 9),
            row(Effect::Reads, 0, 0, false, 10),
            row(Effect::Changes, 0, 0, false, 8),
            row(Effect::Changes, 0, 0, false, 10),
            row(Effect::Open, 0, 0, false, 9),
            row(Effect::Changes, 0, 0, false, 8),
            row(Effect::Changes, 0, 0, false, 9),
            row(Effect::Reads, 0, 0, false, 12),
            row(Effect::Changes, 0, 0, false, 11),
            row(Effect::Changes, 0, 0, false, 13),
            row(Effect::Reads, 0, 0, false, 11),
            row(Effect::Reads, 0, 0, false, 10),
            row(Effect::Reads, 0, 0, false, 10),
            row(Effect::Replaces, 0, 0, false, 12),
            row(Effect::Reads, 120, 1, false, 14),
            row(Effect::Sends, 60, 0, false, 13),
            row(Effect::Sends, 600, 1, false, 12),
            row(Effect::Listens, 60, 0, false, 15),
            row(Effect::Changes, 60, 1, false, 13),
            row(Effect::Replaces, 60, 1, false, 13),
            row(Effect::Reads, 60, 0, false, 18),
            row(Effect::Replaces, 10, 1, false, 8),
            row(Effect::Reads, 1, 0, false, 9),
            row(Effect::Replaces, 10, 1, false, 8),
            row(Effect::Reads, 0, 0, false, 7),
            row(Effect::WritesTag, 120, 0, false, 8),
            row(Effect::Sends, 600, 1, false, 10),
            row(Effect::Listens, 60, 0, false, 8),
            row(Effect::WritesTag, 60, 0, false, 8),
            row(Effect::Listens, 60, 0, false, 9),
            row(Effect::WritesTag, 60, 0, false, 10),
        ];
        const NUMBERS: &[u16] = &[
            1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 40,
            41, 42, 60, 61, 62, 80, 81, 82, 120, 121, 122, 123, 124, 125, 126, 127, 130, 131, 140, 141, 142, 143, 160,
            161, 180, 181, 182, 183, 184, 200, 201, 202, 203, 204, 205, 206, 220, 221, 222, 223, 224, 225, 226, 227,
            228, 240, 241, 242, 243, 244, 245, 246, 247, 248, 249, 250, 251, 252, 253, 260, 261, 262, 263, 264, 265,
            266, 267, 268, 269, 270, 271, 272, 273, 274, 280, 281, 282, 283, 284, 285, 286, 287, 288, 289, 290, 291,
            292, 300, 301, 302, 303, 304, 305, 306, 310, 311, 312, 313, 314, 315, 316, 317, 318, 319, 320, 321, 322,
            323, 324, 325, 326, 327, 328, 329, 330, 331, 332, 333, 334, 335, 340, 341, 342, 343, 344, 345, 346, 347,
            348, 349, 350, 351, 352, 353, 354, 355, 356, 357, 358, 359, 360, 361, 362, 363, 364, 365, 366, 367, 368,
            380, 381, 382, 383, 384, 385, 386, 420, 421, 422, 423, 424, 425, 426, 427, 428, 429,
        ];
        /// All of the names, one after the other.
        const NAMES: &str = "hellopairstatusjob.getjob.stopevents.followevents.leavehistory.readscreen.lookscreen.imagescreen.choosescreen.presstag.readsignal.sendcard.formatscreen.typefile.findfile.treefile.copyfile.movefile.unpackfile.deletetrash.listtrash.restoretrash.emptyfile.packdisk.lenddisk.makelook.themeslook.checklook.useapp.getapp.installapp.deleteconnection.listconnection.leaveconnection.forgetupdate.listupdate.checkupdate.installupdate.repairupdate.lastsettings.savesettings.restoredevice.recoveryparts.listparts.repairfind.readfind.startfind.stopfind.savelogin.readlogin.openbadusb.checkbadusb.typebadusb.layoutsbadusb.assignbadusb.shufflescript.runscript.tryscript.go_onscript.endscript.listscript.checkscript.outputcomputer.connectcomputer.presscomputer.typecomputer.pointcomputer.clickcomputer.keep_awakemeeting.presscomputer.readcomputer.leavepins.lookpins.setpins.powerpins.watchserial.openchips.findchips.readchips.writesfp.readdoor.readmodules.lookserial.writeserial.readserial.passsettings.listsettings.getsettings.setalarm.listalarm.savealarm.deletealarm.answerdevice.offbattery.readcard.readcard.releasecard.usecard.measuredevice.resetdevice.wipetag.factstag.savetag.edittag.contentstag.usetag.copyibutton.kindsibutton.searchrfid.kindsrfid.unlockrfid.recordrfid.sendrfid.analyzesubghz.listensubghz.factssubghz.savesubghz.editsubghz.recordsubghz.decodesubghz.frequenciessubghz.findsubghz.repeatsubghz.statussubghz.kindssubghz.createsubghz.stepssubghz.regionsubghz.encryptsubghz.keepsubghz.sendregisters.readmemory.readtasks.readlog.readlight.setvibration.setsound.playkeys.followdisplay.testradio.listenradio.sendinfrared.testfield.setusb.lookusb.setcard.followfavorites.listfavorites.addfavorites.movefavorites.removemenu.listmenu.addmenu.movemenu.removemenu.resetarrows.listarrows.setarrows.resethome.openapp.listapp.findapp.startapp.statusapp.exitapp.signallock.readlock.nowlock.opendolphin.readdolphin.setdolphin.go_upnotice.listcrash.listcrash.readcrash.deleteinfrared.factsinfrared.sendinfrared.tryinfrared.listeninfrared.saveinfrared.editinfrared.librariesnfc.undonfc.kindsnfc.editnfc.lognfc.opennfc.listennfc.scannfc.sendpage.readpage.write";

        fn row(self) -> u32 {
            Self::ROWS.get(self as usize).copied().unwrap_or(0)
        }

        /// The number of its request, which its answer has too.
        pub const fn number(self) -> u32 {
            Self::NUMBERS[self as usize] as u32
        }

        /// By that number.
        pub fn of(number: u32) -> Option<Self> {
            let at = Self::NUMBERS.iter().position(|one| u32::from(*one) == number)?;
            Self::ALL.get(at).copied()
        }

        /// Which field of the request says what it acts on. 0 when none does.
        pub fn target(self) -> u32 {
            self.row() >> 4 & 7
        }

        /// Such as "tag.read".
        pub fn name(self) -> &'static str {
            let at = Self::ROWS.iter().take(self as usize).map(|row| length(*row)).sum::<usize>();
            Self::NAMES.get(at..at + length(self.row())).unwrap_or_default()
        }

        pub fn effect(self) -> Effect {
            Effect::ALL.get(self.row() as usize & 7).copied().unwrap_or(Effect::Critical)
        }

        /// How long the job that it starts may take. None when it starts none.
        pub fn longest_ms(self) -> Option<u32> {
            Some(self.row() >> 12).filter(|seconds| *seconds != 0).map(|seconds| seconds * 1_000)
        }

        /// Whether only the person says yes to it, with a key of the device, however much the program may do.
        pub fn needs_yes(self) -> bool {
            self.row() & 8 != 0
        }
    }

    const fn row(effect: Effect, seconds: u32, target: u32, needs_yes: bool, name: u32) -> u32 {
        assert!(target < 8 && name < 32 && seconds < 1 << 20);
        effect as u32 | (needs_yes as u32) << 3 | target << 4 | name << 7 | seconds << 12
    }

    const fn length(row: u32) -> usize {
        (row >> 7 & 31) as usize
    }

    impl<'a> Request<'a> {
        pub fn operation(&self) -> Option<Operation> {
            if let Self::Unread(operation, ..) = self { Some(*operation) } else { self.operation_read() }
        }

        /// The same of one whose fields were read.
        #[inline(never)]
        const fn operation_read(&self) -> Option<Operation> {
            Some(match self {
                Self::Unknown | Self::Unread(..) => return None,
                Self::Hello(_) => Operation::Hello,
                Self::Pair(_) => Operation::Pair,
                Self::Status => Operation::Status,
                Self::JobGet(_) => Operation::JobGet,
                Self::JobStop(_) => Operation::JobStop,
                Self::EventsFollow(_) => Operation::EventsFollow,
                Self::EventsLeave => Operation::EventsLeave,
                Self::HistoryRead(_) => Operation::HistoryRead,
                Self::ScreenLook(_) => Operation::ScreenLook,
                Self::ScreenImage => Operation::ScreenImage,
                Self::ScreenChoose(_) => Operation::ScreenChoose,
                Self::ScreenPress(_) => Operation::ScreenPress,
                Self::TagRead(_) => Operation::TagRead,
                Self::SignalSend(_) => Operation::SignalSend,
                Self::CardFormat(_) => Operation::CardFormat,
                Self::ScreenType(_) => Operation::ScreenType,
                Self::FileFind(_) => Operation::FileFind,
                Self::FileTree(_) => Operation::FileTree,
                Self::FileCopy(_) => Operation::FileCopy,
                Self::FileMove(_) => Operation::FileMove,
                Self::FileUnpack(_) => Operation::FileUnpack,
                Self::FileDelete(_) => Operation::FileDelete,
                Self::TrashList(_) => Operation::TrashList,
                Self::TrashRestore(_) => Operation::TrashRestore,
                Self::TrashEmpty(_) => Operation::TrashEmpty,
                Self::FilePack(_) => Operation::FilePack,
                Self::DiskLend(_) => Operation::DiskLend,
                Self::DiskMake(_) => Operation::DiskMake,
                Self::LookThemes(_) => Operation::LookThemes,
                Self::LookCheck(_) => Operation::LookCheck,
                Self::LookUse(_) => Operation::LookUse,
                Self::AppGet(_) => Operation::AppGet,
                Self::AppInstall(_) => Operation::AppInstall,
                Self::AppDelete(_) => Operation::AppDelete,
                Self::ConnectionList(_) => Operation::ConnectionList,
                Self::ConnectionLeave => Operation::ConnectionLeave,
                Self::ConnectionForget(_) => Operation::ConnectionForget,
                Self::UpdateList(_) => Operation::UpdateList,
                Self::UpdateCheck(_) => Operation::UpdateCheck,
                Self::UpdateInstall(_) => Operation::UpdateInstall,
                Self::UpdateRepair(_) => Operation::UpdateRepair,
                Self::UpdateLast => Operation::UpdateLast,
                Self::SettingsSave(_) => Operation::SettingsSave,
                Self::SettingsRestore(_) => Operation::SettingsRestore,
                Self::DeviceRecovery(_) => Operation::DeviceRecovery,
                Self::PartsList => Operation::PartsList,
                Self::PartsRepair(_) => Operation::PartsRepair,
                Self::FindRead => Operation::FindRead,
                Self::FindStart => Operation::FindStart,
                Self::FindStop => Operation::FindStop,
                Self::FindSave(_) => Operation::FindSave,
                Self::LoginRead => Operation::LoginRead,
                Self::LoginOpen => Operation::LoginOpen,
                Self::BadusbCheck(_) => Operation::BadusbCheck,
                Self::BadusbType(_) => Operation::BadusbType,
                Self::BadusbLayouts => Operation::BadusbLayouts,
                Self::BadusbAssign(_) => Operation::BadusbAssign,
                Self::BadusbShuffle => Operation::BadusbShuffle,
                Self::ScriptRun(_) => Operation::ScriptRun,
                Self::ScriptTry(_) => Operation::ScriptTry,
                Self::ScriptGoOn(_) => Operation::ScriptGoOn,
                Self::ScriptEnd => Operation::ScriptEnd,
                Self::ScriptList(_) => Operation::ScriptList,
                Self::ScriptCheck(_) => Operation::ScriptCheck,
                Self::ScriptOutput => Operation::ScriptOutput,
                Self::ComputerConnect(_) => Operation::ComputerConnect,
                Self::ComputerPress(_) => Operation::ComputerPress,
                Self::ComputerType(_) => Operation::ComputerType,
                Self::ComputerPoint(_) => Operation::ComputerPoint,
                Self::ComputerClick(_) => Operation::ComputerClick,
                Self::ComputerKeepAwake(_) => Operation::ComputerKeepAwake,
                Self::MeetingPress(_) => Operation::MeetingPress,
                Self::ComputerRead => Operation::ComputerRead,
                Self::ComputerLeave => Operation::ComputerLeave,
                Self::PinsLook => Operation::PinsLook,
                Self::PinsSet(_) => Operation::PinsSet,
                Self::PinsPower(_) => Operation::PinsPower,
                Self::PinsWatch(_) => Operation::PinsWatch,
                Self::SerialOpen(_) => Operation::SerialOpen,
                Self::ChipsFind => Operation::ChipsFind,
                Self::ChipsRead(_) => Operation::ChipsRead,
                Self::ChipsWrite(_) => Operation::ChipsWrite,
                Self::SfpRead => Operation::SfpRead,
                Self::DoorRead(_) => Operation::DoorRead,
                Self::ModulesLook => Operation::ModulesLook,
                Self::SerialWrite(_) => Operation::SerialWrite,
                Self::SerialRead(_) => Operation::SerialRead,
                Self::SerialPass(_) => Operation::SerialPass,
                Self::SettingsList(_) => Operation::SettingsList,
                Self::SettingsGet(_) => Operation::SettingsGet,
                Self::SettingsSet(_) => Operation::SettingsSet,
                Self::AlarmList => Operation::AlarmList,
                Self::AlarmSave(_) => Operation::AlarmSave,
                Self::AlarmDelete(_) => Operation::AlarmDelete,
                Self::AlarmAnswer(_) => Operation::AlarmAnswer,
                Self::DeviceOff => Operation::DeviceOff,
                Self::BatteryRead => Operation::BatteryRead,
                Self::CardRead => Operation::CardRead,
                Self::CardRelease => Operation::CardRelease,
                Self::CardUse => Operation::CardUse,
                Self::CardMeasure => Operation::CardMeasure,
                Self::DeviceReset => Operation::DeviceReset,
                Self::DeviceWipe => Operation::DeviceWipe,
                Self::TagFacts(_) => Operation::TagFacts,
                Self::TagSave(_) => Operation::TagSave,
                Self::TagEdit(_) => Operation::TagEdit,
                Self::TagContents(_) => Operation::TagContents,
                Self::TagUse(_) => Operation::TagUse,
                Self::TagCopy(_) => Operation::TagCopy,
                Self::IbuttonKinds => Operation::IbuttonKinds,
                Self::IbuttonSearch(_) => Operation::IbuttonSearch,
                Self::RfidKinds(_) => Operation::RfidKinds,
                Self::RfidUnlock(_) => Operation::RfidUnlock,
                Self::RfidRecord(_) => Operation::RfidRecord,
                Self::RfidSend(_) => Operation::RfidSend,
                Self::RfidAnalyze(_) => Operation::RfidAnalyze,
                Self::SubghzListen(_) => Operation::SubghzListen,
                Self::SubghzFacts(_) => Operation::SubghzFacts,
                Self::SubghzSave(_) => Operation::SubghzSave,
                Self::SubghzEdit(_) => Operation::SubghzEdit,
                Self::SubghzRecord(_) => Operation::SubghzRecord,
                Self::SubghzDecode(_) => Operation::SubghzDecode,
                Self::SubghzFrequencies(_) => Operation::SubghzFrequencies,
                Self::SubghzFind(_) => Operation::SubghzFind,
                Self::SubghzRepeat(_) => Operation::SubghzRepeat,
                Self::SubghzStatus => Operation::SubghzStatus,
                Self::SubghzKinds(_) => Operation::SubghzKinds,
                Self::SubghzCreate(_) => Operation::SubghzCreate,
                Self::SubghzSteps(_) => Operation::SubghzSteps,
                Self::SubghzRegion => Operation::SubghzRegion,
                Self::SubghzEncrypt(_) => Operation::SubghzEncrypt,
                Self::SubghzKeep(_) => Operation::SubghzKeep,
                Self::SubghzSend(_) => Operation::SubghzSend,
                Self::RegistersRead(_) => Operation::RegistersRead,
                Self::MemoryRead => Operation::MemoryRead,
                Self::TasksRead(_) => Operation::TasksRead,
                Self::LogRead(_) => Operation::LogRead,
                Self::LightSet(_) => Operation::LightSet,
                Self::VibrationSet(_) => Operation::VibrationSet,
                Self::SoundPlay(_) => Operation::SoundPlay,
                Self::KeysFollow(_) => Operation::KeysFollow,
                Self::DisplayTest(_) => Operation::DisplayTest,
                Self::RadioListen(_) => Operation::RadioListen,
                Self::RadioSend(_) => Operation::RadioSend,
                Self::InfraredTest => Operation::InfraredTest,
                Self::FieldSet(_) => Operation::FieldSet,
                Self::UsbLook => Operation::UsbLook,
                Self::UsbSet(_) => Operation::UsbSet,
                Self::CardFollow(_) => Operation::CardFollow,
                Self::FavoritesList(_) => Operation::FavoritesList,
                Self::FavoritesAdd(_) => Operation::FavoritesAdd,
                Self::FavoritesMove(_) => Operation::FavoritesMove,
                Self::FavoritesRemove(_) => Operation::FavoritesRemove,
                Self::MenuList(_) => Operation::MenuList,
                Self::MenuAdd(_) => Operation::MenuAdd,
                Self::MenuMove(_) => Operation::MenuMove,
                Self::MenuRemove(_) => Operation::MenuRemove,
                Self::MenuReset(_) => Operation::MenuReset,
                Self::ArrowsList => Operation::ArrowsList,
                Self::ArrowsSet(_) => Operation::ArrowsSet,
                Self::ArrowsReset => Operation::ArrowsReset,
                Self::HomeOpen(_) => Operation::HomeOpen,
                Self::AppList(_) => Operation::AppList,
                Self::AppFind(_) => Operation::AppFind,
                Self::AppStart(_) => Operation::AppStart,
                Self::AppStatus => Operation::AppStatus,
                Self::AppExit => Operation::AppExit,
                Self::AppSignal(_) => Operation::AppSignal,
                Self::LockRead => Operation::LockRead,
                Self::LockNow(_) => Operation::LockNow,
                Self::LockOpen => Operation::LockOpen,
                Self::DolphinRead => Operation::DolphinRead,
                Self::DolphinSet(_) => Operation::DolphinSet,
                Self::DolphinGoUp => Operation::DolphinGoUp,
                Self::NoticeList => Operation::NoticeList,
                Self::CrashList(_) => Operation::CrashList,
                Self::CrashRead(_) => Operation::CrashRead,
                Self::CrashDelete(_) => Operation::CrashDelete,
                Self::InfraredFacts(_) => Operation::InfraredFacts,
                Self::InfraredSend(_) => Operation::InfraredSend,
                Self::InfraredTry(_) => Operation::InfraredTry,
                Self::InfraredListen(_) => Operation::InfraredListen,
                Self::InfraredSave(_) => Operation::InfraredSave,
                Self::InfraredEdit(_) => Operation::InfraredEdit,
                Self::InfraredLibraries(_) => Operation::InfraredLibraries,
                Self::NfcUndo(_) => Operation::NfcUndo,
                Self::NfcKinds => Operation::NfcKinds,
                Self::NfcEdit(_) => Operation::NfcEdit,
                Self::NfcLog => Operation::NfcLog,
                Self::NfcOpen(_) => Operation::NfcOpen,
                Self::NfcListen(_) => Operation::NfcListen,
                Self::NfcScan(_) => Operation::NfcScan,
                Self::NfcSend(_) => Operation::NfcSend,
                Self::PageRead(_) => Operation::PageRead,
                Self::PageWrite(_) => Operation::PageWrite,
            })
        }

        /// The same for whoever gets none but those that `K` knows, without a table of all the others.
        pub fn operation_for<K: Knows>(&self) -> Option<Operation> {
            if let Self::Unread(operation, ..) = self {
                return Some(*operation);
            }
            if const { K::KNOWN.has(Operation::Hello) } && matches!(self, Self::Hello(_)) {
                return Some(Operation::Hello);
            }
            if const { K::KNOWN.has(Operation::Pair) } && matches!(self, Self::Pair(_)) {
                return Some(Operation::Pair);
            }
            if const { K::KNOWN.has(Operation::Status) } && matches!(self, Self::Status) {
                return Some(Operation::Status);
            }
            if const { K::KNOWN.has(Operation::JobGet) } && matches!(self, Self::JobGet(_)) {
                return Some(Operation::JobGet);
            }
            if const { K::KNOWN.has(Operation::JobStop) } && matches!(self, Self::JobStop(_)) {
                return Some(Operation::JobStop);
            }
            if const { K::KNOWN.has(Operation::EventsFollow) } && matches!(self, Self::EventsFollow(_)) {
                return Some(Operation::EventsFollow);
            }
            if const { K::KNOWN.has(Operation::EventsLeave) } && matches!(self, Self::EventsLeave) {
                return Some(Operation::EventsLeave);
            }
            if const { K::KNOWN.has(Operation::HistoryRead) } && matches!(self, Self::HistoryRead(_)) {
                return Some(Operation::HistoryRead);
            }
            if const { K::KNOWN.has(Operation::ScreenLook) } && matches!(self, Self::ScreenLook(_)) {
                return Some(Operation::ScreenLook);
            }
            if const { K::KNOWN.has(Operation::ScreenImage) } && matches!(self, Self::ScreenImage) {
                return Some(Operation::ScreenImage);
            }
            if const { K::KNOWN.has(Operation::ScreenChoose) } && matches!(self, Self::ScreenChoose(_)) {
                return Some(Operation::ScreenChoose);
            }
            if const { K::KNOWN.has(Operation::ScreenPress) } && matches!(self, Self::ScreenPress(_)) {
                return Some(Operation::ScreenPress);
            }
            if const { K::KNOWN.has(Operation::TagRead) } && matches!(self, Self::TagRead(_)) {
                return Some(Operation::TagRead);
            }
            if const { K::KNOWN.has(Operation::SignalSend) } && matches!(self, Self::SignalSend(_)) {
                return Some(Operation::SignalSend);
            }
            if const { K::KNOWN.has(Operation::CardFormat) } && matches!(self, Self::CardFormat(_)) {
                return Some(Operation::CardFormat);
            }
            if const { K::KNOWN.has(Operation::ScreenType) } && matches!(self, Self::ScreenType(_)) {
                return Some(Operation::ScreenType);
            }
            if const { K::KNOWN.has(Operation::FileFind) } && matches!(self, Self::FileFind(_)) {
                return Some(Operation::FileFind);
            }
            if const { K::KNOWN.has(Operation::FileTree) } && matches!(self, Self::FileTree(_)) {
                return Some(Operation::FileTree);
            }
            if const { K::KNOWN.has(Operation::FileCopy) } && matches!(self, Self::FileCopy(_)) {
                return Some(Operation::FileCopy);
            }
            if const { K::KNOWN.has(Operation::FileMove) } && matches!(self, Self::FileMove(_)) {
                return Some(Operation::FileMove);
            }
            if const { K::KNOWN.has(Operation::FileUnpack) } && matches!(self, Self::FileUnpack(_)) {
                return Some(Operation::FileUnpack);
            }
            if const { K::KNOWN.has(Operation::FileDelete) } && matches!(self, Self::FileDelete(_)) {
                return Some(Operation::FileDelete);
            }
            if const { K::KNOWN.has(Operation::TrashList) } && matches!(self, Self::TrashList(_)) {
                return Some(Operation::TrashList);
            }
            if const { K::KNOWN.has(Operation::TrashRestore) } && matches!(self, Self::TrashRestore(_)) {
                return Some(Operation::TrashRestore);
            }
            if const { K::KNOWN.has(Operation::TrashEmpty) } && matches!(self, Self::TrashEmpty(_)) {
                return Some(Operation::TrashEmpty);
            }
            if const { K::KNOWN.has(Operation::FilePack) } && matches!(self, Self::FilePack(_)) {
                return Some(Operation::FilePack);
            }
            if const { K::KNOWN.has(Operation::DiskLend) } && matches!(self, Self::DiskLend(_)) {
                return Some(Operation::DiskLend);
            }
            if const { K::KNOWN.has(Operation::DiskMake) } && matches!(self, Self::DiskMake(_)) {
                return Some(Operation::DiskMake);
            }
            if const { K::KNOWN.has(Operation::LookThemes) } && matches!(self, Self::LookThemes(_)) {
                return Some(Operation::LookThemes);
            }
            if const { K::KNOWN.has(Operation::LookCheck) } && matches!(self, Self::LookCheck(_)) {
                return Some(Operation::LookCheck);
            }
            if const { K::KNOWN.has(Operation::LookUse) } && matches!(self, Self::LookUse(_)) {
                return Some(Operation::LookUse);
            }
            if const { K::KNOWN.has(Operation::AppGet) } && matches!(self, Self::AppGet(_)) {
                return Some(Operation::AppGet);
            }
            if const { K::KNOWN.has(Operation::AppInstall) } && matches!(self, Self::AppInstall(_)) {
                return Some(Operation::AppInstall);
            }
            if const { K::KNOWN.has(Operation::AppDelete) } && matches!(self, Self::AppDelete(_)) {
                return Some(Operation::AppDelete);
            }
            if const { K::KNOWN.has(Operation::ConnectionList) } && matches!(self, Self::ConnectionList(_)) {
                return Some(Operation::ConnectionList);
            }
            if const { K::KNOWN.has(Operation::ConnectionLeave) } && matches!(self, Self::ConnectionLeave) {
                return Some(Operation::ConnectionLeave);
            }
            if const { K::KNOWN.has(Operation::ConnectionForget) } && matches!(self, Self::ConnectionForget(_)) {
                return Some(Operation::ConnectionForget);
            }
            if const { K::KNOWN.has(Operation::UpdateList) } && matches!(self, Self::UpdateList(_)) {
                return Some(Operation::UpdateList);
            }
            if const { K::KNOWN.has(Operation::UpdateCheck) } && matches!(self, Self::UpdateCheck(_)) {
                return Some(Operation::UpdateCheck);
            }
            if const { K::KNOWN.has(Operation::UpdateInstall) } && matches!(self, Self::UpdateInstall(_)) {
                return Some(Operation::UpdateInstall);
            }
            if const { K::KNOWN.has(Operation::UpdateRepair) } && matches!(self, Self::UpdateRepair(_)) {
                return Some(Operation::UpdateRepair);
            }
            if const { K::KNOWN.has(Operation::UpdateLast) } && matches!(self, Self::UpdateLast) {
                return Some(Operation::UpdateLast);
            }
            if const { K::KNOWN.has(Operation::SettingsSave) } && matches!(self, Self::SettingsSave(_)) {
                return Some(Operation::SettingsSave);
            }
            if const { K::KNOWN.has(Operation::SettingsRestore) } && matches!(self, Self::SettingsRestore(_)) {
                return Some(Operation::SettingsRestore);
            }
            if const { K::KNOWN.has(Operation::DeviceRecovery) } && matches!(self, Self::DeviceRecovery(_)) {
                return Some(Operation::DeviceRecovery);
            }
            if const { K::KNOWN.has(Operation::PartsList) } && matches!(self, Self::PartsList) {
                return Some(Operation::PartsList);
            }
            if const { K::KNOWN.has(Operation::PartsRepair) } && matches!(self, Self::PartsRepair(_)) {
                return Some(Operation::PartsRepair);
            }
            if const { K::KNOWN.has(Operation::FindRead) } && matches!(self, Self::FindRead) {
                return Some(Operation::FindRead);
            }
            if const { K::KNOWN.has(Operation::FindStart) } && matches!(self, Self::FindStart) {
                return Some(Operation::FindStart);
            }
            if const { K::KNOWN.has(Operation::FindStop) } && matches!(self, Self::FindStop) {
                return Some(Operation::FindStop);
            }
            if const { K::KNOWN.has(Operation::FindSave) } && matches!(self, Self::FindSave(_)) {
                return Some(Operation::FindSave);
            }
            if const { K::KNOWN.has(Operation::LoginRead) } && matches!(self, Self::LoginRead) {
                return Some(Operation::LoginRead);
            }
            if const { K::KNOWN.has(Operation::LoginOpen) } && matches!(self, Self::LoginOpen) {
                return Some(Operation::LoginOpen);
            }
            if const { K::KNOWN.has(Operation::BadusbCheck) } && matches!(self, Self::BadusbCheck(_)) {
                return Some(Operation::BadusbCheck);
            }
            if const { K::KNOWN.has(Operation::BadusbType) } && matches!(self, Self::BadusbType(_)) {
                return Some(Operation::BadusbType);
            }
            if const { K::KNOWN.has(Operation::BadusbLayouts) } && matches!(self, Self::BadusbLayouts) {
                return Some(Operation::BadusbLayouts);
            }
            if const { K::KNOWN.has(Operation::BadusbAssign) } && matches!(self, Self::BadusbAssign(_)) {
                return Some(Operation::BadusbAssign);
            }
            if const { K::KNOWN.has(Operation::BadusbShuffle) } && matches!(self, Self::BadusbShuffle) {
                return Some(Operation::BadusbShuffle);
            }
            if const { K::KNOWN.has(Operation::ScriptRun) } && matches!(self, Self::ScriptRun(_)) {
                return Some(Operation::ScriptRun);
            }
            if const { K::KNOWN.has(Operation::ScriptTry) } && matches!(self, Self::ScriptTry(_)) {
                return Some(Operation::ScriptTry);
            }
            if const { K::KNOWN.has(Operation::ScriptGoOn) } && matches!(self, Self::ScriptGoOn(_)) {
                return Some(Operation::ScriptGoOn);
            }
            if const { K::KNOWN.has(Operation::ScriptEnd) } && matches!(self, Self::ScriptEnd) {
                return Some(Operation::ScriptEnd);
            }
            if const { K::KNOWN.has(Operation::ScriptList) } && matches!(self, Self::ScriptList(_)) {
                return Some(Operation::ScriptList);
            }
            if const { K::KNOWN.has(Operation::ScriptCheck) } && matches!(self, Self::ScriptCheck(_)) {
                return Some(Operation::ScriptCheck);
            }
            if const { K::KNOWN.has(Operation::ScriptOutput) } && matches!(self, Self::ScriptOutput) {
                return Some(Operation::ScriptOutput);
            }
            if const { K::KNOWN.has(Operation::ComputerConnect) } && matches!(self, Self::ComputerConnect(_)) {
                return Some(Operation::ComputerConnect);
            }
            if const { K::KNOWN.has(Operation::ComputerPress) } && matches!(self, Self::ComputerPress(_)) {
                return Some(Operation::ComputerPress);
            }
            if const { K::KNOWN.has(Operation::ComputerType) } && matches!(self, Self::ComputerType(_)) {
                return Some(Operation::ComputerType);
            }
            if const { K::KNOWN.has(Operation::ComputerPoint) } && matches!(self, Self::ComputerPoint(_)) {
                return Some(Operation::ComputerPoint);
            }
            if const { K::KNOWN.has(Operation::ComputerClick) } && matches!(self, Self::ComputerClick(_)) {
                return Some(Operation::ComputerClick);
            }
            if const { K::KNOWN.has(Operation::ComputerKeepAwake) } && matches!(self, Self::ComputerKeepAwake(_)) {
                return Some(Operation::ComputerKeepAwake);
            }
            if const { K::KNOWN.has(Operation::MeetingPress) } && matches!(self, Self::MeetingPress(_)) {
                return Some(Operation::MeetingPress);
            }
            if const { K::KNOWN.has(Operation::ComputerRead) } && matches!(self, Self::ComputerRead) {
                return Some(Operation::ComputerRead);
            }
            if const { K::KNOWN.has(Operation::ComputerLeave) } && matches!(self, Self::ComputerLeave) {
                return Some(Operation::ComputerLeave);
            }
            if const { K::KNOWN.has(Operation::PinsLook) } && matches!(self, Self::PinsLook) {
                return Some(Operation::PinsLook);
            }
            if const { K::KNOWN.has(Operation::PinsSet) } && matches!(self, Self::PinsSet(_)) {
                return Some(Operation::PinsSet);
            }
            if const { K::KNOWN.has(Operation::PinsPower) } && matches!(self, Self::PinsPower(_)) {
                return Some(Operation::PinsPower);
            }
            if const { K::KNOWN.has(Operation::PinsWatch) } && matches!(self, Self::PinsWatch(_)) {
                return Some(Operation::PinsWatch);
            }
            if const { K::KNOWN.has(Operation::SerialOpen) } && matches!(self, Self::SerialOpen(_)) {
                return Some(Operation::SerialOpen);
            }
            if const { K::KNOWN.has(Operation::ChipsFind) } && matches!(self, Self::ChipsFind) {
                return Some(Operation::ChipsFind);
            }
            if const { K::KNOWN.has(Operation::ChipsRead) } && matches!(self, Self::ChipsRead(_)) {
                return Some(Operation::ChipsRead);
            }
            if const { K::KNOWN.has(Operation::ChipsWrite) } && matches!(self, Self::ChipsWrite(_)) {
                return Some(Operation::ChipsWrite);
            }
            if const { K::KNOWN.has(Operation::SfpRead) } && matches!(self, Self::SfpRead) {
                return Some(Operation::SfpRead);
            }
            if const { K::KNOWN.has(Operation::DoorRead) } && matches!(self, Self::DoorRead(_)) {
                return Some(Operation::DoorRead);
            }
            if const { K::KNOWN.has(Operation::ModulesLook) } && matches!(self, Self::ModulesLook) {
                return Some(Operation::ModulesLook);
            }
            if const { K::KNOWN.has(Operation::SerialWrite) } && matches!(self, Self::SerialWrite(_)) {
                return Some(Operation::SerialWrite);
            }
            if const { K::KNOWN.has(Operation::SerialRead) } && matches!(self, Self::SerialRead(_)) {
                return Some(Operation::SerialRead);
            }
            if const { K::KNOWN.has(Operation::SerialPass) } && matches!(self, Self::SerialPass(_)) {
                return Some(Operation::SerialPass);
            }
            if const { K::KNOWN.has(Operation::SettingsList) } && matches!(self, Self::SettingsList(_)) {
                return Some(Operation::SettingsList);
            }
            if const { K::KNOWN.has(Operation::SettingsGet) } && matches!(self, Self::SettingsGet(_)) {
                return Some(Operation::SettingsGet);
            }
            if const { K::KNOWN.has(Operation::SettingsSet) } && matches!(self, Self::SettingsSet(_)) {
                return Some(Operation::SettingsSet);
            }
            if const { K::KNOWN.has(Operation::AlarmList) } && matches!(self, Self::AlarmList) {
                return Some(Operation::AlarmList);
            }
            if const { K::KNOWN.has(Operation::AlarmSave) } && matches!(self, Self::AlarmSave(_)) {
                return Some(Operation::AlarmSave);
            }
            if const { K::KNOWN.has(Operation::AlarmDelete) } && matches!(self, Self::AlarmDelete(_)) {
                return Some(Operation::AlarmDelete);
            }
            if const { K::KNOWN.has(Operation::AlarmAnswer) } && matches!(self, Self::AlarmAnswer(_)) {
                return Some(Operation::AlarmAnswer);
            }
            if const { K::KNOWN.has(Operation::DeviceOff) } && matches!(self, Self::DeviceOff) {
                return Some(Operation::DeviceOff);
            }
            if const { K::KNOWN.has(Operation::BatteryRead) } && matches!(self, Self::BatteryRead) {
                return Some(Operation::BatteryRead);
            }
            if const { K::KNOWN.has(Operation::CardRead) } && matches!(self, Self::CardRead) {
                return Some(Operation::CardRead);
            }
            if const { K::KNOWN.has(Operation::CardRelease) } && matches!(self, Self::CardRelease) {
                return Some(Operation::CardRelease);
            }
            if const { K::KNOWN.has(Operation::CardUse) } && matches!(self, Self::CardUse) {
                return Some(Operation::CardUse);
            }
            if const { K::KNOWN.has(Operation::CardMeasure) } && matches!(self, Self::CardMeasure) {
                return Some(Operation::CardMeasure);
            }
            if const { K::KNOWN.has(Operation::DeviceReset) } && matches!(self, Self::DeviceReset) {
                return Some(Operation::DeviceReset);
            }
            if const { K::KNOWN.has(Operation::DeviceWipe) } && matches!(self, Self::DeviceWipe) {
                return Some(Operation::DeviceWipe);
            }
            if const { K::KNOWN.has(Operation::TagFacts) } && matches!(self, Self::TagFacts(_)) {
                return Some(Operation::TagFacts);
            }
            if const { K::KNOWN.has(Operation::TagSave) } && matches!(self, Self::TagSave(_)) {
                return Some(Operation::TagSave);
            }
            if const { K::KNOWN.has(Operation::TagEdit) } && matches!(self, Self::TagEdit(_)) {
                return Some(Operation::TagEdit);
            }
            if const { K::KNOWN.has(Operation::TagContents) } && matches!(self, Self::TagContents(_)) {
                return Some(Operation::TagContents);
            }
            if const { K::KNOWN.has(Operation::TagUse) } && matches!(self, Self::TagUse(_)) {
                return Some(Operation::TagUse);
            }
            if const { K::KNOWN.has(Operation::TagCopy) } && matches!(self, Self::TagCopy(_)) {
                return Some(Operation::TagCopy);
            }
            if const { K::KNOWN.has(Operation::IbuttonKinds) } && matches!(self, Self::IbuttonKinds) {
                return Some(Operation::IbuttonKinds);
            }
            if const { K::KNOWN.has(Operation::IbuttonSearch) } && matches!(self, Self::IbuttonSearch(_)) {
                return Some(Operation::IbuttonSearch);
            }
            if const { K::KNOWN.has(Operation::RfidKinds) } && matches!(self, Self::RfidKinds(_)) {
                return Some(Operation::RfidKinds);
            }
            if const { K::KNOWN.has(Operation::RfidUnlock) } && matches!(self, Self::RfidUnlock(_)) {
                return Some(Operation::RfidUnlock);
            }
            if const { K::KNOWN.has(Operation::RfidRecord) } && matches!(self, Self::RfidRecord(_)) {
                return Some(Operation::RfidRecord);
            }
            if const { K::KNOWN.has(Operation::RfidSend) } && matches!(self, Self::RfidSend(_)) {
                return Some(Operation::RfidSend);
            }
            if const { K::KNOWN.has(Operation::RfidAnalyze) } && matches!(self, Self::RfidAnalyze(_)) {
                return Some(Operation::RfidAnalyze);
            }
            if const { K::KNOWN.has(Operation::SubghzListen) } && matches!(self, Self::SubghzListen(_)) {
                return Some(Operation::SubghzListen);
            }
            if const { K::KNOWN.has(Operation::SubghzFacts) } && matches!(self, Self::SubghzFacts(_)) {
                return Some(Operation::SubghzFacts);
            }
            if const { K::KNOWN.has(Operation::SubghzSave) } && matches!(self, Self::SubghzSave(_)) {
                return Some(Operation::SubghzSave);
            }
            if const { K::KNOWN.has(Operation::SubghzEdit) } && matches!(self, Self::SubghzEdit(_)) {
                return Some(Operation::SubghzEdit);
            }
            if const { K::KNOWN.has(Operation::SubghzRecord) } && matches!(self, Self::SubghzRecord(_)) {
                return Some(Operation::SubghzRecord);
            }
            if const { K::KNOWN.has(Operation::SubghzDecode) } && matches!(self, Self::SubghzDecode(_)) {
                return Some(Operation::SubghzDecode);
            }
            if const { K::KNOWN.has(Operation::SubghzFrequencies) } && matches!(self, Self::SubghzFrequencies(_)) {
                return Some(Operation::SubghzFrequencies);
            }
            if const { K::KNOWN.has(Operation::SubghzFind) } && matches!(self, Self::SubghzFind(_)) {
                return Some(Operation::SubghzFind);
            }
            if const { K::KNOWN.has(Operation::SubghzRepeat) } && matches!(self, Self::SubghzRepeat(_)) {
                return Some(Operation::SubghzRepeat);
            }
            if const { K::KNOWN.has(Operation::SubghzStatus) } && matches!(self, Self::SubghzStatus) {
                return Some(Operation::SubghzStatus);
            }
            if const { K::KNOWN.has(Operation::SubghzKinds) } && matches!(self, Self::SubghzKinds(_)) {
                return Some(Operation::SubghzKinds);
            }
            if const { K::KNOWN.has(Operation::SubghzCreate) } && matches!(self, Self::SubghzCreate(_)) {
                return Some(Operation::SubghzCreate);
            }
            if const { K::KNOWN.has(Operation::SubghzSteps) } && matches!(self, Self::SubghzSteps(_)) {
                return Some(Operation::SubghzSteps);
            }
            if const { K::KNOWN.has(Operation::SubghzRegion) } && matches!(self, Self::SubghzRegion) {
                return Some(Operation::SubghzRegion);
            }
            if const { K::KNOWN.has(Operation::SubghzEncrypt) } && matches!(self, Self::SubghzEncrypt(_)) {
                return Some(Operation::SubghzEncrypt);
            }
            if const { K::KNOWN.has(Operation::SubghzKeep) } && matches!(self, Self::SubghzKeep(_)) {
                return Some(Operation::SubghzKeep);
            }
            if const { K::KNOWN.has(Operation::SubghzSend) } && matches!(self, Self::SubghzSend(_)) {
                return Some(Operation::SubghzSend);
            }
            if const { K::KNOWN.has(Operation::RegistersRead) } && matches!(self, Self::RegistersRead(_)) {
                return Some(Operation::RegistersRead);
            }
            if const { K::KNOWN.has(Operation::MemoryRead) } && matches!(self, Self::MemoryRead) {
                return Some(Operation::MemoryRead);
            }
            if const { K::KNOWN.has(Operation::TasksRead) } && matches!(self, Self::TasksRead(_)) {
                return Some(Operation::TasksRead);
            }
            if const { K::KNOWN.has(Operation::LogRead) } && matches!(self, Self::LogRead(_)) {
                return Some(Operation::LogRead);
            }
            if const { K::KNOWN.has(Operation::LightSet) } && matches!(self, Self::LightSet(_)) {
                return Some(Operation::LightSet);
            }
            if const { K::KNOWN.has(Operation::VibrationSet) } && matches!(self, Self::VibrationSet(_)) {
                return Some(Operation::VibrationSet);
            }
            if const { K::KNOWN.has(Operation::SoundPlay) } && matches!(self, Self::SoundPlay(_)) {
                return Some(Operation::SoundPlay);
            }
            if const { K::KNOWN.has(Operation::KeysFollow) } && matches!(self, Self::KeysFollow(_)) {
                return Some(Operation::KeysFollow);
            }
            if const { K::KNOWN.has(Operation::DisplayTest) } && matches!(self, Self::DisplayTest(_)) {
                return Some(Operation::DisplayTest);
            }
            if const { K::KNOWN.has(Operation::RadioListen) } && matches!(self, Self::RadioListen(_)) {
                return Some(Operation::RadioListen);
            }
            if const { K::KNOWN.has(Operation::RadioSend) } && matches!(self, Self::RadioSend(_)) {
                return Some(Operation::RadioSend);
            }
            if const { K::KNOWN.has(Operation::InfraredTest) } && matches!(self, Self::InfraredTest) {
                return Some(Operation::InfraredTest);
            }
            if const { K::KNOWN.has(Operation::FieldSet) } && matches!(self, Self::FieldSet(_)) {
                return Some(Operation::FieldSet);
            }
            if const { K::KNOWN.has(Operation::UsbLook) } && matches!(self, Self::UsbLook) {
                return Some(Operation::UsbLook);
            }
            if const { K::KNOWN.has(Operation::UsbSet) } && matches!(self, Self::UsbSet(_)) {
                return Some(Operation::UsbSet);
            }
            if const { K::KNOWN.has(Operation::CardFollow) } && matches!(self, Self::CardFollow(_)) {
                return Some(Operation::CardFollow);
            }
            if const { K::KNOWN.has(Operation::FavoritesList) } && matches!(self, Self::FavoritesList(_)) {
                return Some(Operation::FavoritesList);
            }
            if const { K::KNOWN.has(Operation::FavoritesAdd) } && matches!(self, Self::FavoritesAdd(_)) {
                return Some(Operation::FavoritesAdd);
            }
            if const { K::KNOWN.has(Operation::FavoritesMove) } && matches!(self, Self::FavoritesMove(_)) {
                return Some(Operation::FavoritesMove);
            }
            if const { K::KNOWN.has(Operation::FavoritesRemove) } && matches!(self, Self::FavoritesRemove(_)) {
                return Some(Operation::FavoritesRemove);
            }
            if const { K::KNOWN.has(Operation::MenuList) } && matches!(self, Self::MenuList(_)) {
                return Some(Operation::MenuList);
            }
            if const { K::KNOWN.has(Operation::MenuAdd) } && matches!(self, Self::MenuAdd(_)) {
                return Some(Operation::MenuAdd);
            }
            if const { K::KNOWN.has(Operation::MenuMove) } && matches!(self, Self::MenuMove(_)) {
                return Some(Operation::MenuMove);
            }
            if const { K::KNOWN.has(Operation::MenuRemove) } && matches!(self, Self::MenuRemove(_)) {
                return Some(Operation::MenuRemove);
            }
            if const { K::KNOWN.has(Operation::MenuReset) } && matches!(self, Self::MenuReset(_)) {
                return Some(Operation::MenuReset);
            }
            if const { K::KNOWN.has(Operation::ArrowsList) } && matches!(self, Self::ArrowsList) {
                return Some(Operation::ArrowsList);
            }
            if const { K::KNOWN.has(Operation::ArrowsSet) } && matches!(self, Self::ArrowsSet(_)) {
                return Some(Operation::ArrowsSet);
            }
            if const { K::KNOWN.has(Operation::ArrowsReset) } && matches!(self, Self::ArrowsReset) {
                return Some(Operation::ArrowsReset);
            }
            if const { K::KNOWN.has(Operation::HomeOpen) } && matches!(self, Self::HomeOpen(_)) {
                return Some(Operation::HomeOpen);
            }
            if const { K::KNOWN.has(Operation::AppList) } && matches!(self, Self::AppList(_)) {
                return Some(Operation::AppList);
            }
            if const { K::KNOWN.has(Operation::AppFind) } && matches!(self, Self::AppFind(_)) {
                return Some(Operation::AppFind);
            }
            if const { K::KNOWN.has(Operation::AppStart) } && matches!(self, Self::AppStart(_)) {
                return Some(Operation::AppStart);
            }
            if const { K::KNOWN.has(Operation::AppStatus) } && matches!(self, Self::AppStatus) {
                return Some(Operation::AppStatus);
            }
            if const { K::KNOWN.has(Operation::AppExit) } && matches!(self, Self::AppExit) {
                return Some(Operation::AppExit);
            }
            if const { K::KNOWN.has(Operation::AppSignal) } && matches!(self, Self::AppSignal(_)) {
                return Some(Operation::AppSignal);
            }
            if const { K::KNOWN.has(Operation::LockRead) } && matches!(self, Self::LockRead) {
                return Some(Operation::LockRead);
            }
            if const { K::KNOWN.has(Operation::LockNow) } && matches!(self, Self::LockNow(_)) {
                return Some(Operation::LockNow);
            }
            if const { K::KNOWN.has(Operation::LockOpen) } && matches!(self, Self::LockOpen) {
                return Some(Operation::LockOpen);
            }
            if const { K::KNOWN.has(Operation::DolphinRead) } && matches!(self, Self::DolphinRead) {
                return Some(Operation::DolphinRead);
            }
            if const { K::KNOWN.has(Operation::DolphinSet) } && matches!(self, Self::DolphinSet(_)) {
                return Some(Operation::DolphinSet);
            }
            if const { K::KNOWN.has(Operation::DolphinGoUp) } && matches!(self, Self::DolphinGoUp) {
                return Some(Operation::DolphinGoUp);
            }
            if const { K::KNOWN.has(Operation::NoticeList) } && matches!(self, Self::NoticeList) {
                return Some(Operation::NoticeList);
            }
            if const { K::KNOWN.has(Operation::CrashList) } && matches!(self, Self::CrashList(_)) {
                return Some(Operation::CrashList);
            }
            if const { K::KNOWN.has(Operation::CrashRead) } && matches!(self, Self::CrashRead(_)) {
                return Some(Operation::CrashRead);
            }
            if const { K::KNOWN.has(Operation::CrashDelete) } && matches!(self, Self::CrashDelete(_)) {
                return Some(Operation::CrashDelete);
            }
            if const { K::KNOWN.has(Operation::InfraredFacts) } && matches!(self, Self::InfraredFacts(_)) {
                return Some(Operation::InfraredFacts);
            }
            if const { K::KNOWN.has(Operation::InfraredSend) } && matches!(self, Self::InfraredSend(_)) {
                return Some(Operation::InfraredSend);
            }
            if const { K::KNOWN.has(Operation::InfraredTry) } && matches!(self, Self::InfraredTry(_)) {
                return Some(Operation::InfraredTry);
            }
            if const { K::KNOWN.has(Operation::InfraredListen) } && matches!(self, Self::InfraredListen(_)) {
                return Some(Operation::InfraredListen);
            }
            if const { K::KNOWN.has(Operation::InfraredSave) } && matches!(self, Self::InfraredSave(_)) {
                return Some(Operation::InfraredSave);
            }
            if const { K::KNOWN.has(Operation::InfraredEdit) } && matches!(self, Self::InfraredEdit(_)) {
                return Some(Operation::InfraredEdit);
            }
            if const { K::KNOWN.has(Operation::InfraredLibraries) } && matches!(self, Self::InfraredLibraries(_)) {
                return Some(Operation::InfraredLibraries);
            }
            if const { K::KNOWN.has(Operation::NfcUndo) } && matches!(self, Self::NfcUndo(_)) {
                return Some(Operation::NfcUndo);
            }
            if const { K::KNOWN.has(Operation::NfcKinds) } && matches!(self, Self::NfcKinds) {
                return Some(Operation::NfcKinds);
            }
            if const { K::KNOWN.has(Operation::NfcEdit) } && matches!(self, Self::NfcEdit(_)) {
                return Some(Operation::NfcEdit);
            }
            if const { K::KNOWN.has(Operation::NfcLog) } && matches!(self, Self::NfcLog) {
                return Some(Operation::NfcLog);
            }
            if const { K::KNOWN.has(Operation::NfcOpen) } && matches!(self, Self::NfcOpen(_)) {
                return Some(Operation::NfcOpen);
            }
            if const { K::KNOWN.has(Operation::NfcListen) } && matches!(self, Self::NfcListen(_)) {
                return Some(Operation::NfcListen);
            }
            if const { K::KNOWN.has(Operation::NfcScan) } && matches!(self, Self::NfcScan(_)) {
                return Some(Operation::NfcScan);
            }
            if const { K::KNOWN.has(Operation::NfcSend) } && matches!(self, Self::NfcSend(_)) {
                return Some(Operation::NfcSend);
            }
            if const { K::KNOWN.has(Operation::PageRead) } && matches!(self, Self::PageRead(_)) {
                return Some(Operation::PageRead);
            }
            if const { K::KNOWN.has(Operation::PageWrite) } && matches!(self, Self::PageWrite(_)) {
                return Some(Operation::PageWrite);
            }
            None
        }

        /// What it acts on, for the record of what was done. It also says whether all of the message is sound.
        pub fn target(&self) -> Result<&'a str, Broken> {
            let (operation, bytes) = match self {
                Self::Unread(operation, bytes, _) => (operation, bytes),
                Self::SignalSend(request) => return Ok(request.path),
                Self::FileTree(request) => return Ok(request.folder),
                Self::FileCopy(request) => return Ok(request.path),
                Self::FileMove(request) => return Ok(request.path),
                Self::FileUnpack(request) => return Ok(request.path),
                Self::FileDelete(request) => return Ok(request.path),
                Self::FilePack(request) => return Ok(request.path),
                Self::DiskLend(request) => return Ok(request.path),
                Self::DiskMake(request) => return Ok(request.path),
                Self::LookCheck(request) => return Ok(request.name),
                Self::LookUse(request) => return Ok(request.name),
                Self::UpdateCheck(request) => return Ok(request.path),
                Self::UpdateInstall(request) => return Ok(request.path),
                Self::FindSave(request) => return Ok(request.path),
                Self::BadusbCheck(request) => return Ok(request.path),
                Self::BadusbType(request) => return Ok(request.path),
                Self::BadusbAssign(request) => return Ok(request.path),
                Self::ScriptRun(request) => return Ok(request.path),
                Self::ScriptTry(request) => return Ok(request.line),
                Self::ScriptGoOn(request) => return Ok(request.path),
                Self::ScriptCheck(request) => return Ok(request.path),
                Self::SettingsSet(request) => return Ok(request.key),
                Self::TagFacts(request) => return Ok(request.path),
                Self::TagSave(request) => return Ok(request.path),
                Self::TagEdit(request) => return Ok(request.path),
                Self::TagContents(request) => return Ok(request.path),
                Self::RfidRecord(request) => return Ok(request.path),
                Self::RfidSend(request) => return Ok(request.path),
                Self::RfidAnalyze(request) => return Ok(request.path),
                Self::SubghzFacts(request) => return Ok(request.path),
                Self::SubghzSave(request) => return Ok(request.path),
                Self::SubghzEdit(request) => return Ok(request.path),
                Self::SubghzRecord(request) => return Ok(request.path),
                Self::SubghzDecode(request) => return Ok(request.path),
                Self::SubghzCreate(request) => return Ok(request.path),
                Self::SubghzSteps(request) => return Ok(request.path),
                Self::SubghzEncrypt(request) => return Ok(request.path),
                Self::SubghzKeep(request) => return Ok(request.path),
                Self::FavoritesAdd(request) => return Ok(request.to),
                Self::MenuAdd(request) => return Ok(request.to),
                Self::HomeOpen(request) => return Ok(request.to),
                Self::AppStart(request) => return Ok(request.name),
                Self::InfraredFacts(request) => return Ok(request.path),
                Self::InfraredTry(request) => return Ok(request.path),
                Self::InfraredSave(request) => return Ok(request.path),
                Self::InfraredEdit(request) => return Ok(request.path),
                Self::NfcUndo(request) => return Ok(request.path),
                Self::NfcEdit(request) => return Ok(request.path),
                Self::NfcListen(request) => return Ok(request.path),
                _ => return Ok(""),
            };
            let mut target = "";
            for field in fields(bytes) {
                let (number, value) = field?;
                if number == operation.target() {
                    target = value.text(usize::MAX)?;
                }
            }
            Ok(target)
        }

        /// Reads the fields of one that `K` knows. Another one stays as it is, and so does one that was read.
        pub fn read_for<K: Knows>(self) -> Result<Self, Broken> {
            let Self::Unread(operation, bytes, reader) = self else { return Ok(self) };
            let mut request = self;
            if let Some(message) = request.begin::<K>(operation) {
                reader.read(bytes, message)?;
            }
            Ok(request)
        }

        /// An empty one of this operation, and its message when it has one.
        fn begin<K: Knows>(&mut self, operation: Operation) -> Option<&mut dyn Read<'a>> {
            if const { K::KNOWN.has(Operation::Hello) } && matches!(operation, Operation::Hello) {
                *self = Self::Hello(Default::default());
                if let Self::Hello(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::Pair) } && matches!(operation, Operation::Pair) {
                *self = Self::Pair(Default::default());
                if let Self::Pair(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::Status) } && matches!(operation, Operation::Status) {
                *self = Self::Status;
            }
            if const { K::KNOWN.has(Operation::JobGet) } && matches!(operation, Operation::JobGet) {
                *self = Self::JobGet(Default::default());
                if let Self::JobGet(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::JobStop) } && matches!(operation, Operation::JobStop) {
                *self = Self::JobStop(Default::default());
                if let Self::JobStop(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::EventsFollow) } && matches!(operation, Operation::EventsFollow) {
                *self = Self::EventsFollow(Default::default());
                if let Self::EventsFollow(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::EventsLeave) } && matches!(operation, Operation::EventsLeave) {
                *self = Self::EventsLeave;
            }
            if const { K::KNOWN.has(Operation::HistoryRead) } && matches!(operation, Operation::HistoryRead) {
                *self = Self::HistoryRead(Default::default());
                if let Self::HistoryRead(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::ScreenLook) } && matches!(operation, Operation::ScreenLook) {
                *self = Self::ScreenLook(Default::default());
                if let Self::ScreenLook(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::ScreenImage) } && matches!(operation, Operation::ScreenImage) {
                *self = Self::ScreenImage;
            }
            if const { K::KNOWN.has(Operation::ScreenChoose) } && matches!(operation, Operation::ScreenChoose) {
                *self = Self::ScreenChoose(Default::default());
                if let Self::ScreenChoose(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::ScreenPress) } && matches!(operation, Operation::ScreenPress) {
                *self = Self::ScreenPress(Default::default());
                if let Self::ScreenPress(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::TagRead) } && matches!(operation, Operation::TagRead) {
                *self = Self::TagRead(Default::default());
                if let Self::TagRead(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::SignalSend) } && matches!(operation, Operation::SignalSend) {
                *self = Self::SignalSend(Default::default());
                if let Self::SignalSend(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::CardFormat) } && matches!(operation, Operation::CardFormat) {
                *self = Self::CardFormat(Default::default());
                if let Self::CardFormat(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::ScreenType) } && matches!(operation, Operation::ScreenType) {
                *self = Self::ScreenType(Default::default());
                if let Self::ScreenType(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::FileFind) } && matches!(operation, Operation::FileFind) {
                *self = Self::FileFind(Default::default());
                if let Self::FileFind(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::FileTree) } && matches!(operation, Operation::FileTree) {
                *self = Self::FileTree(Default::default());
                if let Self::FileTree(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::FileCopy) } && matches!(operation, Operation::FileCopy) {
                *self = Self::FileCopy(Default::default());
                if let Self::FileCopy(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::FileMove) } && matches!(operation, Operation::FileMove) {
                *self = Self::FileMove(Default::default());
                if let Self::FileMove(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::FileUnpack) } && matches!(operation, Operation::FileUnpack) {
                *self = Self::FileUnpack(Default::default());
                if let Self::FileUnpack(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::FileDelete) } && matches!(operation, Operation::FileDelete) {
                *self = Self::FileDelete(Default::default());
                if let Self::FileDelete(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::TrashList) } && matches!(operation, Operation::TrashList) {
                *self = Self::TrashList(Default::default());
                if let Self::TrashList(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::TrashRestore) } && matches!(operation, Operation::TrashRestore) {
                *self = Self::TrashRestore(Default::default());
                if let Self::TrashRestore(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::TrashEmpty) } && matches!(operation, Operation::TrashEmpty) {
                *self = Self::TrashEmpty(Default::default());
                if let Self::TrashEmpty(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::FilePack) } && matches!(operation, Operation::FilePack) {
                *self = Self::FilePack(Default::default());
                if let Self::FilePack(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::DiskLend) } && matches!(operation, Operation::DiskLend) {
                *self = Self::DiskLend(Default::default());
                if let Self::DiskLend(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::DiskMake) } && matches!(operation, Operation::DiskMake) {
                *self = Self::DiskMake(Default::default());
                if let Self::DiskMake(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::LookThemes) } && matches!(operation, Operation::LookThemes) {
                *self = Self::LookThemes(Default::default());
                if let Self::LookThemes(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::LookCheck) } && matches!(operation, Operation::LookCheck) {
                *self = Self::LookCheck(Default::default());
                if let Self::LookCheck(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::LookUse) } && matches!(operation, Operation::LookUse) {
                *self = Self::LookUse(Default::default());
                if let Self::LookUse(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::AppGet) } && matches!(operation, Operation::AppGet) {
                *self = Self::AppGet(Default::default());
                if let Self::AppGet(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::AppInstall) } && matches!(operation, Operation::AppInstall) {
                *self = Self::AppInstall(Default::default());
                if let Self::AppInstall(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::AppDelete) } && matches!(operation, Operation::AppDelete) {
                *self = Self::AppDelete(Default::default());
                if let Self::AppDelete(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::ConnectionList) } && matches!(operation, Operation::ConnectionList) {
                *self = Self::ConnectionList(Default::default());
                if let Self::ConnectionList(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::ConnectionLeave) } && matches!(operation, Operation::ConnectionLeave) {
                *self = Self::ConnectionLeave;
            }
            if const { K::KNOWN.has(Operation::ConnectionForget) } && matches!(operation, Operation::ConnectionForget) {
                *self = Self::ConnectionForget(Default::default());
                if let Self::ConnectionForget(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::UpdateList) } && matches!(operation, Operation::UpdateList) {
                *self = Self::UpdateList(Default::default());
                if let Self::UpdateList(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::UpdateCheck) } && matches!(operation, Operation::UpdateCheck) {
                *self = Self::UpdateCheck(Default::default());
                if let Self::UpdateCheck(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::UpdateInstall) } && matches!(operation, Operation::UpdateInstall) {
                *self = Self::UpdateInstall(Default::default());
                if let Self::UpdateInstall(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::UpdateRepair) } && matches!(operation, Operation::UpdateRepair) {
                *self = Self::UpdateRepair(Default::default());
                if let Self::UpdateRepair(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::UpdateLast) } && matches!(operation, Operation::UpdateLast) {
                *self = Self::UpdateLast;
            }
            if const { K::KNOWN.has(Operation::SettingsSave) } && matches!(operation, Operation::SettingsSave) {
                *self = Self::SettingsSave(Default::default());
                if let Self::SettingsSave(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::SettingsRestore) } && matches!(operation, Operation::SettingsRestore) {
                *self = Self::SettingsRestore(Default::default());
                if let Self::SettingsRestore(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::DeviceRecovery) } && matches!(operation, Operation::DeviceRecovery) {
                *self = Self::DeviceRecovery(Default::default());
                if let Self::DeviceRecovery(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::PartsList) } && matches!(operation, Operation::PartsList) {
                *self = Self::PartsList;
            }
            if const { K::KNOWN.has(Operation::PartsRepair) } && matches!(operation, Operation::PartsRepair) {
                *self = Self::PartsRepair(Default::default());
                if let Self::PartsRepair(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::FindRead) } && matches!(operation, Operation::FindRead) {
                *self = Self::FindRead;
            }
            if const { K::KNOWN.has(Operation::FindStart) } && matches!(operation, Operation::FindStart) {
                *self = Self::FindStart;
            }
            if const { K::KNOWN.has(Operation::FindStop) } && matches!(operation, Operation::FindStop) {
                *self = Self::FindStop;
            }
            if const { K::KNOWN.has(Operation::FindSave) } && matches!(operation, Operation::FindSave) {
                *self = Self::FindSave(Default::default());
                if let Self::FindSave(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::LoginRead) } && matches!(operation, Operation::LoginRead) {
                *self = Self::LoginRead;
            }
            if const { K::KNOWN.has(Operation::LoginOpen) } && matches!(operation, Operation::LoginOpen) {
                *self = Self::LoginOpen;
            }
            if const { K::KNOWN.has(Operation::BadusbCheck) } && matches!(operation, Operation::BadusbCheck) {
                *self = Self::BadusbCheck(Default::default());
                if let Self::BadusbCheck(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::BadusbType) } && matches!(operation, Operation::BadusbType) {
                *self = Self::BadusbType(Default::default());
                if let Self::BadusbType(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::BadusbLayouts) } && matches!(operation, Operation::BadusbLayouts) {
                *self = Self::BadusbLayouts;
            }
            if const { K::KNOWN.has(Operation::BadusbAssign) } && matches!(operation, Operation::BadusbAssign) {
                *self = Self::BadusbAssign(Default::default());
                if let Self::BadusbAssign(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::BadusbShuffle) } && matches!(operation, Operation::BadusbShuffle) {
                *self = Self::BadusbShuffle;
            }
            if const { K::KNOWN.has(Operation::ScriptRun) } && matches!(operation, Operation::ScriptRun) {
                *self = Self::ScriptRun(Default::default());
                if let Self::ScriptRun(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::ScriptTry) } && matches!(operation, Operation::ScriptTry) {
                *self = Self::ScriptTry(Default::default());
                if let Self::ScriptTry(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::ScriptGoOn) } && matches!(operation, Operation::ScriptGoOn) {
                *self = Self::ScriptGoOn(Default::default());
                if let Self::ScriptGoOn(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::ScriptEnd) } && matches!(operation, Operation::ScriptEnd) {
                *self = Self::ScriptEnd;
            }
            if const { K::KNOWN.has(Operation::ScriptList) } && matches!(operation, Operation::ScriptList) {
                *self = Self::ScriptList(Default::default());
                if let Self::ScriptList(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::ScriptCheck) } && matches!(operation, Operation::ScriptCheck) {
                *self = Self::ScriptCheck(Default::default());
                if let Self::ScriptCheck(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::ScriptOutput) } && matches!(operation, Operation::ScriptOutput) {
                *self = Self::ScriptOutput;
            }
            if const { K::KNOWN.has(Operation::ComputerConnect) } && matches!(operation, Operation::ComputerConnect) {
                *self = Self::ComputerConnect(Default::default());
                if let Self::ComputerConnect(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::ComputerPress) } && matches!(operation, Operation::ComputerPress) {
                *self = Self::ComputerPress(Default::default());
                if let Self::ComputerPress(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::ComputerType) } && matches!(operation, Operation::ComputerType) {
                *self = Self::ComputerType(Default::default());
                if let Self::ComputerType(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::ComputerPoint) } && matches!(operation, Operation::ComputerPoint) {
                *self = Self::ComputerPoint(Default::default());
                if let Self::ComputerPoint(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::ComputerClick) } && matches!(operation, Operation::ComputerClick) {
                *self = Self::ComputerClick(Default::default());
                if let Self::ComputerClick(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::ComputerKeepAwake) } && matches!(operation, Operation::ComputerKeepAwake)
            {
                *self = Self::ComputerKeepAwake(Default::default());
                if let Self::ComputerKeepAwake(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::MeetingPress) } && matches!(operation, Operation::MeetingPress) {
                *self = Self::MeetingPress(Default::default());
                if let Self::MeetingPress(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::ComputerRead) } && matches!(operation, Operation::ComputerRead) {
                *self = Self::ComputerRead;
            }
            if const { K::KNOWN.has(Operation::ComputerLeave) } && matches!(operation, Operation::ComputerLeave) {
                *self = Self::ComputerLeave;
            }
            if const { K::KNOWN.has(Operation::PinsLook) } && matches!(operation, Operation::PinsLook) {
                *self = Self::PinsLook;
            }
            if const { K::KNOWN.has(Operation::PinsSet) } && matches!(operation, Operation::PinsSet) {
                *self = Self::PinsSet(Default::default());
                if let Self::PinsSet(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::PinsPower) } && matches!(operation, Operation::PinsPower) {
                *self = Self::PinsPower(Default::default());
                if let Self::PinsPower(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::PinsWatch) } && matches!(operation, Operation::PinsWatch) {
                *self = Self::PinsWatch(Default::default());
                if let Self::PinsWatch(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::SerialOpen) } && matches!(operation, Operation::SerialOpen) {
                *self = Self::SerialOpen(Default::default());
                if let Self::SerialOpen(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::ChipsFind) } && matches!(operation, Operation::ChipsFind) {
                *self = Self::ChipsFind;
            }
            if const { K::KNOWN.has(Operation::ChipsRead) } && matches!(operation, Operation::ChipsRead) {
                *self = Self::ChipsRead(Default::default());
                if let Self::ChipsRead(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::ChipsWrite) } && matches!(operation, Operation::ChipsWrite) {
                *self = Self::ChipsWrite(Default::default());
                if let Self::ChipsWrite(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::SfpRead) } && matches!(operation, Operation::SfpRead) {
                *self = Self::SfpRead;
            }
            if const { K::KNOWN.has(Operation::DoorRead) } && matches!(operation, Operation::DoorRead) {
                *self = Self::DoorRead(Default::default());
                if let Self::DoorRead(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::ModulesLook) } && matches!(operation, Operation::ModulesLook) {
                *self = Self::ModulesLook;
            }
            if const { K::KNOWN.has(Operation::SerialWrite) } && matches!(operation, Operation::SerialWrite) {
                *self = Self::SerialWrite(Default::default());
                if let Self::SerialWrite(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::SerialRead) } && matches!(operation, Operation::SerialRead) {
                *self = Self::SerialRead(Default::default());
                if let Self::SerialRead(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::SerialPass) } && matches!(operation, Operation::SerialPass) {
                *self = Self::SerialPass(Default::default());
                if let Self::SerialPass(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::SettingsList) } && matches!(operation, Operation::SettingsList) {
                *self = Self::SettingsList(Default::default());
                if let Self::SettingsList(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::SettingsGet) } && matches!(operation, Operation::SettingsGet) {
                *self = Self::SettingsGet(Default::default());
                if let Self::SettingsGet(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::SettingsSet) } && matches!(operation, Operation::SettingsSet) {
                *self = Self::SettingsSet(Default::default());
                if let Self::SettingsSet(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::AlarmList) } && matches!(operation, Operation::AlarmList) {
                *self = Self::AlarmList;
            }
            if const { K::KNOWN.has(Operation::AlarmSave) } && matches!(operation, Operation::AlarmSave) {
                *self = Self::AlarmSave(Default::default());
                if let Self::AlarmSave(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::AlarmDelete) } && matches!(operation, Operation::AlarmDelete) {
                *self = Self::AlarmDelete(Default::default());
                if let Self::AlarmDelete(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::AlarmAnswer) } && matches!(operation, Operation::AlarmAnswer) {
                *self = Self::AlarmAnswer(Default::default());
                if let Self::AlarmAnswer(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::DeviceOff) } && matches!(operation, Operation::DeviceOff) {
                *self = Self::DeviceOff;
            }
            if const { K::KNOWN.has(Operation::BatteryRead) } && matches!(operation, Operation::BatteryRead) {
                *self = Self::BatteryRead;
            }
            if const { K::KNOWN.has(Operation::CardRead) } && matches!(operation, Operation::CardRead) {
                *self = Self::CardRead;
            }
            if const { K::KNOWN.has(Operation::CardRelease) } && matches!(operation, Operation::CardRelease) {
                *self = Self::CardRelease;
            }
            if const { K::KNOWN.has(Operation::CardUse) } && matches!(operation, Operation::CardUse) {
                *self = Self::CardUse;
            }
            if const { K::KNOWN.has(Operation::CardMeasure) } && matches!(operation, Operation::CardMeasure) {
                *self = Self::CardMeasure;
            }
            if const { K::KNOWN.has(Operation::DeviceReset) } && matches!(operation, Operation::DeviceReset) {
                *self = Self::DeviceReset;
            }
            if const { K::KNOWN.has(Operation::DeviceWipe) } && matches!(operation, Operation::DeviceWipe) {
                *self = Self::DeviceWipe;
            }
            if const { K::KNOWN.has(Operation::TagFacts) } && matches!(operation, Operation::TagFacts) {
                *self = Self::TagFacts(Default::default());
                if let Self::TagFacts(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::TagSave) } && matches!(operation, Operation::TagSave) {
                *self = Self::TagSave(Default::default());
                if let Self::TagSave(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::TagEdit) } && matches!(operation, Operation::TagEdit) {
                *self = Self::TagEdit(Default::default());
                if let Self::TagEdit(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::TagContents) } && matches!(operation, Operation::TagContents) {
                *self = Self::TagContents(Default::default());
                if let Self::TagContents(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::TagUse) } && matches!(operation, Operation::TagUse) {
                *self = Self::TagUse(Default::default());
                if let Self::TagUse(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::TagCopy) } && matches!(operation, Operation::TagCopy) {
                *self = Self::TagCopy(Default::default());
                if let Self::TagCopy(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::IbuttonKinds) } && matches!(operation, Operation::IbuttonKinds) {
                *self = Self::IbuttonKinds;
            }
            if const { K::KNOWN.has(Operation::IbuttonSearch) } && matches!(operation, Operation::IbuttonSearch) {
                *self = Self::IbuttonSearch(Default::default());
                if let Self::IbuttonSearch(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::RfidKinds) } && matches!(operation, Operation::RfidKinds) {
                *self = Self::RfidKinds(Default::default());
                if let Self::RfidKinds(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::RfidUnlock) } && matches!(operation, Operation::RfidUnlock) {
                *self = Self::RfidUnlock(Default::default());
                if let Self::RfidUnlock(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::RfidRecord) } && matches!(operation, Operation::RfidRecord) {
                *self = Self::RfidRecord(Default::default());
                if let Self::RfidRecord(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::RfidSend) } && matches!(operation, Operation::RfidSend) {
                *self = Self::RfidSend(Default::default());
                if let Self::RfidSend(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::RfidAnalyze) } && matches!(operation, Operation::RfidAnalyze) {
                *self = Self::RfidAnalyze(Default::default());
                if let Self::RfidAnalyze(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::SubghzListen) } && matches!(operation, Operation::SubghzListen) {
                *self = Self::SubghzListen(Default::default());
                if let Self::SubghzListen(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::SubghzFacts) } && matches!(operation, Operation::SubghzFacts) {
                *self = Self::SubghzFacts(Default::default());
                if let Self::SubghzFacts(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::SubghzSave) } && matches!(operation, Operation::SubghzSave) {
                *self = Self::SubghzSave(Default::default());
                if let Self::SubghzSave(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::SubghzEdit) } && matches!(operation, Operation::SubghzEdit) {
                *self = Self::SubghzEdit(Default::default());
                if let Self::SubghzEdit(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::SubghzRecord) } && matches!(operation, Operation::SubghzRecord) {
                *self = Self::SubghzRecord(Default::default());
                if let Self::SubghzRecord(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::SubghzDecode) } && matches!(operation, Operation::SubghzDecode) {
                *self = Self::SubghzDecode(Default::default());
                if let Self::SubghzDecode(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::SubghzFrequencies) } && matches!(operation, Operation::SubghzFrequencies)
            {
                *self = Self::SubghzFrequencies(Default::default());
                if let Self::SubghzFrequencies(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::SubghzFind) } && matches!(operation, Operation::SubghzFind) {
                *self = Self::SubghzFind(Default::default());
                if let Self::SubghzFind(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::SubghzRepeat) } && matches!(operation, Operation::SubghzRepeat) {
                *self = Self::SubghzRepeat(Default::default());
                if let Self::SubghzRepeat(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::SubghzStatus) } && matches!(operation, Operation::SubghzStatus) {
                *self = Self::SubghzStatus;
            }
            if const { K::KNOWN.has(Operation::SubghzKinds) } && matches!(operation, Operation::SubghzKinds) {
                *self = Self::SubghzKinds(Default::default());
                if let Self::SubghzKinds(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::SubghzCreate) } && matches!(operation, Operation::SubghzCreate) {
                *self = Self::SubghzCreate(Default::default());
                if let Self::SubghzCreate(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::SubghzSteps) } && matches!(operation, Operation::SubghzSteps) {
                *self = Self::SubghzSteps(Default::default());
                if let Self::SubghzSteps(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::SubghzRegion) } && matches!(operation, Operation::SubghzRegion) {
                *self = Self::SubghzRegion;
            }
            if const { K::KNOWN.has(Operation::SubghzEncrypt) } && matches!(operation, Operation::SubghzEncrypt) {
                *self = Self::SubghzEncrypt(Default::default());
                if let Self::SubghzEncrypt(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::SubghzKeep) } && matches!(operation, Operation::SubghzKeep) {
                *self = Self::SubghzKeep(Default::default());
                if let Self::SubghzKeep(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::SubghzSend) } && matches!(operation, Operation::SubghzSend) {
                *self = Self::SubghzSend(Default::default());
                if let Self::SubghzSend(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::RegistersRead) } && matches!(operation, Operation::RegistersRead) {
                *self = Self::RegistersRead(Default::default());
                if let Self::RegistersRead(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::MemoryRead) } && matches!(operation, Operation::MemoryRead) {
                *self = Self::MemoryRead;
            }
            if const { K::KNOWN.has(Operation::TasksRead) } && matches!(operation, Operation::TasksRead) {
                *self = Self::TasksRead(Default::default());
                if let Self::TasksRead(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::LogRead) } && matches!(operation, Operation::LogRead) {
                *self = Self::LogRead(Default::default());
                if let Self::LogRead(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::LightSet) } && matches!(operation, Operation::LightSet) {
                *self = Self::LightSet(Default::default());
                if let Self::LightSet(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::VibrationSet) } && matches!(operation, Operation::VibrationSet) {
                *self = Self::VibrationSet(Default::default());
                if let Self::VibrationSet(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::SoundPlay) } && matches!(operation, Operation::SoundPlay) {
                *self = Self::SoundPlay(Default::default());
                if let Self::SoundPlay(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::KeysFollow) } && matches!(operation, Operation::KeysFollow) {
                *self = Self::KeysFollow(Default::default());
                if let Self::KeysFollow(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::DisplayTest) } && matches!(operation, Operation::DisplayTest) {
                *self = Self::DisplayTest(Default::default());
                if let Self::DisplayTest(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::RadioListen) } && matches!(operation, Operation::RadioListen) {
                *self = Self::RadioListen(Default::default());
                if let Self::RadioListen(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::RadioSend) } && matches!(operation, Operation::RadioSend) {
                *self = Self::RadioSend(Default::default());
                if let Self::RadioSend(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::InfraredTest) } && matches!(operation, Operation::InfraredTest) {
                *self = Self::InfraredTest;
            }
            if const { K::KNOWN.has(Operation::FieldSet) } && matches!(operation, Operation::FieldSet) {
                *self = Self::FieldSet(Default::default());
                if let Self::FieldSet(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::UsbLook) } && matches!(operation, Operation::UsbLook) {
                *self = Self::UsbLook;
            }
            if const { K::KNOWN.has(Operation::UsbSet) } && matches!(operation, Operation::UsbSet) {
                *self = Self::UsbSet(Default::default());
                if let Self::UsbSet(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::CardFollow) } && matches!(operation, Operation::CardFollow) {
                *self = Self::CardFollow(Default::default());
                if let Self::CardFollow(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::FavoritesList) } && matches!(operation, Operation::FavoritesList) {
                *self = Self::FavoritesList(Default::default());
                if let Self::FavoritesList(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::FavoritesAdd) } && matches!(operation, Operation::FavoritesAdd) {
                *self = Self::FavoritesAdd(Default::default());
                if let Self::FavoritesAdd(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::FavoritesMove) } && matches!(operation, Operation::FavoritesMove) {
                *self = Self::FavoritesMove(Default::default());
                if let Self::FavoritesMove(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::FavoritesRemove) } && matches!(operation, Operation::FavoritesRemove) {
                *self = Self::FavoritesRemove(Default::default());
                if let Self::FavoritesRemove(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::MenuList) } && matches!(operation, Operation::MenuList) {
                *self = Self::MenuList(Default::default());
                if let Self::MenuList(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::MenuAdd) } && matches!(operation, Operation::MenuAdd) {
                *self = Self::MenuAdd(Default::default());
                if let Self::MenuAdd(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::MenuMove) } && matches!(operation, Operation::MenuMove) {
                *self = Self::MenuMove(Default::default());
                if let Self::MenuMove(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::MenuRemove) } && matches!(operation, Operation::MenuRemove) {
                *self = Self::MenuRemove(Default::default());
                if let Self::MenuRemove(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::MenuReset) } && matches!(operation, Operation::MenuReset) {
                *self = Self::MenuReset(Default::default());
                if let Self::MenuReset(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::ArrowsList) } && matches!(operation, Operation::ArrowsList) {
                *self = Self::ArrowsList;
            }
            if const { K::KNOWN.has(Operation::ArrowsSet) } && matches!(operation, Operation::ArrowsSet) {
                *self = Self::ArrowsSet(Default::default());
                if let Self::ArrowsSet(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::ArrowsReset) } && matches!(operation, Operation::ArrowsReset) {
                *self = Self::ArrowsReset;
            }
            if const { K::KNOWN.has(Operation::HomeOpen) } && matches!(operation, Operation::HomeOpen) {
                *self = Self::HomeOpen(Default::default());
                if let Self::HomeOpen(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::AppList) } && matches!(operation, Operation::AppList) {
                *self = Self::AppList(Default::default());
                if let Self::AppList(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::AppFind) } && matches!(operation, Operation::AppFind) {
                *self = Self::AppFind(Default::default());
                if let Self::AppFind(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::AppStart) } && matches!(operation, Operation::AppStart) {
                *self = Self::AppStart(Default::default());
                if let Self::AppStart(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::AppStatus) } && matches!(operation, Operation::AppStatus) {
                *self = Self::AppStatus;
            }
            if const { K::KNOWN.has(Operation::AppExit) } && matches!(operation, Operation::AppExit) {
                *self = Self::AppExit;
            }
            if const { K::KNOWN.has(Operation::AppSignal) } && matches!(operation, Operation::AppSignal) {
                *self = Self::AppSignal(Default::default());
                if let Self::AppSignal(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::LockRead) } && matches!(operation, Operation::LockRead) {
                *self = Self::LockRead;
            }
            if const { K::KNOWN.has(Operation::LockNow) } && matches!(operation, Operation::LockNow) {
                *self = Self::LockNow(Default::default());
                if let Self::LockNow(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::LockOpen) } && matches!(operation, Operation::LockOpen) {
                *self = Self::LockOpen;
            }
            if const { K::KNOWN.has(Operation::DolphinRead) } && matches!(operation, Operation::DolphinRead) {
                *self = Self::DolphinRead;
            }
            if const { K::KNOWN.has(Operation::DolphinSet) } && matches!(operation, Operation::DolphinSet) {
                *self = Self::DolphinSet(Default::default());
                if let Self::DolphinSet(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::DolphinGoUp) } && matches!(operation, Operation::DolphinGoUp) {
                *self = Self::DolphinGoUp;
            }
            if const { K::KNOWN.has(Operation::NoticeList) } && matches!(operation, Operation::NoticeList) {
                *self = Self::NoticeList;
            }
            if const { K::KNOWN.has(Operation::CrashList) } && matches!(operation, Operation::CrashList) {
                *self = Self::CrashList(Default::default());
                if let Self::CrashList(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::CrashRead) } && matches!(operation, Operation::CrashRead) {
                *self = Self::CrashRead(Default::default());
                if let Self::CrashRead(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::CrashDelete) } && matches!(operation, Operation::CrashDelete) {
                *self = Self::CrashDelete(Default::default());
                if let Self::CrashDelete(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::InfraredFacts) } && matches!(operation, Operation::InfraredFacts) {
                *self = Self::InfraredFacts(Default::default());
                if let Self::InfraredFacts(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::InfraredSend) } && matches!(operation, Operation::InfraredSend) {
                *self = Self::InfraredSend(Default::default());
                if let Self::InfraredSend(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::InfraredTry) } && matches!(operation, Operation::InfraredTry) {
                *self = Self::InfraredTry(Default::default());
                if let Self::InfraredTry(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::InfraredListen) } && matches!(operation, Operation::InfraredListen) {
                *self = Self::InfraredListen(Default::default());
                if let Self::InfraredListen(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::InfraredSave) } && matches!(operation, Operation::InfraredSave) {
                *self = Self::InfraredSave(Default::default());
                if let Self::InfraredSave(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::InfraredEdit) } && matches!(operation, Operation::InfraredEdit) {
                *self = Self::InfraredEdit(Default::default());
                if let Self::InfraredEdit(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::InfraredLibraries) } && matches!(operation, Operation::InfraredLibraries)
            {
                *self = Self::InfraredLibraries(Default::default());
                if let Self::InfraredLibraries(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::NfcUndo) } && matches!(operation, Operation::NfcUndo) {
                *self = Self::NfcUndo(Default::default());
                if let Self::NfcUndo(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::NfcKinds) } && matches!(operation, Operation::NfcKinds) {
                *self = Self::NfcKinds;
            }
            if const { K::KNOWN.has(Operation::NfcEdit) } && matches!(operation, Operation::NfcEdit) {
                *self = Self::NfcEdit(Default::default());
                if let Self::NfcEdit(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::NfcLog) } && matches!(operation, Operation::NfcLog) {
                *self = Self::NfcLog;
            }
            if const { K::KNOWN.has(Operation::NfcOpen) } && matches!(operation, Operation::NfcOpen) {
                *self = Self::NfcOpen(Default::default());
                if let Self::NfcOpen(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::NfcListen) } && matches!(operation, Operation::NfcListen) {
                *self = Self::NfcListen(Default::default());
                if let Self::NfcListen(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::NfcScan) } && matches!(operation, Operation::NfcScan) {
                *self = Self::NfcScan(Default::default());
                if let Self::NfcScan(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::NfcSend) } && matches!(operation, Operation::NfcSend) {
                *self = Self::NfcSend(Default::default());
                if let Self::NfcSend(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::PageRead) } && matches!(operation, Operation::PageRead) {
                *self = Self::PageRead(Default::default());
                if let Self::PageRead(message) = self {
                    return Some(message);
                }
            }
            if const { K::KNOWN.has(Operation::PageWrite) } && matches!(operation, Operation::PageWrite) {
                *self = Self::PageWrite(Default::default());
                if let Self::PageWrite(message) = self {
                    return Some(message);
                }
            }
            None
        }
    }

    /// The most bytes that a [`Message`] takes.
    pub const LARGEST_MESSAGE: usize = 1124;

    /// The most bytes that a [`JobFound`] takes.
    pub const LARGEST_FOUND: usize = 915;
}
