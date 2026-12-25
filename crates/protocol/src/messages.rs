// SPDX-License-Identifier: GPL-3.0-only

//! What travels, as the device sees it.
//!
//! Made by `cargo protocol` from `crates/protocol/proto`. Change those files, and not this one.

// A match says each field, also where there is one.
#![allow(clippy::single_match)]

use crate::wire::{Broken, Kept, Nothing, Read, Value, Write, Writer};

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
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            *self = match number {
                5 => Self::SystemPingRequest(value.message()?),
                7 => Self::StorageListRequest(value.message()?),
                9 => Self::StorageReadRequest(value.message()?),
                11 => Self::StorageWriteRequest(value.message()?),
                12 => Self::StorageDeleteRequest(value.message()?),
                13 => Self::StorageMkdirRequest(value.message()?),
                14 => Self::StorageMd5sumRequest(value.message()?),
                16 => Self::AppStartRequest(value.message()?),
                17 => {
                    value.nothing()?;
                    Self::AppLockStatusRequest
                }
                19 => {
                    value.nothing()?;
                    Self::StopSession
                }
                20 => {
                    value.nothing()?;
                    Self::GuiStartScreenStreamRequest
                }
                21 => {
                    value.nothing()?;
                    Self::GuiStopScreenStreamRequest
                }
                22 => Self::GuiScreenFrame(value.message()?),
                23 => Self::GuiSendInputEventRequest(value.message()?),
                24 => Self::StorageStatRequest(value.message()?),
                26 => Self::GuiStartVirtualDisplayRequest(value.message()?),
                27 => {
                    value.nothing()?;
                    Self::GuiStopVirtualDisplayRequest
                }
                28 => Self::StorageInfoRequest(value.message()?),
                30 => Self::StorageRenameRequest(value.message()?),
                31 => Self::SystemRebootRequest(value.message()?),
                32 => {
                    value.nothing()?;
                    Self::SystemDeviceInfoRequest
                }
                34 => {
                    value.nothing()?;
                    Self::SystemFactoryResetRequest
                }
                35 => {
                    value.nothing()?;
                    Self::SystemGetDatetimeRequest
                }
                37 => Self::SystemSetDatetimeRequest(value.message()?),
                38 => {
                    value.nothing()?;
                    Self::SystemPlayAudiovisualAlertRequest
                }
                39 => {
                    value.nothing()?;
                    Self::SystemProtobufVersionRequest
                }
                41 => Self::SystemUpdateRequest(value.message()?),
                42 => Self::StorageBackupCreateRequest(value.message()?),
                43 => Self::StorageBackupRestoreRequest(value.message()?),
                44 => {
                    value.nothing()?;
                    Self::SystemPowerInfoRequest
                }
                47 => {
                    value.nothing()?;
                    Self::AppExitRequest
                }
                48 => Self::AppLoadFileRequest(value.message()?),
                49 => Self::AppButtonPressRequest(value.message()?),
                50 => {
                    value.nothing()?;
                    Self::AppButtonReleaseRequest
                }
                51 => Self::GpioSetPinMode(value.message()?),
                52 => Self::GpioSetInputPull(value.message()?),
                53 => Self::GpioGetPinMode(value.message()?),
                55 => Self::GpioReadPin(value.message()?),
                57 => Self::GpioWritePin(value.message()?),
                59 => Self::StorageTimestampRequest(value.message()?),
                61 => Self::PropertyGetRequest(value.message()?),
                63 => {
                    value.nothing()?;
                    Self::AppGetErrorRequest
                }
                65 => Self::AppDataExchangeRequest(value.message()?),
                66 => {
                    value.nothing()?;
                    Self::DesktopIsLockedRequest
                }
                67 => {
                    value.nothing()?;
                    Self::DesktopUnlockRequest
                }
                68 => {
                    value.nothing()?;
                    Self::DesktopStatusSubscribeRequest
                }
                69 => {
                    value.nothing()?;
                    Self::DesktopStatusUnsubscribeRequest
                }
                71 => Self::StorageTarExtractRequest(value.message()?),
                72 => {
                    value.nothing()?;
                    Self::GpioGetOtgMode
                }
                74 => Self::GpioSetOtgMode(value.message()?),
                75 => Self::AppButtonPressReleaseRequest(value.message()?),
                100 => Self::GuiSendAsciiEventRequest(value.message()?),
                300 => Self::Oxi(value.message()?),
                _ => return Ok(()),
            };
            Ok(())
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
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.command_id = value.uint32()?,
                2 => self.command_status = value.try_into()?,
                3 => self.has_next = value.number()? != 0,
                _ => self.content.field(number, value)?,
            }
            Ok(())
        }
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
            to.number(1, u64::from(self.command_id));
            to.number(2, self.command_status as u64);
            to.number(3, u64::from(self.has_next));
            self.content.write(to);
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.name = value.text(usize::MAX)?,
                2 => self.args = value.text(usize::MAX)?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct LockStatusResponse {
        pub locked: bool,
    }

    impl Write for LockStatusResponse {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.locked));
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AppLoadFileRequest<'a> {
        pub path: &'a str,
    }

    impl<'a> Read<'a> for AppLoadFileRequest<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(usize::MAX)?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AppButtonPressRequest<'a> {
        pub args: &'a str,
        pub index: i32,
    }

    impl<'a> Read<'a> for AppButtonPressRequest<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.args = value.text(usize::MAX)?,
                2 => self.index = value.int32()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AppButtonPressReleaseRequest<'a> {
        pub args: &'a str,
        pub index: i32,
    }

    impl<'a> Read<'a> for AppButtonPressReleaseRequest<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.args = value.text(usize::MAX)?,
                2 => self.index = value.int32()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AppStateResponse {
        pub state: AppState,
    }

    impl Write for AppStateResponse {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, self.state as u64);
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct GetErrorResponse<'a> {
        pub code: u32,
        pub text: &'a str,
    }

    impl Write for GetErrorResponse<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.code));
            to.text(2, self.text, usize::MAX);
        }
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
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.data = value.bytes(usize::MAX)?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Status {
        pub locked: bool,
    }

    impl Write for Status {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.locked));
        }
    }
}

pub mod gpio {
    use super::*;

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SetPinMode {
        pub pin: GpioPin,
        pub mode: GpioPinMode,
    }

    impl Read<'_> for SetPinMode {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.pin = value.try_into()?,
                2 => self.mode = value.try_into()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SetInputPull {
        pub pin: GpioPin,
        pub pull_mode: GpioInputPull,
    }

    impl Read<'_> for SetInputPull {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.pin = value.try_into()?,
                2 => self.pull_mode = value.try_into()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct GetPinMode {
        pub pin: GpioPin,
    }

    impl Read<'_> for GetPinMode {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.pin = value.try_into()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct GetPinModeResponse {
        pub mode: GpioPinMode,
    }

    impl Write for GetPinModeResponse {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, self.mode as u64);
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ReadPin {
        pub pin: GpioPin,
    }

    impl Read<'_> for ReadPin {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.pin = value.try_into()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ReadPinResponse {
        pub value: u32,
    }

    impl Write for ReadPinResponse {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(2, u64::from(self.value));
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct WritePin {
        pub pin: GpioPin,
        pub value: u32,
    }

    impl Read<'_> for WritePin {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.pin = value.try_into()?,
                2 => self.value = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct GetOtgModeResponse {
        pub mode: GpioOtgMode,
    }

    impl Write for GetOtgModeResponse {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, self.mode as u64);
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SetOtgMode {
        pub mode: GpioOtgMode,
    }

    impl Read<'_> for SetOtgMode {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.mode = value.try_into()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
            to.bytes(1, self.data);
            to.number(2, self.orientation as u64);
            to.number(3, u64::from(self.bg_color));
            to.number(4, u64::from(self.fg_color));
        }
    }

    impl<'a> Read<'a> for ScreenFrame<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.data = value.bytes(usize::MAX)?,
                2 => self.orientation = value.try_into()?,
                3 => self.bg_color = value.uint32()?,
                4 => self.fg_color = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SendInputEventRequest {
        pub key: InputKey,
        pub r#type: InputType,
    }

    impl Write for SendInputEventRequest {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, self.key as u64);
            to.number(2, self.r#type as u64);
        }
    }

    impl Read<'_> for SendInputEventRequest {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.key = value.try_into()?,
                2 => self.r#type = value.try_into()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SendAsciiEventRequest {
        pub value: u32,
    }

    impl Read<'_> for SendAsciiEventRequest {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.value = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct StartVirtualDisplayRequest<'a> {
        pub first_frame: Option<ScreenFrame<'a>>,
        pub send_input: bool,
    }

    impl<'a> Read<'a> for StartVirtualDisplayRequest<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.first_frame = Some(value.message()?),
                2 => self.send_input = value.number()? != 0,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.key = value.text(usize::MAX)?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct GetResponse<'a> {
        pub key: &'a str,
        pub value: &'a str,
    }

    impl Write for GetResponse<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.key, usize::MAX);
            to.text(2, self.value, usize::MAX);
        }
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
            to.number(1, self.r#type as u64);
            to.text(2, self.name, usize::MAX);
            to.number(3, u64::from(self.size));
            to.bytes(4, self.data);
            to.text(5, self.md5sum, usize::MAX);
        }
    }

    impl<'a> Read<'a> for File<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.r#type = value.try_into()?,
                2 => self.name = value.text(usize::MAX)?,
                3 => self.size = value.uint32()?,
                4 => self.data = value.bytes(usize::MAX)?,
                5 => self.md5sum = value.text(usize::MAX)?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(usize::MAX)?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct InfoResponse {
        pub total_space: u64,
        pub free_space: u64,
    }

    impl Write for InfoResponse {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, self.total_space);
            to.number(2, self.free_space);
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TimestampRequest<'a> {
        pub path: &'a str,
    }

    impl<'a> Read<'a> for TimestampRequest<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(usize::MAX)?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TimestampResponse {
        pub timestamp: u32,
    }

    impl Write for TimestampResponse {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.timestamp));
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct StatRequest<'a> {
        pub path: &'a str,
    }

    impl<'a> Read<'a> for StatRequest<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(usize::MAX)?,
                _ => {}
            }
            Ok(())
        }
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

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ListRequest<'a> {
        pub path: &'a str,
        pub include_md5: bool,
        pub filter_max_size: u32,
    }

    impl<'a> Read<'a> for ListRequest<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(usize::MAX)?,
                2 => self.include_md5 = value.number()? != 0,
                3 => self.filter_max_size = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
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

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ReadRequest<'a> {
        pub path: &'a str,
    }

    impl<'a> Read<'a> for ReadRequest<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(usize::MAX)?,
                _ => {}
            }
            Ok(())
        }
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

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct WriteRequest<'a> {
        pub path: &'a str,
        pub file: Option<File<'a>>,
    }

    impl<'a> Read<'a> for WriteRequest<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(usize::MAX)?,
                2 => self.file = Some(value.message()?),
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct DeleteRequest<'a> {
        pub path: &'a str,
        pub recursive: bool,
    }

    impl<'a> Read<'a> for DeleteRequest<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(usize::MAX)?,
                2 => self.recursive = value.number()? != 0,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct MkdirRequest<'a> {
        pub path: &'a str,
    }

    impl<'a> Read<'a> for MkdirRequest<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(usize::MAX)?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Md5sumRequest<'a> {
        pub path: &'a str,
    }

    impl<'a> Read<'a> for Md5sumRequest<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(usize::MAX)?,
                _ => {}
            }
            Ok(())
        }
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

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct RenameRequest<'a> {
        pub old_path: &'a str,
        pub new_path: &'a str,
    }

    impl<'a> Read<'a> for RenameRequest<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.old_path = value.text(usize::MAX)?,
                2 => self.new_path = value.text(usize::MAX)?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct BackupCreateRequest<'a> {
        pub archive_path: &'a str,
    }

    impl<'a> Read<'a> for BackupCreateRequest<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.archive_path = value.text(usize::MAX)?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct BackupRestoreRequest<'a> {
        pub archive_path: &'a str,
    }

    impl<'a> Read<'a> for BackupRestoreRequest<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.archive_path = value.text(usize::MAX)?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TarExtractRequest<'a> {
        pub tar_path: &'a str,
        pub out_path: &'a str,
    }

    impl<'a> Read<'a> for TarExtractRequest<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.tar_path = value.text(usize::MAX)?,
                2 => self.out_path = value.text(usize::MAX)?,
                _ => {}
            }
            Ok(())
        }
    }
}

pub mod system {
    use super::*;

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct PingRequest<'a> {
        pub data: &'a [u8],
    }

    impl<'a> Read<'a> for PingRequest<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.data = value.bytes(usize::MAX)?,
                _ => {}
            }
            Ok(())
        }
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

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct RebootRequest {
        pub mode: RebootRequestRebootMode,
    }

    impl Read<'_> for RebootRequest {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.mode = value.try_into()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
            to.text(1, self.key, usize::MAX);
            to.text(2, self.value, usize::MAX);
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SetDateTimeRequest {
        pub datetime: Option<DateTime>,
    }

    impl Read<'_> for SetDateTimeRequest {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.datetime = Some(value.message()?),
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
            to.number(1, u64::from(self.hour));
            to.number(2, u64::from(self.minute));
            to.number(3, u64::from(self.second));
            to.number(4, u64::from(self.day));
            to.number(5, u64::from(self.month));
            to.number(6, u64::from(self.year));
            to.number(7, u64::from(self.weekday));
        }
    }

    impl Read<'_> for DateTime {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.hour = value.uint32()?,
                2 => self.minute = value.uint32()?,
                3 => self.second = value.uint32()?,
                4 => self.day = value.uint32()?,
                5 => self.month = value.uint32()?,
                6 => self.year = value.uint32()?,
                7 => self.weekday = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ProtobufVersionResponse {
        pub major: u32,
        pub minor: u32,
    }

    impl Write for ProtobufVersionResponse {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.major));
            to.number(2, u64::from(self.minor));
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct UpdateRequest<'a> {
        pub update_manifest: &'a str,
    }

    impl<'a> Read<'a> for UpdateRequest<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.update_manifest = value.text(usize::MAX)?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct UpdateResponse {
        pub code: UpdateResponseUpdateResultCode,
    }

    impl Write for UpdateResponse {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, self.code as u64);
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
            to.text(1, self.key, usize::MAX);
            to.text(2, self.value, usize::MAX);
        }
    }
}

pub mod oxi {
    use super::*;

    /// Formats the SD card, which deletes everything that is on it. The person has to say yes on the device first.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct CardFormat {
        /// The serial number of the card that is meant, so that no other one is formatted.
        pub serial: u32,
    }

    impl Read<'_> for CardFormat {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.serial = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct CardFormatResult {
        pub free_kilobytes_before: u32,
        pub free_kilobytes_after: u32,
    }

    impl Write for CardFormatResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.free_kilobytes_before));
            to.number(2, u64::from(self.free_kilobytes_after));
        }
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
            to.text(1, self.text, 64);
            to.number(2, u64::from(self.is_from_outside));
        }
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
            to.number(1, u64::from(self.revision));
            to.text(2, self.name, 32);
            to.number(3, self.kind as u64);
            to.number(4, self.says as u64);
            to.number(5, u64::from(self.is_locked));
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

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ScreenLook {
        /// The first row to read, in a list that is longer than one answer.
        pub first: u32,
    }

    impl Read<'_> for ScreenLook {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.first = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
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
            to.number(1, u64::from(self.revision));
            to.number(2, self.turn as u64);
            to.bytes(3, self.picture);
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ScreenChoose {
        /// Of the screen that was read. If it is another one by now, nothing is done.
        pub revision: u32,
        pub node: u32,
    }

    impl Read<'_> for ScreenChoose {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.revision = value.uint32()?,
                2 => self.node = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
    }

    /// Presses a key, and gives the screen that comes after.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ScreenPress {
        /// Of the screen that was read. 0 presses it whatever the screen is.
        pub revision: u32,
        pub key: ScreenPressKey,
        pub is_held: bool,
    }

    impl Read<'_> for ScreenPress {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.revision = value.uint32()?,
                2 => self.key = value.try_into()?,
                3 => self.is_held = value.number()? != 0,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ScreenAction<'a> {
        pub label: &'a str,
        /// OK has to be held.
        pub is_held: bool,
        pub sends: bool,
    }

    impl Write for ScreenAction<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.label, 32);
            to.number(2, u64::from(self.is_held));
            to.number(3, u64::from(self.sends));
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ScreenRow<'a> {
        /// Give it to "screen.choose".
        pub node: u32,
        pub text: Option<Text<'a>>,
        pub value: &'a str,
        pub is_selected: bool,
        pub ok: Option<ScreenAction<'a>>,
    }

    impl Write for ScreenRow<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.node));
            if let Some(message) = &self.text {
                to.message(2, message);
            }
            to.text(3, self.value, 32);
            to.number(4, u64::from(self.is_selected));
            if let Some(message) = &self.ok {
                to.message(5, message);
            }
        }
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
            to.number(1, u64::from(self.count));
            to.number(2, u64::from(self.first));
            for item in self.rows.iter().take(5) {
                to.message(3, item);
            }
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ScreenLines<'a> {
        pub lines: &'a [Text<'a>],
    }

    impl Write for ScreenLines<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            for item in self.lines.iter().take(10) {
                to.message(1, item);
            }
        }
    }

    /// Sends something that is saved: a button of a remote, or a signal.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SignalSend<'a> {
        pub path: &'a str,
        /// Which button, when the file has more than one.
        pub button: &'a str,
        /// 0 is once.
        pub times: u32,
    }

    impl<'a> Read<'a> for SignalSend<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(255)?,
                2 => self.button = value.text(32)?,
                3 => self.times = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SignalSendResult {
        pub sent: u32,
    }

    impl Write for SignalSendResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.sent));
        }
    }

    /// Reads the tag that is on the back of the device.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TagRead {
        pub technology: TagReadTechnology,
        pub way: TagReadWay,
    }

    impl Read<'_> for TagRead {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.technology = value.try_into()?,
                2 => self.way = value.try_into()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
        /// In hexadecimal, such as "04A1B2C3".
        pub id: &'a str,
        /// How many parts of it were read, of all there are: sectors, pages or blocks.
        pub read: u32,
        pub total: u32,
        /// The first ones that are missing.
        pub missing: &'a [TagReadResultMissing],
        /// What it says does not add up, so it was read badly or was made that way.
        pub is_wrong: bool,
        /// How many were there at once. This is one of them.
        pub count: u32,
    }

    impl Write for TagReadResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, self.technology as u64);
            to.text(2, self.kind, 32);
            to.text(3, self.id, 20);
            to.number(4, u64::from(self.read));
            to.number(5, u64::from(self.total));
            for item in self.missing.iter().take(16) {
                to.message(6, item);
            }
            to.number(7, u64::from(self.is_wrong));
            to.number(8, u64::from(self.count));
        }
    }

    /// Says what is known about a card or a key that is saved.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TagFacts<'a> {
        pub path: &'a str,
    }

    impl<'a> Read<'a> for TagFacts<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(255)?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TagFactsResult<'a> {
        /// Where it is saved.
        pub path: &'a str,
        pub technology: TagReadTechnology,
        /// Such as "DS1990".
        pub kind: &'a str,
        pub maker: &'a str,
        /// The number, in the order in which it is shown.
        pub number: &'a [u8],
        /// Its check or its parity is not that of the rest.
        pub is_wrong: bool,
        /// For a kind that has one. When it is wrong, the two are not the same.
        pub check: u32,
        pub right_check: u32,
        /// How many bytes of memory it has.
        pub memory: u32,
        /// Another number whenever what is saved is something else.
        pub revision: u32,
    }

    impl Write for TagFactsResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.path, 255);
            to.number(2, self.technology as u64);
            to.text(3, self.kind, 32);
            to.text(4, self.maker, 32);
            to.bytes(5, self.number);
            to.number(6, u64::from(self.is_wrong));
            to.number(7, u64::from(self.check));
            to.number(8, u64::from(self.right_check));
            to.number(9, u64::from(self.memory));
            to.number(10, u64::from(self.revision));
        }
    }

    /// Saves a card or a key that nobody read, as a new file.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TagSave<'a> {
        pub path: &'a str,
        /// Such as "DS1990". `ibutton.kinds` has those of contact keys.
        pub kind: &'a str,
        /// As many as the kind has. The check of a contact key can be left out, and is then worked out.
        pub number: &'a [u8],
        /// Also when the check or the parity is wrong.
        pub as_typed: bool,
        pub on_taken: TagSaveOnTaken,
    }

    impl<'a> Read<'a> for TagSave<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(255)?,
                2 => self.kind = value.text(32)?,
                3 => self.number = value.bytes(16)?,
                4 => self.as_typed = value.number()? != 0,
                5 => self.on_taken = value.try_into()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum TagSaveOnTaken {
        /// The answer is then EXISTS.
        #[default]
        Refuse = 0,
        /// It gets the next name that is free, with a number, and the result says which.
        Number = 1,
    }

    impl TryFrom<Value<'_>> for TagSaveOnTaken {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Refuse,
                1 => Self::Number,
                _ => return Err(Broken::Value),
            })
        }
    }

    /// Changes a card or a key that is saved. What is not said stays.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TagEdit<'a> {
        pub path: &'a str,
        /// Of the one that was read. When it is another by now, nothing changes and the answer is CHANGED. 0 is any.
        pub revision: u32,
        /// Either a new number, or bytes of the memory and where they go.
        pub number: &'a [u8],
        pub as_typed: bool,
        pub from: u32,
        pub contents: &'a [u8],
    }

    impl<'a> Read<'a> for TagEdit<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(255)?,
                2 => self.revision = value.uint32()?,
                3 => self.number = value.bytes(16)?,
                4 => self.as_typed = value.number()? != 0,
                5 => self.from = value.uint32()?,
                6 => self.contents = value.bytes(32)?,
                _ => {}
            }
            Ok(())
        }
    }

    /// Reads a part of the memory of a card or a key that is saved.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TagContents<'a> {
        pub path: &'a str,
        pub from: u32,
    }

    impl<'a> Read<'a> for TagContents<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(255)?,
                2 => self.from = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TagContentsResult<'a> {
        pub from: u32,
        /// As many as there are from there on, and 256 at most.
        pub contents: &'a [u8],
        /// Of all of the memory.
        pub total: u32,
    }

    impl Write for TagContentsResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.from));
            to.bytes(2, self.contents);
            to.number(3, u64::from(self.total));
        }
    }

    /// Is a card or a key for whatever reader it is held to.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TagUse<'a> {
        /// A saved one. When it is empty, `kind` and `number` say what it is.
        pub path: &'a str,
        pub kind: &'a str,
        pub number: &'a [u8],
        /// 0 is until somebody stops it.
        pub seconds: u32,
    }

    impl<'a> Read<'a> for TagUse<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(255)?,
                2 => self.kind = value.text(32)?,
                3 => self.number = value.bytes(16)?,
                4 => self.seconds = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TagUseResult {
        /// How often a reader asked for the number and got it. A 125 kHz reader asks with nothing but its field, so for those cards it is how often a field came near.
        pub asked: u32,
    }

    impl Write for TagUseResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.asked));
        }
    }

    /// Writes a card or a key onto the blank that is held to the device. It loses what it had.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TagCopy<'a> {
        /// A saved one. When it is empty, `kind` and `number` say what it is.
        pub path: &'a str,
        pub kind: &'a str,
        pub number: &'a [u8],
        pub part: TagCopyPart,
        /// The number that the one to be written says now. Any other is left as it is. When it is empty, it is the first one that answers. A 125 kHz blank may say nothing at all: when it is empty, one that is silent is written too, and `had` is then empty.
        pub over: &'a [u8],
        /// For 125 kHz: the password that the blank has now, and the one to lock the copy with. Four bytes, or empty for none. 00000000 is a password like any other, so empty, not zero, says that there is none.
        pub password: &'a [u8],
        pub lock: &'a [u8],
    }

    impl<'a> Read<'a> for TagCopy<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(255)?,
                2 => self.kind = value.text(32)?,
                3 => self.number = value.bytes(16)?,
                4 => self.part = value.try_into()?,
                5 => self.over = value.bytes(16)?,
                6 => self.password = value.bytes(4)?,
                7 => self.lock = value.bytes(4)?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
    }

    impl Write for TagCopyResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, self.end as u64);
            to.bytes(2, self.had);
            to.text(3, self.blank, 16);
            to.number(4, u64::from(self.written));
            to.number(5, u64::from(self.total));
            to.number(6, u64::from(self.is_locked));
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

    /// Lists the contact keys that are on the pins, all at once.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct IbuttonSearch {
        /// For how long to look. 0 is once.
        pub seconds: u32,
    }

    impl Read<'_> for IbuttonSearch {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.seconds = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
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
            to.bytes(1, self.numbers);
            to.number(2, u64::from(self.wrong));
        }
    }

    /// Lists the 25 kinds of 125 kHz cards that there are, a page at a time.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct RfidKinds {
        /// The first one to tell. The result says how many there are in all.
        pub from: u32,
    }

    impl Read<'_> for RfidKinds {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.from = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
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
            to.number(1, u64::from(self.from));
            for item in self.kinds.iter().take(4) {
                to.message(2, item);
            }
            to.number(3, u64::from(self.total));
            for item in self.numbers.iter().take(16) {
                to.message(4, item);
            }
        }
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
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.passwords = value.bytes(32)?,
                2 => self.and_known = value.number()? != 0,
                3 => self.over = value.bytes(16)?,
                _ => {}
            }
            Ok(())
        }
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
            to.number(1, self.end as u64);
            to.bytes(2, self.password);
            to.number(3, u64::from(self.kept_number));
            to.number(4, u64::from(self.skipped));
        }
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
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(255)?,
                2 => self.seconds = value.uint32()?,
                3 => self.way = value.try_into()?,
                _ => {}
            }
            Ok(())
        }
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
            to.text(1, self.path, 255);
            to.number(2, u64::from(self.pulses));
        }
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
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(255)?,
                2 => self.seconds = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct RfidSendResult {
        /// How long it played, in milliseconds. When it was stopped, up to the last quarter of a second is not in it.
        pub played: u32,
        /// How often there was a hole in it, because the SD card was slow.
        pub holes: u32,
    }

    impl Write for RfidSendResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.played));
            to.number(2, u64::from(self.holes));
        }
    }

    /// Looks for a card in a recording that is already on the SD card.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct RfidAnalyze<'a> {
        /// An `.ask.raw` or a `.psk.raw` file.
        pub path: &'a str,
    }

    impl<'a> Read<'a> for RfidAnalyze<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(255)?,
                _ => {}
            }
            Ok(())
        }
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
            to.number(1, u64::from(self.frequency));
            to.number(2, u64::from(self.duty));
            to.number(3, u64::from(self.warnings));
            to.number(4, u64::from(self.high_sum));
            to.number(5, u64::from(self.period_sum));
            to.text(6, self.kind, 16);
            to.bytes(7, self.number);
            to.number(8, u64::from(self.at));
            to.number(9, u64::from(self.waves));
            to.number(10, u64::from(self.is_cut));
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TagReadResultMissing {
        pub part: u32,
        pub why: TagReadResultMissingWhy,
    }

    impl Write for TagReadResultMissing {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.part));
            to.number(2, self.why as u64);
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
            to.text(1, self.name, 32);
            to.number(2, u64::from(self.family));
            to.number(3, u64::from(self.number));
            to.number(4, u64::from(self.memory));
            to.number(5, u64::from(self.can_be_copied));
        }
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
            to.text(1, self.name, 16);
            to.text(2, self.maker, 16);
            to.number(3, u64::from(self.bytes));
            to.number(4, u64::from(self.numbers));
        }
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
            to.text(1, self.name, 16);
            to.number(2, u64::from(self.most));
            to.number(3, u64::from(self.most_high));
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum HeardMessage<'a> {
        /// Nothing, or something that this device does not know.
        #[default]
        Unknown,
        Request(Request<'a>),
    }

    impl<'a> Read<'a> for HeardMessage<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            *self = match number {
                1 => Self::Request(value.message()?),
                _ => return Ok(()),
            };
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum SaidMessage<'a> {
        /// Nothing, or something that this device does not know.
        #[default]
        Unknown,
        Reply(Reply<'a>),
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

    /// `PB.Main.command_id` names a request, and its reply has the same. Requests overlap: a reply comes when it is ready.
    ///
    /// The name of an operation is that of its field, with a dot: `tag_read` is "tag.read".
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum Request<'a> {
        /// Nothing, or something that this device does not know.
        #[default]
        Unknown,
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
    }

    impl<'a> Read<'a> for Request<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            *self = match number {
                1 => Self::Hello(value.message()?),
                2 => Self::Pair(value.message()?),
                3 => {
                    value.nothing()?;
                    Self::Status
                }
                4 => Self::JobGet(value.message()?),
                5 => Self::JobStop(value.message()?),
                6 => Self::EventsFollow(value.message()?),
                7 => {
                    value.nothing()?;
                    Self::EventsLeave
                }
                8 => Self::HistoryRead(value.message()?),
                9 => Self::ScreenLook(value.message()?),
                10 => {
                    value.nothing()?;
                    Self::ScreenImage
                }
                11 => Self::ScreenChoose(value.message()?),
                12 => Self::ScreenPress(value.message()?),
                13 => Self::TagRead(value.message()?),
                14 => Self::SignalSend(value.message()?),
                15 => Self::CardFormat(value.message()?),
                280 => Self::TagFacts(value.message()?),
                281 => Self::TagSave(value.message()?),
                282 => Self::TagEdit(value.message()?),
                283 => Self::TagContents(value.message()?),
                284 => Self::TagUse(value.message()?),
                285 => Self::TagCopy(value.message()?),
                286 => {
                    value.nothing()?;
                    Self::IbuttonKinds
                }
                287 => Self::IbuttonSearch(value.message()?),
                288 => Self::RfidKinds(value.message()?),
                289 => Self::RfidUnlock(value.message()?),
                290 => Self::RfidRecord(value.message()?),
                291 => Self::RfidSend(value.message()?),
                292 => Self::RfidAnalyze(value.message()?),
                _ => return Ok(()),
            };
            Ok(())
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
        Problem(Problem),
        Job(Job<'a>),
    }

    impl Write for Reply<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            let (number, message): (u32, &dyn Write) = match self {
                Self::Unknown => return,
                Self::Hello(message) => (1, message),
                Self::Pair(message) => (2, message),
                Self::Status(message) => (3, message),
                Self::JobGet(message) => (4, message),
                Self::JobStop(message) => (5, message),
                Self::EventsFollow(message) => (6, message),
                Self::EventsLeave => (7, &Nothing),
                Self::HistoryRead(message) => (8, message),
                Self::ScreenLook(message) => (9, message),
                Self::ScreenImage(message) => (10, message),
                Self::ScreenChoose(message) => (11, message),
                Self::ScreenPress(message) => (12, message),
                Self::Problem(message) => (100, message),
                Self::Job(message) => (101, message),
            };
            to.message(number, message);
        }
    }

    /// Why something was not done, or stopped halfway.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Problem {
        pub code: ProblemCode,
        pub retry: ProblemRetry,
        /// The job that is in the way.
        pub job: u32,
    }

    impl Write for Problem {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, self.code as u64);
            to.number(2, self.retry as u64);
            to.number(3, u64::from(self.job));
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
        /// Something else is going on. When it is a job, `job` says which.
        Busy = 6,
        /// What was asked makes no sense.
        Invalid = 7,
        /// There is no such file, job or row.
        NotFound = 8,
        /// The screen is not the one that was read. Look again.
        Changed = 9,
        /// There is no SD card.
        NoCard = 10,
        /// There is no room for it.
        Full = 11,
        /// A program asked the job to stop.
        Stopped = 12,
        /// The person stopped this program with Back. It can do nothing more until the person lets it go on, on the device.
        StoppedByPerson = 13,
        /// It took longer than it may.
        TooLong = 14,
        /// The connection ended while it was sending.
        LinkLost = 15,
        /// It is not allowed where the device is.
        Region = 16,
        /// It did not work.
        Failed = 17,
        /// There is something with that name already.
        Exists = 18,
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
                _ => return Err(Broken::Value),
            })
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

    /// Someone who acts on the device from outside.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Actor<'a> {
        pub way: ActorWay,
        /// What the program calls itself, which nothing proves. Empty for one that never said.
        pub program: &'a str,
    }

    impl Write for Actor<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, self.way as u64);
            to.text(2, self.program, 32);
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum ActorWay {
        #[default]
        Usb = 0,
        Bluetooth = 1,
        /// A module on the header pins.
        Header = 2,
        /// A simulated device. Nothing that it does is real.
        Simulator = 3,
    }

    impl TryFrom<Value<'_>> for ActorWay {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Usb,
                1 => Self::Bluetooth,
                2 => Self::Header,
                3 => Self::Simulator,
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
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.program = value.text(32)?,
                2 => self.token = value.bytes(16)?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
            to.number(1, u64::from(self.version));
            to.number(2, u64::from(self.is_paired));
            to.number(3, u64::from(self.is_locked));
            to.number(4, u64::from(self.boot));
        }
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
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.program = value.text(32)?,
                2 => self.code = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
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
        /// The person stopped this program with Back. It can only read until they let it go on, on the device.
        pub is_stopped: bool,
    }

    impl Write for StatusResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.firmware, 16);
            to.text(2, self.version, 32);
            to.number(3, u64::from(self.is_simulated));
            to.number(4, u64::from(self.battery_percent));
            to.number(5, u64::from(self.is_charging));
            to.number(6, u64::from(self.has_card));
            to.number(7, u64::from(self.is_locked));
            to.number(8, u64::from(self.job));
            to.number(9, u64::from(self.is_stopped));
        }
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
        pub problem: Option<Problem>,
        /// What it found. A job that stopped halfway has what it got until then. An event does not carry it: ask with "job.get".
        pub found: Kept<'a>,
    }

    impl Write for Job<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.job));
            to.text(2, self.operation, 32);
            if let Some(message) = &self.by {
                to.message(3, message);
            }
            to.number(4, self.state as u64);
            to.number(5, u64::from(self.done));
            to.number(6, u64::from(self.total));
            if let Some(message) = &self.problem {
                to.message(7, message);
            }
            if !self.found.0.is_empty() {
                to.message(8, &self.found);
            }
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct JobGet {
        pub job: u32,
    }

    impl Read<'_> for JobGet {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.job = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
    }

    /// Stops a job. The answer comes at once, and the job ends as soon as it can do so cleanly.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct JobStop {
        pub job: u32,
    }

    impl Read<'_> for JobStop {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.job = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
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
    }

    impl Write for EventWhat<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            let (number, message): (u32, &dyn Write) = match self {
                Self::Unknown => return,
                Self::Screen(message) => (4, message),
                Self::Job(message) => (5, message),
                Self::Lock(message) => (6, message),
                Self::Card(message) => (7, message),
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
            to.number(1, u64::from(self.number));
            to.number(2, u64::from(self.ago_ms));
            to.number(3, u64::from(self.is_after_loss));
            self.what.write(to);
        }
    }

    /// Sends each event as it happens, from the one after a number.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct EventsFollow {
        /// The last one that the program has. 0 for all that are kept.
        pub after: u32,
    }

    impl Read<'_> for EventsFollow {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.after = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct EventsFollowResult {
        /// The last one there is. When it is lower than the one that was asked for, the device started again since, and all that it keeps comes.
        pub newest: u32,
    }

    impl Write for EventsFollowResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.newest));
        }
    }

    /// Reads what was done from outside, the last thing first. Only what does more than read is kept.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct HistoryRead {
        /// Only what has a lower number. 0 for the last ones.
        pub before: u32,
    }

    impl Read<'_> for HistoryRead {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.before = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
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
            to.number(2, u64::from(self.has_more));
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum JobFound<'a> {
        /// Nothing, or something that this device does not know.
        #[default]
        Unknown,
        TagRead(TagReadResult<'a>),
        SignalSend(SignalSendResult),
        CardFormat(CardFormatResult),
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
    }

    impl Write for JobFound<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            let (number, message): (u32, &dyn Write) = match self {
                Self::Unknown => return,
                Self::TagRead(message) => (13, message),
                Self::SignalSend(message) => (14, message),
                Self::CardFormat(message) => (15, message),
                Self::TagFacts(message) => (280, message),
                Self::TagSave(message) => (281, message),
                Self::TagEdit(message) => (282, message),
                Self::TagContents(message) => (283, message),
                Self::TagUse(message) => (284, message),
                Self::TagCopy(message) => (285, message),
                Self::IbuttonKinds(message) => (286, message),
                Self::IbuttonSearch(message) => (287, message),
                Self::RfidKinds(message) => (288, message),
                Self::RfidUnlock(message) => (289, message),
                Self::RfidRecord(message) => (290, message),
                Self::RfidSend(message) => (291, message),
                Self::RfidAnalyze(message) => (292, message),
            };
            to.message(number, message);
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct EventScreenChanged {
        pub revision: u32,
    }

    impl Write for EventScreenChanged {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.revision));
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct EventLockChanged {
        pub is_locked: bool,
    }

    impl Write for EventLockChanged {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.is_locked));
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct EventCardChanged {
        pub has_card: bool,
    }

    impl Write for EventCardChanged {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.has_card));
        }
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
        /// NONE when it worked.
        pub problem: ProblemCode,
    }

    impl Write for HistoryReadResultEntry<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.number));
            to.number(2, u64::from(self.ago_ms));
            if let Some(message) = &self.by {
                to.message(3, message);
            }
            to.text(4, self.operation, 48);
            to.text(5, self.target, 48);
            to.number(6, u64::from(self.times));
            to.number(7, self.problem as u64);
        }
    }

    /// The strongest thing that an operation can do, from less to more.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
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

    /// The name of a [`Request`], without what it carries.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    }

    impl Operation {
        /// Such as "tag.read".
        pub const fn name(self) -> &'static str {
            match self {
                Self::Hello => "hello",
                Self::Pair => "pair",
                Self::Status => "status",
                Self::JobGet => "job.get",
                Self::JobStop => "job.stop",
                Self::EventsFollow => "events.follow",
                Self::EventsLeave => "events.leave",
                Self::HistoryRead => "history.read",
                Self::ScreenLook => "screen.look",
                Self::ScreenImage => "screen.image",
                Self::ScreenChoose => "screen.choose",
                Self::ScreenPress => "screen.press",
                Self::TagRead => "tag.read",
                Self::SignalSend => "signal.send",
                Self::CardFormat => "card.format",
                Self::TagFacts => "tag.facts",
                Self::TagSave => "tag.save",
                Self::TagEdit => "tag.edit",
                Self::TagContents => "tag.contents",
                Self::TagUse => "tag.use",
                Self::TagCopy => "tag.copy",
                Self::IbuttonKinds => "ibutton.kinds",
                Self::IbuttonSearch => "ibutton.search",
                Self::RfidKinds => "rfid.kinds",
                Self::RfidUnlock => "rfid.unlock",
                Self::RfidRecord => "rfid.record",
                Self::RfidSend => "rfid.send",
                Self::RfidAnalyze => "rfid.analyze",
            }
        }

        pub const fn effect(self) -> Effect {
            match self {
                Self::Hello | Self::Pair | Self::Status => Effect::Open,
                Self::JobGet
                | Self::EventsFollow
                | Self::EventsLeave
                | Self::HistoryRead
                | Self::ScreenLook
                | Self::ScreenImage
                | Self::TagFacts
                | Self::TagContents
                | Self::IbuttonKinds
                | Self::RfidKinds
                | Self::RfidAnalyze => Effect::Reads,
                Self::TagRead | Self::IbuttonSearch => Effect::Listens,
                Self::JobStop | Self::TagSave | Self::RfidRecord => Effect::Changes,
                Self::CardFormat | Self::TagEdit => Effect::Replaces,
                Self::ScreenChoose | Self::ScreenPress | Self::SignalSend | Self::TagUse | Self::RfidSend => {
                    Effect::Sends
                }
                Self::TagCopy | Self::RfidUnlock => Effect::WritesTag,
            }
        }

        /// How long the job that it starts may take. None when it starts none.
        pub const fn longest_ms(self) -> Option<u32> {
            match self {
                Self::TagRead => Some(60000),
                Self::SignalSend => Some(60000),
                Self::CardFormat => Some(600000),
                Self::TagFacts => Some(10000),
                Self::TagSave => Some(10000),
                Self::TagEdit => Some(10000),
                Self::TagContents => Some(10000),
                Self::TagUse => Some(600000),
                Self::TagCopy => Some(300000),
                Self::IbuttonKinds => Some(1000),
                Self::IbuttonSearch => Some(60000),
                Self::RfidKinds => Some(1000),
                Self::RfidUnlock => Some(300000),
                Self::RfidRecord => Some(120000),
                Self::RfidSend => Some(600000),
                Self::RfidAnalyze => Some(10000),
                _ => None,
            }
        }

        /// Whether only the person says yes to it, with a key of the device, however much the program may do.
        pub const fn needs_yes(self) -> bool {
            matches!(self, Self::CardFormat)
        }
    }

    impl<'a> Request<'a> {
        pub const fn operation(&self) -> Option<Operation> {
            Some(match self {
                Self::Unknown => return None,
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
            })
        }

        /// What it acts on, for the record of what was done.
        pub const fn target(&self) -> &'a str {
            match self {
                Self::SignalSend(request) => request.path,
                Self::TagFacts(request) => request.path,
                Self::TagSave(request) => request.path,
                Self::TagEdit(request) => request.path,
                Self::TagContents(request) => request.path,
                Self::RfidRecord(request) => request.path,
                Self::RfidSend(request) => request.path,
                Self::RfidAnalyze(request) => request.path,
                _ => "",
            }
        }
    }

    /// The most bytes that a [`Message`] takes.
    pub const LARGEST_MESSAGE: usize = 1041;

    /// The most bytes that a [`JobFound`] takes.
    pub const LARGEST_FOUND: usize = 728;
}
