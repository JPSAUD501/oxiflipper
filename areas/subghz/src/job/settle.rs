// SPDX-License-Identifier: GPL-3.0-only

//! What comes of a signal once it is in [`Held`]: who made the remote, whether a file has it already, and the log. All of
//! it needs the card, and is the larger half of listening, so each part does as much of it as it has to:
//!
//! - A part whose screens open over the list only [`Hears`], and [`Held`] knows what is still due.
//! - The part that has the list [`Settles`] each code at once.
//! - What writes the others, and what saves without anybody's name for it, is as large as what hears them. So that is in a
//!   part of its own, which does it with [`settle`] when nothing listens any more. For whoever listens for hours it does so
//!   meanwhile, in a moment when nobody sends.

use oxiflipper_app::Tell;
use oxiflipper_design::Line;
use oxiflipper_ports::apart;
use oxiflipper_ports::codes::{Code, Name, Needs};
use oxiflipper_ui::NewNames;

use super::{AUTOSAVE, Bench, Trouble, card, log, maker};
use crate::{Again, Found, Held, Kept, Listening, Repeats, heard::Rows, held::Due};

/// What whoever listens does about a signal beside keeping it in the list.
pub trait Settling {
    /// Before it hears anything.
    async fn begin(&mut self, how: &Listening, bench: &mut Bench<'_>, held: &mut Held);

    /// Finds who made it, before anybody hears of it.
    async fn name(&self, code: Code, bench: &mut Bench<'_>) -> Code;

    /// After something new is in the list, which came at `now`.
    async fn bring(&mut self, how: &Listening, now: u64, bench: &mut Bench<'_>, held: &mut Held);

    /// Whether this listening has to end for what only another part can do.
    fn is_time(&self, now: u64, saves_all: bool) -> bool;
}

/// Nothing of it. All is for the part that has the list.
pub struct Hears;

impl Settling for Hears {
    async fn begin(&mut self, _: &Listening, _: &mut Bench<'_>, _: &mut Held) {}

    async fn name(&self, code: Code, _: &mut Bench<'_>) -> Code {
        code
    }

    async fn bring(&mut self, _: &Listening, _: u64, _: &mut Bench<'_>, _: &mut Held) {}

    fn is_time(&self, _: u64, _: bool) -> bool {
        false
    }
}

/// Brings each code to the card as it comes, and knows since when there is something that the card does not have yet and
/// only another part can bring to it.
#[derive(Default)]
pub struct Settles {
    /// When the first of it came.
    since: Option<u64>,
    /// When the last signal came.
    last: u64,
}

impl Settles {
    /// Nobody sends any more when it was quiet for so long, in milliseconds. Another part takes about one second until this
    /// one hears again.
    const QUIET: u64 = 3_000;
    /// After so long the first quiet moment is the one. Until then what is no code is lost with the battery.
    const LONG: u64 = 300_000;

    /// Says what is for another part when that is news.
    async fn look(&mut self, saves_all: bool, held: &Held, now: u64, tell: &Tell<'_, Found>) {
        let is_owed = (held.is_on_card || saves_all) && held.next_due().is_some();
        if is_owed != self.since.is_some() {
            self.since = is_owed.then_some(now);
            tell.fact(Found::IsDue(is_owed)).await;
        }
        self.last = now;
    }
}

impl Settling for Settles {
    async fn begin(&mut self, how: &Listening, bench: &mut Bench<'_>, held: &mut Held) {
        settle_codes(how.saves_all, bench, held).await;
        if how.repeats == Repeats::OneRow {
            join(bench, held).await;
            settle_codes(how.saves_all, bench, held).await;
        }
        self.look(how.saves_all, held, bench.clock.now(), bench.tell).await;
    }

    async fn name(&self, code: Code, bench: &mut Bench<'_>) -> Code {
        if code.protocol().needs() == Needs::Maker {
            maker(&mut bench.files, bench.cipher, bench.codes, code).await.0
        } else {
            code
        }
    }

    async fn bring(&mut self, how: &Listening, now: u64, bench: &mut Bench<'_>, held: &mut Held) {
        settle_codes(how.saves_all, bench, held).await;
        self.look(how.saves_all, held, now, bench.tell).await;
    }

    fn is_time(&self, now: u64, saves_all: bool) -> bool {
        let Some(waited) = self.since.map(|since| now.saturating_sub(since)) else { return false };
        let is_quiet = now.saturating_sub(self.last) >= Self::QUIET;
        // Somewhere it is never quiet.
        is_quiet && (saves_all || waited >= Self::LONG) || waited >= 2 * Self::LONG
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
pub async fn remove(at: u8, bench: &mut Bench<'_>, held: &mut Held) {
    held.remove(at);
    forget(at, bench, held).await;
}

async fn forget(at: u8, bench: &mut Bench<'_>, held: &mut Held) {
    let done = log::forget(&mut bench.files, held, at).await;
    is_there(done, held, bench.tell).await;
    held.settled(at);
}

/// The same remote has only one row from now on, also of those that came before the person wanted that.
async fn join(bench: &mut Bench<'_>, held: &mut Held) {
    for into in 0..Rows::MOST as u8 {
        while let Some(gone) = held.join(bench.codes, into) {
            bench.tell.fact(Found::Joined { into, gone, times: held.times(into) }).await;
            let done = log::join(&mut bench.files, held, into, gone).await;
            is_there(done, held, bench.tell).await;
        }
    }
}

/// Finds who made one that was heard where nobody could look.
async fn name_later(at: u8, bench: &mut Bench<'_>, held: &mut Held) {
    if let Some((code, ..)) = held.whole(at)
        && code.protocol().needs() == Needs::Maker
        && code.maker().name.is_none()
    {
        let (code, _) = maker(&mut bench.files, bench.cipher, bench.codes, code).await;
        held.change(at, &code);
        if let Some(name) = code.maker().name.filter(|name| *name != Name::UNKNOWN) {
            bench.tell.fact(Found::Made { at, name }).await;
        }
    }
}

/// Finds the file of the person that has it already.
async fn recognize(at: u8, bench: &mut Bench<'_>, held: &mut Held) {
    if held.is_saved(at) {
        return;
    }
    if let Some((code, ..)) = held.whole(at)
        && let Some(name) = card::known(&code, &mut bench.files, bench.codes).await
    {
        held.saved(at);
        let done = log::keep_name(&mut bench.files, held, at, name.as_str()).await;
        is_there(done, held, bench.tell).await;
        bench.tell.fact(Found::Named { at, name }).await;
    }
}

/// Brings the card to the codes that are held, and leaves all that is no code to [`settle`]. When it saves all, that is
/// true of each new one too.
async fn settle_codes(saves_all: bool, bench: &mut Bench<'_>, held: &mut Held) {
    while let Some((at, due)) = held.next_code_due(saves_all) {
        if due == Due::GONE {
            forget(at, bench, held).await;
            continue;
        }
        name_later(at, bench, held).await;
        if let Some((code, radio, when)) = held.whole(at) {
            let done = log::keep_code(&mut bench.files, held, at, (&code, &radio, when)).await;
            is_there(done, held, bench.tell).await;
        }
        held.settled(at);
        if due.is_new() {
            recognize(at, bench, held).await;
        }
    }
}

/// Brings the card to all that is held. When this is stopped halfway, the rest is still due. `names` is how a signal is
/// called that nobody saved by hand, and is none when those are not saved.
pub async fn settle(
    names: Option<NewNames>,
    bench: &mut Bench<'_>,
    again: Again,
    held: &mut Held,
) -> Result<(), Trouble> {
    while let Some((at, due)) = held.next_due() {
        if due == Due::GONE {
            forget(at, bench, held).await;
            continue;
        }
        apart(|| name_later(at, bench, held)).await;
        let name = match names {
            Some(names) if due.is_new() && !held.is_saved(at) => {
                Some(apart(|| autosave(at, names, bench, again, held)).await?)
            }
            _ => None,
        };
        let mut done = apart(|| log::keep(&mut bench.files, held, again, at)).await;
        if let (Ok(()), Some(name)) = (&done, &name) {
            done = log::keep_name(&mut bench.files, held, at, name.as_str()).await;
        }
        is_there(done, held, bench.tell).await;
        held.settled(at);
        if due.is_new() {
            apart(|| recognize(at, bench, held)).await;
        }
    }
    Ok(())
}

/// Saves what was heard, and gives the name that it got. Nobody looked at it, so the name says which protocol it is.
async fn autosave(
    at: u8,
    names: NewNames,
    bench: &mut Bench<'_>,
    again: Again,
    held: &mut Held,
) -> Result<Line, Trouble> {
    let (kept, radio, when) = held.get(at, again).ok_or(Trouble::Gone)?;
    let word = match &kept {
        Kept::Code(code) => code.protocol().name(),
        Kept::Bits(_) => "BinRAW",
        Kept::Report { report, .. } => report.kind(),
    };
    let files = &mut bench.files;
    let name = card::free(files, AUTOSAVE, names.name(word, when, bench.clock.now()).as_str()).await?;
    let file = card::file_of(name.as_str());
    let saving = card::write(files, AUTOSAVE.path(file.as_str())?, &kept, &radio).await?;
    saving.finish().await?;
    held.saved(at);
    Ok(name)
}
