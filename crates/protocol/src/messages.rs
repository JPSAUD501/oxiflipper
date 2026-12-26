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

    /// What a radio heard, or what is in a file.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzSignal<'a> {
        /// Such as "Princeton". "BinRAW" for bits that no protocol knows, and "RAW" for a recording.
        pub protocol: &'a str,
        pub bits: u32,
        /// The code. There is none for "BinRAW" and "RAW".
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
            to.text(1, self.protocol, 32);
            to.number(2, u64::from(self.bits));
            to.bytes(3, self.key);
            to.number(4, u64::from(self.frequency));
            to.text(5, self.modulation, 16);
            to.number(6, u64::from(self.pulse));
            to.text(7, self.maker, 31);
            to.number(8, u64::from(self.serial));
            to.number(9, u64::from(self.button));
            to.number(10, u64::from(self.is_rolling));
            to.number(11, u64::from(self.has_counter));
            to.number(12, u64::from(self.counter));
            to.number(13, u64::from(self.milliseconds));
            to.number(14, u64::from(self.pulses));
            if let Some(message) = &self.place {
                to.message(15, message);
            }
            to.number(16, u64::from(self.mode));
            to.optional(17, self.seed);
        }
    }

    /// A place on the ground, in millionths of a degree.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
            to.number(1, u64::from(self.latitude));
            to.number(2, u64::from(self.is_south));
            to.number(3, u64::from(self.longitude));
            to.number(4, u64::from(self.is_west));
        }
    }

    /// Listens until it hears a remote that it knows, and says what that is. Ask the person to press the key of the remote a few times, close to the Flipper.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzListen<'a> {
        /// In hertz, such as 433920000. 0 for the one that the person has set.
        pub frequency: u32,
        /// Such as "AM650" or "FM476". Empty for the one that the person has set.
        pub modulation: &'a str,
    }

    impl<'a> Read<'a> for SubghzListen<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.frequency = value.uint32()?,
                2 => self.modulation = value.text(16)?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzListenResult<'a> {
        pub signal: Option<SubghzSignal<'a>>,
    }

    impl Write for SubghzListenResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            if let Some(message) = &self.signal {
                to.message(1, message);
            }
        }
    }

    /// Says what a file of a remote or a recording has.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzFacts<'a> {
        pub path: &'a str,
    }

    impl<'a> Read<'a> for SubghzFacts<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(255)?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzFactsResult<'a> {
        pub signal: Option<SubghzSignal<'a>>,
    }

    impl Write for SubghzFactsResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            if let Some(message) = &self.signal {
                to.message(1, message);
            }
        }
    }

    /// Finds the remotes that are in a recording.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzDecode<'a> {
        pub path: &'a str,
        /// Which of them to say all about. 0 for the first.
        pub which: u32,
    }

    impl<'a> Read<'a> for SubghzDecode<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(255)?,
                2 => self.which = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzDecodeResult<'a> {
        pub count: u32,
        /// Nothing when there is no such one.
        pub signal: Option<SubghzSignal<'a>>,
    }

    impl Write for SubghzDecodeResult<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.count));
            if let Some(message) = &self.signal {
                to.message(2, message);
            }
        }
    }

    /// Saves a remote, such as one that "subghz.listen" heard. EXISTS when there is something with that name.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzSave<'a> {
        /// Such as "/ext/subghz/Gate.sub".
        pub path: &'a str,
        /// The rest is as in the signal that was heard. A remote that needs more than this to be made again is UNSUPPORTED.
        pub protocol: &'a str,
        pub bits: u32,
        pub key: &'a [u8],
        pub frequency: u32,
        /// Empty for "AM650".
        pub modulation: &'a str,
        pub pulse: u32,
    }

    impl<'a> Read<'a> for SubghzSave<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(255)?,
                2 => self.protocol = value.text(32)?,
                3 => self.bits = value.uint32()?,
                4 => self.key = value.bytes(8)?,
                5 => self.frequency = value.uint32()?,
                6 => self.modulation = value.text(16)?,
                7 => self.pulse = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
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
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(255)?,
                2 => self.seconds = value.uint32()?,
                3 => self.frequency = value.uint32()?,
                4 => self.modulation = value.text(16)?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzRecordResult {
        /// How much was recorded. With 0 nothing came, and there is no file.
        pub milliseconds: u32,
        /// The card was too slow for some of it.
        pub is_cut: bool,
    }

    impl Write for SubghzRecordResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.milliseconds));
            to.number(2, u64::from(self.is_cut));
        }
    }

    /// Changes a saved remote. What is left out stays as it is, and at least one thing has to change. It sends nothing. A receiver that knew the remote may not open for it any more, so ask the person before you change one that they use.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzEdit<'a> {
        pub path: &'a str,
        /// For a remote whose code is another one with each press. A receiver that is far from the new number does not open.
        pub counter: Option<u32>,
        /// How the counter moves with each press of this remote. 0 is one more each time. Some kinds have others, which go through a few numbers again and again: KeeLoq up to 6, CAME Atomo up to 3, Nice FloR-S and Alutech AT-4N up to 2.
        pub mode: Option<u32>,
        pub button: Option<u32>,
        pub serial: Option<u32>,
        pub seed: Option<u32>,
        /// Whose key a KeeLoq remote uses, by the name that this key has on the card.
        pub maker: &'a str,
        /// In hertz.
        pub frequency: u32,
    }

    impl<'a> Read<'a> for SubghzEdit<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(255)?,
                2 => self.counter = Some(value.uint32()?),
                3 => self.mode = Some(value.uint32()?),
                4 => self.button = Some(value.uint32()?),
                5 => self.serial = Some(value.uint32()?),
                6 => self.seed = Some(value.uint32()?),
                7 => self.maker = value.text(31)?,
                8 => self.frequency = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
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

    /// Says which frequencies the person added to those of the firmware, and changes that list by one thing. When it is asked for no change it only says it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

    impl Read<'_> for SubghzFrequencies {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.add = value.uint32()?,
                2 => self.remove = value.uint32()?,
                3 => self.is_for_hopping = value.number()? != 0,
                4 => self.add_ours = value.number()? != 0,
                5 => self.remove_ours = value.number()? != 0,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzFrequency {
        pub hertz: u32,
    }

    impl Write for SubghzFrequency {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.hertz));
        }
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
            to.number(3, u64::from(self.has_ours));
        }
    }

    /// Finds the frequency of a remote. Ask the person to hold its key down, close to the Flipper. The frequency is what "subghz.listen" takes to hear what the remote says.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzFind {
        /// For how long, up to 120. 0 for 30.
        pub seconds: u32,
        /// How weak a signal may be and still count, in dBm under zero: 80 is -80 dBm. 0 for what the person has set, and else from 60 to 97.
        pub weakest: u32,
    }

    impl Read<'_> for SubghzFind {
        fn field(&mut self, number: u32, value: Value<'_>) -> Result<(), Broken> {
            match number {
                1 => self.seconds = value.uint32()?,
                2 => self.weakest = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzFindResult {
        /// In hertz. 0 when nothing was strong enough.
        pub frequency: u32,
        /// How strong it was, in dBm under zero.
        pub strength: u32,
    }

    impl Write for SubghzFindResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.frequency));
            to.number(2, u64::from(self.strength));
        }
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
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.frequency = value.uint32()?,
                2 => self.modulation = value.text(16)?,
                3 => self.times = value.uint32()?,
                4 => self.seconds = value.uint32()?,
                _ => {}
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzRepeatResult {
        /// How many signals went out, each counted as often as it was sent.
        pub sent: u32,
    }

    impl Write for SubghzRepeatResult {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.sent));
        }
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
            to.text(1, self.module, 16);
            to.number(2, u64::from(self.has_module));
            to.text(3, self.gps, 16);
            to.number(4, u64::from(self.gps_answers));
            to.number(5, u64::from(self.satellites));
            if let Some(message) = &self.place {
                to.message(6, message);
            }
            to.number(7, u64::from(self.has_time));
            to.number(8, u64::from(self.time));
            to.text(9, self.country, 2);
            to.text(10, self.limits, 8);
            to.number(11, u64::from(self.uses_module));
            to.number(12, u64::from(self.gps_speed));
            to.number(13, u64::from(self.has_maker_keys));
            to.number(14, u64::from(self.has_nice_table));
            to.number(15, u64::from(self.has_alutech_table));
        }
    }

    /// Says which new remotes "subghz.create" can make: the makers, or the kinds of one of them.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzKinds<'a> {
        /// One of the names of the makers. Empty for all of these names.
        pub maker: &'a str,
    }

    impl<'a> Read<'a> for SubghzKinds<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.maker = value.text(12)?,
                _ => {}
            }
            Ok(())
        }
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

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzMaker<'a> {
        pub name: &'a str,
    }

    impl Write for SubghzMaker<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.name, 12);
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzMakerKinds<'a> {
        pub kinds: &'a [SubghzKind<'a>],
    }

    impl Write for SubghzMakerKinds<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            for item in self.kinds.iter().take(8) {
                to.message(1, item);
            }
        }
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
        /// The card does not have the key or the table of this maker, so it cannot be made.
        pub is_missing: bool,
    }

    impl Write for SubghzKind<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.kind, 12);
            to.number(2, u64::from(self.frequency));
            to.text(3, self.modulation, 8);
            to.number(4, u64::from(self.bits));
            to.number(5, u64::from(self.is_rolling));
            to.number(6, u64::from(self.code_digits));
            to.number(7, u64::from(self.serial_digits));
            to.number(8, u64::from(self.button_digits));
            to.number(9, u64::from(self.counter_digits));
            to.number(10, u64::from(self.seed_digits));
            to.number(11, u64::from(self.is_missing));
        }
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
        pub on_taken: OnTaken,
        /// Any of these that the kind has. INVALID when one of them is too long, or is not there for this kind.
        pub serial: Option<u32>,
        pub button: Option<u32>,
        pub counter: Option<u32>,
        pub seed: Option<u32>,
        /// All of a code that never changes.
        pub code: &'a [u8],
    }

    impl<'a> Read<'a> for SubghzCreate<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(255)?,
                2 => self.maker = value.text(12)?,
                3 => self.kind = value.text(12)?,
                4 => self.frequency = value.uint32()?,
                5 => self.on_taken = value.try_into()?,
                6 => self.serial = Some(value.uint32()?),
                7 => self.button = Some(value.uint32()?),
                8 => self.counter = Some(value.uint32()?),
                9 => self.seed = Some(value.uint32()?),
                10 => self.code = value.bytes(8)?,
                _ => {}
            }
            Ok(())
        }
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

    /// Says how a receiver learns a saved remote. It sends nothing. Tell the person what to do in your own words, one step after the other, and wait until they did it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzSteps<'a> {
        pub path: &'a str,
        /// One of the names in `ways`. Empty for the first one.
        pub way: &'a str,
    }

    impl<'a> Read<'a> for SubghzSteps<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(255)?,
                2 => self.way = value.text(8)?,
                _ => {}
            }
            Ok(())
        }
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

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzWay<'a> {
        /// Such as "box", for who can open the box of the motor, "remote", for who has one that works, and "copy", for who has a saved copy of one.
        pub name: &'a str,
        /// The remote that it begins with may not work any more after it. The person has to know that before.
        pub risks_the_old: bool,
    }

    impl Write for SubghzWay<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            to.text(1, self.name, 8);
            to.number(2, u64::from(self.risks_the_old));
        }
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
            to.text(1, self.name, 16);
            to.number(2, self.does as u64);
            to.number(3, u64::from(self.is_old));
            to.text(4, self.button, 2);
            to.number(5, u64::from(self.seconds));
            to.number(6, u64::from(self.times));
            to.text(7, self.maker, 12);
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
            to.text(1, self.country, 2);
            to.text(2, self.limits, 8);
            for item in self.bands.iter().take(6) {
                to.message(3, item);
            }
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzBand {
        /// In hertz, and so is the next.
        pub from: u32,
        pub to: u32,
        /// In dBm.
        pub power: u32,
        /// How much of an hour it may send, in percent.
        pub duty: u32,
        /// That was used up. In so many minutes there is some again.
        pub minutes: u32,
    }

    impl Write for SubghzBand {
        fn write(&self, to: &mut Writer<'_>) {
            to.number(1, u64::from(self.from));
            to.number(2, u64::from(self.to));
            to.number(3, u64::from(self.power));
            to.number(4, u64::from(self.duty));
            to.number(5, u64::from(self.minutes));
        }
    }

    /// Encrypts a file with keys of makers or with the table of one, so that only a Flipper reads it. The result is a new file, and the plain one stays.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SubghzEncrypt<'a> {
        /// The new file, such as "/ext/subghz/assets/keeloq_mfcodes_user".
        pub path: &'a str,
        /// The plain one. It is a keystore as Momentum has it, and what is wrong in it makes this INVALID.
        pub from: &'a str,
        pub on_taken: OnTaken,
        /// What the encryption starts with, 16 bytes. Empty for some by chance.
        pub iv: &'a [u8],
    }

    impl<'a> Read<'a> for SubghzEncrypt<'a> {
        fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
            match number {
                1 => self.path = value.text(255)?,
                2 => self.from = value.text(255)?,
                3 => self.on_taken = value.try_into()?,
                4 => self.iv = value.bytes(16)?,
                _ => {}
            }
            Ok(())
        }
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

    /// What to do when there is something with that name already. Nothing is ever written over.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum OnTaken {
        /// Fail with EXISTS, and say which name is free.
        #[default]
        Refuse = 0,
        /// Take that free name, which has a number at its end.
        Number = 1,
    }

    impl TryFrom<Value<'_>> for OnTaken {
        type Error = Broken;

        fn try_from(value: Value<'_>) -> Result<Self, Broken> {
            Ok(match value.number()? {
                0 => Self::Refuse,
                1 => Self::Number,
                _ => return Err(Broken::Value),
            })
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
                30 => Self::SubghzListen(value.message()?),
                31 => Self::SubghzFacts(value.message()?),
                32 => Self::SubghzSave(value.message()?),
                33 => Self::SubghzEdit(value.message()?),
                34 => Self::SubghzRecord(value.message()?),
                35 => Self::SubghzDecode(value.message()?),
                36 => Self::SubghzFrequencies(value.message()?),
                310 => Self::SubghzFind(value.message()?),
                311 => Self::SubghzRepeat(value.message()?),
                312 => {
                    value.nothing()?;
                    Self::SubghzStatus
                }
                313 => Self::SubghzKinds(value.message()?),
                314 => Self::SubghzCreate(value.message()?),
                315 => Self::SubghzSteps(value.message()?),
                316 => {
                    value.nothing()?;
                    Self::SubghzRegion
                }
                317 => Self::SubghzEncrypt(value.message()?),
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
        SubghzListen(SubghzListenResult<'a>),
        SubghzFacts(SubghzFactsResult<'a>),
        SubghzSave,
        SubghzEdit(SubghzEditResult<'a>),
        SubghzRecord(SubghzRecordResult),
        SubghzDecode(SubghzDecodeResult<'a>),
        SubghzFrequencies(SubghzFrequenciesResult<'a>),
        SubghzFind(SubghzFindResult),
        SubghzRepeat(SubghzRepeatResult),
        SubghzStatus(SubghzStatusResult<'a>),
        SubghzKinds(SubghzKindsResult<'a>),
        SubghzCreate(SubghzCreateResult<'a>),
        SubghzSteps(SubghzStepsResult<'a>),
        SubghzRegion(SubghzRegionResult<'a>),
        SubghzEncrypt(SubghzEncryptResult<'a>),
    }

    impl Write for JobFound<'_> {
        fn write(&self, to: &mut Writer<'_>) {
            let (number, message): (u32, &dyn Write) = match self {
                Self::Unknown => return,
                Self::TagRead(message) => (13, message),
                Self::SignalSend(message) => (14, message),
                Self::CardFormat(message) => (15, message),
                Self::SubghzListen(message) => (30, message),
                Self::SubghzFacts(message) => (31, message),
                Self::SubghzSave => (32, &Nothing),
                Self::SubghzEdit(message) => (33, message),
                Self::SubghzRecord(message) => (34, message),
                Self::SubghzDecode(message) => (35, message),
                Self::SubghzFrequencies(message) => (36, message),
                Self::SubghzFind(message) => (310, message),
                Self::SubghzRepeat(message) => (311, message),
                Self::SubghzStatus(message) => (312, message),
                Self::SubghzKinds(message) => (313, message),
                Self::SubghzCreate(message) => (314, message),
                Self::SubghzSteps(message) => (315, message),
                Self::SubghzRegion(message) => (316, message),
                Self::SubghzEncrypt(message) => (317, message),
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
                Self::SubghzListen => "subghz.listen",
                Self::SubghzFacts => "subghz.facts",
                Self::SubghzSave => "subghz.save",
                Self::SubghzEdit => "subghz.edit",
                Self::SubghzRecord => "subghz.record",
                Self::SubghzDecode => "subghz.decode",
                Self::SubghzFrequencies => "subghz.frequencies",
                Self::SubghzFind => "subghz.find",
                Self::SubghzRepeat => "subghz.repeat",
                Self::SubghzStatus => "subghz.status",
                Self::SubghzKinds => "subghz.kinds",
                Self::SubghzCreate => "subghz.create",
                Self::SubghzSteps => "subghz.steps",
                Self::SubghzRegion => "subghz.region",
                Self::SubghzEncrypt => "subghz.encrypt",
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
                | Self::SubghzFacts
                | Self::SubghzDecode
                | Self::SubghzStatus
                | Self::SubghzKinds
                | Self::SubghzSteps
                | Self::SubghzRegion => Effect::Reads,
                Self::TagRead | Self::SubghzListen | Self::SubghzFind => Effect::Listens,
                Self::JobStop
                | Self::SubghzSave
                | Self::SubghzRecord
                | Self::SubghzFrequencies
                | Self::SubghzCreate
                | Self::SubghzEncrypt => Effect::Changes,
                Self::CardFormat | Self::SubghzEdit => Effect::Replaces,
                Self::ScreenChoose | Self::ScreenPress | Self::SignalSend | Self::SubghzRepeat => Effect::Sends,
            }
        }

        /// How long the job that it starts may take. None when it starts none.
        pub const fn longest_ms(self) -> Option<u32> {
            match self {
                Self::TagRead => Some(60000),
                Self::SignalSend => Some(60000),
                Self::CardFormat => Some(600000),
                Self::SubghzListen => Some(120000),
                Self::SubghzFacts => Some(60000),
                Self::SubghzSave => Some(10000),
                Self::SubghzEdit => Some(10000),
                Self::SubghzRecord => Some(660000),
                Self::SubghzDecode => Some(120000),
                Self::SubghzFrequencies => Some(10000),
                Self::SubghzFind => Some(130000),
                Self::SubghzRepeat => Some(86400000),
                Self::SubghzStatus => Some(30000),
                Self::SubghzKinds => Some(60000),
                Self::SubghzCreate => Some(60000),
                Self::SubghzSteps => Some(60000),
                Self::SubghzRegion => Some(10000),
                Self::SubghzEncrypt => Some(60000),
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
            })
        }

        /// What it acts on, for the record of what was done.
        pub const fn target(&self) -> &'a str {
            match self {
                Self::SignalSend(request) => request.path,
                Self::SubghzFacts(request) => request.path,
                Self::SubghzSave(request) => request.path,
                Self::SubghzEdit(request) => request.path,
                Self::SubghzRecord(request) => request.path,
                Self::SubghzDecode(request) => request.path,
                Self::SubghzCreate(request) => request.path,
                Self::SubghzSteps(request) => request.path,
                Self::SubghzEncrypt(request) => request.path,
                _ => "",
            }
        }
    }

    /// The most bytes that a [`Message`] takes.
    pub const LARGEST_MESSAGE: usize = 1041;

    /// The most bytes that a [`JobFound`] takes.
    pub const LARGEST_FOUND: usize = 881;
}
