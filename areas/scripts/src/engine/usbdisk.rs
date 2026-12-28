// SPDX-License-Identifier: GPL-3.0-only

//! A disk image as the drive of a computer: the module `usbdisk`.

use core::future::poll_fn;
use core::task::{Context, Poll};

use oxiflipper_design::Text as Written;
use oxiflipper_ports::disk::{Disk, End, Image, State};
use oxiflipper_ports::{Files, Random, Taken};
use oxiflipper_script::{CallId, Class, Fault, ScriptDoor, Text, Value, Values};
use oxiflipper_storage::Error;

use super::Ports;
use super::devices::{Called, Device, Given, Needs, Which, taken};
use super::life::{Reply, Source, What, refuse};
use super::paths::{On, Where};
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

pub struct Drive<'p> {
    disk: Given<'p, dyn Disk + 'p>,
    is_lent: bool,
}

impl Drive<'_> {
    fn rest(&mut self) {
        if core::mem::take(&mut self.is_lent)
            && let Ok(disk) = self.disk.get()
        {
            disk.rest();
        }
    }
}

impl Drop for Drive<'_> {
    fn drop(&mut self) {
        self.rest();
    }
}

enum Job {
    /// With so many bytes. The file is of this job once it was seen that nothing else has its name.
    Create {
        place: Where,
        size: u64,
        is_ours: bool,
    },
    Start(Where),
    Stop,
}

pub struct UsbDisk {
    errand: Option<(CallId, Job)>,
    /// The file that the computer has, or gets again after a pause.
    lent: Option<Where>,
    /// How that is, as far as it was heard.
    state: Option<State>,
    /// It is over, and nobody was told yet.
    is_news: bool,
    /// The image that is ready, until somebody else knows that it is of the script.
    pub made: Option<Where>,
}

impl Device for UsbDisk {
    const CLASSES: &'static [Class] = CLASSES;
    type Held<'p> = Drive<'p>;

    fn holds<'p>(ports: &mut Ports<'p>) -> Drive<'p> {
        let drivers = &mut ports.drivers;
        Drive { disk: Given::new(drivers.disk.take(), drivers.permit), is_lent: false }
    }

    fn new(_: &str) -> Self {
        Self { errand: None, lent: None, state: None, is_news: false, made: None }
    }

    fn module(&mut self, values: &mut dyn Values) -> Result<Value, Fault> {
        let module = values.new_handle(Thing::UsbDisk.id(), 0)?;
        let ejected = Source::Device(Which::UsbDisk, 0).give(values)?;
        values.set(module, "ejected", ejected)?;
        Ok(module.into())
    }

    fn call(&mut self, values: &mut dyn Values, called: Called, _: &mut Drive<'_>) -> Result<Reply, Fault> {
        let job = match find(called.class, called.item).ok_or(Refusal::Later.fault())? {
            Does::CreateImage => {
                let place = image(values)?;
                let size: f64 = values.argument(1)?;
                if !(1.0..=LARGEST).contains(&size) || libm::trunc(size) != size {
                    return Err(Fault::BadArgument(1));
                }
                Job::Create { place, size: size as u64, is_ours: false }
            }
            Does::Start if self.lent.is_some() => return Err(Refusal::IsOn.fault()),
            Does::Start => Job::Start(image(values)?),
            _ if self.lent.is_none() => return Err(Refusal::IsOff.fault()),
            Does::Stop => Job::Stop,
            Does::WasEjected => {
                return match self.state {
                    // As in Momentum, a cable that comes out is one of them.
                    Some(State::Over(End::Ejected | End::Unplugged)) => Ok(Value::TRUE.into()),
                    Some(State::Over(end)) => Err(self.lost(values, end)),
                    _ => Ok(Value::FALSE.into()),
                };
            }
        };
        self.errand = Some((called.id, job));
        Ok(Reply::Later)
    }

    fn hears(&mut self, cx: &mut Context<'_>, drive: &mut Drive<'_>) -> bool {
        let Some(place) = &self.lent else { return false };
        if matches!(self.state, Some(State::Over(_))) {
            return false;
        }
        if !drive.is_lent {
            // It was paused, and somebody else may have the cable by now.
            self.state = None;
            if !matches!(lend(drive, place), Ok(Ok(()))) {
                self.state = Some(State::Over(End::Taken));
                return true;
            }
        }
        let Ok(disk) = drive.disk.get() else { return false };
        let mut has_changed = false;
        while let Poll::Ready(state) = disk.poll_state(cx, self.state) {
            (self.state, has_changed) = (Some(state), true);
            if let State::Over(_) = state {
                self.is_news = true;
                break;
            }
        }
        has_changed
    }

    fn happened(&mut self) -> Option<(u8, What)> {
        core::mem::take(&mut self.is_news).then_some((0, What::Nothing))
    }

    fn needs(&self, _: Option<&dyn Values>) -> Option<Needs> {
        let (_, job) = self.errand.as_ref()?;
        Some(Needs { room: Some((64, 1)), is_long: matches!(job, Job::Create { .. }) })
    }

    async fn does(&mut self, script: &mut dyn ScriptDoor, drive: &mut Self::Held<'_>, ports: &mut Ports<'_>) {
        let Some(values) = script.values() else { return };
        let answer = match &mut self.errand {
            None => return,
            Some((_, Job::Create { place, size, is_ours })) => {
                let made = create(place, *size, is_ours, &mut ports.files, ports.random).await;
                self.made = made.is_ok().then(|| place.clone());
                made.map_err(|error| wrong(values, place, error))
            }
            Some((_, Job::Start(place))) => {
                let there = match place.path() {
                    Ok(path) => ports
                        .files
                        .stat(path)
                        .await
                        .and_then(|info| if info.is_folder { Err(Error::IsAFolder) } else { Ok(()) }),
                    Err(error) => Err(error),
                };
                match there {
                    Err(error) => Err(wrong(values, place, error)),
                    Ok(()) => lend(drive, place).map_err(Refusal::fault).and_then(|lent| {
                        lent.map_err(|by| taken(values, &by))?;
                        (self.lent, self.state) = (Some(place.clone()), None);
                        Ok(())
                    }),
                }
            }
            Some((_, Job::Stop)) => {
                drive.rest();
                if let Ok(disk) = drive.disk.get() {
                    poll_fn(|cx| disk.poll_back(cx)).await;
                }
                (self.lent, self.is_news) = (None, false);
                Ok(())
            }
        };
        let Some(call) = self.gives_up() else { return };
        match answer {
            Ok(()) => script.answer(call, Value::UNDEFINED),
            Err(fault) => script.fail(call, fault),
        };
    }

    fn gives_up(&mut self) -> Option<CallId> {
        self.errand.take().map(|(call, _)| call)
    }

    async fn ends(&mut self, _: bool, ports: &mut Ports<'_>) {
        // An image that is not whole is no use to anybody.
        if let Some((_, Job::Create { place, is_ours: true, .. })) = self.errand.take()
            && let Ok(path) = place.path()
        {
            _ = ports.files.delete(path).await;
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

/// Which file of the card the script means.
fn image(values: &mut dyn Values) -> Result<Where, Fault> {
    let given: Text = values.argument(0)?;
    let place = Where::new(values.text(given)).ok();
    place.filter(|place| place.on == On::Card && !place.is_secret() && !place.is_root()).ok_or(Fault::BadArgument(0))
}

fn lend(drive: &mut Drive<'_>, place: &Where) -> Result<Result<(), Taken>, Refusal> {
    let path = place.path().map_err(|_| Refusal::Unopened)?;
    let begun = drive.disk.get()?.begin(&Image { path, is_read_only: false, identity: None }, false);
    drive.is_lent = begun.is_ok();
    Ok(begun.map_err(|by| Taken { by: Written::of(by.as_str()), is_cable: true }))
}

async fn create(
    place: &Where,
    size: u64,
    is_ours: &mut bool,
    files: &mut Files<'_>,
    random: &dyn Random,
) -> Result<(), Error> {
    let path = place.path()?;
    match files.stat(path).await {
        // It was stopped in the middle, and begins again.
        Ok(_) if *is_ours => files.delete(path).await?,
        Ok(_) => return Err(Error::Exists),
        Err(Error::NotFound) => *is_ours = true,
        Err(error) => return Err(error),
    }
    let folders = place.around().count();
    for at in (0..folders).rev() {
        let Some(folder) = place.around().nth(at).filter(|folder| !folder.is_root()) else { continue };
        match files.make_folder(folder.path()?).await {
            Ok(()) | Err(Error::Exists) => {}
            Err(error) => return Err(error),
        }
    }
    let mut serial = [0; 4];
    // A computer only tells two disks apart by it.
    _ = random.fill(&mut serial);
    files.create_image(path, size, u32::from_le_bytes(serial)).await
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
