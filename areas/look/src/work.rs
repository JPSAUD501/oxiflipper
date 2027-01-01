// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, and whoever does it.

use core::future::pending;

use oxiflipper_app::Tell;
use oxiflipper_design::Text;
use oxiflipper_ports::{Backlight, Files};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_theme::{Fitting, NoCode, Summary, ThemeName, Unused};
use oxiflipper_ui::{Needs, Permit, Stays, card_code, options::Rgb};

use crate::{
    Why,
    prepare::{Bench, Made, check, list, prepare},
};

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub enum Work {
    /// Goes through the themes on the card, and gives each as [`Found::Theme`], in any order.
    List,
    /// Looks at all files of a theme, and changes nothing. It ends as [`Work::Use`] does.
    Check { theme: ThemeName },
    /// Writes the prepared file of a theme, unless it is there, says what is in it: [`Found::Ready`], and brings it to the
    /// screens: [`Found::Worn`]. It ends once the settings say its name. When it stops before that, the one of before is
    /// there again.
    Use { theme: ThemeName },
    /// Shows these colors on the light, and has no end of its own. The settings stay as they are. When it is over, whoever
    /// has the light shows what the settings say by then: see [`light`](crate::light).
    Shine { lights: [Rgb; 3] },
}

impl oxiflipper_ui::Work for Work {
    fn effect(&self) -> Effect {
        match self {
            Self::List | Self::Check { .. } | Self::Shine { .. } => Effect::Reads,
            Self::Use { .. } => Effect::Changes,
        }
    }

    fn needs(&self) -> Needs {
        match self {
            Self::List | Self::Check { .. } | Self::Use { .. } | Self::Shine { .. } => Needs::NOTHING,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::List => "look.themes",
            Self::Check { .. } => "look.check",
            Self::Use { .. } => "look.use",
            Self::Shine { .. } => "look.light",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub enum Found {
    /// What is in it is known when it was used before.
    Theme {
        name: ThemeName,
        prepared: Option<Summary>,
    },
    /// A file of the theme that is not used, from its folder on.
    LeftOut {
        file: Text<{ Self::PATH }>,
        why: Why,
    },
    Ready(Summary),
    /// The screens have the theme, or can have the original one, and the settings are to say it.
    Worn,
}

impl Found {
    /// The longest path of a file, in bytes. A longer one comes without its start.
    pub const PATH: usize = 79;
}

/// What a work needs. The light and the card are each for one work at a time.
pub struct Tools<'a, 'f> {
    pub files: &'a mut Files<'f>,
    pub bench: &'a mut Bench,
    pub backlight: &'a dyn Backlight,
    /// Whoever keeps its [`fetch`](oxiflipper_theme::Wardrobe::fetch) going has another desk for the files, because this work waits for it.
    pub fitting: &'a Fitting,
}

/// Does a work. It can be dropped at any time, and then nothing is half done. So whoever runs it drops it as soon as nobody
/// wants it: see [`Stop::race`](oxiflipper_ports::Stop::race).
pub async fn work(
    work: &Work,
    permit: Option<&Permit>,
    tools: Tools<'_, '_>,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let Tools { files, bench, backlight, fitting } = tools;
    match (work, permit) {
        (Work::List, _) => list(files, tell).await,
        (Work::Check { theme }, _) => check(files, bench, theme, tell).await,
        (Work::Use { theme }, Some(permit)) => {
            let made = prepare(files, bench, theme, true, permit, tell).await?;
            let trial = match (fitting.try_on(theme).await, made) {
                // Somebody else changed the file that was there, and only whoever reads all of it sees that.
                (Err(Unused::NotPrepared | Unused::Damaged), Made::Before) => {
                    prepare(files, bench, theme, false, permit, tell).await?;
                    fitting.try_on(theme).await
                }
                (tried, _) => tried,
            };
            let trial = trial.map_err(problem)?;
            tell.fact(Found::Worn).await;
            trial.is_chosen().await;
            Ok(())
        }
        (Work::Use { .. }, None) => Err(ProblemCode::Refused),
        (Work::Shine { lights }, _) => {
            backlight.show(lights.map(|Rgb(color)| color));
            pending().await
        }
    }
}

const fn problem(why: Unused) -> ProblemCode {
    match why {
        Unused::NotPrepared => ProblemCode::NotFound,
        Unused::Damaged => ProblemCode::Damaged,
        Unused::Card(error) => card_code(error),
        Unused::NotWritten => ProblemCode::Failed,
        Unused::NoCode(NoCode::NoRoom) => ProblemCode::TooManyOpen,
        Unused::NoCode(NoCode::OtherBuild) => ProblemCode::Unsupported,
        Unused::NoCode(NoCode::Damaged) => ProblemCode::Changed,
    }
}
