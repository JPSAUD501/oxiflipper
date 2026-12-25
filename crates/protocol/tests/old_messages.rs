// SPDX-License-Identifier: GPL-3.0-only

//! Every message of the old protocol against the bytes that Momentum's own definitions give for it.

use oxiflipper_protocol::{
    Frame, Inbox, Outbox, app, desktop, gpio, gui,
    pb::{CommandStatus, HeardMain, HeardMainContent as Heard, SaidMain, SaidMainContent as Said},
    property, read, storage, system,
};

/// What is in `old_messages.txt`, in the same order.
#[derive(Clone)]
enum Message {
    Heard(HeardMain<'static>),
    Said(SaidMain<'static>),
}

fn heard(command_id: u32, content: Heard<'static>) -> Message {
    Message::Heard(HeardMain { command_id, command_status: CommandStatus::Ok, has_next: false, content })
}

fn said(command_id: u32, content: Said<'static>) -> Message {
    Message::Said(SaidMain { command_id, command_status: CommandStatus::Ok, has_next: false, content })
}

/// One that says that there is more to come.
fn part(message: Message) -> Message {
    match message {
        Message::Heard(main) => Message::Heard(HeardMain { has_next: true, ..main }),
        Message::Said(main) => Message::Said(SaidMain { has_next: true, ..main }),
    }
}

const MD5: &str = "d41d8cd98f00b204e9800998ecf8427e";
const NFC: &[u8] = b"Filetype: Flipper NFC device\nVersion: 4\n# \
    0123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789\n";

fn messages() -> Vec<Message> {
    use storage::{File, FileType};
    let not_empty = CommandStatus::ErrorStorageDirNotEmpty;
    let new_year = system::DateTime { hour: 1, day: 1, month: 1, year: 2027, weekday: 5, ..Default::default() };
    let eve = system::DateTime { hour: 23, minute: 59, second: 58, day: 31, month: 12, year: 2026, weekday: 4 };
    vec![
        Message::Said(SaidMain { command_id: 1, command_status: not_empty, has_next: false, content: Said::Empty }),
        part(said(300, Said::Empty)),
        heard(2, Heard::SystemPingRequest(system::PingRequest { data: b"\0\xFFping" })),
        said(2, Said::SystemPingResponse(system::PingResponse { data: b"\0\xFFping" })),
        heard(
            3,
            Heard::StorageListRequest(storage::ListRequest {
                path: "/ext/subghz",
                include_md5: true,
                filter_max_size: 1_000_000,
            }),
        ),
        part(said(
            3,
            Said::StorageListResponse(storage::ListResponse {
                file: &[
                    File { r#type: FileType::Dir, name: "assets", size: 0, data: &[], md5sum: "" },
                    File { r#type: FileType::File, name: "gate.sub", size: u32::MAX, data: &[], md5sum: MD5 },
                ],
            }),
        )),
        heard(4, Heard::StorageReadRequest(storage::ReadRequest { path: "/ext/nfc/card.nfc" })),
        part(said(
            4,
            Said::StorageReadResponse(storage::ReadResponse { file: Some(File { data: NFC, ..Default::default() }) }),
        )),
        part(heard(
            5,
            Heard::StorageWriteRequest(storage::WriteRequest {
                path: "/ext/infrared/tv.ir",
                file: Some(File { data: b"Filetype: IR signals file\n", ..Default::default() }),
            }),
        )),
        heard(6, Heard::StorageDeleteRequest(storage::DeleteRequest { path: "/ext/old", recursive: true })),
        heard(7, Heard::StorageMkdirRequest(storage::MkdirRequest { path: "/ext/new" })),
        heard(8, Heard::StorageMd5sumRequest(storage::Md5sumRequest { path: "/ext/update/f7.tar" })),
        said(8, Said::StorageMd5sumResponse(storage::Md5sumResponse { md5sum: MD5 })),
        heard(9, Heard::AppStartRequest(app::StartRequest { name: "NFC", args: "RPC" })),
        heard(10, Heard::AppLockStatusRequest),
        said(10, Said::AppLockStatusResponse(app::LockStatusResponse { locked: true })),
        heard(11, Heard::StopSession),
        heard(12, Heard::GuiStartScreenStreamRequest),
        heard(13, Heard::GuiStopScreenStreamRequest),
        said(
            0,
            Said::GuiScreenFrame(gui::ScreenFrame {
                data: &[1, 2, 3],
                orientation: gui::ScreenOrientation::VerticalFlip,
                bg_color: 0x00FF_8800,
                fg_color: 1,
            }),
        ),
        heard(
            14,
            Heard::GuiSendInputEventRequest(gui::SendInputEventRequest {
                key: gui::InputKey::Back,
                r#type: gui::InputType::Long,
            }),
        ),
        heard(15, Heard::StorageStatRequest(storage::StatRequest { path: "/any/apps" })),
        said(
            15,
            Said::StorageStatResponse(storage::StatResponse {
                file: Some(File { r#type: FileType::Dir, ..Default::default() }),
            }),
        ),
        heard(
            16,
            Heard::GuiStartVirtualDisplayRequest(gui::StartVirtualDisplayRequest {
                first_frame: Some(gui::ScreenFrame { data: &[0xFF], ..Default::default() }),
                send_input: true,
            }),
        ),
        heard(17, Heard::GuiStopVirtualDisplayRequest),
        heard(18, Heard::StorageInfoRequest(storage::InfoRequest { path: "/ext" })),
        said(
            18,
            Said::StorageInfoResponse(storage::InfoResponse {
                total_space: 63_864_569_856,
                free_space: 63_000_000_000,
            }),
        ),
        heard(19, Heard::StorageRenameRequest(storage::RenameRequest { old_path: "/ext/a", new_path: "/ext/b" })),
        heard(20, Heard::SystemRebootRequest(system::RebootRequest { mode: system::RebootRequestRebootMode::Update })),
        heard(21, Heard::SystemDeviceInfoRequest),
        part(said(
            21,
            Said::SystemDeviceInfoResponse(system::DeviceInfoResponse { key: "hardware_model", value: "Flipper Zero" }),
        )),
        heard(22, Heard::SystemFactoryResetRequest),
        heard(23, Heard::SystemGetDatetimeRequest),
        said(23, Said::SystemGetDatetimeResponse(system::GetDateTimeResponse { datetime: Some(eve) })),
        heard(24, Heard::SystemSetDatetimeRequest(system::SetDateTimeRequest { datetime: Some(new_year) })),
        heard(25, Heard::SystemPlayAudiovisualAlertRequest),
        heard(26, Heard::SystemProtobufVersionRequest),
        said(26, Said::SystemProtobufVersionResponse(system::ProtobufVersionResponse { major: 0, minor: 25 })),
        heard(27, Heard::SystemUpdateRequest(system::UpdateRequest { update_manifest: "/ext/update/update.fuf" })),
        said(
            27,
            Said::SystemUpdateResponse(system::UpdateResponse {
                code: system::UpdateResponseUpdateResultCode::UnspecifiedError,
            }),
        ),
        heard(28, Heard::StorageBackupCreateRequest(storage::BackupCreateRequest { archive_path: "/ext/backup.tar" })),
        heard(
            29,
            Heard::StorageBackupRestoreRequest(storage::BackupRestoreRequest { archive_path: "/ext/backup.tar" }),
        ),
        heard(30, Heard::SystemPowerInfoRequest),
        part(said(30, Said::SystemPowerInfoResponse(system::PowerInfoResponse { key: "charge_level", value: "87" }))),
        heard(31, Heard::AppExitRequest),
        heard(32, Heard::AppLoadFileRequest(app::AppLoadFileRequest { path: "/ext/subghz/gate.sub" })),
        heard(33, Heard::AppButtonPressRequest(app::AppButtonPressRequest { args: "Power", index: -1 })),
        heard(34, Heard::AppButtonReleaseRequest),
        heard(35, Heard::AppButtonPressReleaseRequest(app::AppButtonPressReleaseRequest { args: "Mute", index: 7 })),
        heard(36, Heard::GpioSetPinMode(gpio::SetPinMode { pin: gpio::GpioPin::Pa7, mode: gpio::GpioPinMode::Input })),
        heard(
            37,
            Heard::GpioSetInputPull(gpio::SetInputPull {
                pin: gpio::GpioPin::Pc3,
                pull_mode: gpio::GpioInputPull::Down,
            }),
        ),
        heard(38, Heard::GpioGetPinMode(gpio::GetPinMode { pin: gpio::GpioPin::Pb2 })),
        said(38, Said::GpioGetPinModeResponse(gpio::GetPinModeResponse { mode: gpio::GpioPinMode::Input })),
        heard(39, Heard::GpioReadPin(gpio::ReadPin { pin: gpio::GpioPin::Pc0 })),
        said(39, Said::GpioReadPinResponse(gpio::ReadPinResponse { value: 1 })),
        heard(40, Heard::GpioWritePin(gpio::WritePin { pin: gpio::GpioPin::Pa4, value: 1 })),
        heard(41, Heard::GpioGetOtgMode),
        said(41, Said::GpioGetOtgModeResponse(gpio::GetOtgModeResponse { mode: gpio::GpioOtgMode::On })),
        heard(42, Heard::GpioSetOtgMode(gpio::SetOtgMode { mode: gpio::GpioOtgMode::On })),
        said(0, Said::AppStateResponse(app::AppStateResponse { state: app::AppState::AppStarted })),
        heard(43, Heard::StorageTimestampRequest(storage::TimestampRequest { path: "/ext/nfc" })),
        said(43, Said::StorageTimestampResponse(storage::TimestampResponse { timestamp: 1_798_156_800 })),
        heard(44, Heard::PropertyGetRequest(property::GetRequest { key: "devinfo" })),
        part(said(
            44,
            Said::PropertyGetResponse(property::GetResponse { key: "devinfo.hardware.uid", value: "0011223344556677" }),
        )),
        heard(45, Heard::AppGetErrorRequest),
        said(45, Said::AppGetErrorResponse(app::GetErrorResponse { code: 2, text: "Can't load file" })),
        heard(46, Heard::AppDataExchangeRequest(app::DataExchangeRequest { data: &[0, 1] })),
        heard(47, Heard::DesktopIsLockedRequest),
        heard(48, Heard::DesktopUnlockRequest),
        heard(49, Heard::DesktopStatusSubscribeRequest),
        heard(50, Heard::DesktopStatusUnsubscribeRequest),
        said(0, Said::DesktopStatus(desktop::Status { locked: true })),
        heard(
            51,
            Heard::StorageTarExtractRequest(storage::TarExtractRequest { tar_path: "/ext/a.tar", out_path: "/ext/a" }),
        ),
        heard(52, Heard::GuiSendAsciiEventRequest(gui::SendAsciiEventRequest { value: 65 })),
    ]
}

/// Every value of what is one of a few, in the same order too.
fn values() -> Vec<Message> {
    use CommandStatus::*;
    use gpio::GpioPin::*;
    use gui::{InputKey, InputType, ScreenFrame, ScreenOrientation, SendInputEventRequest};
    use system::{RebootRequestRebootMode as Reboot, UpdateResponseUpdateResultCode as Update};
    let statuses = [
        Ok,
        Error,
        ErrorDecode,
        ErrorNotImplemented,
        ErrorBusy,
        ErrorStorageNotReady,
        ErrorStorageExist,
        ErrorStorageNotExist,
        ErrorStorageInvalidParameter,
        ErrorStorageDenied,
        ErrorStorageInvalidName,
        ErrorStorageInternal,
        ErrorStorageNotImplemented,
        ErrorStorageAlreadyOpen,
        ErrorContinuousCommandInterrupted,
        ErrorInvalidParameters,
        ErrorAppCantStart,
        ErrorAppSystemLocked,
        ErrorStorageDirNotEmpty,
        ErrorVirtualDisplayAlreadyStarted,
        ErrorVirtualDisplayNotStarted,
        ErrorAppNotRunning,
        ErrorAppCmdError,
        ErrorGpioModeIncorrect,
        ErrorGpioUnknownPinMode,
    ];
    let keys = [InputKey::Up, InputKey::Down, InputKey::Right, InputKey::Left, InputKey::Ok, InputKey::Back];
    let types = [InputType::Press, InputType::Release, InputType::Short, InputType::Long, InputType::Repeat];
    let keys = keys.map(|key| SendInputEventRequest { key, ..Default::default() }).into_iter();
    let types = types.map(|r#type| SendInputEventRequest { r#type, ..Default::default() });
    let orientations = [
        ScreenOrientation::Horizontal,
        ScreenOrientation::HorizontalFlip,
        ScreenOrientation::Vertical,
        ScreenOrientation::VerticalFlip,
    ];
    let results = [
        Update::Ok,
        Update::ManifestPathInvalid,
        Update::ManifestFolderNotFound,
        Update::ManifestInvalid,
        Update::StageMissing,
        Update::StageIntegrityError,
        Update::ManifestPointerError,
        Update::TargetMismatch,
        Update::OutdatedManifestVersion,
        Update::IntFull,
        Update::UnspecifiedError,
    ];
    let mut all = Vec::new();
    all.extend(statuses.map(|command_status| {
        Message::Said(SaidMain { command_id: 0, command_status, has_next: false, content: Said::Empty })
    }));
    all.extend(keys.chain(types).map(|event| heard(0, Heard::GuiSendInputEventRequest(event))));
    all.extend(
        orientations
            .map(|orientation| said(0, Said::GuiScreenFrame(ScreenFrame { orientation, ..Default::default() }))),
    );
    all.extend(
        [Reboot::Os, Reboot::Dfu, Reboot::Update]
            .map(|mode| heard(0, Heard::SystemRebootRequest(system::RebootRequest { mode }))),
    );
    all.extend(results.map(|code| said(0, Said::SystemUpdateResponse(system::UpdateResponse { code }))));
    all.extend([Pc0, Pc1, Pc3, Pb2, Pb3, Pa4, Pa6, Pa7].map(|pin| heard(0, Heard::GpioReadPin(gpio::ReadPin { pin }))));
    all.extend(
        [gpio::GpioPinMode::Output, gpio::GpioPinMode::Input]
            .map(|mode| said(0, Said::GpioGetPinModeResponse(gpio::GetPinModeResponse { mode }))),
    );
    all.extend(
        [gpio::GpioInputPull::No, gpio::GpioInputPull::Up, gpio::GpioInputPull::Down]
            .map(|pull_mode| heard(0, Heard::GpioSetInputPull(gpio::SetInputPull { pin: Pc0, pull_mode }))),
    );
    all.extend(
        [gpio::GpioOtgMode::Off, gpio::GpioOtgMode::On]
            .map(|mode| heard(0, Heard::GpioSetOtgMode(gpio::SetOtgMode { mode }))),
    );
    all.extend(
        [app::AppState::AppClosed, app::AppState::AppStarted]
            .map(|state| said(0, Said::AppStateResponse(app::AppStateResponse { state }))),
    );
    all
}

/// The text of each message, and its bytes.
fn fixtures() -> Vec<(&'static str, Vec<u8>)> {
    let lines = include_str!("old_messages.txt").lines().filter(|line| !line.is_empty() && !line.starts_with('#'));
    let lines: Vec<_> = lines.collect();
    let byte = |digits: &[u8]| u8::from_str_radix(std::str::from_utf8(digits).expect("digits"), 16).expect("a byte");
    let bytes = |line: &str| line.as_bytes()[2..].chunks(2).map(byte).collect();
    lines.chunks(2).map(|pair| (pair[0], bytes(pair[1]))).collect()
}

#[test]
fn every_old_message_is_that_of_momentum() {
    let (messages, fixtures) = ([messages(), values()].concat(), fixtures());
    assert_eq!(messages.len(), fixtures.len());
    for (message, (text, bytes)) in messages.into_iter().zip(fixtures) {
        match message {
            Message::Heard(expected) => {
                // In the smallest pieces there are.
                let mut inbox = Inbox::new();
                for byte in &bytes {
                    assert_eq!(inbox.feed(&[*byte]), 1, "{text}");
                }
                let Frame::Whole(frame) = inbox.frame() else { panic!("{text}: {:?}", inbox.frame()) };
                let mut main = HeardMain::default();
                assert_eq!(read(frame, &mut main), Ok(()), "{text}");
                assert_eq!(main, expected, "{text}");
            }
            Message::Said(main) => {
                let mut outbox = Outbox::new();
                assert_eq!(outbox.put(&main), Ok(()), "{text}");
                let mut room = [0; 1024];
                let length = outbox.take(&mut room);
                assert_eq!(room[..length], bytes, "{text}");
            }
        }
    }
}
