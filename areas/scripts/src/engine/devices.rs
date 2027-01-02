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
//! - **The code of one is only there once a script asked for it.** It comes from a [`Machine`](super::Machine), and stays
//!   until the script is over or [another one](Which::can_go) has to be there. What is not there when a script calls it comes
//!   again, and then the call goes on.
//! - **What one remembers stays here,** in [`States`]. It has no address in it, so it is as it was when the code comes back
//!   at another place, after a pause.
//! - **What only some scripts need is in [`Lent`],** by what they use. Whoever runs them lends it to those that say so, and
//!   the others get that memory.
//!
//! Whoever brings another one writes that file, a line of the table and a field there or in the struct of its group. What it needs of the hardware
//! is a field of [`Drivers`]. The page of a script says what it does with [`Use::of`](crate::Use::of), and
//! [`asks`](super::asks) what a script can ask for by a name.

use core::cell::RefMut;
use core::ops::ControlFlow;
use core::task::{Context, Waker};

use oxiflipper_design::Line;

use oxiflipper_ports::codes::{Cipher, Codes};
use oxiflipper_ports::{Beacons, Keyboard, Limits, Permit, Pins, Radio, SerialEar, Stand, Stopped, Taken, Wires, disk};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_script::{CallId, Class, ClassId, Classes, Code, Fault, Loaded, ScriptDoor, Value, Values};

use super::asks::Asks;
use super::chores::{Chore, Does};
use super::lends::Lends;
use super::life::{Idle, Reply, Source, What, refuse};
use super::machine::Extra;
use super::{
    Ports, acts, badusb, blebeacon, card, checks, drawing, event_loop, flipper, gpio, gui, host, i2c, math, pictures,
    screens, serial, signals, storage, subghz, usbdisk, views,
};
use crate::name_of;
use crate::work::{Act, Found, Refusal, Shows, Use};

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

/// The bytes and the values that anything takes here that has no size of its own.
pub const ROOM: (usize, usize) = (512, 16);

/// A function of a module that the script called.
pub struct Called<'c> {
    /// Which of the classes of the module, and which of its members.
    pub class: u8,
    pub item: u8,
    /// How often it was asked before this: see [`Reply::More`], [`Reply::Needs`] and [`Reply::Tidies`].
    pub done: usize,
    /// Milliseconds that the script was not paused.
    pub now: u64,
    /// The path of the script.
    pub script: &'c str,
    pub kit: &'c Kit,
    /// So much happened that the script did not hear of yet that there is no room for more.
    pub is_full: bool,
}

impl Called<'_> {
    /// What the [table](super::things) of a module says that this does.
    pub fn does<C>(&self, find: fn(u8, u8) -> Option<C>) -> Result<C, Fault> {
        find(self.class, self.item).ok_or(Refusal::Later.fault())
    }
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
    /// The same, because of the card.
    Card(ProblemCode),
}

impl From<card::Halt> for Halt {
    fn from(halt: card::Halt) -> Self {
        match halt {
            card::Halt::Stopped => Self::Stopped,
            card::Halt::Problem(code) => Self::Card(code),
        }
    }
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
    /// What `require` gives, once for each script and each name. The name is what comes after the one of the module, which is
    /// nothing for most. Code that is a part of another module has nothing for a script.
    fn module(&mut self, _name: &str, _values: &mut dyn Values) -> Result<Value, Fault> {
        Err(Refusal::NoModule.fault())
    }

    /// What this function does that the page of the script has to say before. That the script has the module says nothing of
    /// it.
    fn wants(&self, _class: u8, _item: u8) -> Option<Use> {
        None
    }

    /// The bytes and the values that this call may make.
    fn room(&self, _values: &dyn Values, _called: &Called<'_>) -> (usize, usize) {
        ROOM
    }

    /// The script called a function, and there is [room](Self::room) for what it makes. What takes a while is put in `job`, answered
    /// with [`Reply::Later`] and then done by [`Self::does`].
    fn call(
        &mut self,
        _values: &mut dyn Values,
        _called: &Called<'_>,
        _job: &mut Option<Job>,
        _ports: &mut Ports<'_>,
    ) -> Result<Reply, Fault> {
        Err(Refusal::Later.fault())
    }

    /// The script stands still in a [loop](super::life::Wait::Loop) of this, and there is [`ROOM`]: the next thing that is
    /// due happens.
    fn idle(&mut self, _script: &mut dyn ScriptDoor, _now: u64, _typed: &Line) -> Result<Idle, Fault> {
        Ok(Idle::Over)
    }

    /// The person did this on a screen of the script. It may be the answer to what the job asked them.
    fn acts(
        &mut self,
        _values: &mut dyn Values,
        _act: Act,
        _typed: &str,
        _job: Option<&Job>,
    ) -> Result<ControlFlow<Value>, Fault> {
        Ok(ControlFlow::Continue(()))
    }

    /// The screen that the person sees, if it is one of the script.
    fn shows(&self, _values: &dyn Values) -> Option<Shows> {
        None
    }

    /// Tells what is on that screen, from this place on, or gives the text that is. A picture is only told when it
    /// has changed.
    fn tells<'v>(
        &mut self,
        _values: &'v dyn Values,
        _look: u32,
        _has_changed: bool,
        _lends: &Lends,
        _says: &mut dyn FnMut(&mut Option<Found>) -> Result<(), Stopped>,
    ) -> Result<Option<&'v [u8]>, Stopped> {
        Ok(None)
    }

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
    Gui(gui::Pick),
    Icon(pictures::Loads),
    I2c(i2c::Errand),
    Serial(serial::Errand),
    Storage(storage::Errand),
    SubGhz(subghz::Errand),
    UsbDisk(usbdisk::Errand),
}

/// The code of a device. It is part of the engine, or a file of its own that came with `require`.
#[derive(Clone, Copy)]
pub struct Module {
    /// None when it is in something that was not [lent](Lent).
    of: fn(&mut States) -> Option<&mut dyn Device>,
}

/// The code that is there, besides the engine.
#[derive(Clone, Copy)]
pub struct Kit {
    modules: [Option<Module>; Which::ALL.len()],
    /// Of the engine itself.
    pub loaded: Loaded,
    pub folders: Option<storage::Folders>,
    pub asks: Option<Asks>,
}

impl Kit {
    pub const NONE: Self = Self { modules: [None; Which::ALL.len()], loaded: Loaded::NONE, folders: None, asks: None };

    pub fn put(&mut self, which: Which, module: Module) {
        self.modules[which as usize] = Some(module);
    }

    /// This code goes. What [`States`] has of a module stays.
    pub fn drop(&mut self, extra: Extra) {
        match extra {
            Extra::Device(which) => self.modules[which as usize] = None,
            Extra::Folders => self.folders = None,
            Extra::Asks => self.asks = None,
            Extra::Code(Code::Expressions) => self.loaded.expressions = None,
            Extra::Code(Code::Curves) => self.loaded.curves = None,
            Extra::Code(Code::Tables) => self.loaded.tables = None,
            Extra::Code(Code::Seldom) => self.loaded.seldom = None,
            Extra::Chore(_) => {}
        }
    }

    pub const fn has(&self, which: Which) -> bool {
        self.modules[which as usize].is_some()
    }

    fn get(&self, which: Which) -> Option<Module> {
        self.modules[which as usize]
    }
}

/// What a module remembers of one script.
pub trait State: Default {
    /// Whether its code can go while the script goes on: nothing happens by itself, and nothing has to be ended.
    fn is_idle(&self) -> bool {
        true
    }

    /// Has nothing of the script before.
    #[inline(never)]
    fn begin(&mut self) {
        *self = Self::default();
    }
}

/// Makes [`Which`] and [`States`]. Those with an arrow are in a part of [`Lent`].
macro_rules! devices {
    ($($(#[$note:meta])* $name:literal $which:ident $count:literal $(: $field:ident $module:ident :: $device:ident)?
        $(=> $part_of:ident . $far:ident $away:ident)? $(, $other:ident :: $part:ident)?;)*) => {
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
            /// The classes that a script finds: see [`things`](super::things). They are always here, whether the code for them
            /// is or not.
            pub const CLASSES: &'static [&'static [Class]] = &[host::CLASSES, $([$($module::CLASSES,)? $($away::CLASSES,)? $($other::CLASSES,)? &[]][0]),*];
        }

        /// What all of them remember of one script.
        #[derive(Default)]
        pub struct States {
            $($(pub $field: $module::$device,)?)*
            pub lent: Lent,
        }

        impl States {
            /// Nothing of the script before. One after the other, because all of them are more than the stack has room for.
            fn begin(&mut self) {
                $($(self.$field.begin();)?)*
                self.lent.begin();
            }

            /// See [`State::is_idle`].
            fn is_idle(&self, which: Which) -> bool {
                match which {
                    $($(Which::$which => self.$field.is_idle(),)?)*
                    $($(Which::$which => self.lent.$part_of.as_ref().is_none_or(|part| part.$far.is_idle()),)?)*
                    _ => true,
                }
            }

            /// What is true of the screens whether the code for them is there or not.
            fn screens(&mut self) -> &mut gui::Screens {
                &mut self.gui
            }
        }

        impl Module {
            /// The one of this device, if anything here does what it needs. A program has only those that it asks for.
            pub const fn of(which: Which) -> Option<Self> {
                match which {
                    $($(Which::$which => {
                        assert!($module::CLASSES.len() == $count);
                        Some(Self { of: |states| Some(&mut states.$field) })
                    })?)*
                    $($(Which::$which => {
                        assert!($away::CLASSES.len() == $count);
                        Some(Self { of: |states| states.lent.$part_of.as_mut().map(|part| &mut part.$far as _) })
                    })?)*
                    $($(Which::$which => {
                        assert!($other::CLASSES.len() == $count);
                        Some(Self {
                            of: |states| {
                                let part: &mut $other::$part = &mut states.gui;
                                Some(part)
                            },
                        })
                    })?)*
                    _ => None,
                }
            }
        }
    };
}

devices! {
    /// What the person does on the screens of a script.
    "acts" Acts 0, acts::Acted;

    /// A keyboard and a mouse for a computer.
    "badusb" BadUsb 1 => typing.badusb badusb;

    /// What the Bluetooth of the device says to everybody.
    "blebeacon" BleBeacon 1: blebeacon blebeacon::BleBeacon;

    /// The screens of it that are a picture.
    "drawing" Drawing 0, drawing::Drawn;

    /// Who listens to what, and the timers.
    "event_loop" EventLoop 3: event_loop event_loop::EventLoop;

    /// What a script can know of the device.
    "flipper" Flipper 1: flipper flipper::Flipper;

    /// The pins, one at a time.
    "gpio" Gpio 2 => wired.gpio gpio;

    /// What shows the screens of a script.
    "gui" Gui 3: gui gui::Gui;

    /// The pictures for them.
    "icon" Icon 2, pictures::Pictured;

    /// Chips on two pins.
    "i2c" I2c 1: i2c i2c::I2c;

    "math" Math 1: math math::Math;

    /// Light, sound and vibration.
    "notification" Notification 1: notification signals::Signals;

    /// The screen of it that the person sees.
    "screens" Screens 0, screens::Seen;

    /// Another device on the pins of a serial port.
    "serial" Serial 1 => wired.serial serial;

    /// Chips on four pins. Momentum has it, and nothing here does what it needs yet.
    "spi" Spi 0;

    /// Files of the card and of a disk image.
    "storage" Storage 2 => stored.storage storage;

    /// Signals below 1 GHz.
    "subghz" SubGhz 1: subghz subghz::SubGhz;

    /// What Momentum's scripts check a firmware with.
    "tests" Tests 1: tests checks::Checks;

    /// A disk image as the drive of a computer.
    "usbdisk" UsbDisk 1 => stored.usbdisk usbdisk;

    /// The sensors of the video game module, as the chips on four pins.
    "vgm" Vgm 0;

    /// What makes the screens of a script, and fills them.
    "views" Views 2, views::Filled;
}

impl Which {
    /// What a script gets for this name.
    pub fn find(name: &str) -> Option<Self> {
        match name.strip_prefix("gui/") {
            Some("file_picker") => return Some(Self::Gui),
            Some("icon") => return Some(Self::Icon),
            Some(_) => return Some(Self::Views),
            None => {}
        }
        let (which, _) = Self::ALL.iter().zip(Self::NAMES).find(|one| *one.1 == name)?;
        let is_inner = matches!(which, Self::Acts | Self::Drawing | Self::Icon | Self::Screens | Self::Views);
        (!is_inner).then_some(*which)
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
}

/// What a script with files has besides [`States`].
#[derive(Default)]
pub struct Stored {
    pub storage: storage::Storage,
    usbdisk: usbdisk::UsbDisk,
}

/// What a script has that does something with what is wired to the device.
#[derive(Default)]
pub struct Wired {
    gpio: gpio::Gpio,
    serial: serial::Serial,
}

/// What a script has that is the keyboard of a computer.
#[derive(Default)]
pub struct Typing {
    badusb: badusb::BadUsb,
}

/// Each for a script that says one of its uses.
#[derive(Default)]
pub struct Lent {
    pub stored: Option<RefMut<'static, Stored>>,
    pub wired: Option<RefMut<'static, Wired>>,
    pub typing: Option<RefMut<'static, Typing>>,
}

impl Stored {
    pub const USES: [Use; 2] = [Use::Files, Use::Drive];
}

impl Wired {
    pub const USES: [Use; 2] = [Use::Power, Use::Pins];
}

impl Typing {
    pub const USES: [Use; 1] = [Use::Typing];
}

impl Lent {
    fn begin(&mut self) {
        if let Some(Stored { storage, usbdisk }) = self.stored.as_deref_mut() {
            storage.begin();
            usbdisk.begin();
        }
        if let Some(Wired { gpio, serial }) = self.wired.as_deref_mut() {
            gpio.begin();
            serial.begin();
        }
        if let Some(Typing { badusb }) = self.typing.as_deref_mut() {
            badusb.begin();
        }
    }
}

/// Looks at one device, and at the call that waits for it, if one does. Says whether that is enough.
type Looks<'a> = dyn FnMut(Which, &mut dyn Device, Option<&mut Job>) -> bool + 'a;

/// The devices of one script, as far as it does not matter which one it is.
#[derive(Default)]
pub struct Devices {
    states: States,
    job: Option<Job>,
    /// Whose job that is, and which call waits for it.
    asked: Option<(Which, CallId)>,
}

impl Devices {
    /// For one job, which gives it back with the empty one. Until the script is over it is the same for each.
    pub fn lend(&mut self, lent: Lent) {
        self.states.lent = lent;
    }

    fn storage(&self) -> Option<&storage::Storage> {
        self.states.lent.stored.as_ref().map(|stored| &stored.storage)
    }

    /// Another script has them: the one with this path.
    pub fn begin(&mut self, path: &str) {
        let Self { states, job, asked } = self;
        states.begin();
        if let Some(stored) = &mut states.lent.stored {
            stored.storage.is_of(name_of(path));
        }
        (*job, *asked) = (None, None);
    }

    /// The next one that has to be here whatever the script does.
    pub fn lacks(&self, kit: &Kit) -> Option<Which> {
        Which::ALL.iter().copied().find(|one| !self.states.is_idle(*one) && !kit.has(*one))
    }

    /// See [`State::is_idle`].
    pub fn is_idle(&self, which: Which) -> bool {
        self.states.is_idle(which)
    }

    /// Files are open, and the code that lets go of them is not here.
    pub fn has_files_without(&self, kit: &Kit) -> bool {
        !kit.has(Which::Storage) && (self.has_files() || matches!(self.job, Some(Job::Storage(_))))
    }

    /// Whether there is something to end on the card, for which the code has to be there.
    pub fn has_to_end(&self) -> bool {
        self.job.is_some() || self.has_files()
    }

    fn has_files(&self) -> bool {
        self.storage().is_some_and(storage::Storage::has_to_end)
    }

    /// The one that has to answer a call.
    pub fn owner(&self) -> Option<Which> {
        self.asked.map(|(which, _)| which)
    }

    /// Whether a call waits for one of them.
    pub const fn is_busy(&self) -> bool {
        self.job.is_some()
    }

    pub fn get(&mut self, which: Which, kit: &Kit) -> Result<&mut dyn Device, Fault> {
        kit.get(which).and_then(|module| (module.of)(&mut self.states)).ok_or(Refusal::Later.fault())
    }

    /// Goes over those that the script has, until one says that it is enough. Gives that one.
    fn each(&mut self, kit: &Kit, with: &mut Looks<'_>) -> Option<Which> {
        let owner = self.asked.map(|(which, _)| which);
        Which::ALL.iter().copied().find(|which| {
            let device = kit.get(*which).and_then(|module| (module.of)(&mut self.states));
            device.is_some_and(|device| with(*which, device, self.job.as_mut().filter(|_| owner == Some(*which))))
        })
    }

    /// What `require` gives for this name of it.
    pub fn module(&mut self, which: Which, name: &str, kit: &Kit, values: &mut dyn Values) -> Result<Value, Fault> {
        self.get(which, kit)?.module(name, values)
    }

    pub fn call(
        &mut self,
        which: Which,
        id: CallId,
        values: &mut dyn Values,
        called: &Called<'_>,
        ports: &mut Ports<'_>,
    ) -> Result<Reply, Fault> {
        let device = called.kit.get(which).and_then(|module| (module.of)(&mut self.states));
        let reply = device.ok_or(Refusal::Later.fault())?.call(values, called, &mut self.job, ports);
        self.asked = self.job.as_ref().map(|_| (which, id));
        reply
    }

    /// No script reaches this any more. It is known here, because the code for it may be away.
    pub fn gone(&mut self, values: &mut dyn Values, class: ClassId, number: u32) {
        if let (Some((Which::Storage, _)), Some(stored)) = (Which::of(class), &mut self.states.lent.stored) {
            stored.storage.gone(number);
        }
        self.states.screens().gone(values, class, number);
        self.states.event_loop.gone(values, class, number);
    }

    pub const fn events(&mut self) -> &mut event_loop::EventLoop {
        &mut self.states.event_loop
    }

    /// Whether the script listens to "Screen before".
    pub fn hears_back(&self) -> bool {
        self.states.event_loop.is_listening(Source::BEFORE)
    }

    pub fn screens(&self) -> &gui::Screens {
        &self.states.gui
    }

    /// Says what the person has to pick, while the script waits for that.
    pub fn asks(&self) -> Option<Found> {
        let Some(Job::Gui(gui::Pick { folder, files })) = &self.job else { return None };
        Some(Found::Picks { folder: folder.clone(), files: files.clone() })
    }

    /// Who has to hear what the person does, if anybody does.
    pub fn hearer(&self) -> Option<Which> {
        (matches!(self.job, Some(Job::Gui(_))) || self.screens().seen().is_some()).then_some(Which::Acts)
    }

    /// As [`Device::acts`]. Gives the call that has its answer.
    pub fn acts(
        &mut self,
        values: &mut dyn Values,
        act: Act,
        typed: &str,
        kit: &Kit,
    ) -> Result<Option<(CallId, Value)>, Fault> {
        let module = self.hearer().and_then(|which| kit.get(which));
        let Some(device) = module.and_then(|module| (module.of)(&mut self.states)) else { return Ok(None) };
        let answer = device.acts(values, act, typed, self.job.as_ref())?;
        Ok(answer.break_value().and_then(|answer| Some((self.gives_up()?, answer))))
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
        let mut has_come = false;
        _ = self.each(kit, &mut |_, device, _| {
            // Every one is asked, because each wakes for itself.
            has_come |= device.hears(cx, ports);
            false
        });
        has_come
    }

    /// Does what is due by now, and hears of all that happened. Gives the time of what comes next.
    pub fn passes(&mut self, now: u64, kit: &Kit, ports: &mut Ports<'_>) -> Option<u64> {
        let mut next = self.states.screens().passes(now);
        _ = self.each(kit, &mut |_, device, job| {
            _ = device.hears(&mut Context::from_waker(Waker::noop()), ports);
            next = sooner(next, device.passes(now, job, ports));
            false
        });
        loop {
            let (mut of, mut happened) = (Which::Gui, self.states.screens().happened());
            if happened.is_none() {
                let found = self.each(kit, &mut |_, device, _| {
                    happened = device.happened();
                    happened.is_some()
                });
                of = found.unwrap_or(of);
            }
            let Some((at, what)) = happened else { return next };
            // What the person does, and what a script sends itself, waits for who comes to listen.
            if of == Which::Gui || self.states.event_loop.is_listening(Source { of, at }) {
                // A script that is so slow misses some.
                _ = self.states.event_loop.push(Source { of, at }, what);
            }
        }
    }

    pub fn stays(&mut self, now: u64, kit: &Kit) -> Option<u64> {
        let mut end = None;
        _ = self.each(kit, &mut |_, device, _| {
            end = end.max(device.stays(now));
            false
        });
        end
    }

    /// The one that has to put something away, whatever the script does.
    pub fn leaves(&mut self, kit: &Kit) -> Option<Which> {
        self.each(kit, &mut |_, device, _| device.has_left())
    }

    /// The one that has a job, when that can go on.
    pub fn needs(&mut self, kit: &Kit, values: Option<&dyn Values>) -> Option<(Which, Needs)> {
        let (owner, _) = self.asked?;
        let job = self.job.as_ref()?;
        let needs = match (kit.get(owner), job) {
            (Some(module), _) => (module.of)(&mut self.states)?.needs(job, values)?,
            // The code for it is the next thing that it needs, if it is not with the folders.
            (None, Job::Storage(errand)) => errand.needs(values),
            // It waits for what the person picks, and who shows the screens hears of that.
            (None, Job::Gui(_)) => return None,
            (None, _) => Needs { room: ROOM, is_long: false },
        };
        Some((owner, needs))
    }

    /// The code that the job needs next, when that is not here.
    pub fn needs_code(&mut self, kit: &Kit) -> Option<Extra> {
        if self.is_of_folders() {
            return kit.folders.is_none().then_some(Extra::Folders);
        }
        let (owner, _) = self.asked?;
        let Some(module) = kit.get(owner) else { return Some(Extra::Device(owner)) };
        (module.of)(&mut self.states)?.chore(self.job.as_ref()?).map(Extra::Chore)
    }

    fn is_of_folders(&self) -> bool {
        matches!(&self.job, Some(Job::Storage(errand)) if errand.is_of_folders())
    }

    /// Does that with the code for it.
    pub fn does_chore(&mut self, does: Does, ports: &mut Ports<'_>, here: Stand<'_>) -> Result<(), Stopped> {
        self.job.as_mut().map_or(Ok(()), |job| does(&mut self.states, job, ports, here))
    }

    /// Does a part of what this one has to do.
    pub fn does(
        &mut self,
        which: Which,
        script: &mut dyn ScriptDoor,
        kit: &Kit,
        ports: &mut Ports<'_>,
    ) -> Result<(), ProblemCode> {
        if let Ok(device) = self.get(which, kit)
            && device.has_left()
        {
            device.tidies(ports);
            return Ok(());
        }
        let Some(values) = script.values() else { return Ok(()) };
        let mut done = Ok(());
        if let (Some(folders), true) = (kit.folders, self.is_of_folders()) {
            done = self.job.as_mut().map_or(Ok(()), |job| folders(&mut self.states, values, job, ports));
            if done.is_ok() && (self.is_of_folders() || self.needs_code(kit).is_some()) {
                return Ok(());
            }
        }
        let Some(job) = &mut self.job else { return Ok(()) };
        let device = kit.get(which).and_then(|module| (module.of)(&mut self.states));
        let answer = match done.and_then(|()| device.map_or(Ok(None), |device| device.does(values, job, ports))) {
            Ok(None) | Err(Halt::Stopped) => return Ok(()),
            Err(Halt::Card(code)) => return Err(code),
            Ok(Some(value)) => Ok(value),
            Err(Halt::Fault(fault)) => Err(fault),
        };
        // What a script made it can remove for good, whichever of its modules made it.
        if let Some(stored) = &mut self.states.lent.stored
            && let Some(made) = stored.usbdisk.made.take()
        {
            stored.storage.made(made);
        }
        if let Some(call) = self.gives_up() {
            match answer {
                Ok(value) => script.answer(call, value),
                Err(fault) => script.fail(call, fault),
            };
        }
        Ok(())
    }

    /// The job is over. The script may go on in another one.
    pub fn rests(&mut self, kit: &Kit, ports: &mut Ports<'_>) {
        _ = self.each(kit, &mut |_, device, _| {
            device.rests(ports);
            false
        });
    }

    /// The script is over.
    pub fn ends(&mut self, has_failed: bool, kit: &Kit, ports: &mut Ports<'_>) {
        _ = self.each(kit, &mut |_, device, job| {
            device.ends(has_failed, job.as_deref(), ports);
            false
        });
        _ = self.gives_up();
    }
}

/// The one of two times that comes first, as far as there are any.
pub fn sooner(one: Option<u64>, other: Option<u64>) -> Option<u64> {
    match (one, other) {
        (Some(one), Some(other)) => Some(one.min(other)),
        _ => one.or(other),
    }
}
