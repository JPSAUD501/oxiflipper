// SPDX-License-Identifier: GPL-3.0-only

use core::cmp::Ordering;
use core::fmt;

#[cfg(doc)]
use crate::Together;
use crate::{Form, Letters};

/// Each folder in here is a pack, and its name is the name of the pack.
pub const PACKS: &str = "/ext/asset_packs";

/// Where packs were in the first versions. A pack in here moves to [`PACKS`], when there is nothing of that name. Otherwise it
/// stays, and is not in the list.
///
/// That is a rule of ours. Momentum puts both folders together, and a file whose name is taken gets a number after it, which
/// no animation and no icon asks for.
pub const OLD_FOLDER: &str = "/ext/dolphin_custom";

/// In bytes. In Momentum it is 31, and a longer one is in its list and cannot be found when it is chosen.
pub const LONGEST_PACK_NAME: usize = 64;

/// The folder inside that of an animation with a `meta.txt` and pictures for the display held upright. These are always
/// [together](Together).
///
/// That is ours. Momentum opens what the `meta.txt` beside it names and nothing else, and its packer passes over folders, so
/// there the animation plays as if this one was not there.
pub const UPRIGHT: &str = "upright";

/// The name of the file [`Together`].
pub const TOGETHER: &str = "frames.bms";

/// Where the animations come from. They are those of the pack when it has a [`Path::Manifest`], and else the ones that come
/// with the firmware, all of them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Home<'a> {
    Pack(&'a str),
    Original,
}

/// Where a file of a pack is. Any of them may be missing, and then what we have stays as it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Path<'a> {
    /// An icon that does not move, by its folder and name, such as `Archive/dir_10px`.
    Icon {
        pack: &'a str,
        name: &'a str,
    },
    /// What an icon that moves says about its pictures.
    MovingIcon {
        pack: &'a str,
        name: &'a str,
    },
    MovingIconPicture {
        pack: &'a str,
        name: &'a str,
        frame: Frame,
    },
    Letters {
        pack: &'a str,
        letters: Letters,
    },
    /// The list of the animations.
    Manifest(Home<'a>),
    /// What an animation says about its pictures of this form.
    Animation {
        home: Home<'a>,
        name: &'a str,
        form: Form,
    },
    /// One for the display held across, where they are not [together](Self::Together).
    AnimationPicture {
        home: Home<'a>,
        name: &'a str,
        frame: Frame,
    },
    /// All of its pictures of this form, in one file.
    Together {
        home: Home<'a>,
        name: &'a str,
        form: Form,
    },
}

/// The file of one picture of several.
///
/// Momentum opens the pictures of an animation only as `frame_0.bm`, and those of an icon only as `frame_00.bm`, while its
/// document has the first for both. So one that is missing is there with the other spelling, perhaps.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Frame {
    pub number: u8,
    pub spelling: Spelling,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Spelling {
    /// `frame_0.bm`
    Short,
    /// `frame_00.bm`
    TwoDigits,
}

/// Whether a folder in [`PACKS`] is a pack. The others are hidden ones, and those with a name of more than
/// [`LONGEST_PACK_NAME`].
pub fn is_name(folder: &str) -> bool {
    (1..=LONGEST_PACK_NAME).contains(&folder.len()) && !folder.starts_with('.')
}

/// The order in which a person reads the names. Capital letters are no different.
pub fn order(one: &str, other: &str) -> Ordering {
    let small = |byte: u8| byte.to_ascii_lowercase();
    one.bytes().map(small).cmp(other.bytes().map(small)).then_with(|| one.cmp(other))
}

impl fmt::Display for Home<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pack(pack) => write!(f, "{PACKS}/{pack}/Anims"),
            Self::Original => f.write_str("/ext/dolphin"),
        }
    }
}

impl fmt::Display for Path<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Icon { pack, name } => write!(f, "{PACKS}/{pack}/Icons/{name}.bmx"),
            Self::MovingIcon { pack, name } => write!(f, "{PACKS}/{pack}/Icons/{name}/meta"),
            Self::MovingIconPicture { pack, name, frame } => write!(f, "{PACKS}/{pack}/Icons/{name}/{frame}"),
            Self::Letters { pack, letters } => write!(f, "{PACKS}/{pack}/Fonts/{}.u8f", letters.file()),
            Self::Manifest(home) => write!(f, "{home}/manifest.txt"),
            Self::Animation { home, name, form: Form::Wide } => write!(f, "{home}/{name}/meta.txt"),
            Self::Animation { home, name, form: Form::Upright } => write!(f, "{home}/{name}/{UPRIGHT}/meta.txt"),
            Self::AnimationPicture { home, name, frame } => write!(f, "{home}/{name}/{frame}"),
            Self::Together { home, name, form: Form::Wide } => write!(f, "{home}/{name}/{TOGETHER}"),
            Self::Together { home, name, form: Form::Upright } => write!(f, "{home}/{name}/{UPRIGHT}/{TOGETHER}"),
        }
    }
}

impl fmt::Display for Frame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.spelling {
            Spelling::Short => write!(f, "frame_{}.bm", self.number),
            Spelling::TwoDigits => write!(f, "frame_{:02}.bm", self.number),
        }
    }
}
