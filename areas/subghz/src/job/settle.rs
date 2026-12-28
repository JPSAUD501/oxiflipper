// SPDX-License-Identifier: GPL-3.0-only

//! What comes of a signal once it is in [`Held`]: who made the remote, whether a file has it already, and the log. All of
//! it needs the card, and is the larger half of listening. So a part whose screens open over the list only hears, and
//! [`Held`] knows what is still due. The part that has the list does that when it is back.

use oxiflipper_app::Tell;
use oxiflipper_design::Line;
use oxiflipper_ports::codes::{Cipher, Code, Codes, Name, Needs};
use oxiflipper_ports::{Clock, Files};
use oxiflipper_ui::NewNames;

use super::{AUTOSAVE, Trouble, card, log, maker};
use crate::{Found, Held, Kept, Listening, Repeats, heard::Rows, held::Due};

/// What a signal is called that nobody saved by hand.
#[derive(Clone, Copy)]
pub struct Called<'c> {
    pub names: NewNames,
    pub clock: &'c dyn Clock,
}

pub(super) trait Then {
    /// Before the first one.
    async fn begin(
        how: &Listening,
        called: Called<'_>,
        files: &mut Files<'_>,
        cipher: &mut dyn Cipher,
        codes: &mut dyn Codes,
        held: &mut Held,
        tell: &Tell<'_, Found>,
    ) -> Result<(), Trouble>;

    /// Before anybody hears of it.
    async fn name(files: &mut Files<'_>, cipher: &mut dyn Cipher, codes: &dyn Codes, code: Code) -> Code;

    async fn settle(
        saves_all: bool,
        called: Called<'_>,
        files: &mut Files<'_>,
        cipher: &mut dyn Cipher,
        codes: &dyn Codes,
        held: &mut Held,
        tell: &Tell<'_, Found>,
    ) -> Result<(), Trouble>;
}

/// At once.
pub(super) struct WithCard;

/// Later, by the part that has the list.
pub(super) struct Under;

impl Then for WithCard {
    async fn begin(
        how: &Listening,
        called: Called<'_>,
        files: &mut Files<'_>,
        cipher: &mut dyn Cipher,
        codes: &mut dyn Codes,
        held: &mut Held,
        tell: &Tell<'_, Found>,
    ) -> Result<(), Trouble> {
        settle(how.saves_all, called, files, cipher, codes, held, tell).await?;
        if how.repeats == Repeats::OneRow {
            for into in 0..Rows::MOST as u8 {
                while let Some(gone) = held.join(codes, into) {
                    tell.fact(Found::Joined { into, gone, times: held.times(into) }).await;
                    let done = log::join(files, held, into, gone).await;
                    is_there(done, held, tell).await;
                }
            }
            settle(how.saves_all, called, files, cipher, codes, held, tell).await?;
        }
        Ok(())
    }

    async fn name(files: &mut Files<'_>, cipher: &mut dyn Cipher, codes: &dyn Codes, code: Code) -> Code {
        if code.protocol().needs() == Needs::Maker { maker(files, cipher, codes, code).await.0 } else { code }
    }

    async fn settle(
        saves_all: bool,
        called: Called<'_>,
        files: &mut Files<'_>,
        cipher: &mut dyn Cipher,
        codes: &dyn Codes,
        held: &mut Held,
        tell: &Tell<'_, Found>,
    ) -> Result<(), Trouble> {
        settle(saves_all, called, files, cipher, codes, held, tell).await
    }
}

impl Then for Under {
    async fn begin(
        _: &Listening,
        _: Called<'_>,
        _: &mut Files<'_>,
        _: &mut dyn Cipher,
        _: &mut dyn Codes,
        _: &mut Held,
        _: &Tell<'_, Found>,
    ) -> Result<(), Trouble> {
        Ok(())
    }

    async fn name(_: &mut Files<'_>, _: &mut dyn Cipher, _: &dyn Codes, code: Code) -> Code {
        code
    }

    async fn settle(
        _: bool,
        _: Called<'_>,
        _: &mut Files<'_>,
        _: &mut dyn Cipher,
        _: &dyn Codes,
        _: &mut Held,
        _: &Tell<'_, Found>,
    ) -> Result<(), Trouble> {
        Ok(())
    }
}

/// Without its card the list is still here, and only lost with the area. The screen says so before the person leaves.
async fn is_there(done: Result<(), Trouble>, held: &mut Held, tell: &Tell<'_, Found>) {
    if done.is_err() {
        held.is_on_card = false;
        tell.fact(Found::NotKept).await;
    }
}

/// Forgets one that the person removed.
pub async fn remove(at: u8, files: &mut Files<'_>, held: &mut Held, tell: &Tell<'_, Found>) -> Result<(), Trouble> {
    held.remove(at);
    let done = log::forget(files, held, at).await;
    is_there(done, held, tell).await;
    held.settled(at);
    Ok(())
}

/// Brings the card to what is held. When this is stopped halfway, the rest is still due.
pub async fn settle(
    saves_all: bool,
    called: Called<'_>,
    files: &mut Files<'_>,
    cipher: &mut dyn Cipher,
    codes: &dyn Codes,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    while let Some((at, due)) = held.next_due() {
        if due == Due::GONE {
            let done = log::forget(files, held, at).await;
            is_there(done, held, tell).await;
            held.settled(at);
            continue;
        }
        if let Some((Kept::Code(code), ..)) = held.get(at)
            && code.protocol().needs() == Needs::Maker
            && code.maker().name.is_none()
        {
            let (code, _) = maker(files, cipher, codes, code).await;
            held.change(at, &code);
            if let Some(name) = code.maker().name.filter(|name| *name != Name::UNKNOWN) {
                tell.fact(Found::Made { at, name }).await;
            }
        }
        let is_new = due.is_new();
        let name = if saves_all && is_new && !held.is_saved(at) {
            Some(autosave(at, called, files, held).await?)
        } else {
            None
        };
        let done = log::keep(files, held, at, name.as_ref().map(Line::as_str)).await;
        is_there(done, held, tell).await;
        held.settled(at);
        if !is_new || held.is_saved(at) {
            continue;
        }
        let known = match held.get(at) {
            Some((Kept::Code(code), ..)) => card::known(&code, files, codes).await,
            _ => None,
        };
        if let Some(name) = known {
            held.saved(at);
            let done = log::keep(files, held, at, Some(name.as_str())).await;
            is_there(done, held, tell).await;
            tell.fact(Found::Named { at, name }).await;
        }
    }
    Ok(())
}

/// Saves what was heard, and gives the name that it got. Nobody looked at it, so the name says which protocol it is.
async fn autosave(at: u8, called: Called<'_>, files: &mut Files<'_>, held: &mut Held) -> Result<Line, Trouble> {
    let (kept, radio, when) = held.get(at).ok_or(Trouble::Gone)?;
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
