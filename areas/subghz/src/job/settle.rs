// SPDX-License-Identifier: GPL-3.0-only

//! What comes of a signal once it is in [`Held`]: who made the remote, whether a file has it already, and the log. All of
//! it needs the card, and is the larger half of listening, so each part does as much of it as it has to:
//!
//! - A part whose screens open over the list only hears, and [`Held`] knows what is still due.
//! - The part that has the list brings each code to the card at once, with [`settle_codes`].
//! - What writes the others, and what saves without anybody's name for it, is as large as what hears them. So that is in a
//!   part of its own, which does it with [`settle`] when nothing listens any more. For whoever listens for hours it does so
//!   meanwhile, in a moment when nobody sends.

use oxiflipper_app::Tell;
use oxiflipper_design::Line;
use oxiflipper_ports::codes::{Cipher, Code, Codes, Name, Needs};
use oxiflipper_ports::{Clock, Files, apart};
use oxiflipper_ui::NewNames;

use super::{AUTOSAVE, Trouble, card, log, maker};
use crate::{Again, Found, Held, Kept, heard::Rows, held::Due};

/// What a signal is called that nobody saved by hand.
#[derive(Clone, Copy)]
pub struct Called<'c> {
    pub names: NewNames,
    pub clock: &'c dyn Clock,
}

/// Without its card the list is still here, and only lost with the area. The screen says so before the person leaves.
async fn is_there(done: Result<(), Trouble>, held: &mut Held, tell: &Tell<'_, Found>) {
    if done.is_err() {
        held.is_on_card = false;
        tell.fact(Found::NotKept).await;
    }
}

/// Forgets one that the person removed.
pub async fn remove(at: u8, files: &mut Files<'_>, held: &mut Held, tell: &Tell<'_, Found>) {
    held.remove(at);
    forget(at, files, held, tell).await;
}

async fn forget(at: u8, files: &mut Files<'_>, held: &mut Held, tell: &Tell<'_, Found>) {
    let done = log::forget(files, held, at).await;
    is_there(done, held, tell).await;
    held.settled(at);
}

/// The same remote has only one row from now on, also of those that came before the person wanted that.
pub async fn join(files: &mut Files<'_>, codes: &dyn Codes, held: &mut Held, tell: &Tell<'_, Found>) {
    for into in 0..Rows::MOST as u8 {
        while let Some(gone) = held.join(codes, into) {
            tell.fact(Found::Joined { into, gone, times: held.times(into) }).await;
            let done = log::join(files, held, into, gone).await;
            is_there(done, held, tell).await;
        }
    }
}

/// Finds who made it, before anybody hears of it.
pub async fn name(files: &mut Files<'_>, cipher: &mut dyn Cipher, codes: &dyn Codes, code: Code) -> Code {
    if code.protocol().needs() == Needs::Maker { maker(files, cipher, codes, code).await.0 } else { code }
}

/// The same for one that was heard where nobody could look.
async fn name_later(
    at: u8,
    files: &mut Files<'_>,
    cipher: &mut dyn Cipher,
    codes: &dyn Codes,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) {
    if let Some((code, ..)) = held.whole(at)
        && code.protocol().needs() == Needs::Maker
        && code.maker().name.is_none()
    {
        let (code, _) = maker(files, cipher, codes, code).await;
        held.change(at, &code);
        if let Some(name) = code.maker().name.filter(|name| *name != Name::UNKNOWN) {
            tell.fact(Found::Made { at, name }).await;
        }
    }
}

/// Finds the file of the person that has it already.
async fn recognize(at: u8, files: &mut Files<'_>, codes: &dyn Codes, held: &mut Held, tell: &Tell<'_, Found>) {
    if held.is_saved(at) {
        return;
    }
    if let Some((code, ..)) = held.whole(at)
        && let Some(name) = card::known(&code, files, codes).await
    {
        held.saved(at);
        let done = log::keep_name(files, held, at, name.as_str()).await;
        is_there(done, held, tell).await;
        tell.fact(Found::Named { at, name }).await;
    }
}

/// Brings the card to the codes that are held, and leaves all that is no code to [`settle`]. When it saves all, that is
/// true of each new one too.
pub async fn settle_codes(
    saves_all: bool,
    files: &mut Files<'_>,
    cipher: &mut dyn Cipher,
    codes: &dyn Codes,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) {
    while let Some((at, due)) = held.next_code_due(saves_all) {
        if due == Due::GONE {
            forget(at, files, held, tell).await;
            continue;
        }
        name_later(at, files, cipher, codes, held, tell).await;
        if let Some((code, radio, when)) = held.whole(at) {
            let done = log::keep_code(files, held, at, (&code, &radio, when)).await;
            is_there(done, held, tell).await;
        }
        held.settled(at);
        if due.is_new() {
            recognize(at, files, codes, held, tell).await;
        }
    }
}

/// Brings the card to all that is held. When this is stopped halfway, the rest is still due.
#[allow(clippy::too_many_arguments, reason = "each is lent for itself, as in `send_file`")]
pub async fn settle(
    saves_all: bool,
    called: Called<'_>,
    files: &mut Files<'_>,
    cipher: &mut dyn Cipher,
    codes: &dyn Codes,
    again: Again,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    while let Some((at, due)) = held.next_due() {
        if due == Due::GONE {
            forget(at, files, held, tell).await;
            continue;
        }
        apart(|| name_later(at, files, cipher, codes, held, tell)).await;
        let name = if saves_all && due.is_new() && !held.is_saved(at) {
            Some(apart(|| autosave(at, called, files, again, held)).await?)
        } else {
            None
        };
        let mut done = apart(|| log::keep(files, held, again, at)).await;
        if let (Ok(()), Some(name)) = (&done, &name) {
            done = log::keep_name(files, held, at, name.as_str()).await;
        }
        is_there(done, held, tell).await;
        held.settled(at);
        if due.is_new() {
            apart(|| recognize(at, files, codes, held, tell)).await;
        }
    }
    Ok(())
}

/// Saves what was heard, and gives the name that it got. Nobody looked at it, so the name says which protocol it is.
async fn autosave(
    at: u8,
    called: Called<'_>,
    files: &mut Files<'_>,
    again: Again,
    held: &mut Held,
) -> Result<Line, Trouble> {
    let (kept, radio, when) = held.get(at, again).ok_or(Trouble::Gone)?;
    let word = match &kept {
        Kept::Code(code) => code.protocol().name(),
        Kept::Bits(_) => "BinRAW",
        Kept::Report { report, .. } => report.kind(),
    };
    let name = card::free(files, AUTOSAVE, called.names.name(word, when, called.clock.now()).as_str()).await?;
    let file = card::file_of(name.as_str());
    let saving = card::write(files, AUTOSAVE.path(file.as_str())?, &kept, &radio).await?;
    saving.finish().await?;
    held.saved(at);
    Ok(name)
}
