// SPDX-License-Identifier: GPL-3.0-only

//! Does what the screens want done, with the ports of the device.

use oxiflipper_app::Tell;
use oxiflipper_design::Text;
use oxiflipper_modules::Listed;
pub use oxiflipper_packages::Asker;
use oxiflipper_packages::{self as packages, OnCard, Place, is_file};
use oxiflipper_ports::{Battery, Card, Clock, Folder, Stop, machine::Machine};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::Error;
use oxiflipper_ui::{Ending, card_code};
use oxiflipper_update::{Reason, Workspace, save_settings};

use crate::work::{Found, Work};

mod install;
mod look;
mod repair;
mod restore;

pub use install::{install, recover};
pub use look::look;
pub(crate) use repair::MOST_CHANGED;
pub use repair::repair;
pub use restore::restore;

/// Where the copies of the settings are.
const BACKUPS: Folder = Folder::new("backup");

/// The parts of the device that this needs.
#[derive(Clone, Copy)]
pub struct Ports<'p> {
    pub card: &'p dyn Card,
    pub clock: &'p dyn Clock,
    pub battery: &'p dyn Battery,
    pub machine: &'p dyn Machine,
    /// The parts of this firmware that are on the card.
    pub parts: &'p [Listed],
}

impl<'p> Ports<'p> {
    /// What a package needs of them.
    const fn all_but_parts(self) -> packages::Ports<'p> {
        packages::Ports { card: self.card, clock: self.clock, battery: self.battery, machine: self.machine }
    }
}

/// Does a work to its end, or until it is told to stop. There is one [`Workspace`], and it is lent for as long as this
/// goes on. A device that lends it only to who needs it calls the one that this calls.
pub async fn work(
    work: &Work,
    ports: Ports<'_>,
    asker: Asker<'_>,
    space: &mut Workspace,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    match work {
        Work::Look
        | Work::WaitForCable
        | Work::Describe { .. }
        | Work::News { .. }
        | Work::Last { .. }
        | Work::Picture { .. }
        | Work::Backups
        | Work::Save { .. } => look(work, ports, asker, stop, tell).await,
        Work::Check { .. } | Work::Install { .. } => install(work, ports, asker, space, stop, tell).await,
        Work::Recovery(which) => recover(*which, ports, asker, tell).await,
        Work::Restore { .. } => restore(work, ports, asker, space, stop, tell).await,
        Work::Repair { .. } => repair(work, ports, asker, space, stop, tell).await,
    }
}

/// Goes on until it is done or told to stop, when the one who asked may.
async fn until<T, F: Future<Output = Result<T, ProblemCode>>>(
    work: &Work,
    asker: Asker<'_>,
    stop: &Stop,
    begin: impl FnOnce() -> F,
) -> Result<T, Ending> {
    if work.needs_permit() && asker.permit.is_none() {
        return Err(Ending::Failed(ProblemCode::Refused));
    }
    match stop.race(begin).await {
        Err(_) => Err(Ending::Stopped),
        Ok(done) => done.map_err(Ending::Failed),
    }
}

impl Work {
    fn needs_permit(&self) -> bool {
        use oxiflipper_protocol::oxi::Effect;
        oxiflipper_ui::Work::effect(self) > Effect::Listens
    }
}

/// Saves the settings, never over a file that is there, and gives where they are.
async fn save(card: &mut OnCard<'_, '_>, to: Option<&Place>, ports: Ports<'_>) -> Result<(Place, u32), ProblemCode> {
    let place = match to {
        Some(place) if is_file(card, place.as_str()).await.map_err(card_code)? => return Err(ProblemCode::Exists),
        Some(place) => place.clone(),
        None => {
            match card.files.make_folder(BACKUPS.itself()).await {
                Ok(()) | Err(Error::Exists) => {}
                Err(error) => return Err(card_code(error)),
            }
            let now = ports.clock.date();
            let mut number = 1;
            loop {
                let (year, month, day) = (now.year, now.month, now.day);
                let place = if number == 1 {
                    Text::from_format(format_args!("backup/settings-{year:04}-{month:02}-{day:02}.tar"))
                } else {
                    Text::from_format(format_args!("backup/settings-{year:04}-{month:02}-{day:02} ({number}).tar"))
                };
                if !is_file(card, place.as_str()).await.map_err(card_code)? {
                    break place;
                }
                number += 1;
            }
        }
    };
    let bytes = save_settings(card, place.as_str(), is_private, &mut [0; 512]).await.map_err(code_of)?;
    Ok((place, u32::try_from(bytes).unwrap_or(u32::MAX)))
}

/// What is never in a copy: the passcode, the keys, the pairings, and the rights of others.
fn is_private(name: &str) -> bool {
    const WORDS: [&str; 5] = ["passcode", "lock", "keys", "pairing", "rights"];
    // Whole words, because a clock has a lock in it.
    name.split(['.', '_', '-']).any(|part| WORDS.iter().any(|word| part.starts_with(word)))
}

const fn code_of(reason: Reason) -> ProblemCode {
    match reason {
        Reason::NoRoom(_) => ProblemCode::Full,
        Reason::NotWhole | Reason::Damaged => ProblemCode::Invalid,
        _ => ProblemCode::Failed,
    }
}
