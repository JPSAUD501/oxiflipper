// SPDX-License-Identifier: GPL-3.0-only

//! What a new remote needs from the old one: its seed, all of it, or a copy that is on the card already.

use core::num::NonZeroU32;
use core::ops::ControlFlow;

use oxiflipper_app::Tell;
use oxiflipper_design::Line;
use oxiflipper_ports::{Clock, Files, Radio};
use oxiflipper_subghz::{
    BinRaw, Cipher, Code, Extra, Fact, Maker, Owner, Protocol, Refused, Secret, Selection, Signal,
};

use super::air::{Catcher, Caught, There, Tuner};
use super::card::each;
use super::{SIGNALS, Trouble, log, owner, read, secret, without};
use crate::{FOLDER, Found, Held, Learning, Moment, Of, Repeats, Reports, Wants, WhenFull, report::Senses};

/// What a remote of KeeLoq has as its button while it says its seed.
const TEACHING: u8 = 0xF;

/// The same remote for a receiver whose remotes have this seed.
pub fn with_seed(code: &Code, seed: NonZeroU32, secret: &Secret) -> Result<Code, Refused> {
    // Its counter goes on from where it is, and only its own seed says where that is.
    let remote = code.remote(secret).filter(|remote| remote.counter.is_some()).ok_or(Refused::NoSeed)?;
    code.with(Extra::Seed(Some(seed.get()))).with_remote(&remote, secret)
}

pub async fn learn(
    how: &Learning,
    files: &mut Files<'_>,
    clock: &dyn Clock,
    radio: &mut dyn Radio,
    cipher: &mut dyn Cipher,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let old = match how.wants {
        Wants::Seed(_) => None,
        Wants::Remote { maker, seed } => match owner(files, cipher, maker).await {
            Some(owner) => Some((owner, seed)),
            None => return Err(without(files, Refused::NoMaker).await),
        },
    };
    let frequency = how.setting.frequency;
    let senses = Senses::new(how.setting.modulation, Reports::NONE);
    let mut catcher = Catcher::new(frequency, Selection::ALL, senses, false, &mut []);
    let mut tuner = Tuner::new(&how.setting, tell);
    loop {
        tuner.go(radio, frequency).await?;
        let mut there = There::new(radio, clock);
        loop {
            let code = match catcher.next(&mut there).await {
                Caught::Code(code) => code,
                Caught::Elsewhere => break,
                Caught::Nothing | Caught::Bits | Caught::Report(_) => continue,
            };
            let seed = said_seed(&code);
            match (how.wants, &old) {
                (Wants::Seed(protocol), _) => {
                    if let Some(seed) = seed.filter(|_| code.protocol() == protocol) {
                        tell.fact(Found::Seed(seed)).await;
                        return Ok(());
                    }
                }
                (Wants::Remote { .. }, Some((owner, its_seed))) if seed.is_none() => {
                    let Some(code) = of_owner(&code, owner, *its_seed) else { continue };
                    let moment = Moment {
                        frequency,
                        modulation: how.setting.modulation,
                        strength: there.loudness(),
                        when: clock.date(),
                        place: None,
                        of: Of::Air,
                    };
                    let mut news = [None, None];
                    let mut places = news.iter_mut();
                    let at = held.keep(&code, &moment, Repeats::OneRow, WhenFull::RemoveOld, &mut |found| {
                        if let Some(place) = places.next() {
                            *place = Some(found);
                        }
                    });
                    // The screen goes on once it knows, and nobody waits for the card after that.
                    if let Some(at) = at {
                        let _ = log::keep(files, held, at, Some(moment.strength), None).await;
                    }
                    for found in news.into_iter().flatten() {
                        tell.fact(found).await;
                    }
                    return Ok(());
                }
                (Wants::Remote { .. }, _) => {}
            }
        }
        drop(there);
        catcher.reset();
    }
}

/// What a remote says that is teaching, and nothing for any other code.
pub fn said_seed(code: &Code) -> Option<NonZeroU32> {
    let (mut is_teaching, mut seed) = (false, None);
    code.facts(&Secret::None, |fact| match (code.protocol(), fact) {
        (Protocol::FaacSlh, Fact::Programming) | (Protocol::KeeLoq, Fact::Button(TEACHING, _)) => is_teaching = true,
        (Protocol::FaacSlh, Fact::Seed(said)) => seed = said,
        // Its first digit is the one of the button (Read, `documentation/SubGHzRemoteProg.md` of upstream).
        (Protocol::KeeLoq, Fact::Hopping(said)) => seed = Some(said & 0x0FFF_FFFF),
        _ => {}
    });
    NonZeroU32::new(seed.filter(|_| is_teaching)?)
}

/// The code with its maker and its seed, when it is a remote that has both.
fn of_owner(code: &Code, owner: &Owner, seed: NonZeroU32) -> Option<Code> {
    if code.protocol() != Protocol::KeeLoq {
        return None;
    }
    let code = code.with(Extra::Maker(Maker { name: Some(*owner.name()), seed: Some(seed.get()) }));
    code.remote(&Secret::Maker(*owner))?.counter?;
    Some(code)
}

pub async fn others(
    maker: &str,
    path: &str,
    files: &mut Files<'_>,
    cipher: &mut dyn Cipher,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    of_folder("", maker, path, files, cipher, tell).await?;
    // One after the other, so that there is only one list of names in memory.
    for number in 0.. {
        let (mut left, mut folder) = (number, None);
        each(SIGNALS.itself(), files, async |_, name, is_folder| {
            match (is_folder, left) {
                (true, 0) => {
                    folder = Some(name);
                    return ControlFlow::Break(());
                }
                (true, _) => left -= 1,
                (false, _) => {}
            }
            ControlFlow::Continue(())
        })
        .await?;
        let Some(folder) = folder else { break };
        of_folder(folder.as_str(), maker, path, files, cipher, tell).await?;
    }
    Ok(())
}

/// The remotes of this maker that are in one folder. A file that makes no sense is of another one.
async fn of_folder(
    folder: &str,
    maker: &str,
    path: &str,
    files: &mut Files<'_>,
    cipher: &mut dyn Cipher,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let slash = if folder.is_empty() { "" } else { "/" };
    let mut bits = BinRaw::EMPTY;
    each(SIGNALS.path(folder)?, files, async |files, name, is_folder| {
        let name = Line::from_format(format_args!("{folder}{slash}{}", name.as_str()));
        let other = Line::from_format(format_args!("{FOLDER}/{}", name.as_str()));
        if is_folder || other.as_str() == path {
            return ControlFlow::Continue(());
        }
        let Ok((saved, _)) = read(files, other.as_str(), &mut bits).await else { return ControlFlow::Continue(()) };
        let Signal::Code(code) = saved.signal else { return ControlFlow::Continue(()) };
        // Only a file without a name has to be opened with the keys.
        let code = match code.maker().name {
            None if code.protocol() == Protocol::KeeLoq => secret(files, cipher, code).await.0,
            _ => code,
        };
        if code.maker().name.is_some_and(|name| name.as_str() == maker) {
            tell.fact(Found::File { name, is_folder }).await;
        }
        ControlFlow::Continue(())
    })
    .await
}
