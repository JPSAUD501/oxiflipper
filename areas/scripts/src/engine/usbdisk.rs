// SPDX-License-Identifier: GPL-3.0-only

//! A disk image as the drive of a computer: the module `usbdisk`.

use core::future::poll_fn;
use core::task::{Context, Poll};

use oxiflipper_design::Text as Written;
use oxiflipper_ports::disk::{self, End, Image};
use oxiflipper_ports::{PlainFiles, Stand, Stop, Stopped, Taken, but};
use oxiflipper_script::{Fault, Text, Value, Values};
use oxiflipper_storage::Error;

use super::Ports;
use super::chores::Chore;
use super::devices::{Called, Device, Halt, Job, Needs, State, States, Which, given, taken};
use super::life::{Reply, Source, What, refuse};
use super::paths::Where;
use super::store::{Why, number};
use super::things::things;
use crate::work::Refusal;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Does {
    CreateImage,
    Start,
    Stop,
    WasEjected,
}

things! {
    Does, Which::UsbDisk.first();
    UsbDisk {
        "createImage": Does::CreateImage,
        "start": Does::Start,
        "stop": Does::Stop,
        "wasEjected": Does::WasEjected,
    }
}

/// The largest image that Momentum makes.
const LARGEST: f64 = 2_147_483_647.0;

pub enum Errand {
    /// With so many bytes. The file is of this job once it was seen that nothing else has its name.
    Create {
        place: Where,
        size: u64,
        is_ours: bool,
        /// What came of it.
        end: Option<Result<(), Why>>,
    },
    Start(Where),
    Stop,
}

#[derive(Default)]
pub struct UsbDisk {
    /// The file that the computer has, or gets again after a pause.
    lent: Option<Where>,
    /// It has it in this job.
    is_lent: bool,
    /// How that is, as far as it was heard.
    state: Option<disk::State>,
    /// It is over, and nobody was told yet.
    is_news: bool,
    /// The path of the image that is ready, as a number, until somebody else knows that it is of the script.
    pub made: Option<u64>,
}

impl State for UsbDisk {
    fn is_idle(&self) -> bool {
        self.lent.is_none()
    }
}

impl Device for UsbDisk {
    fn module(&mut self, _: &str, values: &mut dyn Values) -> Result<Value, Fault> {
        let module = values.new_handle(Thing::UsbDisk.id(), 0)?;
        let ejected = Source { of: Which::UsbDisk, at: 0 }.give(values)?;
        values.set(module, "ejected", ejected)?;
        Ok(module.into())
    }

    fn call(
        &mut self,
        values: &mut dyn Values,
        called: &Called<'_>,
        job: &mut Option<Job>,
        _: &mut Ports<'_>,
    ) -> Result<Reply, Fault> {
        let errand = match called.does(find)? {
            Does::CreateImage => {
                let mut place = Where::NOWHERE;
                image(values, &mut place)?;
                let size: f64 = values.argument(1)?;
                if !(1.0..=LARGEST).contains(&size) || libm::trunc(size) != size {
                    return Err(Fault::BadArgument(1));
                }
                Errand::Create { place, size: size as u64, is_ours: false, end: None }
            }
            Does::Start if self.lent.is_some() => return Err(Refusal::IsOn.fault()),
            Does::Start => {
                let mut place = Where::NOWHERE;
                image(values, &mut place)?;
                Errand::Start(place)
            }
            _ if self.lent.is_none() => return Err(Refusal::IsOff.fault()),
            Does::Stop => Errand::Stop,
            Does::WasEjected => {
                return match self.state {
                    // As in Momentum, a cable that comes out is one of them.
                    Some(disk::State::Over(End::Ejected | End::Unplugged)) => Ok(Value::TRUE.into()),
                    Some(disk::State::Over(end)) => Err(self.lost(values, end)),
                    _ => Ok(Value::FALSE.into()),
                };
            }
        };
        *job = Some(Job::UsbDisk(errand));
        Ok(Reply::Later)
    }

    fn hears(&mut self, cx: &mut Context<'_>, ports: &mut Ports<'_>) -> bool {
        let Some(place) = &self.lent else { return false };
        if matches!(self.state, Some(disk::State::Over(_))) {
            return false;
        }
        if !self.is_lent {
            // It was paused, and somebody else may have the cable by now.
            self.state = None;
            if !lend(place, ports).is_ok_and(|begun| begun.is_ok()) {
                self.state = Some(disk::State::Over(End::Taken));
                return true;
            }
            self.is_lent = true;
        }
        let Ok(disk) = given!(ports.drivers, disk) else { return false };
        let mut has_changed = false;
        while let Poll::Ready(state) = disk.poll_state(cx, self.state) {
            (self.state, has_changed) = (Some(state), true);
            if let disk::State::Over(_) = state {
                self.is_news = true;
                break;
            }
        }
        has_changed
    }

    fn happened(&mut self) -> Option<(u8, What)> {
        core::mem::take(&mut self.is_news).then_some((0, What::Nothing))
    }

    fn needs(&self, job: &Job, _: Option<&dyn Values>) -> Option<Needs> {
        Some(Needs { room: (64, 1), is_long: matches!(job, Job::UsbDisk(Errand::Create { end: None, .. })) })
    }

    fn chore(&self, job: &Job) -> Option<Chore> {
        matches!(job, Job::UsbDisk(Errand::Create { end: None, .. })).then_some(Chore::Image)
    }

    fn does(&mut self, values: &mut dyn Values, job: &mut Job, ports: &mut Ports<'_>) -> Result<Option<Value>, Halt> {
        let Job::UsbDisk(job) = job else { return Err(Refusal::Later.into()) };
        match job {
            Errand::Create { place, end, .. } => {
                end.take().unwrap_or(Ok(())).map_err(|why| halt(values, place, why))?;
                self.made = Some(number(place));
            }
            Errand::Start(place) => {
                is_file(place, ports).map_err(|why| halt(values, place, why))?;
                lend(place, ports)?.map_err(|by| taken(values, &by))?;
                (self.lent, self.is_lent, self.state) = (Some(place.clone()), true, None);
            }
            Errand::Stop => {
                self.rests(ports);
                if let Ok(disk) = given!(ports.drivers, disk) {
                    ports.here.wait(poll_fn(|cx| disk.poll_back(cx)))?;
                }
                (self.lent, self.is_news) = (None, false);
            }
        }
        Ok(Some(Value::UNDEFINED))
    }

    fn rests(&mut self, ports: &mut Ports<'_>) {
        if core::mem::take(&mut self.is_lent)
            && let Ok(disk) = given!(ports.drivers, disk)
        {
            disk.rest();
        }
    }

    fn ends(&mut self, _: bool, job: Option<&Job>, ports: &mut Ports<'_>) {
        // An image that is not whole is no use to anybody.
        if let Some(Job::UsbDisk(Errand::Create { place, is_ours: true, .. })) = job
            && let Ok(path) = place.path()
        {
            _ = ports.card().with(&Stop::new()).delete(path);
        }
    }
}

impl UsbDisk {
    /// It is over, and not because the person ended it.
    fn lost(&self, values: &mut dyn Values, end: End) -> Fault {
        let Some(place) = &self.lent else { return Refusal::IsOff.fault() };
        match end {
            End::File(error) => wrong(values, place, error),
            End::Empty => refuse(values, Refusal::BadImage, place.as_str()),
            End::Ejected | End::Unplugged | End::Stopped | End::Taken => Refusal::InUse.fault(),
        }
    }
}

/// Goes to the file of the card that the script means.
fn image(values: &mut dyn Values, place: &mut Where) -> Result<(), Fault> {
    let given: Text = values.argument(0)?;
    if place.is_file(values.text(given)) { Ok(()) } else { Err(Fault::BadArgument(0)) }
}

fn lend(place: &Where, ports: &mut Ports<'_>) -> Result<Result<(), Taken>, Refusal> {
    let path = place.path().map_err(|_| Refusal::Unopened)?;
    let begun = given!(ports.drivers, disk)?.begin(&Image { path, is_read_only: false, identity: None }, false);
    Ok(begun.map_err(|by| Taken { by: Written::of(by.as_str()), is_cable: true }))
}

fn is_file(place: &Where, ports: &mut Ports<'_>) -> Result<(), Why> {
    let info = ports.card().stat(place.path()?)?;
    if info.is_folder { Err(Error::IsAFolder.into()) } else { Ok(()) }
}

/// What [`Chore::Image`] does.
pub fn makes(_: &mut States, job: &mut Job, ports: &mut Ports<'_>, here: Stand<'_>) -> Result<(), Stopped> {
    if let Job::UsbDisk(Errand::Create { place, size, is_ours, end }) = job {
        match create(place, *size, is_ours, ports, here) {
            Err(Why::Stopped) => return Err(Stopped),
            made => *end = Some(made),
        }
    }
    Ok(())
}

fn create(place: &Where, size: u64, is_ours: &mut bool, ports: &mut Ports<'_>, here: Stand<'_>) -> Result<(), Why> {
    makes_way(place, is_ours, ports.files.at(here))?;
    let mut serial = [0; 4];
    // A computer only tells two disks apart by it.
    _ = ports.random.fill(&mut serial);
    Ok(here.wait(ports.files.create_image(place.path()?, size, u32::from_le_bytes(serial)))??)
}

/// Nothing may have the name of the image, and its folder has to be there.
fn makes_way(place: &Where, is_ours: &mut bool, files: PlainFiles<'_>) -> Result<(), Why> {
    let path = place.path()?;
    match files.find(path)? {
        // It was stopped in the middle, and begins again.
        Some(_) if *is_ours => files.delete(path)?,
        Some(_) => return Err(Error::Exists.into()),
        None => *is_ours = true,
    }
    let folders = place.around().count();
    for at in (0..folders).rev() {
        let Some(folder) = place.around().nth(at).filter(|folder| !folder.is_root()) else { continue };
        files.make_folder(folder.path()?).or_else(but(Error::Exists))?;
    }
    Ok(())
}

fn halt(values: &mut dyn Values, place: &Where, why: Why) -> Halt {
    match why {
        Why::Stopped => Halt::Stopped,
        Why::Card(error) => wrong(values, place, error).into(),
        _ => Refusal::Unopened.into(),
    }
}

fn wrong(values: &mut dyn Values, place: &Where, error: Error) -> Fault {
    let why = match error {
        Error::Exists => Refusal::Exists,
        Error::Full => Refusal::CardFull,
        Error::InUse => Refusal::InUse,
        // No disk has such a size.
        Error::Unknown | Error::TooLarge => return Fault::BadArgument(1),
        _ => Refusal::Unopened,
    };
    refuse(values, why, place.shown().as_str())
}
