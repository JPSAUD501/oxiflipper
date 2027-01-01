// SPDX-License-Identifier: GPL-3.0-only

//! The modules with which a script reaches the device, beyond its own memory and its screens. Each is a [`Device`] in a
//! file of its own, and the table [further down](Which) is the only place that knows which there are.
//!
//! ```text
//! Life --> Devices --> Kit --> Module (code that came with `require`) --> Drivers
//!             |                   |
//!             +----- States <-----+
//! ```
//!
//! - **The code of one is only there once a script asked for it.** It comes from a [`Machine`](super::Machine) and stays as
//!   long as the script, so what a function does is no further away than a function that the firmware has.
//! - **What one remembers stays here,** in [`States`]. It has no address in it, so it is as it was when the code comes back
//!   at another place, after a pause.
//!
//! Whoever brings another one writes that file, a line of the table and a field of [`States`]. What it needs of the hardware
//! is a field of [`Drivers`]. The page of a script says what it does with [`Use::of`](crate::Use::of), and
//! [`has_feature`](super::host::has_feature) knows what a script can ask for by a name.

use core::task::{Context, Waker};

use oxiflipper_ports::codes::{Cipher, Codes};
use oxiflipper_ports::{Beacons, Keyboard, Limits, Permit, Pins, Radio, SerialEar, Stand, Stopped, Taken, Wires, disk};
use oxiflipper_script::{CallId, Class, ClassId, Classes, Curves, Fault, ScriptDoor, Value, Values};

use super::chores::{Chore, Does};
use super::life::{Reply, What, refuse};
use super::machine::Extra;
use super::{Ports, badusb, blebeacon, checks, gpio, host, i2c, serial, signals, storage, subghz, usbdisk};
use crate::name_of;
use crate::work::{Refusal, Use};

/// What acts on the world outside of the device. Each job of a script takes from here what its modules want.
#[derive(Default)]
pub struct Drivers<'p> {
    /// The yes of the person to what the page of the script says. Without it nothing else here does anything, but for a
    /// radio that listens.
    pub permit: Option<&'p dyn Permit>,
    pub pins: Option<&'p mut dyn Pins>,
    pub serial: Option<&'p mut dyn SerialEar>,
    pub wires: Option<&'p mut dyn Wires>,
    pub keyboard: Option<&'p mut dyn Keyboard>,
    /// What the finder tag of the person sends goes on after it.
    pub beacons: Option<&'p dyn Beacons>,
    pub disk: Option<&'p mut dyn disk::Disk>,
    pub radio: Option<&'p mut dyn Radio>,
    /// Opens the keys of the makers, which no script sees.
    pub cipher: Option<&'p mut dyn Cipher>,
    pub codes: Option<&'p mut dyn Codes>,
    /// How far the person let the radio send. It is no more than the region allows until they say so.
    pub limits: Limits,
}

/// A driver, for whoever has the yes that it needs.
macro_rules! given {
    ($drivers:expr, $driver:ident) => {
        match &mut $drivers {
            $crate::engine::Drivers { permit: None, .. } => Err($crate::work::Refusal::Unsaid),
            $crate::engine::Drivers { $driver: Some(driver), .. } => Ok(&mut **driver),
            _ => Err($crate::work::Refusal::Later),
        }
    };
}

pub(super) use given;

/// Something else has what the script wants.
pub fn taken(values: &mut dyn Values, by: &Taken) -> Fault {
    match by.by.as_str() {
        "" => Refusal::InUse.fault(),
        name => refuse(values, Refusal::TakenBy, name),
    }
}

/// A function of a device that the script called.
#[derive(Clone, Copy)]
pub struct Called {
    /// Which of the classes of the device, and which of its members.
    pub class: u8,
    pub item: u8,
    /// Milliseconds that the script was not paused.
    pub now: u64,
    /// It is asked again after a [`Reply::Tidies`].
    pub is_tidy: bool,
}

/// Work that takes a while, such as with the card.
pub struct Needs {
    /// The bytes and the values that the next part of it may make.
    pub room: (usize, usize),
    /// It can take so long that what the script printed has to be told before.
    pub is_long: bool,
}

/// Why a part of a work was the last one, without a value.
pub enum Halt {
    Fault(Fault),
    /// The job has to stop. The next one does this part again.
    Stopped,
}

impl From<Fault> for Halt {
    fn from(fault: Fault) -> Self {
        Self::Fault(fault)
    }
}

impl From<Refusal> for Halt {
    fn from(refusal: Refusal) -> Self {
        Self::Fault(refusal.fault())
    }
}

impl From<Stopped> for Halt {
    fn from(Stopped: Stopped) -> Self {
        Self::Stopped
    }
}

/// What a module does with the device.
///
/// It lives as long as its script, also while that is paused. What it has of the hardware does not: [`Self::rests`] lets
/// go of that.
pub trait Device {
    /// What `require` gives, once for each script.
    fn module(&mut self, values: &mut dyn Values) -> Result<Value, Fault>;

    /// What this function does that the page of the script has to say before. That the script has the module says nothing of
    /// it.
    fn wants(&self, _class: u8, _item: u8) -> Option<Use> {
        None
    }

    /// The script called a function, and there is room for a few small things. What takes a while is put in `job`, answered
    /// with [`Reply::Later`] and then done by [`Self::does`].
    fn call(
        &mut self,
        values: &mut dyn Values,
        called: Called,
        job: &mut Option<Job>,
        ports: &mut Ports<'_>,
    ) -> Result<Reply, Fault>;

    /// Takes what came from outside, until there is no more, and wakes the one who asked when there is. Says whether
    /// something came.
    fn hears(&mut self, _cx: &mut Context<'_>, _ports: &mut Ports<'_>) -> bool {
        false
    }

    /// The next thing that happened and that a script can listen to: which of its [sources](super::life::Source::Device).
    fn happened(&mut self) -> Option<(u8, What)> {
        None
    }

    /// Does what is due by now, and gives the time of what comes next.
    fn passes(&mut self, _now: u64, _job: Option<&mut Job>, _ports: &mut Ports<'_>) -> Option<u64> {
        None
    }

    /// The script came to its end. Until when it has to stay for what it began.
    fn stays(&self, _now: u64) -> Option<u64> {
        None
    }

    /// What the next part of the job takes, or nothing while it waits for something. There are no values in the middle of a
    /// step of the script.
    fn needs(&self, _job: &Job, _values: Option<&dyn Values>) -> Option<Needs> {
        None
    }

    /// Code that the job needs next, and that is not in the module. [`Self::does`] goes on with what it came to.
    fn chore(&self, _job: &Job) -> Option<Chore> {
        None
    }

    /// Does a part of the job, and gives the answer to the call after the last one. A part is short, because no key is heard
    /// meanwhile. What it waits for can fail at any point, and then the next job of the script does the part again.
    fn does(
        &mut self,
        _values: &mut dyn Values,
        _job: &mut Job,
        _ports: &mut Ports<'_>,
    ) -> Result<Option<Value>, Halt> {
        Err(Refusal::Later.into())
    }

    /// Whether something has to be put away that no script has any more, and a function that does a part of it.
    fn has_left(&self) -> bool {
        false
    }

    fn tidies(&mut self, _ports: &mut Ports<'_>) {}

    /// The person paused the script, or it is over: nothing of the hardware stays as the script wanted it. A key that is
    /// down, a carrier, a pin.
    fn rests(&mut self, _ports: &mut Ports<'_>) {}

    /// The script is over, with an error or without one. `job` is what it was in the middle of.
    fn ends(&mut self, _has_failed: bool, _job: Option<&Job>, _ports: &mut Ports<'_>) {}
}

/// What a call of the script waits for. There is one at most, because the script stands still for it.
#[allow(clippy::large_enum_variant, reason = "there is one, and no heap to put the paths in")]
pub enum Job {
    BadUsb(badusb::Typing),
    Gpio(oxiflipper_ports::Pin),
    I2c(i2c::Errand),
    Serial(serial::Errand),
    Storage(storage::Errand),
    SubGhz(subghz::Errand),
    UsbDisk(usbdisk::Errand),
}

/// The code of a device. It is part of the engine, or a file of its own that came with `require`.
#[derive(Clone, Copy)]
pub struct Module {
    /// Its functions, and those of what it gives: see [`things`](super::things). As many as [the table](Which) says.
    classes: &'static [Class],
    of: fn(&mut States) -> &mut dyn Device,
}

/// The code that is there, besides the engine.
#[derive(Clone, Copy)]
pub struct Kit {
    modules: [Option<Module>; Which::ALL.len()],
    pub curves: Option<Curves>,
    pub folders: Option<storage::Folders>,
}

impl Kit {
    pub const NONE: Self = Self { modules: [None; Which::ALL.len()], curves: None, folders: None };

    pub fn put(&mut self, which: Which, module: Module) {
        self.modules[which as usize] = Some(module);
    }

    /// Its code goes, and what [`States`] has of it stays.
    pub fn drop(&mut self, which: Which) {
        self.modules[which as usize] = None;
    }

    fn get(&self, which: Which) -> Option<Module> {
        self.modules[which as usize]
    }

    /// Lets a script find what is in here, and nothing of what was there before.
    pub fn register(&self, classes: &Classes) {
        for which in Which::ALL.iter().copied().filter(|which| which.is_here()) {
            // There is room for more.
            _ = classes.register(which.first(), self.get(which).map_or(&[], |module| module.classes));
        }
    }
}

/// What a module remembers of one script.
pub trait State: Default {
    /// Has nothing of the script before.
    #[inline(never)]
    fn begin(&mut self) {
        *self = Self::default();
    }
}

/// Makes [`Which`] and [`States`].
macro_rules! devices {
    ($($(#[$note:meta])* $name:literal $which:ident $count:literal $(: $field:ident $module:ident :: $device:ident)?;)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Which {
            $($(#[$note])* $which,)*
        }

        impl Which {
            pub const ALL: &'static [Self] = &[$(Self::$which),*];
            const NAMES: &'static [&'static str] = &[$($name),*];
            const FILES: &'static [&'static str] = &[$(concat!("script_", $name)),*];
            /// How many classes each has. They come after those of [`host`], in this order.
            const COUNTS: &'static [u8] = &[$($count),*];
        }

        /// What all of them remember of one script.
        #[derive(Default)]
        pub struct States {
            $($(pub $field: $module::$device,)?)*
        }

        impl States {
            /// Nothing of the script before. One after the other, because all of them are more than the stack has room for.
            fn begin(&mut self) {
                $($(self.$field.begin();)?)*
            }
        }

        impl Module {
            /// The one of this device, if anything here does what it needs. A program has only those that it asks for.
            pub const fn of(which: Which) -> Option<Self> {
                match which {
                    $($(Which::$which => {
                        assert!($module::CLASSES.len() == $count);
                        Some(Self { classes: $module::CLASSES, of: |states| &mut states.$field })
                    })?)*
                    _ => None,
                }
            }
        }
    };
}

devices! {
    /// A keyboard and a mouse for a computer.
    "badusb" BadUsb 1: badusb badusb::BadUsb;

    /// What the Bluetooth of the device says to everybody.
    "blebeacon" BleBeacon 1: blebeacon blebeacon::BleBeacon;

    /// The pins, one at a time.
    "gpio" Gpio 2: gpio gpio::Gpio;

    /// Chips on two pins.
    "i2c" I2c 1: i2c i2c::I2c;

    /// Light, sound and vibration.
    "notification" Notification 1: notification signals::Signals;

    /// Another device on the pins of a serial port.
    "serial" Serial 1: serial serial::Serial;

    /// Chips on four pins. Momentum has it, and nothing here does what it needs yet.
    "spi" Spi 0;

    /// Files of the card and of a disk image.
    "storage" Storage 2: storage storage::Storage;

    /// Signals below 1 GHz.
    "subghz" SubGhz 1: subghz subghz::SubGhz;

    /// What Momentum's scripts check a firmware with.
    "tests" Tests 1: tests checks::Checks;

    /// A disk image as the drive of a computer.
    "usbdisk" UsbDisk 1: usbdisk usbdisk::UsbDisk;

    /// The sensors of the video game module, as the chips on four pins.
    "vgm" Vgm 0;
}

impl Which {
    pub fn find(name: &str) -> Option<Self> {
        Self::ALL.iter().zip(Self::NAMES).find(|one| *one.1 == name).map(|one| *one.0)
    }

    pub const fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }

    /// The name of its file.
    pub const fn module(self) -> &'static str {
        Self::FILES[self as usize]
    }

    pub const fn is_here(self) -> bool {
        Self::COUNTS[self as usize] > 0
    }

    /// The first of its classes.
    pub const fn first(self) -> ClassId {
        let (mut places, mut at) = (host::CLASSES.len() as u8, 0);
        while at < self as usize {
            places += Self::COUNTS[at];
            at += 1;
        }
        Classes::FIRST.plus(places)
    }

    /// The one that has this class, and its place there.
    pub fn of(class: ClassId) -> Option<(Self, u8)> {
        Self::ALL.iter().find_map(|one| {
            let place = one.first().places_to(class)?;
            (place < Self::COUNTS[*one as usize]).then_some((*one, place))
        })
    }

    const fn bit(self) -> u16 {
        1 << self as u8
    }
}

/// The devices of one script, as far as it does not matter which one it is.
#[derive(Default)]
pub struct Devices {
    states: States,
    job: Option<Job>,
    /// Whose job that is, and which call waits for it.
    asked: Option<(Which, CallId)>,
    /// Those that the script has, a bit for each.
    wanted: u16,
}

impl Devices {
    /// Another script has them: the one with this path.
    pub fn begin(&mut self, path: &str) {
        let Self { states, job, asked, wanted } = self;
        states.begin();
        states.storage.is_of(name_of(path));
        (*job, *asked, *wanted) = (None, None, 0);
    }

    /// The next one that the script has and whose code is not here.
    pub fn lacks(&self, kit: &Kit) -> Option<Which> {
        Which::ALL.iter().copied().find(|one| self.wanted & one.bit() != 0 && kit.get(*one).is_none())
    }

    /// The same, without the one that the script can do without until the [`folders`](storage::folders) are done.
    pub fn needs_now(&self, kit: &Kit) -> Option<Which> {
        self.lacks(kit).filter(|which| *which != Which::Storage || kit.folders.is_none() || !self.is_of_folders())
    }

    /// Files are open, and the code that lets go of them is not here.
    pub fn has_files_without(&self, kit: &Kit) -> bool {
        kit.get(Which::Storage).is_none() && self.states.storage.has_to_end()
    }

    /// Whether there is something to end on the card, for which the code has to be there.
    pub fn has_to_end(&self) -> bool {
        self.job.is_some() || self.states.storage.has_to_end()
    }

    /// Whether a call waits for one of them.
    pub const fn is_busy(&self) -> bool {
        self.job.is_some()
    }

    fn get(&mut self, which: Which, kit: &Kit) -> Result<&mut dyn Device, Fault> {
        let module = kit.get(which).ok_or(Refusal::Later.fault())?;
        Ok((module.of)(&mut self.states))
    }

    /// Goes over those that the script has, until one gives something.
    fn each<T>(
        &mut self,
        kit: &Kit,
        mut with: impl FnMut(Which, &mut dyn Device, Option<&mut Job>) -> Option<T>,
    ) -> Option<T> {
        let owner = self.asked.map(|(which, _)| which);
        Which::ALL.iter().copied().find_map(|which| {
            let device = (kit.get(which)?.of)(&mut self.states);
            with(which, device, self.job.as_mut().filter(|_| owner == Some(which)))
        })
    }

    /// What `require` gives. None when the code has to come first.
    pub fn module(&mut self, which: Which, kit: &Kit, values: &mut dyn Values) -> Result<Option<Value>, Fault> {
        self.wanted |= which.bit();
        if kit.get(which).is_none() {
            return Ok(None);
        }
        self.get(which, kit)?.module(values).map(Some)
    }

    /// As [`Device::wants`].
    pub fn wants(&mut self, which: Which, kit: &Kit, class: u8, item: u8) -> Option<Use> {
        self.get(which, kit).ok()?.wants(class, item)
    }

    pub fn call(
        &mut self,
        which: Which,
        id: CallId,
        values: &mut dyn Values,
        called: Called,
        kit: &Kit,
        ports: &mut Ports<'_>,
    ) -> Result<Reply, Fault> {
        let module = kit.get(which).ok_or(Refusal::Later.fault())?;
        let reply = (module.of)(&mut self.states).call(values, called, &mut self.job, ports);
        self.asked = self.job.as_ref().map(|_| (which, id));
        reply
    }

    /// No script reaches the file with this number any more, which is the only thing here that is owned.
    pub fn gone(&mut self, number: u32) {
        self.states.storage.gone(number);
    }

    /// The script does not wait for this call any more.
    pub fn left(&mut self, call: CallId) {
        if self.asked.is_some_and(|(_, id)| id == call) {
            _ = self.gives_up();
        }
    }

    /// There is no memory for what the job came to. Gives the call that waits for it.
    pub fn gives_up(&mut self) -> Option<CallId> {
        self.job = None;
        self.asked.take().map(|(_, call)| call)
    }

    pub fn hears(&mut self, cx: &mut Context<'_>, kit: &Kit, ports: &mut Ports<'_>) -> bool {
        // Every one is asked, because each wakes for itself.
        let mut has_come = false;
        _ = self.each(kit, |_, device, _| -> Option<()> {
            has_come |= device.hears(cx, ports);
            None
        });
        has_come
    }

    pub fn happened(&mut self, kit: &Kit) -> Option<(Which, u8, What)> {
        self.each(kit, |which, device, _| device.happened().map(|(at, what)| (which, at, what)))
    }

    pub fn passes(&mut self, now: u64, kit: &Kit, ports: &mut Ports<'_>) -> Option<u64> {
        self.hears(&mut Context::from_waker(Waker::noop()), kit, ports);
        let mut next: Option<u64> = None;
        _ = self.each(kit, |_, device, job| -> Option<()> {
            next = next.into_iter().chain(device.passes(now, job, ports)).min();
            None
        });
        next
    }

    pub fn stays(&mut self, now: u64, kit: &Kit) -> Option<u64> {
        let mut end = None;
        _ = self.each(kit, |_, device, _| -> Option<()> {
            end = end.max(device.stays(now));
            None
        });
        end
    }

    /// The one that has to put something away, whatever the script does.
    pub fn leaves(&mut self, kit: &Kit) -> Option<Which> {
        self.each(kit, |which, device, _| device.has_left().then_some(which))
    }

    /// The one that has a job, when that can go on.
    pub fn needs(&mut self, kit: &Kit, values: Option<&dyn Values>) -> Option<(Which, Needs)> {
        if let (Some(Job::Storage(errand)), None) = (&self.job, kit.get(Which::Storage)) {
            return Some((Which::Storage, errand.needs(values)));
        }
        self.each(kit, |which, device, job| Some((which, device.needs(job?, values)?)))
    }

    /// The code that the job needs next, when that is not here.
    pub fn needs_code(&mut self, kit: &Kit) -> Option<Extra> {
        if kit.folders.is_none() && self.is_of_folders() {
            return Some(Extra::Folders);
        }
        if let (Some(which), Some(_)) = (self.needs_now(kit), &self.job) {
            return Some(Extra::Device(which));
        }
        self.each(kit, |_, device, job| device.chore(job?)).map(Extra::Chore)
    }

    fn is_of_folders(&self) -> bool {
        matches!(&self.job, Some(Job::Storage(errand)) if errand.is_of_folders())
    }

    /// Does that with the code for it.
    pub fn does_chore(&mut self, does: Does, ports: &mut Ports<'_>, here: Stand<'_>) -> Result<(), Stopped> {
        self.job.as_mut().map_or(Ok(()), |job| does(&mut self.states, job, ports, here))
    }

    /// Does a part of what this one has to do.
    pub fn does(&mut self, which: Which, script: &mut dyn ScriptDoor, kit: &Kit, ports: &mut Ports<'_>) {
        if let Ok(device) = self.get(which, kit)
            && device.has_left()
        {
            return device.tidies(ports);
        }
        let Some(values) = script.values() else { return };
        let mut done = Ok(());
        if let (Some(folders), true) = (kit.folders, self.is_of_folders()) {
            done = self.job.as_mut().map_or(Ok(()), |job| folders(&mut self.states, values, job, ports));
            if done.is_ok() && (self.is_of_folders() || self.needs_code(kit).is_some()) {
                return;
            }
        }
        let Some(job) = &mut self.job else { return };
        let module = kit.get(which);
        let answer = match done
            .and_then(|()| module.map_or(Ok(None), |module| (module.of)(&mut self.states).does(values, job, ports)))
        {
            Ok(None) | Err(Halt::Stopped) => return,
            Ok(Some(value)) => Ok(value),
            Err(Halt::Fault(fault)) => Err(fault),
        };
        // What a script made it can remove for good, whichever of its modules made it.
        if let Some(made) = self.states.usbdisk.made.take() {
            self.states.storage.made(made);
        }
        let Some(call) = self.gives_up() else { return };
        match answer {
            Ok(value) => script.answer(call, value),
            Err(fault) => script.fail(call, fault),
        };
    }

    /// The job is over. The script may go on in another one.
    pub fn rests(&mut self, kit: &Kit, ports: &mut Ports<'_>) {
        _ = self.each(kit, |_, device, _| -> Option<()> {
            device.rests(ports);
            None
        });
    }

    /// The script is over.
    pub fn ends(&mut self, has_failed: bool, kit: &Kit, ports: &mut Ports<'_>) {
        _ = self.each(kit, |_, device, job| -> Option<()> {
            device.ends(has_failed, job.as_deref(), ports);
            None
        });
        _ = self.gives_up();
    }
}
