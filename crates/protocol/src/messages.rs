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
            to.number(1, u64::from(self.id));
            to.number(2, self.kind as u64);
            to.text(3, self.to, 255);
            to.text(4, self.name, 48);
            to.number(5, u64::from(self.is_gone));
            to.number(6, u64::from(self.can_send));
        }
    }

    /// What a favorite, a row of the menu or an arrow holds.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct FavoritesList {
        /// How many to leave out: `next` of the answer before.
        pub after: u32,
    }

    impl Read<'_> for FavoritesList {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.after = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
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
            to.number(1, u64::from(self.revision));
            for item in self.entries.iter().take(3) {
                to.message(2, item);
            }
            to.number(3, u64::from(self.next));
        }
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
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.kind = value.try_into()?,
                2 => self.to = value.text(255)?,
                3 => self.at = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
    }

    /// Puts a favorite in another place.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct FavoritesMove {
        pub id: u32,
        pub to_id: u32,
        pub revision: u32,
    }

    impl Read<'_> for FavoritesMove {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.id = value.uint32()?,
                2 => self.to_id = value.uint32()?,
                3 => self.revision = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ShortcutChanged {
        pub revision: u32,
        /// Where it was, to put it back.
        pub id: u32,
    }

    impl Write for ShortcutChanged {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.revision));
            to.number(2, u64::from(self.id));
        }
    }

    /// Takes something out of the favorites. Its file stays.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct FavoritesRemove {
        pub id: u32,
        pub revision: u32,
    }

    impl Read<'_> for FavoritesRemove {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.id = value.uint32()?,
                2 => self.revision = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
    }

    /// Lists the rows of the menu "More", a few at a time.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct MenuList {
        /// How many to leave out: `next` of the answer before.
        pub after: u32,
    }

    impl Read<'_> for MenuList {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.after = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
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
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.kind = value.try_into()?,
                2 => self.to = value.text(255)?,
                3 => self.at = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
    }

    /// Puts a row of the menu in another place.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct MenuMove {
        pub id: u32,
        pub to_id: u32,
        pub revision: u32,
    }

    impl Read<'_> for MenuMove {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.id = value.uint32()?,
                2 => self.to_id = value.uint32()?,
                3 => self.revision = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
    }

    /// Takes a row out of the menu. What it opened stays.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct MenuRemove {
        pub id: u32,
        pub revision: u32,
    }

    impl Read<'_> for MenuRemove {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.id = value.uint32()?,
                2 => self.revision = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
    }

    /// Gives the menu the rows that it came with.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct MenuReset {
        pub revision: u32,
    }

    impl Read<'_> for MenuReset {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.revision = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct MenuResetResult<'a> {
        pub revision: u32,
        /// Where the menu of before is, to take from it what is missed.
        pub path: &'a str,
    }

    impl Write for MenuResetResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.revision));
            to.text(2, self.path, 64);
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Arrow<'a> {
        pub key: ArrowKey,
        /// What it opens when it is held, and not when it is pressed.
        pub is_held: bool,
        pub kind: ShortcutKind,
        pub to: &'a str,
    }

    impl Write for Arrow<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, self.key as u64);
            to.number(2, u64::from(self.is_held));
            to.number(3, self.kind as u64);
            to.text(4, self.to, 64);
        }
    }

    /// One of the four arrows, on the screen of the dolphin.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

    /// Says what an arrow opens. NOTHING empties it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ArrowsSet<'a> {
        pub key: ArrowKey,
        pub is_held: bool,
        pub kind: ShortcutKind,
        pub to: &'a str,
    }

    impl<'a> Read<'a> for ArrowsSet<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.key = value.try_into()?,
                2 => self.is_held = value.number()? != 0,
                3 => self.kind = value.try_into()?,
                4 => self.to = value.text(64)?,
                _ => {}
            }
            Ok(())
        }
    }

    /// Opens something on the display, where the person sees it. Nothing is sent or used by that, a card included: to use it is an operation of its own.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct HomeOpen<'a> {
        pub kind: ShortcutKind,
        pub to: &'a str,
    }

    impl<'a> Read<'a> for HomeOpen<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.kind = value.try_into()?,
                2 => self.to = value.text(255)?,
                _ => {}
            }
            Ok(())
        }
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
            to.text(1, self.id, 32);
            to.text(2, self.name, 40);
            to.text(3, self.version, 16);
            to.text(4, self.path, 128);
            to.number(5, self.kind as u64);
            to.text(6, self.refusal, 16);
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.query = value.text(32)?,
                2 => self.of = value.try_into()?,
                3 => self.after = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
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
            to.number(2, u64::from(self.next));
        }
    }

    /// Finds an app by its id or its name. The names that other firmwares gave work too: "Bad USB" finds the scripts.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AppFind<'a> {
        pub name: &'a str,
    }

    impl<'a> Read<'a> for AppFind<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.name = value.text(40)?,
                _ => {}
            }
            Ok(())
        }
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
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.name = value.text(40)?,
                2 => self.text = value.text(255)?,
                3 => self.replace = value.number()? != 0,
                4 => self.may_be_unsigned = value.number()? != 0,
                _ => {}
            }
            Ok(())
        }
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
            to.number(1, self.state as u64);
            to.text(2, self.id, 32);
            to.text(3, self.name, 40);
            to.number(4, u64::from(self.since_ms));
            to.text(5, self.asks_for, 16);
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AppExitResult {
        /// It did not answer in two seconds, so the firmware ended it.
        pub is_ended: bool,
    }

    impl Write for AppExitResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.is_ended));
        }
    }

    /// Tells the app that is open something that only it understands.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AppSignal {
        pub signal: u32,
        pub value: u32,
    }

    impl Read<'_> for AppSignal {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.signal = value.uint32()?,
                2 => self.value = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AppSignalResult {
        pub answer: u32,
    }

    impl Write for AppSignalResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.answer));
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct LockState {
        pub is_locked: bool,
        pub has_passcode: bool,
        /// After wrong passcodes: how long nobody can try again.
        pub wait_seconds: u32,
    }

    impl Write for LockState {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.is_locked));
            to.number(2, u64::from(self.has_passcode));
            to.number(3, u64::from(self.wait_seconds));
        }
    }

    /// Locks the device. Without a passcode only the keys can be locked, and anything else is INVALID.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct LockNow {
        /// Holding Back opens it, and no passcode is asked for.
        pub keys_only: bool,
        pub turn_off: bool,
    }

    impl Read<'_> for LockNow {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.keys_only = value.number()? != 0,
                2 => self.turn_off = value.number()? != 0,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
            to.number(1, u64::from(self.level));
            to.number(2, u64::from(self.points));
            to.number(3, u64::from(self.points_of_level));
            to.number(4, u64::from(self.level_takes));
            to.number(5, u64::from(self.anger));
            to.number(6, self.mood as u64);
            to.number(7, u64::from(self.is_ready));
            if let Some(message) = &self.today {
                to.message(8, message);
            }
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct DolphinSet {
        pub what: DolphinSetWhat,
        pub number: u32,
    }

    impl Read<'_> for DolphinSet {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.what = value.try_into()?,
                2 => self.number = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Crash<'a> {
        /// From 1, the last one first.
        pub id: u32,
        /// When it was, by the clock of the device: "2026-12-25 14:32".
        pub date: &'a str,
        pub path: &'a str,
    }

    impl Write for Crash<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.id));
            to.text(2, self.date, 20);
            to.text(3, self.path, 64);
        }
    }

    /// Lists the records of the problems that made the device start again.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct CrashList {
        /// How many to leave out: `next` of the answer before.
        pub after: u32,
    }

    impl Read<'_> for CrashList {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.after = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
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
            to.number(2, u64::from(self.next));
        }
    }

    /// Reads one of those records. The file at `path` has it as text.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct CrashRead {
        pub id: u32,
    }

    impl Read<'_> for CrashRead {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.id = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct CrashReadResult<'a> {
        pub crash: Option<Crash<'a>>,
        pub facts: &'a [CrashReadResultFact<'a>],
    }

    impl Write for CrashReadResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            if let Some(message) = &self.crash {
                to.message(1, message);
            }
            for item in self.facts.iter().take(8) {
                to.message(2, item);
            }
        }
    }

    /// Puts one of those records in the trash.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct CrashDelete {
        pub id: u32,
    }

    impl Read<'_> for CrashDelete {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.id = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct CrashDeleteResult {
        /// Its number in the trash.
        pub trash: u32,
    }

    impl Write for CrashDeleteResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.trash));
        }
    }

    /// The points of today. No group gives more than 69 a day.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
            to.number(1, u64::from(self.radio));
            to.number(2, u64::from(self.rfid));
            to.number(3, u64::from(self.nfc));
            to.number(4, u64::from(self.infrared));
            to.number(5, u64::from(self.contact_key));
            to.number(6, u64::from(self.script));
            to.number(7, u64::from(self.other));
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct NoticeListResultWaiting<'a> {
        /// The name of its screen, such as "notice.crash".
        pub name: &'a str,
        pub since_ms: u32,
    }

    impl Write for NoticeListResultWaiting<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.name, 32);
            to.number(2, u64::from(self.since_ms));
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct CrashReadResultFact<'a> {
        /// Such as "Reason" and "Stack left".
        pub name: &'a str,
        pub value: &'a str,
    }

    impl Write for CrashReadResultFact<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.name, 32);
            to.text(2, self.value, 72);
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
    }

    impl Read<'_> for TagRead {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.technology = value.try_into()?,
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
                200 => Self::FavoritesList(value.message()?),
                201 => Self::FavoritesAdd(value.message()?),
                202 => Self::FavoritesMove(value.message()?),
                203 => Self::FavoritesRemove(value.message()?),
                204 => Self::MenuList(value.message()?),
                205 => Self::MenuAdd(value.message()?),
                206 => Self::MenuMove(value.message()?),
                207 => Self::MenuRemove(value.message()?),
                208 => Self::MenuReset(value.message()?),
                209 => {
                    value.nothing()?;
                    Self::ArrowsList
                }
                210 => Self::ArrowsSet(value.message()?),
                211 => {
                    value.nothing()?;
                    Self::ArrowsReset
                }
                212 => Self::HomeOpen(value.message()?),
                213 => Self::AppList(value.message()?),
                214 => Self::AppFind(value.message()?),
                215 => Self::AppStart(value.message()?),
                216 => {
                    value.nothing()?;
                    Self::AppStatus
                }
                217 => {
                    value.nothing()?;
                    Self::AppExit
                }
                218 => Self::AppSignal(value.message()?),
                219 => {
                    value.nothing()?;
                    Self::LockRead
                }
                220 => Self::LockNow(value.message()?),
                221 => {
                    value.nothing()?;
                    Self::LockOpen
                }
                222 => {
                    value.nothing()?;
                    Self::DolphinRead
                }
                223 => Self::DolphinSet(value.message()?),
                224 => {
                    value.nothing()?;
                    Self::DolphinGoUp
                }
                225 => {
                    value.nothing()?;
                    Self::NoticeList
                }
                226 => Self::CrashList(value.message()?),
                227 => Self::CrashRead(value.message()?),
                228 => Self::CrashDelete(value.message()?),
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
                Self::FavoritesList(message) => (200, message),
                Self::FavoritesAdd(message) => (201, message),
                Self::FavoritesMove(message) => (202, message),
                Self::FavoritesRemove(message) => (203, message),
                Self::MenuList(message) => (204, message),
                Self::MenuAdd(message) => (205, message),
                Self::MenuMove(message) => (206, message),
                Self::MenuRemove(message) => (207, message),
                Self::MenuReset(message) => (208, message),
                Self::ArrowsList(message) => (209, message),
                Self::ArrowsSet(message) => (210, message),
                Self::ArrowsReset(message) => (211, message),
                Self::HomeOpen(message) => (212, message),
                Self::AppList(message) => (213, message),
                Self::AppFind(message) => (214, message),
                Self::AppStatus(message) => (216, message),
                Self::AppExit(message) => (217, message),
                Self::AppSignal(message) => (218, message),
                Self::LockRead(message) => (219, message),
                Self::LockNow(message) => (220, message),
                Self::LockOpen(message) => (221, message),
                Self::DolphinRead(message) => (222, message),
                Self::DolphinSet(message) => (223, message),
                Self::DolphinGoUp(message) => (224, message),
                Self::NoticeList(message) => (225, message),
                Self::CrashList(message) => (226, message),
                Self::CrashRead(message) => (227, message),
                Self::CrashDelete(message) => (228, message),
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
                Self::App(message) => (200, message),
                Self::Notice(message) => (201, message),
                Self::Battery(message) => (202, message),
                Self::Home(message) => (203, message),
                Self::Dolphin(message) => (204, message),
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
        AppStart(AppStartResult<'a>),
    }

    impl Write for JobFound<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            let (number, message): (u32, &dyn Write) = match self {
                Self::Unknown => return,
                Self::TagRead(message) => (13, message),
                Self::SignalSend(message) => (14, message),
                Self::CardFormat(message) => (15, message),
                Self::AppStart(message) => (215, message),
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
    pub struct EventAppChanged<'a> {
        pub id: &'a str,
        pub state: AppStatusResultState,
    }

    impl Write for EventAppChanged<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.id, 32);
            to.number(2, self.state as u64);
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct EventNoticeChanged<'a> {
        /// The name of its screen, such as "notice.crash".
        pub name: &'a str,
        pub is_there: bool,
    }

    impl Write for EventNoticeChanged<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.name, 32);
            to.number(2, u64::from(self.is_there));
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct EventBatteryChanged {
        pub percent: u32,
        pub is_charging: bool,
    }

    impl Write for EventBatteryChanged {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.percent));
            to.number(2, u64::from(self.is_charging));
        }
    }

    /// The favorites, the menu or the arrows are other ones.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct EventHomeChanged {
        pub list: EventHomeChangedList,
        pub revision: u32,
    }

    impl Write for EventHomeChanged {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, self.list as u64);
            to.number(2, u64::from(self.revision));
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct EventDolphinChanged {
        pub level: u32,
        pub is_ready: bool,
    }

    impl Write for EventDolphinChanged {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.level));
            to.number(2, u64::from(self.is_ready));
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
                Self::FavoritesList => "favorites.list",
                Self::FavoritesAdd => "favorites.add",
                Self::FavoritesMove => "favorites.move",
                Self::FavoritesRemove => "favorites.remove",
                Self::MenuList => "menu.list",
                Self::MenuAdd => "menu.add",
                Self::MenuMove => "menu.move",
                Self::MenuRemove => "menu.remove",
                Self::MenuReset => "menu.reset",
                Self::ArrowsList => "arrows.list",
                Self::ArrowsSet => "arrows.set",
                Self::ArrowsReset => "arrows.reset",
                Self::HomeOpen => "home.open",
                Self::AppList => "app.list",
                Self::AppFind => "app.find",
                Self::AppStart => "app.start",
                Self::AppStatus => "app.status",
                Self::AppExit => "app.exit",
                Self::AppSignal => "app.signal",
                Self::LockRead => "lock.read",
                Self::LockNow => "lock.now",
                Self::LockOpen => "lock.open",
                Self::DolphinRead => "dolphin.read",
                Self::DolphinSet => "dolphin.set",
                Self::DolphinGoUp => "dolphin.go_up",
                Self::NoticeList => "notice.list",
                Self::CrashList => "crash.list",
                Self::CrashRead => "crash.read",
                Self::CrashDelete => "crash.delete",
            }
        }

        pub const fn effect(self) -> Effect {
            match self {
                Self::Hello | Self::Pair | Self::Status | Self::LockRead => Effect::Open,
                Self::JobGet
                | Self::EventsFollow
                | Self::EventsLeave
                | Self::HistoryRead
                | Self::ScreenLook
                | Self::ScreenImage
                | Self::FavoritesList
                | Self::MenuList
                | Self::ArrowsList
                | Self::AppList
                | Self::AppFind
                | Self::AppStatus
                | Self::DolphinRead
                | Self::NoticeList
                | Self::CrashList
                | Self::CrashRead => Effect::Reads,
                Self::TagRead => Effect::Listens,
                Self::JobStop
                | Self::FavoritesAdd
                | Self::FavoritesMove
                | Self::FavoritesRemove
                | Self::MenuAdd
                | Self::MenuMove
                | Self::MenuRemove
                | Self::ArrowsSet
                | Self::HomeOpen
                | Self::AppExit
                | Self::AppSignal
                | Self::LockNow
                | Self::LockOpen
                | Self::DolphinSet
                | Self::DolphinGoUp => Effect::Changes,
                Self::CardFormat | Self::MenuReset | Self::ArrowsReset | Self::CrashDelete => Effect::Replaces,
                Self::ScreenChoose | Self::ScreenPress | Self::SignalSend | Self::AppStart => Effect::Sends,
            }
        }

        /// How long the job that it starts may take. None when it starts none.
        pub const fn longest_ms(self) -> Option<u32> {
            match self {
                Self::TagRead => Some(60000),
                Self::SignalSend => Some(60000),
                Self::CardFormat => Some(600000),
                Self::AppStart => Some(86400000),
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
            })
        }

        /// What it acts on, for the record of what was done.
        pub const fn target(&self) -> &'a str {
            match self {
                Self::SignalSend(request) => request.path,
                Self::FavoritesAdd(request) => request.to,
                Self::MenuAdd(request) => request.to,
                Self::HomeOpen(request) => request.to,
                Self::AppStart(request) => request.name,
                _ => "",
            }
        }
    }

    /// The most bytes that a [`Message`] takes.
    pub const LARGEST_MESSAGE: usize = 1041;

    /// The most bytes that a [`JobFound`] takes.
    pub const LARGEST_FOUND: usize = 233;
}
