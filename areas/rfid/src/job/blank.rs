// SPDX-License-Identifier: GPL-3.0-only

//! What writes a T5577 or an EM4305 and reads it back: a password that no copier knows is suggested, a card is copied to
//! a blank, and a locked T5577 is tried with one password after another.
//!
//! A blank never says whether it took a write, so a copy is judged by reading the card again
//! ([`Writing`](oxiflipper_rfid::Writing)). Two other things are asked of the chip in a way that changes nothing, so that
//! the screen says only what is true: whether a T5577 has a password ([`Open`](oxiflipper_rfid::t5577::Open), the direct
//! read of block 0), and whether an EM4305 wants one to be written ([`Answer`](oxiflipper_rfid::em4305::Answer), the read
//! of its configuration word). Where the card had its number before the write, the number does not prove that it took a
//! new password, and it is opened with that one for a moment. The reasons are in [`docs/architecture/hardware.md`](../../../docs/architecture/hardware.md).

use oxiflipper_app::Tell;
use oxiflipper_design::{Line, Text};
use oxiflipper_files::{Change, Data, Place, Update};
use oxiflipper_ports::{Blanking, Clock, Coil, Files, Heard, Random, Reading, Stop};
use oxiflipper_rfid::{
    Card, Demodulation, Progress, Reader, Writing, em4305,
    t5577::{self, Image, Open, Password},
};
use oxiflipper_signal::Pulse;
use oxiflipper_tags::{Chip, Copied};
use oxiflipper_ui::Permit;

use super::{PASSWORD_FIELD, Trouble, place};
use crate::{Found, Unlocked};

/// How many times a blank is written before it is clear that nothing changes.
const ROUNDS: usize = 3;
/// How many pulses a driver gives at a time.
const ROOM: usize = 64;
/// Writes go out in the field that a reader makes to hear most cards. A card that answers another is read back in that
/// one, so a write always starts at 125 kHz whatever the card.
const WRITING: Demodulation = Demodulation::Ask;

/// Makes a password that no copier knows, and that is not all zeros. While there are no numbers for one none is offered,
/// and the person can still type theirs.
pub async fn suggest(random: &dyn Random, tell: &Tell<'_, Found>) -> Result<(), Trouble> {
    let mut bytes = [0; 4];
    let password = loop {
        random.fill(&mut bytes)?;
        let password = u32::from_be_bytes(bytes);
        if password != 0 && !t5577::PASSWORDS.contains(&password) {
            break password;
        }
    };
    tell.fact(Found::Password(password)).await;
    Ok(())
}

/// Writes one blank, both ways, and reads it back, for at most a few rounds. It says which chip took the card, or why
/// none did. When nothing took, it asks the chip whether it is locked, so it says "it has a password" only where that was
/// proven. The password, when there is one, is kept in the card's file after the write worked.
#[allow(clippy::too_many_arguments, reason = "a write touches the coil, the clock, the files and the person's answer")]
pub async fn copy(
    card: &Card,
    there: Option<Card>,
    old: Password,
    new: Password,
    path: Option<&Line>,
    from: Option<&Line>,
    coil: &mut dyn Coil,
    clock: &dyn Clock,
    files: &mut Files<'_>,
    permit: Option<&Permit>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let permit = permit.ok_or(Trouble::Unasked)?;
    // A program copies a saved card by its file: the card and the password it had come from there.
    let (card, old) = match from {
        Some(path) => {
            let (card, saved) = super::read_card(files, place(path.as_str())?).await?;
            (card, old.or(saved))
        }
        None => (*card, old),
    };
    let card = &card;
    let demod = card.protocol().demodulation();
    // None when no reader would hear this card, so nobody could tell whether it was written.
    let (Some(mut writing), Some(wanted)) = (Writing::new(card), card.as_written()) else {
        tell.fact(Found::Copied(Copied::Never)).await;
        return Ok(());
    };
    // A password only goes on a T5577, and only where the card leaves room for it.
    let t5577 = card.t5577().filter(|image| new.is_none() || image.write(old, new).is_some());
    let em4305 = new.is_none().then(|| card.em4305()).flatten();
    if t5577.is_none() && em4305.is_none() {
        tell.fact(Found::Copied(Copied::Never)).await;
        return Ok(());
    }
    // What is on the back has to be the one that was approved, or silent as it was.
    let had = look(coil, clock, demod).await?;
    tell.fact(Found::Had(had)).await;
    let had_its_number = had.and_then(|found| found.as_written()) == Some(wanted);
    match had {
        Some(_) if had_its_number && new.is_none() => {
            tell.fact(Found::Copied(Copied::Same)).await;
            return Ok(());
        }
        Some(found) if Some(found) != there => {
            tell.fact(Found::Another).await;
            return Ok(());
        }
        _ => {}
    }
    let start = clock.now();
    let mut saw = false;
    for _ in 0..ROUNDS {
        if stop.is_stopped() {
            break;
        }
        if let Some(image) = &t5577
            && let Some(mut write) = image.write(old, new)
        {
            let heard = write_and_read(&mut write, demod, coil, clock, permit).await?;
            saw |= heard.is_some();
            if writing.judge(heard, elapsed(clock, start)) == Progress::Written {
                let has_it = match new {
                    Some(new) if had_its_number => has_password(image, new, wanted, demod, coil, clock, permit).await?,
                    _ => true,
                };
                if has_it {
                    return done(Chip::T5577, new, path, files, tell).await;
                }
            }
        }
        if let Some(image) = &em4305 {
            let mut write = image.write(old);
            let heard = write_and_read(&mut write, demod, coil, clock, permit).await?;
            saw |= heard.is_some();
            if writing.judge(heard, elapsed(clock, start)) == Progress::Written {
                return done(Chip::Em4305, None, path, files, tell).await;
            }
        }
        // Between two rounds a card that is neither the one approved nor the one being written ends it.
        if let Some(found) = look(coil, clock, demod).await?
            && found.as_written() != Some(wanted)
            && Some(found) != there
        {
            tell.fact(Found::Another).await;
            return Ok(());
        }
    }
    let copied = if !saw {
        Copied::NoneThere
    } else if established_lock(card, em4305.is_some(), coil, clock, permit).await? {
        Copied::Locked
    } else {
        Copied::NoChange
    };
    tell.fact(Found::Copied(copied)).await;
    Ok(())
}

/// Whether a card that sends this number has this password. One that has it can be opened with it, and only an open one
/// answers the direct read. It is closed again before this says anything, whatever was heard.
async fn has_password(
    image: &Image,
    password: u32,
    wanted: Card,
    demod: Demodulation,
    coil: &mut dyn Coil,
    clock: &dyn Clock,
    permit: &Permit,
) -> Result<bool, Trouble> {
    let mut gaps = t5577::open(password).chain(t5577::ask());
    let was_opened = prove(&mut gaps, &mut Open::unlocked(), coil, clock, permit).await?;
    for _ in 0..ROUNDS {
        let heard = write_and_read(&mut image.close(), demod, coil, clock, permit).await?;
        // An EM4100 sends its number while it is open too.
        if heard.and_then(|card| card.as_written()) == Some(wanted)
            && !prove(&mut t5577::ask(), &mut Open::unlocked(), coil, clock, permit).await?
        {
            return Ok(was_opened);
        }
    }
    Ok(false)
}

/// Raises the field to write in it, once the chip has forgotten what it was doing and has woken up again.
async fn raise<'c>(coil: &'c mut dyn Coil, clock: &dyn Clock, permit: &'c Permit) -> Blanking<'c> {
    clock.sleep(Writing::HALT.into()).await;
    let blanking = Blanking::new(coil, permit, WRITING.field());
    clock.sleep(Writing::WAKE.into()).await;
    blanking
}

/// Writes the gaps at 125 kHz and reads the card back. A card that answers that same field is read with the field never
/// dropping; one that answers another, such as the phase-coded cards, is read in the field that it needs once the write
/// is over.
async fn write_and_read(
    gaps: &mut (impl Iterator<Item = Pulse> + ?Sized),
    demod: Demodulation,
    coil: &mut dyn Coil,
    clock: &dyn Clock,
    permit: &Permit,
) -> Result<Option<Card>, Trouble> {
    let mut reader = Reader::new(demod);
    let mut buffer = [Pulse::low(0); ROOM];
    {
        let mut blanking = raise(coil, clock, permit).await;
        blanking.write(&mut { gaps }).await.map_err(|_| Trouble::Late)?;
        if demod == WRITING {
            let end = clock.now().saturating_add(u64::from(Writing::READ_BACK));
            loop {
                let left = end.saturating_sub(clock.now());
                if left == 0 {
                    return Ok(None);
                }
                let Some(Heard::Pulses(count)) = clock.within(left, || blanking.hear(&mut buffer)).await else {
                    continue;
                };
                if let Some(card) = feed(buffer.get(..count).unwrap_or_default(), &mut reader) {
                    return Ok(Some(card));
                }
            }
        }
    }
    // The field dropped. A phase-coded card is read in its own, weaker field.
    let mut reading = Reading::new(coil, demod.field());
    let start = clock.now();
    let end = start.saturating_add(u64::from(Reader::SETTLE + Writing::READ_BACK));
    loop {
        let left = end.saturating_sub(clock.now());
        if left == 0 {
            return Ok(None);
        }
        let Some(Heard::Pulses(count)) = clock.within(left, || reading.hear(&mut buffer)).await else {
            continue;
        };
        let settled = clock.now().saturating_sub(start) >= u64::from(Reader::SETTLE);
        if settled && let Some(card) = feed(buffer.get(..count).unwrap_or_default(), &mut reader) {
            return Ok(Some(card));
        }
    }
}

/// Feeds a reader what the field said, and gives the card it believes.
fn feed(pulses: &[Pulse], reader: &mut Reader) -> Option<Card> {
    pulses.iter().filter_map(|pulse| reader.feed(*pulse)).last()
}

/// Whether a copy that did not take failed because the blank has a password, as far as that can be asked without changing
/// anything. Only an EM4305 says so: reading its configuration word tells whether it wants a password to be written. A
/// T5577 cannot be told from a card that no write reaches, so this says no, and the screen stays "locked, or not made for
/// it".
async fn established_lock(
    card: &Card,
    maybe_em4305: bool,
    coil: &mut dyn Coil,
    clock: &dyn Clock,
    permit: &Permit,
) -> Result<bool, Trouble> {
    let Some(mut answer) = maybe_em4305.then(|| em4305::Answer::new(card)).flatten() else {
        return Ok(false);
    };
    let mut blanking = raise(coil, clock, permit).await;
    blanking.write(&mut em4305::ask()).await.map_err(|_| Trouble::Late)?;
    let mut buffer = [Pulse::low(0); ROOM];
    let end = clock.now().saturating_add(u64::from(Reader::SETTLE + Reader::PATIENCE));
    loop {
        let left = end.saturating_sub(clock.now());
        if left == 0 {
            return Ok(false);
        }
        let Some(Heard::Pulses(count)) = clock.within(left, || blanking.hear(&mut buffer)).await else {
            continue;
        };
        for pulse in buffer.get(..count).unwrap_or_default() {
            if let Some(locked) = answer.feed(*pulse) {
                return Ok(locked);
            }
        }
    }
}

/// Says the copy worked, and keeps the password in the card's file. A password that cannot be saved there is told, so the
/// person can write it down; the card is written all the same.
async fn done(
    chip: Chip,
    password: Password,
    path: Option<&Line>,
    files: &mut Files<'_>,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let kept = match (path, password) {
        (Some(path), Some(password)) => keep_password(path.as_str(), password, files).await.is_ok(),
        // Nothing to save, or a card that is not saved and so has no file for it.
        _ => password.is_none(),
    };
    let copied = match (password, kept) {
        (Some(password), false) => Copied::WriteDown { chip, password },
        _ => Copied::Done { chip, password },
    };
    tell.fact(Found::Copied(copied)).await;
    Ok(())
}

/// Puts the password into the card's file, keeping its other lines.
async fn keep_password(path: &str, password: u32, files: &mut Files<'_>) -> Result<(), Trouble> {
    let path = place(path)?;
    let hex = Text::<8>::from_format(format_args!("{password:08X}"));
    let mut file = files.open(path).await?;
    let mut update: Update<'_, 1> = Update::new([(PASSWORD_FIELD, Change::Set(Data::Text(hex.as_str())))]);
    let _: core::ops::ControlFlow<()> = files
        .read_text(&mut file, Place::START, |part| {
            update.scan(&part);
            core::ops::ControlFlow::Continue(())
        })
        .await?;
    let mut saving = files.save(path).await?;
    saving.write_pieces(&mut file, &mut update.pieces()).await?;
    saving.finish().await?;
    Ok(())
}

/// How many passwords from the person's list are read before the rest are left out. It is far more than any list a
/// person would keep by hand.
const FROM_FILE: usize = 256;

/// Tries one password after another on a locked T5577, and says which one opened it. The given ones come first, then,
/// when `and_known`, the ones that copiers are known to use and the lines of the person's `passwords.txt`.
///
/// A card in password mode goes on sending its number whatever is tried, so hearing the number proves nothing. The proof
/// is the direct read of block 0, which a chip answers only once it has no password: an unlocked T5577 answers it, a
/// still-locked one goes on with its card. So a password opened the card only when that read is answered after it.
#[allow(clippy::too_many_arguments, reason = "an unlock reads the coil, the clock, the files and the person's answer")]
pub async fn unlock(
    there: Option<Card>,
    first: crate::First,
    and_known: bool,
    coil: &mut dyn Coil,
    clock: &dyn Clock,
    files: &mut Files<'_>,
    permit: Option<&Permit>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let permit = permit.ok_or(Trouble::Unasked)?;
    let demod = Demodulation::Ask;
    // Nothing on the back, nothing to open.
    let seen = look(coil, clock, demod).await?;
    if seen.is_none() && there.is_none() {
        tell.fact(Found::Unlocked(Unlocked::NoneThere)).await;
        return Ok(());
    }
    // With no number named, the first card that answers is the one to open, so hearing it is not "another card".
    let there = there.or(seen);
    // A card that already answers the direct read has no password, and is left as it is.
    if let Some(mut open) = seen.and_then(|card| Open::new(&card))
        && prove(&mut t5577::ask(), &mut open, coil, clock, permit).await?
    {
        tell.fact(Found::Unlocked(Unlocked::Already)).await;
        return Ok(());
    }
    let mut from_file = [0; FROM_FILE];
    let (count, skipped) = if and_known { read_passwords(&mut from_file, files).await? } else { (0, 0) };
    let from_file = from_file.get(..count).unwrap_or_default();
    tell.fact(Found::Passed(skipped)).await;
    let known = and_known.then_some(t5577::PASSWORDS).into_iter().flatten();
    let order = first.iter().chain(known).chain(from_file.iter().copied());
    let known_count = if and_known { t5577::PASSWORDS.len() as u32 } else { 0 };
    let total = first.iter().count() as u32 + known_count + from_file.len() as u32;
    let mut tried = 0;
    for password in order {
        if stop.is_stopped() {
            return Ok(());
        }
        tried += 1;
        tell.progress(tried, total);
        // A card that is neither what was approved nor silent ends it.
        if let Some(found) = look(coil, clock, demod).await?
            && Some(found) != there
        {
            tell.fact(Found::Unlocked(Unlocked::Another)).await;
            return Ok(());
        }
        // The write leaves an open EM4100; the direct read that follows is answered only if it truly opened.
        let mut gaps = t5577::unlock(password).chain(t5577::ask());
        let mut open = Open::unlocked();
        if prove(&mut gaps, &mut open, coil, clock, permit).await? {
            let is_empty = match (there, look(coil, clock, demod).await?) {
                (Some(was), Some(now)) => was.as_written() != now.as_written(),
                (Some(_), None) => true,
                (None, _) => true,
            };
            tell.fact(Found::Unlocked(Unlocked::Opened { password, is_empty })).await;
            return Ok(());
        }
    }
    tell.fact(Found::Unlocked(Unlocked::NoneOpened)).await;
    Ok(())
}

/// Whether the chip answers the direct read that these gaps end with, which proves it has no password. It answers until
/// it has no field, so it is left without one, and says its card again to whoever listens next.
async fn prove(
    gaps: &mut impl Iterator<Item = Pulse>,
    open: &mut Open,
    coil: &mut dyn Coil,
    clock: &dyn Clock,
    permit: &Permit,
) -> Result<bool, Trouble> {
    let is_answered = ask(gaps, open, coil, clock, permit).await;
    clock.sleep(Writing::HALT.into()).await;
    is_answered
}

/// Sends the gaps at 125 kHz and listens. The field stays on from the gaps into the listening, so the answer is not
/// missed.
async fn ask(
    gaps: &mut impl Iterator<Item = Pulse>,
    open: &mut Open,
    coil: &mut dyn Coil,
    clock: &dyn Clock,
    permit: &Permit,
) -> Result<bool, Trouble> {
    let mut blanking = raise(coil, clock, permit).await;
    blanking.write(gaps).await.map_err(|_| Trouble::Late)?;
    let mut buffer = [Pulse::low(0); ROOM];
    let end = clock.now().saturating_add(u64::from(Writing::READ_BACK));
    loop {
        let left = end.saturating_sub(clock.now());
        if left == 0 {
            return Ok(false);
        }
        let Some(Heard::Pulses(count)) = clock.within(left, || blanking.hear(&mut buffer)).await else {
            continue;
        };
        for pulse in buffer.get(..count).unwrap_or_default() {
            if open.feed(*pulse) {
                return Ok(true);
            }
        }
    }
}

/// Reads the passwords of `/ext/lfrfid/passwords.txt` into `all`, as many as there is room for. Gives how many were
/// read and how many lines were no password and were passed over. No file, or no SD card, is no passwords, not a failure.
async fn read_passwords(all: &mut [u32; FROM_FILE], files: &mut Files<'_>) -> Result<(usize, u32), Trouble> {
    use core::ops::ControlFlow;

    let mut file = match files.open(place("/ext/lfrfid/passwords.txt")?).await {
        Ok(file) => file,
        Err(oxiflipper_storage::Error::NotFound | oxiflipper_storage::Error::Gone) => return Ok((0, 0)),
        Err(error) => return Err(error.into()),
    };
    let mut count = 0;
    let mut skipped = 0;
    let flow = files.read_text(&mut file, Place::START, |part| {
        let Ok(line) = core::str::from_utf8(part.raw) else {
            skipped += 1;
            return ControlFlow::Continue(());
        };
        match t5577::password_in(line) {
            Ok(Some(password)) => {
                if let Some(slot) = all.get_mut(count) {
                    *slot = password;
                    count += 1;
                }
            }
            Ok(None) => {}
            Err(_) => skipped += 1,
        }
        ControlFlow::Continue(())
    });
    let _: ControlFlow<()> = flow.await?;
    Ok((count, skipped))
}

/// Reads what is on the back once, long enough to believe a card, or nothing.
async fn look(coil: &mut dyn Coil, clock: &dyn Clock, demod: Demodulation) -> Result<Option<Card>, Trouble> {
    let mut reading = Reading::new(coil, demod.field());
    let mut reader = Reader::new(demod);
    let mut buffer = [Pulse::low(0); ROOM];
    let start = clock.now();
    let end = start.saturating_add(u64::from(Reader::SETTLE + Reader::PATIENCE));
    loop {
        let left = end.saturating_sub(clock.now());
        if left == 0 {
            return Ok(None);
        }
        let Some(Heard::Pulses(count)) = clock.within(left, || reading.hear(&mut buffer)).await else {
            continue;
        };
        let settled = clock.now().saturating_sub(start) >= u64::from(Reader::SETTLE);
        if let Some(card) = feed(buffer.get(..count).unwrap_or_default(), &mut reader)
            && settled
        {
            return Ok(Some(card));
        }
    }
}

/// The time since the first write, in milliseconds.
fn elapsed(clock: &dyn Clock, start: u64) -> u32 {
    clock.now().saturating_sub(start) as u32
}
