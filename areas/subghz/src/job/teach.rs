// SPDX-License-Identifier: GPL-3.0-only

//! What a new remote needs from the old one: its seed, all of it, or a copy that is on the card already.

use core::num::NonZeroU32;
use core::ops::ControlFlow;

use oxiflipper_design::Line;
use oxiflipper_ports::Radio;
use oxiflipper_ports::codes::{Code, Codes, Extra, Fact, Maker, Owner, Protocol, Refused, Secret, Selection, Signal};

use super::air::{Catcher, Caught, There, Tuner};
use super::card::{each_within, preset_in, preset_of};
use super::{Bench, SIGNALS, Trouble, owner, place, read, secret, without};
use crate::{FOLDER, Found, Held, Learning, Meaning, Moment, Of, Repeats, Wants, WhenFull, report::Senses};

/// What a remote of KeeLoq has as its button while it says its seed.
const TEACHING: u8 = 0xF;

pub async fn learn(
    how: &Learning,
    bench: &mut Bench<'_>,
    radio: &mut dyn Radio,
    held: &mut Held,
) -> Result<(), Trouble> {
    let old = match how.wants {
        Wants::Seed(_) => None,
        Wants::Remote { maker, seed } => match owner(&mut bench.files, bench.cipher, bench.codes, maker.key()).await {
            Some(owner) => Some((owner, seed)),
            None => return Err(without(&mut bench.files, Refused::NoMaker).await),
        },
    };
    held.forget(Of::Beside);
    let frequency = how.setting.frequency;
    let preset = match &how.like_file {
        Some(path) => preset_in(place(path.as_str())?, &mut bench.files).await?,
        None => preset_of(&how.setting.modulation, bench).await?,
    };
    let mut tuner = Tuner::new(&how.setting, preset, bench.tell, held).await?;
    let mut catcher = Catcher::new(bench.codes, frequency, Selection::ALL, Senses::default(), false);
    loop {
        let used = tuner.go(radio, frequency, bench.tell).await?;
        let mut there = There::new(radio, bench.clock, used);
        loop {
            let code = match catcher.next(bench.codes, &mut there, &mut [], held.bits()).await? {
                Caught::Code(code) => code,
                Caught::Elsewhere => break,
                Caught::Nothing | Caught::Bits | Caught::Report(_) => continue,
            };
            let seed = said_seed(&code, &Meaning::read(bench.codes, &code, &Secret::None));
            match (how.wants, &old) {
                (Wants::Seed(protocol), _) => {
                    if let Some(seed) = seed.filter(|_| code.protocol() == protocol) {
                        bench.tell.fact(Found::Seed(seed)).await;
                        return Ok(());
                    }
                }
                (Wants::Remote { .. }, Some((owner, its_seed))) if seed.is_none() => {
                    let Some(code) = of_owner(bench.codes, &code, owner, *its_seed) else { continue };
                    let moment = Moment {
                        frequency,
                        modulation: tuner.modulation,
                        strength: there.loudness(),
                        when: bench.clock.date(),
                        place: None,
                        of: Of::Beside,
                    };
                    held.keep(bench.codes, &code, &moment, Repeats::OneRow, WhenFull::RemoveOld).tell(bench.tell).await;
                    return Ok(());
                }
                (Wants::Remote { .. }, _) => {}
            }
        }
        drop(there);
        catcher.reset(bench.codes);
    }
}

/// What a remote says that is teaching, and nothing for any other code.
pub fn said_seed(code: &Code, means: &Meaning) -> Option<NonZeroU32> {
    let (mut is_teaching, mut seed) = (false, None);
    means.facts().for_each(|fact| match (code.protocol(), fact) {
        (Protocol::FaacSlh, Fact::Programming) | (Protocol::KeeLoq, Fact::Button(TEACHING, _)) => is_teaching = true,
        (Protocol::FaacSlh, Fact::Seed(said)) => seed = said,
        // Its first digit is the one of the button (Read, `documentation/SubGHzRemoteProg.md` of upstream).
        (Protocol::KeeLoq, Fact::Hopping(said)) => seed = Some(said & 0x0FFF_FFFF),
        _ => {}
    });
    NonZeroU32::new(seed.filter(|_| is_teaching)?)
}

/// The code with its maker and its seed, when it is a remote that has both.
fn of_owner(codes: &dyn Codes, code: &Code, owner: &Owner, seed: NonZeroU32) -> Option<Code> {
    if code.protocol() != Protocol::KeeLoq {
        return None;
    }
    let code = code.with(Extra::Maker(Maker { name: Some(*owner.name()), seed: Some(seed.get()) }));
    codes.remote(&code, &Secret::Maker(*owner))?.counter?;
    Some(code)
}

/// The remotes of this maker, in whichever folder.
pub async fn others(maker: &str, path: &str, bench: &mut Bench<'_>) -> Result<(), Trouble> {
    let Bench { files, cipher, codes, tell, .. } = bench;
    each_within(
        files,
        |_| true,
        async |files, name| {
            let is_itself = path.strip_prefix(FOLDER).and_then(|path| path.strip_prefix('/')) == Some(name);
            let Ok(other) = SIGNALS.path(name) else { return ControlFlow::Continue(()) };
            if is_itself {
                return ControlFlow::Continue(());
            }
            // A file that makes no sense is of another maker.
            let Ok((saved, _)) = read(files, *codes, other, None).await else { return ControlFlow::Continue(()) };
            let Signal::Code(code) = saved.signal else { return ControlFlow::Continue(()) };
            // Only a file without a name has to be opened with the keys.
            let code = match code.maker().name {
                None if code.protocol() == Protocol::KeeLoq => secret(files, *cipher, *codes, code).await.0,
                _ => code,
            };
            if code.maker().name.is_some_and(|name| name.as_str() == maker) {
                tell.fact(Found::File { name: Line::of(name), is_folder: false }).await;
            }
            ControlFlow::Continue(())
        },
    )
    .await
}
