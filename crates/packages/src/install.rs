// SPDX-License-Identifier: GPL-3.0-only

//! What speaks against a package, all of it at once and before anything is written, and the way from the yes of the person
//! to the updater.

use oxiflipper_ports::{
    Permit, Slot,
    machine::{Chip, Trouble, Whole},
};
use oxiflipper_rescue::{LARGEST_UPDATER, Marked, PACKAGES, POINTER, Program, SPARE};
use oxiflipper_storage::Error;
use oxiflipper_update::{Checked, Device, Files as _, Part, Problem, Reason, Step, Workspace, check, check_files};
use oxiflipper_updating::{Reader, Rest};

use crate::{
    OnCard, Package, Place, Ports, Walk, Word, beside, described,
    hand::{LAST_PICTURE, RESTART},
    is_too_low, kilobytes, leave_word,
    look::read as read_description,
};

/// Where a firmware has what it loads while it runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Parts {
    /// All of it is in its image, so it needs nothing of the card.
    InTheFlash,
}

/// What becomes of the radio stack. Nothing here writes one, so the one that is there stays, whichever it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RadioStack {
    /// The package has none, or the one that is there.
    AsItIs,
    /// The package has another one, and the rest of it goes without. A firmware that knows neither starts all the same,
    /// and only has no Bluetooth (**Read** in upstream's `furi_hal_bt.c`, which writes that to its log and goes on).
    Stays {
        /// None when the second core did not say it.
        there: Option<[u8; 6]>,
        brings: [u8; 6],
    },
}

/// What speaks against a package. More than one thing can.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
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
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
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
    pub radio: RadioStack,
    pub parts: Parts,
    pub against: Against,
}

/// Reads all of a package and writes nothing. It tells how many kilobytes it read, and of how many, to whom the card was
/// opened for. Only a card that is not read any more is an error, and a place where there is no package.
pub async fn weigh(
    card: &mut OnCard<'_, '_>,
    ports: Ports<'_>,
    place: &Place,
    work: &mut Workspace,
) -> Result<Weighed, Error> {
    let chip = ports.machine.chip();
    let (package, description) = described(card, place, chip).await?;
    let mut radio = RadioStack::AsItIs;
    if let Some(description) = description {
        let mut total = 0;
        for name in [&description.loader, &description.firmware, &description.radio.file, &description.resources] {
            total += card.stat(beside(place, name).as_str()).await.map_or(0, |info| info.size);
        }
        card.count_to(total);
        let brings = description.radio.version;
        if !description.radio.file.is_empty() && chip.radio != Some(brings) {
            radio = RadioStack::Stays { there: chip.radio, brings };
        }
    }
    let (checked, mut problem) = match read(card, place, chip, work).await {
        Ok(checked) => (Some(checked), None),
        Err(problem) => (None, Some(problem)),
    };
    let mut needs = 0;
    if let Some(checked) = checked {
        if checked.is_ours {
            needs = checked.room;
            let missing = needs.saturating_sub(Slot::new(ports.card).space().await?.free);
            if missing > 0 {
                problem = Some(Step::Files.problem(Reason::NoRoom(kilobytes(missing))).with(Part::Resources));
            }
        }
        if checked.image.is_none() && checked.package.resources.is_empty() {
            // It is a radio stack and nothing else.
            problem = Some(Step::Bluetooth.problem(Reason::Outside).with(Part::Radio));
        }
    }
    let has_no_updater = match checked {
        Some(checked) if problem.is_none() => {
            !has_updater(card, beside(place, &checked.package.loader).as_str()).await?
        }
        _ => false,
    };
    let against = Against {
        battery: too_low(ports),
        problem,
        has_no_updater,
        has_other_options: checked.is_some_and(|checked| checked.has_other_options),
        is_unsigned: true,
    };
    Ok(Weighed { package, kilobytes: kilobytes(needs), radio, parts: Parts::InTheFlash, against })
}

/// First what goes into the flash, and then what the archive has for the card.
async fn read(card: &mut OnCard<'_, '_>, place: &Place, chip: Chip, work: &mut Workspace) -> Result<Checked, Problem> {
    let Chip { target, end, options, radio } = chip;
    let device = Device { target, end, options, radio };
    let mut checked = check(card, place.as_str(), &device, &mut work.desk()).await?;
    check_files(card, &mut checked, work).await?;
    Ok(checked)
}

/// Whether the resident part finds one that it starts, where it looks for them.
async fn has_updater(card: &mut OnCard<'_, '_>, of_package: &str) -> Result<bool, Error> {
    if is_updater(card, of_package).await? || is_updater(card, SPARE).await? {
        return Ok(true);
    }
    let mut walk = Walk::START;
    while let Some(place) = walk.next(card).await? {
        let Some(place) = place else { continue };
        if !place.as_str().strip_prefix(PACKAGES).is_some_and(|rest| rest.starts_with('/')) {
            break;
        }
        if let Ok((package, _)) = read_description(card, &place).await?
            && is_updater(card, beside(&place, &package.loader).as_str()).await?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether this file is a whole updater of ours, by the mark at its end.
async fn is_updater(card: &mut OnCard<'_, '_>, path: &str) -> Result<bool, Error> {
    let mut file = match card.open(path).await {
        Err(Error::NotFound | Error::NotAFolder | Error::IsAFolder | Error::BadName) => return Ok(false),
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
        let mut count = 0;
        while count < most {
            match card.read(&mut file, at, &mut bytes[count..most]).await? {
                0 => break,
                more => (count, at) = (count + more, at + more as u64),
            }
        }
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
    Card(Error),
    /// The device did not end.
    Machine(Trouble),
    /// It said that it ends, and did not.
    DidNotStart,
}

/// Leaves the word for the updater and starts it. It only comes back when that did not begin.
///
/// Dropped or cut before the device ends, it leaves the firmware as it is. The word can be on the card then, which nobody
/// reads without having been asked to, and [`untold`](crate::untold) says at the next start that nothing came of it.
pub async fn hand_over(ports: Ports<'_>, weighed: &Weighed, yes: Yes<'_>) -> Stayed {
    // The battery goes on getting emptier while the person reads.
    let against = Against { battery: too_low(ports), ..weighed.against };
    if against.stops(yes.agreed) {
        return Stayed::Against(against);
    }
    ports.clock.sleep(LAST_PICTURE).await;
    let card = &mut OnCard::new(ports.card, None);
    let word = Word {
        date: ports.clock.date(),
        by_program: yes.by_program,
        wants: None,
        reader: yes.reader,
        rest: Rest::default(),
        speed: None,
    };
    let stayed = match leave_word(card, &weighed.package.place, word, ports.own).await {
        Err(error) => Stayed::Card(error),
        Ok(()) => match Whole::new(ports.machine).install(yes.permit).await {
            Err(trouble) => Stayed::Machine(trouble),
            Ok(_) => {
                ports.clock.sleep(RESTART).await;
                Stayed::DidNotStart
            }
        },
    };
    let _ = card.delete(POINTER).await;
    stayed
}
