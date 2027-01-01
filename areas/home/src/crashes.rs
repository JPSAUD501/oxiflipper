// SPDX-License-Identifier: GPL-3.0-only

//! The files where whoever starts the device leaves what made it start again. Their names are dates, so the last name is the
//! last one, and nothing has to be kept in memory to go through them.

use core::ops::ControlFlow;

use oxiflipper_design::Text;
use oxiflipper_files::Place as TextPlace;
use oxiflipper_ports::{Files, Folder};
use oxiflipper_storage::{Error, Place, Stamp};
use oxiflipper_ui::Stays;

use crate::work::CARD;

const WHERE: &str = "oxiflipper/crashes";
const FOLDER: Folder = Folder::new(WHERE);
const END: &str = ".txt";

/// The name of one of them.
pub type Name = Text<40>;

/// Each is a line of the file, by its key.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Fact {
    Doing,
    Reason,
    /// Where in the firmware it was. It means nothing to the person, who gives it to whoever helps them.
    Place,
    Version,
    OnFor,
    StackLeft,
    MemoryFree,
    BluetoothCore,
    Registers,
}

impl Fact {
    pub const ALL: [Self; 9] = [
        Self::Doing,
        Self::Reason,
        Self::Place,
        Self::Version,
        Self::OnFor,
        Self::StackLeft,
        Self::MemoryFree,
        Self::BluetoothCore,
        Self::Registers,
    ];
    /// Room for twelve registers of eight digits, with a space between them.
    pub const LONGEST: usize = 112;

    /// For whoever writes the file, `/ext/oxiflipper/crashes/<date>.txt`, as for whoever reads it.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Doing => "Doing",
            Self::Reason => "Reason",
            Self::Place => "Where",
            Self::Version => "Version of the firmware",
            Self::OnFor => "On for",
            Self::StackLeft => "Stack left",
            Self::MemoryFree => "Memory free",
            Self::BluetoothCore => "Bluetooth core",
            Self::Registers => "Registers",
        }
    }

    pub fn of(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|fact| fact.key() == key)
    }
}

/// How the file of a problem at this time is called.
pub fn name_at(when: Stamp) -> Name {
    let Stamp { year, month, day, hour, minute, second } = when;
    Name::from_format(format_args!("{year:04}-{month:02}-{day:02} {hour:02}-{minute:02}-{second:02}{END}"))
}

/// When it was, up to the minute. One that has another name is known by that.
pub fn date_of(name: &str) -> Text<20> {
    let name = name.strip_suffix(END).unwrap_or(name);
    let is_date = name.len() == "2026-12-25 14-32-07".len()
        && name.bytes().enumerate().all(|(at, byte)| match at {
            4 | 7 | 13 | 16 => byte == b'-',
            10 => byte == b' ',
            _ => byte.is_ascii_digit(),
        });
    if is_date { Text::from_format(format_args!("{}:{}", &name[..13], &name[14..16])) } else { Text::of(name) }
}

pub fn path_of(name: &str) -> Text<64> {
    Text::from_format(format_args!("{CARD}{WHERE}/{name}"))
}

/// Puts in the names that come right before this one, the last one first, and says how many there were. Without a name it
/// begins with the last of all.
pub async fn before(files: &mut Files<'_>, name: Option<&str>, into: &mut [Name]) -> Result<usize, Error> {
    let mut count = 0;
    let listed = files.list(FOLDER.itself(), Place::START, |listed| {
        let is_one = !listed.info.is_folder && !listed.name.starts_with('.') && listed.name.ends_with(END);
        let is_before = name.is_none_or(|name| listed.name < name);
        if is_one
            && is_before
            && !listed.is_cut
            && let Some(own) = Name::whole(listed.name)
        {
            let at = into[..count].iter().take_while(|other| other.as_str() > listed.name).count();
            if at < into.len() {
                count = (count + 1).min(into.len());
                into[at..count].rotate_right(1);
                into[at] = own;
            }
        }
        ControlFlow::Continue(())
    });
    match listed.await {
        // The device never had one.
        Ok(_) | Err(Error::NotFound) => Ok(count),
        Err(error) => Err(error),
    }
}

/// Gives what is in one of them, line by line.
pub async fn read(files: &mut Files<'_>, name: &str, give: &mut dyn FnMut(Fact, &str)) -> Result<(), Error> {
    let mut file = files.open(FOLDER.path(name)?).await?;
    let read = files.read_text(&mut file, TextPlace::START, |part| {
        if let Some(field) = part.field.filter(|_| part.is_first)
            && let Some(fact) = Fact::of(field.key)
        {
            give(fact, field.value.beginning());
        }
        ControlFlow::<()>::Continue(())
    });
    read.await.map(drop)
}
