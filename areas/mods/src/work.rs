// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, and doing it with whoever has the mods.

use core::ops::ControlFlow;

use oxiflipper_design::{Line, Text};
use oxiflipper_ports::{
    Permit,
    mods::{About, Delete, Installed, Key, Kin, Listed, Mods, Next, Refusal, Right, Trouble, Trust, Which},
};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_ui::{Ending, Needs, Stays, Told};

use crate::{
    Rows,
    groups::{Among, Folder},
};

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the paths in")]
pub enum Work {
    /// Which groups have a mod: [`Found::Folder`], and [`Found::Count`] at the end.
    Groups,
    /// Some rows of a list from this one on: [`Found::Row`], and [`Found::Count`] at the end.
    List {
        among: Among,
        from: u16,
    },
    /// [`Found::About`].
    About(What),
    /// Opens it, and goes on until it closes. It says first what it is, with [`Found::About`], and [`Found::Next`] when
    /// something comes after it. When it does not open, [`Found::Asks`] or [`Found::Refused`] says why.
    Open {
        what: What,
        /// One of the person's, to open with it.
        file: Option<Line>,
        how: How,
    },
    Allow {
        key: Key,
        right: Right,
        is_allowed: bool,
    },
    /// [`Found::About`] and [`Found::Installed`].
    Install {
        path: Line,
        folder: Folder,
        is_unsigned: bool,
    },
    /// [`Found::About`] and [`Found::Deleted`].
    Delete {
        key: Key,
        how: Delete,
    },
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the path in")]
pub enum What {
    Key(Key),
    /// By its file, from anywhere on the card.
    Path(Line),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum How {
    /// It asks when something is in the way.
    Asking,
    /// The person said that this one may open, although nobody we know signed it. That page said whether it transmits.
    Trusted,
    /// The person said that it is a newer version of the one that they have.
    Newer,
    /// The page that says that it transmits was open, and OK there is the yes for this time.
    Told,
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the texts in")]
pub enum Found {
    Folder(Folder),
    Count(u16),
    Row {
        at: u16,
        listed: Listed,
    },
    About(About),
    Asks(Asks),
    /// What the person said yes to is done, and from here on it opens as any other: [`How::Asking`].
    Answered,
    /// It is closed, and led to this.
    Next(Next),
    Refused(Refusal),
    Installed(Installed),
    /// The number in the trash, when it can come back.
    Deleted(Option<u32>),
}

/// What only the person can answer before a mod opens.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Asks {
    /// Nobody we know signed it.
    ToTrust,
    /// It transmits, and its page says so before it opens.
    ToTransmit,
}

impl oxiflipper_ui::Work for Work {
    fn effect(&self) -> Effect {
        match self {
            Self::Groups | Self::List { .. } | Self::About(_) => Effect::Reads,
            Self::Open { how: How::Asking, .. } => Effect::Reads,
            Self::Open { .. } | Self::Allow { .. } | Self::Install { .. } => Effect::Changes,
            Self::Delete { .. } => Effect::Replaces,
        }
    }

    fn needs(&self) -> Needs {
        match self {
            Self::Groups
            | Self::List { .. }
            | Self::About(_)
            | Self::Open { .. }
            | Self::Allow { .. }
            | Self::Install { .. }
            | Self::Delete { .. } => Needs::NOTHING,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Groups => "mods.groups",
            Self::List { .. } => "mods.list",
            Self::About(_) => "app.get",
            Self::Open { .. } => "mods.open",
            Self::Allow { .. } => "mods.allow",
            Self::Install { .. } => "app.install",
            Self::Delete { .. } => "app.delete",
        }
    }

    /// The yes was used up, and by now its file has the name of a mod. What opens under the quick panel begins again as
    /// that, and hears how it ended there.
    fn becomes(&self, next: &Self) -> bool {
        match (self, next) {
            (Self::Open { what, file, .. }, Self::Open { what: other, file: with, how: How::Asking }) => {
                file == with && (what == other || matches!((what, other), (What::Path(_), What::Key(_))))
            }
            _ => false,
        }
    }
}

impl What {
    fn which(&self) -> Which<'_> {
        match self {
            Self::Key(key) => Which::Key(key),
            Self::Path(path) => Which::Path(path.as_str()),
        }
    }
}

impl Work {
    /// Does it, and says how it ended. `tell` gets all that comes before that. Dropping it stops it.
    ///
    /// To delete takes the permit of the job, so nothing does it without one.
    pub async fn run(
        &self,
        mods: &mut Mods<'_>,
        permit: Option<&dyn Permit>,
        tell: &mut dyn FnMut(Told<Found>),
    ) -> Ending {
        match self.begin(mods, permit, tell).await {
            Ok(Some(key)) => match self.opens(&key, mods).await {
                Ok(found) => {
                    found.into_iter().for_each(|found| tell(Told::Found(found)));
                    Ending::Done
                }
                Err(ending) => ending,
            },
            Ok(None) => Ending::Done,
            Err(ending) => ending,
        }
    }

    /// All of it but to open a mod, which goes on with [`Work::opens`] when this gives the key of one. In between, whoever
    /// does it can let go of what only this needs, because a mod takes most of the memory.
    pub async fn begin(
        &self,
        mods: &mut Mods<'_>,
        permit: Option<&dyn Permit>,
        tell: &mut dyn FnMut(Told<Found>),
    ) -> Result<Option<Key>, Ending> {
        self.does(mods, permit, tell).await.map_err(|trouble| Ending::Failed(code(trouble)))
    }

    /// Goes on until the mod with this key closes, and gives the last thing to tell.
    pub async fn opens(&self, key: &Key, mods: &mut Mods<'_>) -> Result<Option<Found>, Ending> {
        let file = if let Self::Open { file, .. } = self { file.as_ref().map(Line::as_str) } else { None };
        match mods.open(key, file).await {
            Ok(next) => Ok(next.map(Found::Next)),
            Err(Trouble::Unsigned) => Ok(Some(Found::Asks(Asks::ToTrust))),
            Err(trouble) => refused(trouble).map(Some).map_err(|trouble| Ending::Failed(code(trouble))),
        }
    }

    async fn does(
        &self,
        mods: &mut Mods<'_>,
        permit: Option<&dyn Permit>,
        tell: &mut dyn FnMut(Told<Found>),
    ) -> Result<Option<Key>, Trouble> {
        match self {
            Self::Groups => {
                let each = &mut |folder: &str| {
                    if let Some(folder) = Text::whole(folder) {
                        tell(Told::Found(Found::Folder(folder)));
                    }
                };
                let count = mods.folders(each).await?;
                tell(Told::Found(Found::Count(count)));
            }
            Self::List { among, from } => {
                let mut at = *from;
                let end = from.saturating_add(Rows::ROOM);
                let each = &mut |listed| {
                    tell(Told::Found(Found::Row { at, listed }));
                    at = at.saturating_add(1);
                    if at < end { ControlFlow::Continue(()) } else { ControlFlow::Break(()) }
                };
                let count = mods.list(among.port(&mut [""]), *from, each).await?;
                tell(Told::Found(Found::Count(count)));
            }
            Self::About(what) => {
                let about = mods.about(what.which()).await?;
                tell(Told::Found(Found::About(about)));
            }
            Self::Open { what, how, .. } => {
                let found = match may_open(mods, what, *how, tell).await {
                    Ok(Ok(key)) => return Ok(Some(key)),
                    Ok(Err(asks)) => Found::Asks(asks),
                    Err(trouble) => refused(trouble)?,
                };
                tell(Told::Found(found));
            }
            Self::Allow { key, right, is_allowed } => mods.allow(key, *right, *is_allowed).await?,
            Self::Install { path, folder, is_unsigned } => {
                let progress = &mut |done, total| tell(Told::Progress { done, total });
                let installed = mods.install(path.as_str(), folder.as_str(), *is_unsigned, progress).await?;
                // It is there, also when its name cannot be read.
                if let Ok(about) = mods.about(Which::Key(&Key::Mod(installed.id.clone()))).await {
                    tell(Told::Found(Found::About(about)));
                }
                tell(Told::Found(Found::Installed(installed)));
            }
            Self::Delete { key, how } => {
                let permit = permit.ok_or(Trouble::Failed)?;
                // A program only gives the id, and the person reads the name.
                if let Ok(about) = mods.about(Which::Key(key)).await {
                    tell(Told::Found(Found::About(about)));
                }
                let progress = &mut |done, total| tell(Told::Progress { done, total });
                let number = mods.delete(key, *how, permit, progress).await?;
                tell(Told::Found(Found::Deleted(number)));
            }
        }
        Ok(None)
    }
}

/// What its screen says itself of a mod that does not open.
fn refused(trouble: Trouble) -> Result<Found, Trouble> {
    match trouble {
        Trouble::NotFound => Ok(Found::Refused(Refusal::Gone)),
        Trouble::Refused(refusal) => Ok(Found::Refused(refusal)),
        trouble => Err(trouble),
    }
}

/// Gives the key of the mod, or what the person has to answer first.
async fn may_open(
    mods: &mut Mods<'_>,
    what: &What,
    how: How,
    tell: &mut dyn FnMut(Told<Found>),
) -> Result<Result<Key, Asks>, Trouble> {
    let about = mods.about(what.which()).await?;
    let (key, trust, transmits, refused) = (about.key.clone(), about.trust, about.transmits, about.refused);
    tell(Told::Found(Found::About(about)));
    if let Some(refusal) = refused {
        return Err(Trouble::Refused(refusal));
    }
    match how {
        How::Trusted => mods.trust(&key, Kin::Another).await?,
        How::Newer => match mods.trust(&key, Kin::Newer).await {
            Ok(()) if transmits => return Ok(Err(Asks::ToTransmit)),
            Ok(()) => {}
            Err(Trouble::Unsigned) => return Ok(Err(Asks::ToTrust)),
            Err(trouble) => return Err(trouble),
        },
        How::Asking if trust == Trust::Unknown => return Ok(Err(Asks::ToTrust)),
        How::Asking if transmits => return Ok(Err(Asks::ToTransmit)),
        How::Asking | How::Told => {}
    }
    if how != How::Asking {
        tell(Told::Found(Found::Answered));
    }
    Ok(Ok(key))
}

/// The same for a person and for a program.
fn code(trouble: Trouble) -> ProblemCode {
    match trouble {
        Trouble::NoCard => ProblemCode::NoCard,
        Trouble::NotFound | Trouble::Refused(Refusal::Gone) => ProblemCode::NotFound,
        Trouble::Busy => ProblemCode::Busy,
        Trouble::Refused(Refusal::Damaged | Refusal::Untold) => ProblemCode::Invalid,
        Trouble::Refused(_) | Trouble::Unsigned => ProblemCode::Unsupported,
        Trouble::Full => ProblemCode::Full,
        Trouble::NoRoom => ProblemCode::TooManyOpen,
        Trouble::PartMissing => ProblemCode::PartMissing,
        Trouble::Failed => ProblemCode::Failed,
    }
}
