// SPDX-License-Identifier: GPL-3.0-only

//! The file of what was heard, so that nothing is lost when a person leaves the list or the device is off.
//!
//! It has one slot for each place in [`Held`], and a slot is the text of a `.sub` file with a few fields more, except that
//! of a page. A signal that comes is written alone, in its own place. Nothing is written before [`recall`] read what is
//! there, so a new listening adds to the list and only [`start_over`] ends it. Without a card there is only what is in
//! memory.

use oxiflipper_files::{Data, Line, Writer, parts};
use oxiflipper_ports::Files;
use oxiflipper_ports::codes::{BinRaw, Code, Codes, Lines, Name, Radio, Saved, Signal, Strength, SubReader, lines};
use oxiflipper_storage::{Error, File, Stamp};

use super::{Tell, Trouble, card, place, read, report};
use crate::{Again, DRAFT, Found, HEARD, Held, Kept, Moment, Of, Report, Where, heard::Rows, held::When};

/// The bits of a signal that nobody knows are too long for a slot, and there is never more than one of those.
const UNKNOWN: &str = "/ext/subghz/.unknown.sub";
/// Two sectors of the card. The longest code needs less than 400 bytes, a sensor and a page less than 550, and the longest
/// registers of a modulation of the person 370 more. What is free ends with empty lines, and a slot with nothing in it
/// begins with a zero.
const SLOT: usize = 1024;

const STRENGTH: &str = "Heard_strength";
const TIMES: &str = "Heard_times";
const WHEN: &str = "Heard_when";
const SAVED_AS: &str = "Saved_as";
const IS_UNKNOWN: &str = "Is_unknown";

/// What a slot has beside the signal.
#[derive(Clone, Copy, Default)]
struct Beside {
    strength: i16,
    times: u8,
    when: u32,
    saved_as: Option<Name>,
    is_unknown: bool,
}

impl Beside {
    fn lines(&self) -> Lines<'_> {
        lines(&[
            Some(Line::Field(STRENGTH, Data::Signed(self.strength.into()))),
            Some(Line::Field(TIMES, Data::Number(self.times.into()))),
            Some(Line::Field(WHEN, Data::Number(self.when))),
            Some(Line::Field(IS_UNKNOWN, Data::Switch(self.is_unknown))),
            self.saved_as.as_ref().map(|name| Line::Field(SAVED_AS, Data::Text(name.as_str()))),
        ])
    }

    fn read(slot: &[u8]) -> Self {
        let mut beside = Self::default();
        let _: Result<(), ()> = parts(slot, |part| {
            let Some(field) = part.field else { return Ok(()) };
            match field.key {
                STRENGTH => beside.strength = field.value.numbers().one().unwrap_or(0),
                TIMES => beside.times = field.value.numbers().one().unwrap_or(1),
                WHEN => beside.when = field.value.numbers().one().unwrap_or(0),
                SAVED_AS => beside.saved_as = field.value.text().ok().and_then(name),
                IS_UNKNOWN => beside.is_unknown = field.value.switches().one().unwrap_or(false),
                _ => {}
            }
            Ok(())
        });
        beside
    }

    /// None when there is no room for how the radio was set.
    fn moment(&self, radio: &Radio, held: &mut Held) -> Option<Moment> {
        Some(Moment {
            frequency: radio.frequency,
            modulation: held.tune(&radio.preset)?,
            strength: Strength(self.strength),
            when: When(self.when).stamp(),
            place: radio.position.and_then(Where::of_file),
            of: Of::Air,
        })
    }
}

/// As much of it as there is room for.
fn name(text: &str) -> Option<Name> {
    Name::new(&text[..text.floor_char_boundary(Name::LONGEST)])
}

const fn start(at: u8) -> u64 {
    at as u64 * SLOT as u64
}

/// None for one that has nothing in it, or that was never written whole.
async fn slot(files: &mut Files<'_>, file: &mut File, at: u8, into: &mut [u8; SLOT]) -> Result<Option<Beside>, Error> {
    if start(at) >= file.size() {
        return Ok(None);
    }
    let count = files.read(file, start(at), into).await?;
    Ok((count == SLOT && into[0] != 0).then(|| Beside::read(into)))
}

/// Writes one that is held into its slot, which `fill` does with what the slot has beside the signal. Its strength,
/// when it was not heard since, and its name, when there is none here, stay as they are there. What did not come from the
/// air has no slot, and nothing has one without the card.
async fn put(
    files: &mut Files<'_>,
    held: &Held,
    at: u8,
    (when, is_unknown): (Stamp, bool),
    saved_as: Option<&str>,
    fill: &mut dyn FnMut(&Beside, &mut [u8]) -> usize,
) -> Result<(), Trouble> {
    if !held.is_on_card || !held.is_of(at, Of::Air) {
        return Ok(());
    }
    let path = place(HEARD)?;
    let mut file = match files.open(path).await {
        Err(Error::NotFound) => files.create(path).await?,
        file => file?,
    };
    let mut text = [0; SLOT];
    let strength = held.strength(at);
    let before = match strength {
        Some(_) if !held.is_saved(at) => None,
        _ => slot(files, &mut file, at, &mut text).await?,
    };
    let before = before.unwrap_or_default();
    let beside = Beside {
        strength: strength.map_or(before.strength, |strength| strength.0),
        times: held.times(at),
        when: When::of(when).0,
        saved_as: saved_as.and_then(name).or(before.saved_as),
        is_unknown,
    };
    let length = fill(&beside, &mut text);
    match text.get_mut(length..) {
        Some([]) | None => text = [0; SLOT],
        Some(rest) => rest.fill(b'\n'),
    }
    Ok(files.write(&mut file, start(at), &text).await?)
}

/// The slot of a code. Whoever only has codes has no need of what writes the others.
pub async fn keep_code(
    files: &mut Files<'_>,
    held: &Held,
    at: u8,
    (code, radio, when): (&Code, &Radio, Stamp),
    saved_as: Option<&str>,
) -> Result<(), Trouble> {
    put(files, held, at, (when, false), saved_as, &mut |beside, text| {
        Writer::new([radio.lines(), code.lines(), beside.lines()].into_iter().flatten()).fill(text)
    })
    .await
}

/// The slot of whatever is in this place.
pub async fn keep(
    files: &mut Files<'_>,
    held: &Held,
    again: Again,
    at: u8,
    saved_as: Option<&str>,
) -> Result<(), Trouble> {
    let (kept, radio, when) = held.get(at, again).ok_or(Trouble::Gone)?;
    match &kept {
        Kept::Code(code) => keep_code(files, held, at, (code, &radio, when), saved_as).await,
        Kept::Bits(_) => {
            if held.is_on_card && held.is_of(at, Of::Air) {
                card::write(files, place(UNKNOWN)?, &kept, &radio).await?.finish().await?;
            }
            put(files, held, at, (when, true), saved_as, &mut |beside, text| {
                Writer::new(radio.lines().chain(beside.lines())).fill(text)
            })
            .await
        }
        Kept::Report { report, when } => {
            put(files, held, at, (*when, false), saved_as, &mut |beside, text| {
                report::fill(report, (&radio, *when), beside.lines(), text)
            })
            .await
        }
    }
}

/// There is nothing in this place any more.
pub async fn forget(files: &mut Files<'_>, held: &Held, at: u8) -> Result<(), Trouble> {
    if held.is_on_card {
        let mut file = files.open(place(HEARD)?).await?;
        if start(at) < file.size() {
            files.write(&mut file, start(at), &[0]).await?;
        }
    }
    Ok(())
}

/// Two of them are one now, which keeps the name that either had.
pub async fn join(files: &mut Files<'_>, held: &Held, again: Again, into: u8, gone: u8) -> Result<(), Trouble> {
    if !held.is_on_card {
        return Ok(());
    }
    let mut file = files.open(place(HEARD)?).await?;
    let name = slot(files, &mut file, gone, &mut [0; SLOT]).await?.and_then(|gone| gone.saved_as);
    keep(files, held, again, into, name.as_ref().map(Name::as_str)).await
}

async fn open(files: &mut Files<'_>) -> Result<Option<File>, Trouble> {
    match files.open(place(HEARD)?).await {
        Ok(file) => Ok(Some(file)),
        Err(Error::NotFound) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// The signal of a slot. What makes no sense any more is left out, and the others are still there.
fn code_of(text: &[u8], codes: &dyn Codes, bits: &mut BinRaw) -> Option<Saved> {
    let mut reader = SubReader::new(bits);
    parts(text, |part| codes.read(&mut reader, &part).map(drop)).ok()?;
    codes.finish(reader).ok()
}

pub async fn recall(
    files: &mut Files<'_>,
    codes: &dyn Codes,
    again: Again,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    held.empty();
    let Some(mut file) = open(files).await? else {
        held.is_on_card = true;
        return Ok(());
    };
    let mut text = [0; SLOT];
    let mut unknown = None;
    for at in 0..Rows::MOST as u8 {
        let Some(beside) = slot(files, &mut file, at, &mut text).await? else { continue };
        if beside.is_unknown {
            unknown = Some((at, beside));
            continue;
        }
        if let Some(Saved { radio, signal: Signal::Code(code), .. }) = code_of(&text, codes, held.bits())
            && let Some(moment) = beside.moment(&radio, held)
        {
            held.restore(at, Some(&code), &moment, beside.times, beside.saved_as.is_some());
        } else if let Some((report, radio)) = report::recall(&text)
            && let Some(moment) = beside.moment(&radio, held)
        {
            held.restore_report(at, &report, &moment, beside.times, beside.saved_as.is_some());
        }
    }
    // Its bits come last, because each of the others is read into the same place.
    if let Some((at, beside)) = unknown
        && let Ok((Saved { radio, signal: Signal::BinRaw, .. }, _)) =
            read(files, codes, place(UNKNOWN)?, held.bits()).await
        && let Some(moment) = beside.moment(&radio, held)
    {
        held.restore(at, None, &moment, beside.times, beside.saved_as.is_some());
    }
    for at in held.in_order() {
        if held.times(at) == 0 {
            continue;
        }
        let Some(beside) = slot(files, &mut file, at, &mut text).await? else { continue };
        if let Some((Report::Page(page), _)) = report::recall(&text) {
            held.put_text(at, page.text.as_str());
        }
        if let Some(mut heard) = held.heard(codes, again, at, Strength(beside.strength)) {
            heard.maker = beside.saved_as.or(heard.maker);
            tell.fact(Found::Heard(heard)).await;
        }
    }
    held.is_on_card = true;
    Ok(())
}

/// Another list begins, here and on the card.
pub async fn start_over(files: &mut Files<'_>, held: &mut Held) -> Result<(), Trouble> {
    held.begin_list();
    for path in [HEARD, UNKNOWN] {
        match files.delete(place(path)?).await {
            Ok(()) | Err(Error::NotFound) => {}
            Err(error) => return Err(error.into()),
        }
    }
    held.is_on_card = true;
    Ok(())
}

pub async fn look_back(files: &mut Files<'_>, tell: &Tell<'_, Found>) -> Result<(), Trouble> {
    let mut heard = 0;
    if let Some(mut file) = open(files).await? {
        let mut text = [0; SLOT];
        for at in 0..Rows::MOST as u8 {
            let beside = slot(files, &mut file, at, &mut text).await?;
            heard += u8::from(beside.is_some_and(|beside| beside.saved_as.is_none()));
        }
    }
    let has_recording = match files.stat(place(DRAFT)?).await {
        Ok(_) => true,
        Err(Error::NotFound) => false,
        Err(error) => return Err(error.into()),
    };
    tell.fact(Found::Waiting { heard, has_recording }).await;
    Ok(())
}
