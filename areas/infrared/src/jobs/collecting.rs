// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_app::Tell;
use oxiflipper_design::Line;
use oxiflipper_files::{Place, header};
use oxiflipper_infrared::KINDS;
use oxiflipper_ports::{Files, Saving, Stop};
use oxiflipper_ui::Ending;

use super::{
    FNV, Failure, Kept, OTHER, Ports, Result, digest, ending,
    library::Signals,
    next, path_of,
    saving::{is_free, names_for_new},
};
use crate::{Found, Held, Reason, keys::MOST, work::Work};

/// Does a work of the part that makes a remote of a library to its end, or until it is told to stop.
pub async fn run_collecting(
    work: &Work,
    ports: Ports<'_>,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    let Ports { mut files, clock, .. } = ports;
    let result = match work {
        Work::Names { word, names } => {
            let made = names.name(word.as_str(), clock.date(), clock.now());
            stop.race(|| names_for_new(&mut files, &made, tell)).await
        }
        Work::Collect { path, name, number, to } => {
            let signals = Signals::new(path.as_str(), name.as_str(), *number);
            match stop.race(|| collect(&mut files, signals, to, held, tell)).await {
                Ok(Ok(Some(saving))) => Ok(saving.finish().await.map_err(Failure::from)),
                other => other.map(|saving| saving.map(drop)),
            }
        }
        _ => return OTHER,
    };
    ending(result, tell).await
}

/// What worked goes first, and then all others of the same device: those that say the same address, or that are under
/// the same model.
async fn collect<'f>(
    files: &'f mut Files<'_>,
    mut signals: Signals<'_>,
    to: &Line,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<Option<Saving<'f>>> {
    if !is_free(files, to.as_str(), tell).await? {
        return Ok(None);
    }
    let whose = |kept: &core::result::Result<Kept, _>| match kept {
        Ok(Kept::Known(message)) => Some((message.protocol(), message.address())),
        _ => None,
    };
    let own = |name: &Line| name.as_str().bytes().fold(FNV, |own, byte| digest(own, &[byte.to_ascii_lowercase()]));

    let mut file = files.open(path_of(signals.path)?).await?;
    let (first, _) = signals.next(files, &mut file, held.room()).await?.ok_or(Reason::Gone)?;
    let (remote, model) = (whose(&first.kept), signals.model);

    /// The name, where the signal starts and ends, and whether it has the end of its last line.
    const WIDTH: usize = 4;
    let (all, _) = held.room().as_chunks_mut::<WIDTH>();
    let all = &mut all[..MOST];
    all[0] = [own(&first.name), first.place.offset, first.end, first.is_closed.into()];
    let (mut count, mut at, mut from) = (1, 0, Some(Place::START));
    while let Some(place) = from {
        let Some(entry) = next(files, &mut file, place, &mut []).await? else { break };
        let [before, after] = entry.models;
        at = if before > 0 { before } else { at };
        let is_like = model > 0 && at == model || remote.is_some() && whose(&entry.kept) == remote;
        let own = own(&entry.name);
        if is_like
            && !all[..count].iter().any(|[other, ..]| *other == own)
            && let Some(new) = all.get_mut(count)
        {
            *new = [own, entry.place.offset, entry.end, entry.is_closed.into()];
            count += 1;
        }
        at = if after > 0 { after } else { at };
        from = entry.next;
    }

    let mut saving = files.save(path_of(to.as_str())?).await?;
    saving.write_text(header(KINDS[0].name, 1)).await?;
    for [_, start, end, is_closed] in &all[..count] {
        saving.write(b"#\n").await?;
        saving.copy(&mut file, u64::from(*start)..u64::from(*end)).await?;
        if *is_closed == 0 {
            saving.write(b"\n").await?;
        }
    }
    Ok(Some(saving))
}
