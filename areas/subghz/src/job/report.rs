// SPDX-License-Identifier: GPL-3.0-only

//! The work that is only about what is no remote: its place in the list, its files, and its part of the log.

use core::fmt::Write as _;
use core::ops::ControlFlow;

use oxiflipper_app::Tell;
use oxiflipper_design::Line;
use oxiflipper_files::{self as files, Data, Decimal, Line as Written, Part, Place, Value, Writer};
use oxiflipper_ports::codes::{Codes, Position, Radio};
use oxiflipper_ports::ears::pages::{self, Call, Function, PageFile, PageReader, Speed};
use oxiflipper_ports::ears::weather::{self, SavedReader};
use oxiflipper_ports::{Files, Saving};
use oxiflipper_storage::{Error, Stamp};
use oxiflipper_ui::{Choice, options::Value as _};

use super::{Trouble, log, place};
use crate::{
    Fault, Found, Held, Kind, Modulation, Moment, Of, Opened, Page, Repeats, Report, WhenFull, Wrong,
    report::{seconds_of, stamp_of},
};

/// The oldest things go when there is no room for the text of a page.
pub async fn make_room(
    report: &Report,
    repeats: Repeats,
    of: Of,
    files: &mut Files<'_>,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) {
    while let Some(gone) = held.make_room_for(report, repeats, of) {
        // Without a card there is nothing to forget.
        let _ = log::forget(files, held, gone).await;
        tell.fact(Found::Forgotten(gone)).await;
    }
}

/// Finds a place for a report and tells it, as [`keep`](super::air::keep) does for a code.
pub async fn keep(
    codes: &dyn Codes,
    report: Report,
    moment: &Moment,
    repeats: Repeats,
    when_full: WhenFull,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Option<(u8, bool)> {
    let mut news = [None, None];
    let mut places = news.iter_mut();
    let at = held.keep_report(codes, report, moment, repeats, when_full, &mut |found| {
        if let Some(place) = places.next() {
            *place = Some(found);
        }
    });
    let mut is_again = false;
    for found in news.into_iter().flatten() {
        if let Found::Heard(heard) = &found {
            is_again = heard.is_again;
        }
        tell.fact(found).await;
    }
    Some((at?, is_again))
}

/// The file of a sensor in the form of Momentum's apps, and after all that they read, where it was heard.
fn sensor(heard: weather::Heard, radio: &Radio, when: Stamp) -> weather::Saved {
    weather::Saved { radio: *radio, heard, time: seconds_of(when) }
}

fn where_heard<'w>(radio: &Radio) -> impl Iterator<Item = Written<'w>> + use<'w> {
    let place = radio.position.map(|Position { latitude, longitude }| [("Lat", latitude), ("Lon", longitude)]);
    place.into_iter().flatten().map(|(key, degrees)| Written::Field(key, Data::Decimal(Some(degrees))))
}

pub async fn write(report: &Report, radio: &Radio, when: Stamp, to: &mut Saving<'_>) -> Result<(), Error> {
    let heard = match report {
        Report::Weather(reading) => weather::Heard::Weather(*reading),
        Report::Tire(tire) => weather::Heard::Tire(*tire),
        Report::Page(page) => {
            // It came out of a page, so it goes into one.
            let page = pages::Heard::new(page.call, page.text.as_str().as_bytes()).map_err(|_| Error::Corrupt)?;
            return to.write_text(PageFile::new(page.page(), radio.frequency, &radio.preset).lines()).await;
        }
    };
    to.write_text(sensor(heard, radio, when).lines().chain(where_heard(radio))).await
}

/// Whether a file that is none of a remote may be one of these.
pub const fn may_be(fault: &Fault) -> bool {
    matches!(fault.wrong, Wrong::OtherFile | Wrong::Unknown)
}

async fn read_with(
    path: &str,
    files: &mut Files<'_>,
    mut read: impl FnMut(&Part<'_>) -> Result<(), files::Error>,
) -> Result<(), Trouble> {
    let mut file = files.open(place(path)?).await?;
    let flow = files.read_text(&mut file, Place::START, |part| match read(&part) {
        Ok(()) => ControlFlow::Continue(()),
        Err(error) => ControlFlow::Break(error),
    });
    // The reader says it again at its end.
    let _: ControlFlow<files::Error> = flow.await?;
    Ok(())
}

/// Reads the file of a sensor or of a page. `fault` is what is wrong with it as that of a remote, and `when` is when it was
/// written.
pub async fn open(path: &str, files: &mut Files<'_>, fault: Fault, when: Stamp) -> Result<Opened, Trouble> {
    let mut reader = SavedReader::new();
    read_with(path, files, |part| reader.read(part)).await?;
    let fault = match reader.finish().map_err(|error| super::fault(error, "")) {
        Ok(weather::Saved { radio, heard, time }) => {
            let report = match heard {
                weather::Heard::Weather(reading) => Report::Weather(reading),
                weather::Heard::Tire(tire) => Report::Tire(tire),
            };
            return Ok(Opened::new(&radio, Kind::Report(report), stamp_of(time)));
        }
        Err(better) if !may_be(&better) => return Err(Trouble::File(better)),
        Err(better) if fault.wrong == Wrong::OtherFile => better,
        Err(_) => fault,
    };
    let mut reader = PageReader::new();
    read_with(path, files, |part| reader.read(part)).await?;
    match reader.finish().map_err(|error| super::fault(error, "")) {
        Ok(saved) => Ok(Opened {
            frequency: saved.frequency.unwrap_or(0),
            modulation: saved.preset.as_ref().and_then(Modulation::of),
            place: None,
            kind: Kind::Report(Report::Page(Page::of(&saved.page))),
            when,
        }),
        Err(better) if !may_be(&better) => Err(Trouble::File(better)),
        Err(_) => Err(Trouble::File(fault)),
    }
}

/// The file of a page has its text twice, once in numbers, and is too long for a slot of the log. So there it has a form
/// of its own.
const PAGE: &str = "Page";
const TEXT: &str = "Page_text";
const MODULATION: &str = "Modulation";
const FREQUENCY: &str = "Frequency";

/// Writes what the log has of a report into its slot, before what it has of each. Gives how long that is.
pub fn fill<'l>(
    report: &Report,
    moment: (&Radio, Stamp),
    beside: impl Iterator<Item = Written<'l>>,
    slot: &mut [u8],
) -> usize {
    /// A line that somebody else has for longer.
    fn lent<'s, 'l: 's>(line: Written<'l>) -> Written<'s> {
        line
    }
    let (radio, when) = moment;
    let beside = beside.map(lent);
    let heard = match report {
        Report::Weather(reading) => weather::Heard::Weather(*reading),
        Report::Tire(tire) => weather::Heard::Tire(*tire),
        Report::Page(Page { call, text, is_damaged }) => {
            let Call { speed, address, function, is_cut } = *call;
            let numbers = [address, speed.bits_per_second(), function as u32, is_cut.into(), u32::from(*is_damaged)];
            let modulation = Modulation::of(&radio.preset).map_or("", Choice::key);
            let page = [
                Written::Field(FREQUENCY, Data::Number(radio.frequency)),
                Written::Field(MODULATION, Data::Text(modulation)),
                Written::Field(PAGE, Data::Numbers(&numbers)),
                Written::Field(TEXT, Data::Text(text.as_str())),
            ];
            return Writer::new(page.into_iter().chain(where_heard(radio)).chain(beside)).fill(slot);
        }
    };
    Writer::new(sensor(heard, radio, when).lines().chain(where_heard(radio)).chain(beside)).fill(slot)
}

/// What [`fill`] wrote. None for a slot that has something else, or that makes no sense any more.
pub fn recall(slot: &[u8]) -> Option<(Report, Radio)> {
    let mut reader = SavedReader::new();
    // The reader says it again at its end.
    let _: Result<(), files::Error> = files::parts(slot, |part| reader.read(&part));
    match reader.finish() {
        Ok(weather::Saved { radio, heard: weather::Heard::Weather(reading), .. }) => {
            Some((Report::Weather(reading), radio))
        }
        Ok(weather::Saved { radio, heard: weather::Heard::Tire(tire), .. }) => Some((Report::Tire(tire), radio)),
        Err(_) => page(slot),
    }
}

fn page(slot: &[u8]) -> Option<(Report, Radio)> {
    let (mut frequency, mut modulation, mut call, mut text) = (None, None, None, Line::default());
    let mut position = [None, None];
    let degrees = |value: Value<'_>| -> Option<Decimal> { value.decimals().one().ok()? };
    files::parts(slot, |part| {
        let Some(field) = part.field else { return Ok::<_, ()>(()) };
        match field.key {
            FREQUENCY => frequency = field.value.numbers().one().ok(),
            MODULATION => modulation = field.value.text().ok().and_then(Modulation::read),
            PAGE => {
                let numbers: Result<[u32; 5], _> = field.value.numbers().all();
                call = numbers.ok();
            }
            // It has only letters of one byte, so no part of it ends in the middle of one.
            TEXT => {
                let _ = text.write_str(field.value.beginning());
            }
            "Lat" => position[0] = degrees(field.value),
            "Lon" => position[1] = degrees(field.value),
            _ => {}
        }
        Ok(())
    })
    .ok()?;
    let [address, speed, function, is_cut, is_damaged] = call?;
    let call = Call {
        speed: Speed::ALL.into_iter().find(|known| known.bits_per_second() == speed)?,
        address,
        function: *Function::ALL.get(function as usize)?,
        is_cut: is_cut != 0,
    };
    let position = match position {
        [Some(latitude), Some(longitude)] => Some(Position { latitude, longitude }),
        _ => None,
    };
    let radio = Radio { frequency: frequency?, preset: modulation?.preset(), position };
    Some((Report::Page(Page { call, text, is_damaged: is_damaged != 0 }), radio))
}
