// SPDX-License-Identifier: GPL-3.0-only

//! The pictures that a script has, which is what it gets for `gui/icon`: those of the firmware, and those of the card.

use oxiflipper_design::{Icon, Line};
use oxiflipper_script::{ClassId, Fault, Text, Value, Values};
use oxiflipper_ui::CardTrouble;

use super::Ports;
use super::card::{self, on_card};
use super::devices::{Called, Device, Halt, Job, Needs, Which};
use super::gui::{Image, Screens};
use super::life::{Reply, path};
use super::things::things;
use crate::work::Refusal;

#[derive(Clone, Copy)]
enum Call {
    GetBuiltin,
    Load,
}

things! {
    Call, Which::Icon.first();
    Pictures { "getBuiltin": Call::GetBuiltin, "loadFxbm": Call::Load, }
    Picture true {}
}

/// The class of a picture, which other screens have beside their words.
pub const PICTURE: ClassId = Thing::Picture.id();

/// The bytes of a picture come from this file of the card, and a call of this waits for them.
pub struct Loads(Line);

/// What a script made with [`Screens`], for who finds pictures for them.
#[derive(Default)]
pub struct Pictured(pub Screens);

impl Device for Pictured {
    fn module(&mut self, _: &str, _: &mut dyn Values) -> Result<Value, Fault> {
        Ok(Thing::Pictures.id().into())
    }

    fn call(
        &mut self,
        values: &mut dyn Values,
        called: &Called<'_>,
        job: &mut Option<Job>,
        _: &mut Ports<'_>,
    ) -> Result<Reply, Fault> {
        match called.does(find)? {
            Call::GetBuiltin => {
                let name: Text = values.argument(0)?;
                let found = PICTURES.iter().find(|one| one.0.as_bytes() == values.text(name));
                let Some((_, icon, width, height)) = found else {
                    values.blame_text(name);
                    return Err(Refusal::NoPicture.fault());
                };
                let image = Image::Ours { icon: *icon as u8, width: *width, height: *height };
                Ok(values.new_handle(PICTURE, image.number())?.into())
            }
            Call::Load => {
                *job = Some(Job::Icon(Loads(path(values, called.script)?)));
                Ok(Reply::Later)
            }
        }
    }

    fn needs(&self, job: &Job, _: Option<&dyn Values>) -> Option<Needs> {
        matches!(job, Job::Icon(_)).then_some(Needs { room: (BYTES, 8), is_long: false })
    }

    fn does(&mut self, values: &mut dyn Values, job: &mut Job, ports: &mut Ports<'_>) -> Result<Option<Value>, Halt> {
        let Job::Icon(Loads(path)) = job else { return Ok(None) };
        let why = match read_picture(values, path.as_str(), ports) {
            Ok(Some(picture)) => match self.loaded(values, picture) {
                Ok(picture) => return Ok(Some(picture)),
                Err(fault) => fault,
            },
            Ok(None) => Refusal::BadPicture.fault(),
            Err(Unread::Fault(fault)) => fault,
            Err(Unread::Halt(card::Halt::Problem(code))) if CardTrouble::of(code).is_none() => {
                Refusal::Unopened.fault()
            }
            Err(Unread::Halt(halt)) => return Err(halt.into()),
        };
        values.blame(path.as_str());
        Err(why.into())
    }
}

/// How a `.fxbm` begins: how many bytes follow this number, and how wide and tall it is.
const HEAD: usize = 12;

/// Why there is no picture of a file.
enum Unread {
    Halt(card::Halt),
    Fault(Fault),
}

impl<H: Into<card::Halt>> From<H> for Unread {
    fn from(halt: H) -> Self {
        Self::Halt(halt.into())
    }
}

/// Makes a buffer of a picture: a byte for each of its sizes, and its dots. None when the file is none.
fn read_picture(values: &mut dyn Values, path: &str, ports: &mut Ports<'_>) -> Result<Option<Value>, Unread> {
    let files = ports.card();
    let mut file = files.open(on_card(path)?)?;
    let mut head = [0; HEAD];
    if files.read(&mut file, 0, &mut head)? < head.len() {
        return Ok(None);
    }
    let [length, width, height] =
        [0, 4, 8].map(|at| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]));
    if !(1..=LARGEST).contains(&width) || !(1..=LARGEST).contains(&height) {
        return Ok(None);
    }
    let count = width.div_ceil(8) * height;
    if length < 8 + count || file.size() < u64::from(count) + HEAD as u64 {
        return Ok(None);
    }
    let picture = values.new_space(false, 2 + count as usize).map_err(Unread::Fault)?;
    values.fill(picture, 0, &[width as u8, height as u8]);
    let mut at = 0;
    while at < count {
        let mut piece = [0; 128];
        let room = piece.len().min((count - at) as usize);
        let read = files.read(&mut file, HEAD as u64 + u64::from(at), &mut piece[..room])?;
        if read == 0 {
            return Ok(None);
        }
        values.fill(picture, 2 + at as usize, &piece[..read]);
        at += read as u32;
    }
    Ok(Some(picture))
}

/// The most dots that a picture has each way, and the bytes of such a one.
const LARGEST: u32 = 128;
const BYTES: usize = 2 + 16 * 128;

/// Ours in the place of Momentum's pictures: the one that means the same, in the size that the script expects.
const PICTURES: &[(&str, Icon, u8, u8)] = &[
    ("125_10px", Icon::Fob, 10, 10),
    ("Apps_10px", Icon::All, 10, 10),
    ("badusb_10px", Icon::Keyboard, 10, 10),
    ("ble_10px", Icon::Bluetooth, 10, 10),
    ("Ble_connected_15x15", Icon::Bluetooth, 15, 15),
    ("blue_19x20", Icon::Light, 19, 20),
    ("blue_hover_19x20", Icon::Light, 19, 20),
    ("check_big_20x17", Icon::Check, 20, 17),
    ("Clock_18x18", Icon::Clock, 18, 18),
    ("Connected_62x31", Icon::Usb, 62, 31),
    ("cool_30x51", Icon::Air, 30, 51),
    ("dir_10px", Icon::Folder, 10, 10),
    ("dolph_cry_49x54", Icon::Dolphin, 49, 54),
    ("DolphinDone_80x58", Icon::Dolphin, 80, 58),
    ("DolphinMafia_119x62", Icon::Dolphin, 119, 62),
    ("DolphinReadingSuccess_59x63", Icon::Dolphin, 59, 63),
    ("DolphinSaved_92x58", Icon::Dolphin, 92, 58),
    ("DolphinSuccess_91x55", Icon::Dolphin, 91, 55),
    ("DolphinWait_59x54", Icon::Dolphin, 59, 54),
    ("Error_18x18", Icon::Cross, 18, 18),
    ("Error_62x31", Icon::Cross, 62, 31),
    ("exit_19x20", Icon::Cross, 19, 20),
    ("exit_hover_19x20", Icon::Cross, 19, 20),
    ("file_10px", Icon::File, 10, 10),
    ("floppydisk_10px", Icon::Disk, 10, 10),
    ("green_19x20", Icon::Light, 19, 20),
    ("green_hover_19x20", Icon::Light, 19, 20),
    ("ibutt_10px", Icon::Contact, 10, 10),
    ("ir_10px", Icon::Remote, 10, 10),
    ("js_script_10px", Icon::Program, 10, 10),
    ("keyboard_10px", Icon::Keyboard, 10, 10),
    ("Left_mouse_icon_9x9", Icon::Mouse, 9, 9),
    ("loading_10px", Icon::Clock, 10, 10),
    ("LoadingHourglass_24x24", Icon::Clock, 24, 24),
    ("Lock_7x8", Icon::Lock, 9, 9),
    ("mode_19x20", Icon::Settings, 19, 20),
    ("mode_hover_19x20", Icon::Settings, 19, 20),
    ("music_10px", Icon::Sound, 10, 10),
    ("Muted_8x8", Icon::Mute, 9, 9),
    ("mute_19x20", Icon::Mute, 19, 20),
    ("mute_hover_19x20", Icon::Mute, 19, 20),
    ("Nfc_10px", Icon::Card, 10, 10),
    ("off_19x20", Icon::Dark, 19, 20),
    ("off_hover_19x20", Icon::Dark, 19, 20),
    ("ok_19x20", Icon::Check, 19, 20),
    ("ok_hover_19x20", Icon::Check, 19, 20),
    ("play_19x20", Icon::Play, 19, 20),
    ("play_hover_19x20", Icon::Play, 19, 20),
    ("plus_19x20", Icon::Plus, 19, 20),
    ("plus_hover_19x20", Icon::Plus, 19, 20),
    ("power_19x20", Icon::Power, 19, 20),
    ("power_hover_19x20", Icon::Power, 19, 20),
    ("red_19x20", Icon::Light, 19, 20),
    ("red_hover_19x20", Icon::Light, 19, 20),
    ("RFIDSmallChip_14x14", Icon::Fob, 14, 14),
    ("Right_mouse_icon_9x9", Icon::Mouse, 9, 9),
    ("rotate_19x20", Icon::Turn, 19, 20),
    ("rotate_hover_19x20", Icon::Turn, 19, 20),
    ("SDcardFail_11x8", Icon::SdCard, 11, 9),
    ("SDcardMounted_11x8", Icon::SdCard, 11, 9),
    ("search_10px", Icon::Read, 10, 10),
    ("settings_10px", Icon::Settings, 10, 10),
    ("Settings_14", Icon::Settings, 14, 14),
    ("Smile_18x18", Icon::Dolphin, 18, 18),
    ("stop_19x20", Icon::Stop, 19, 20),
    ("stop_hover_19x20", Icon::Stop, 19, 20),
    ("sub1_10px", Icon::Radio, 10, 10),
    ("subrem_10px", Icon::Radio, 10, 10),
    ("Temperature_16x16", Icon::Air, 16, 16),
    ("timer_19x20", Icon::Clock, 19, 20),
    ("timer_hover_19x20", Icon::Clock, 19, 20),
    ("u2f_10px", Icon::Key, 10, 10),
    ("unknown_10px", Icon::File, 10, 10),
    ("Unlock_7x8", Icon::Lock, 9, 9),
    ("update_10px", Icon::Update, 10, 10),
    ("Volup_8x6", Icon::Sound, 9, 9),
    ("volup_24x21", Icon::Sound, 24, 21),
    ("volup_hover_24x21", Icon::Sound, 24, 21),
    ("Warning_30x23", Icon::Warning, 30, 23),
    ("WarningDolphin_45x42", Icon::Warning, 45, 42),
    ("white_19x20", Icon::Light, 19, 20),
    ("white_hover_19x20", Icon::Light, 19, 20),
    ("xremote_10px", Icon::Remote, 10, 10),
];
