// SPDX-License-Identifier: GPL-3.0-only

//! What speaks against a package, all of it at once and before anything is written, and the way from the yes of the person
//! to the updater.

use oxiflipper_design::Text;
use oxiflipper_ports::{
    Missed, Permit, PlainFiles, Stand, Stopped,
    machine::{Chip, Trouble, Whole},
};
use oxiflipper_rescue::{LARGEST_UPDATER, Marked, PACKAGES, PackageReader, Program, SPARE};
use oxiflipper_storage::Error;
use oxiflipper_ui::Stays;
use oxiflipper_update::{Device, Part, Problem, Reason, Step, Workspace, check, check_files};
use oxiflipper_updating::{Reader, Rest, Speed};

use crate::{
    OnCard, Package, Place, Ports, Walk, Word, beside, describe, forget, is_too_low, kilobytes, known_speed, leave,
    look_at, path, restart,
};

/// Where a firmware has what it loads while it runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Parts {
    /// All of it is in its image, so it needs nothing of the card.
    InTheFlash,
}

/// What speaks against a package. More than one thing can.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Against {
    /// So many percent are too few, and there is no cable.
    pub battery: Option<u8>,
    /// It cannot be read, is not whole, is damaged, is for another model, would go where nothing of ours may be written,
    /// or needs more room than there is.
    pub problem: Option<Problem>,
    /// It expects other option bytes than those of the chip. Nothing here writes them, so they stay as they are.
    pub has_other_options: bool,
    /// No updater of ours is on the card. That of another firmware is never started, so its package needs one that the last
    /// update left, or that of any package of ours in the folder for them.
    pub has_no_updater: bool,
    /// Nobody that we know signed it. No package has a signature yet, so this is always so.
    pub is_unsigned: bool,
}

/// What the person was told of, and wants all the same.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Agreed {
    pub other_options: bool,
    pub unsigned: bool,
}

impl Against {
    /// Whether it is not installed, also when the person agreed to this much.
    pub const fn stops(&self, agreed: Agreed) -> bool {
        self.battery.is_some()
            || self.problem.is_some()
            || self.has_no_updater
            || self.has_other_options && !agreed.other_options
            || self.is_unsigned && !agreed.unsigned
    }
}

/// A package that was read, to its last byte when nothing is wrong with it. Only [`weigh`] makes one.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct Weighed {
    pub package: Package,
    /// What its files need on the card. Another firmware puts them there by itself, and looks for the room then.
    pub kilobytes: u32,
    pub parts: Parts,
    pub against: Against,
    /// Where the bar is once all of it was read. The updater goes on from there.
    pub rest: Rest,
    /// How fast this card was.
    pub speed: Speed,
}

/// Reads all of a package and writes nothing. It tells how many kilobytes it read, and of how many, to whom the card was
/// opened for. Only a card that is not read any more is an error, and a place where there is no package.
#[inline(never)]
pub fn weigh(
    card: &mut OnCard<'_, '_>,
    ports: Ports<'_>,
    place: &Place,
    work: &mut Workspace,
) -> Result<Weighed, Missed> {
    let (files, chip) = (card.files, ports.machine.chip());
    let known = known_speed(files)?.unwrap_or_default();
    let package = look_at(files, place, &chip)?;
    let load = package.load;
    card.count_to(u64::from(load.all()) * 1024);
    let start = ports.clock.now();
    let read = read(card, place, &chip, work);
    let took = u32::try_from(ports.clock.now() - start).unwrap_or(u32::MAX);
    let speed = Speed::of(load.all(), took).unwrap_or(known);
    let mut against = Against {
        battery: too_low(ports),
        problem: None,
        has_no_updater: false,
        has_other_options: false,
        is_unsigned: true,
    };
    let mut needs = 0;
    match read {
        Err(problem) => against.problem = Some(problem),
        Ok(read) => {
            needs = read.needs;
            against.has_other_options = read.has_other_options;
            let missing = if needs > 0 { needs.saturating_sub(files.space()?.free) } else { 0 };
            if read.is_only_radio {
                against.problem = Some(Step::Bluetooth.problem(Reason::Outside).with(Part::Radio));
            } else if missing > 0 {
                against.problem = Some(Step::Files.problem(Reason::NoRoom(kilobytes(missing))).with(Part::Resources));
            } else {
                against.has_no_updater = !has_updater(files, read.updater.as_str())?;
            }
        }
    }
    let rest = load.at(load.all(), known, speed);
    Ok(Weighed { package, kilobytes: kilobytes(needs), parts: Parts::InTheFlash, against, rest, speed })
}

/// What matters of a package that is whole.
struct Read {
    /// So many bytes its files take. Another firmware than ours looks for the room by itself, so that is none.
    needs: u64,
    has_other_options: bool,
    /// It has a radio stack and nothing else.
    is_only_radio: bool,
    /// Where its updater is.
    updater: Text<200>,
}

/// First what goes into the flash, and then what the archive has for the card.
#[inline(never)]
fn read(card: &mut OnCard<'_, '_>, place: &Place, chip: &Chip, work: &mut Workspace) -> Result<Read, Problem> {
    let Chip { target, end, options, radio } = *chip;
    let device = Device { target, end, options, radio };
    // It is large, so it stays in the answer.
    let mut checked = check(card, place.as_str(), &device, &mut work.desk());
    let checked = checked.as_mut().map_err(|problem| *problem)?;
    check_files(card, checked, work)?;
    Ok(Read {
        needs: if checked.is_ours { checked.room } else { 0 },
        has_other_options: checked.has_other_options,
        is_only_radio: checked.image.is_none() && checked.package.resources.is_empty(),
        updater: beside(place, &checked.package.loader),
    })
}

/// Whether the resident part finds one that it starts, where it looks for them.
#[inline(never)]
fn has_updater(files: PlainFiles<'_>, of_package: &str) -> Result<bool, Missed> {
    if is_updater(files, of_package)? || is_updater(files, SPARE)? {
        return Ok(true);
    }
    let mut walk = Walk::START;
    while let Some(place) = walk.next_named(files)? {
        if !place.as_str().strip_prefix(PACKAGES).is_some_and(|rest| rest.starts_with('/')) {
            break;
        }
        if let Some(updater) = updater_of(files, &place)?
            && is_updater(files, updater.as_str())?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The one that a package names. There may be no package in this folder.
#[inline(never)]
fn updater_of(files: PlainFiles<'_>, place: &Place) -> Result<Option<Text<200>>, Missed> {
    let mut reader = PackageReader::new();
    match describe(files, place, &mut reader) {
        Ok(Ok(())) => Ok(Some(beside(place, &reader.package().loader))),
        Ok(Err(_)) | Err(Missed::Card(Error::NotFound)) => Ok(None),
        Err(missed) => Err(missed),
    }
}

/// Whether this file is a whole updater of ours, by the mark at its end.
#[inline(never)]
fn is_updater(files: PlainFiles<'_>, name: &str) -> Result<bool, Missed> {
    let mut file = match path(name).map_err(Missed::from).and_then(|path| files.open(path)) {
        Err(Missed::Card(Error::NotFound | Error::NotAFolder | Error::IsAFolder | Error::BadName)) => return Ok(false),
        file => file?,
    };
    let size = file.size();
    if size > LARGEST_UPDATER as u64 {
        return Ok(false);
    }
    let (mut marked, mut at, mut bytes) = (Marked::default(), 0, [0; 512]);
    while at < size {
        // The last piece has to have all of the mark.
        let left = size - at;
        let is_rest_short = (1..Program::MARK as u64).contains(&left.saturating_sub(bytes.len() as u64));
        let most = if is_rest_short { bytes.len() - Program::MARK } else { bytes.len() };
        let count = files.read(&mut file, at, &mut bytes[..most])?;
        at += count as u64;
        if count == 0 {
            return Ok(false);
        }
        marked.add(&bytes[..count]);
    }
    Ok(marked.is(Program::Updater))
}

/// How much the battery has, when an update has to wait for a cable.
pub fn too_low(ports: Ports<'_>) -> Option<u8> {
    let charge = ports.battery.charge();
    charge.percent.filter(|_| is_too_low(charge))
}

/// The yes that a person gave on the device, or a program that they paired with it.
#[derive(Clone, Copy)]
pub struct Yes<'p> {
    pub permit: &'p dyn Permit,
    pub agreed: Agreed,
    pub by_program: bool,
    /// How the person reads, for the updater.
    pub reader: Reader,
}

/// Why the device is still here. Nothing has changed, and no update waits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stayed {
    Against(Against),
    /// The word for the updater could not be written.
    Card(Missed),
    /// The device did not end.
    Machine(Trouble),
    /// It said that it ends, and did not.
    DidNotStart,
}

/// Leaves the word for the updater and starts it. It only comes back when that did not begin, so it is for a place that
/// nothing stops.
///
/// Cut before the device ends, it leaves the firmware as it is. The word can be on the card then, which nobody reads
/// without having been asked to, and [`untold`](crate::untold) says at the next start that nothing came of it.
#[inline(never)]
pub fn hand_over(here: Stand<'_>, ports: Ports<'_>, weighed: &Weighed, yes: Yes<'_>) -> Stayed {
    // The battery goes on getting emptier while the person reads.
    let against = Against { battery: too_low(ports), ..weighed.against };
    if against.stops(yes.agreed) {
        return Stayed::Against(against);
    }
    let files = PlainFiles::new(ports.card, here);
    let word = Word {
        date: ports.clock.date(),
        by_program: yes.by_program,
        wants: None,
        reader: yes.reader,
        rest: weighed.rest,
        speed: Some(weighed.speed),
    };
    let stayed = match leave(files, &weighed.package.place, word, ports.own) {
        Err(missed) => Stayed::Card(missed),
        Ok(()) => match here.wait(restart(ports.clock, Whole::new(ports.machine).install(yes.permit))) {
            Ok(Err(trouble)) => Stayed::Machine(trouble),
            Ok(Ok(())) | Err(Stopped) => Stayed::DidNotStart,
        },
    };
    _ = forget(files);
    stayed
}
