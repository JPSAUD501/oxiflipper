// SPDX-License-Identifier: GPL-3.0-only

//! What is wrong with the SD card, in the same words and with the same way out on every screen that needs it. An area
//! that wants something of the card shows a [`Trouble`] in its own place, and has no words of its own for it.

use oxiflipper_design::{Action, Content, Icon, Key, Label, Line, Message, Picture, Touch, View};
use oxiflipper_protocol::oxi::ProblemCode;

use crate::{
    area::{Errand, Route, Spot, Thing},
    shown::Shown,
    words::{Both, Language, common},
};

pub const NO_CARD: Both = Both("No SD card", "Sem cartão SD");
pub const NOT_READ: Both = Both("SD card not read", "Cartão SD não lido");
const PUT_ONE: Both = Both("Put one in to save things", "Coloque um para salvar");
const READING: Both = Both("Reading the SD card", "Lendo o cartão SD");
const TRY_ANOTHER: Both =
    Both("Take it out and put it in again, or try another", "Tire e coloque de novo, ou tente outro");
const SD_CARD: Both = Both("SD card", "Cartão SD");
const TAKEN_OUT: Both = Both("SD card taken out", "Cartão SD retirado");
const PUT_BACK: Both = Both("Put it back to go on", "Coloque de volta para continuar");
const LEAVE: Both = Both("Leave", "Sair");
const FULL: Both = Both("The SD card is full", "O cartão SD está cheio");
const DELETE_FIRST: Both = Both("Delete something first", "Apague algo antes");
const TRASH: Both = Both("Trash", "Lixeira");
const FILES: Both = Both("Files", "Arquivos");
const FOLDER_FULL: Both = Both("The folder is full", "A pasta está cheia");
const DELETE_IN_IT: Both = Both("Delete something in it first", "Apague algo dela antes");
const LOCKED: Both = Both("The card is locked", "O cartão está travado");
const SAVES_NOTHING: Both = Both("It opens things, and saves nothing", "Ele abre as coisas, mas não salva");
const IN_THE_WAY: Both = Both("A file is in the way", "Um arquivo atrapalha");
const DELETE_LOG: Both = Both("Delete OXIFLIP.LOG to save again", "Apague OXIFLIP.LOG para salvar");
const DELETE: Both = Both("Delete", "Apagar");
const LEAVE_IT: Both = Both("Leave it in", "Não tire ainda");
const STILL_SAVING: Both = Both("It is still saving", "Ainda está salvando");

/// The hidden file of ours that keeps a change of the card whole.
const LOG: &str = "/ext/OXIFLIP.LOG";

/// What is wrong with the card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trouble {
    Missing,
    /// It is there, and its files are not found yet.
    Reading,
    Bad,
    /// It was taken out while the screen used it.
    Gone,
    Full {
        /// How many bytes more there have to be, when somebody knows.
        missing: Option<u64>,
        /// The trash has something, so to empty it helps.
        has_trash: bool,
    },
    FolderFull,
    /// It refuses to be written.
    Locked,
    /// Somebody else's file has the name that ours needs.
    Blocked,
    /// Something writes, so it cannot be taken out.
    InUse,
}

/// Where a key leads from there.
#[derive(Clone, PartialEq, Eq, Debug)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the path in")]
pub enum Way {
    Go(Route),
    /// Do the same again.
    Again,
    /// Stop what uses it.
    Stop,
}

impl Trouble {
    /// What a work that failed says about the card, when that is what it is about. A card that was there when the screen
    /// opened is [gone](Self::Gone), and otherwise it is [missing](Self::Missing): only the screen knows.
    pub const fn of(code: ProblemCode, was_there: bool) -> Option<Self> {
        Some(match code {
            ProblemCode::NoCard if was_there => Self::Gone,
            ProblemCode::NoCard => Self::Missing,
            ProblemCode::CardNotRead => Self::Bad,
            ProblemCode::Full => Self::Full { missing: None, has_trash: true },
            ProblemCode::FolderFull => Self::FolderFull,
            ProblemCode::CardLocked => Self::Locked,
            ProblemCode::CardBlocked => Self::Blocked,
            _ => return None,
        })
    }

    /// Whether the screen goes on by itself as soon as a card can be used.
    pub const fn waits_for_card(self) -> bool {
        matches!(self, Self::Missing | Self::Reading | Self::Bad | Self::Gone)
    }

    /// Shows it in the place of a screen of an area. `body` is for an area that has more to say about a card that is
    /// missing: "Updates come on it".
    pub fn show<'a>(
        self,
        title: impl Into<Label<'a>>,
        body: Option<Both>,
        language: Language,
        to: &mut Shown<'_>,
    ) {
        let title: Label<'_> = title.into();
        let say = |words: Both| words.of(language);
        let missing;
        let (name, heading, body) = match self {
            Self::Missing => ("sdcard.missing", NO_CARD, say(body.unwrap_or(PUT_ONE))),
            Self::Reading => {
                return to.view("sdcard.reading", &View::new(title, Content::Loading(say(READING))));
            }
            Self::Bad => ("sdcard.bad", NOT_READ, say(TRY_ANOTHER)),
            Self::Gone => ("sdcard.gone", TAKEN_OUT, say(PUT_BACK)),
            Self::Full { missing: Some(bytes), .. } => {
                missing = more_needed(bytes, language);
                ("sdcard.full", FULL, missing.as_str())
            }
            Self::Full { missing: None, .. } => ("sdcard.full", FULL, say(DELETE_FIRST)),
            Self::FolderFull => ("sdcard.folder-full", FOLDER_FULL, say(DELETE_IN_IT)),
            Self::Locked => ("sdcard.locked", LOCKED, say(SAVES_NOTHING)),
            Self::Blocked => ("sdcard.blocked", IN_THE_WAY, say(DELETE_LOG)),
            Self::InUse => ("sdcard.in-use", LEAVE_IT, say(STILL_SAVING)),
        };
        let action = match self {
            Self::Missing | Self::Reading | Self::Gone => None,
            Self::Bad => Some(SD_CARD),
            Self::Full { has_trash: true, .. } => Some(TRASH),
            Self::Full { has_trash: false, .. } | Self::FolderFull => Some(FILES),
            Self::Locked => Some(common::TRY_AGAIN),
            Self::Blocked => Some(DELETE),
            Self::InUse => Some(common::STOP),
        };
        let more = (self == Self::Blocked).then(|| say(FILES));
        let back = (self == Self::Gone).then(|| say(LEAVE));
        let picture = Picture::Icon(Icon::SdCard);
        let message = Message { picture, heading: say(heading), body, progress: None };
        let action = action.map(|words| Action::press(say(words)));
        to.view(name, &View { action, more, back, ..View::new(title, Content::Message(message)) });
    }

    /// What OK or Down does on it, if anything.
    pub fn touch(self, touch: Touch, is_ok: bool) -> Option<Way> {
        let is_down = touch == Touch::Press(Key::Down);
        if self == Self::Blocked && is_down {
            return Some(Way::Go(Route::Spot(Spot::new("files.list").about(Line::of(LOG)))));
        }
        if !is_ok {
            return None;
        }
        Some(match self {
            Self::Missing | Self::Reading | Self::Gone => return None,
            Self::Bad => Way::Go(Route::to("settings.card")),
            Self::Full { has_trash: true, .. } => Way::Go(Route::to("files.trash")),
            Self::Full { .. } | Self::FolderFull => Way::Go(Route::to("files.list")),
            Self::Locked => Way::Again,
            Self::Blocked => {
                let name = Line::of("OXIFLIP.LOG");
                Way::Go(Route::Errand(Errand::Delete(Thing { path: Line::of(LOG), name, parts: &[] })))
            }
            Self::InUse => Way::Stop,
        })
    }
}

/// "12 MB more are needed".
fn more_needed(bytes: u64, language: Language) -> Line {
    let kilobytes = bytes.div_ceil(1024).max(1);
    let (count, unit) = match kilobytes {
        ..1024 => (kilobytes, "KB"),
        _ => (kilobytes.div_ceil(1024), "MB"),
    };
    match language {
        Language::English => Line::from_format(format_args!("{count} {unit} more are needed")),
        Language::Portuguese => Line::from_format(format_args!("Faltam {count} {unit}")),
    }
}
