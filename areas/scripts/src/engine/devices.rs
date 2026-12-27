// SPDX-License-Identifier: GPL-3.0-only

//! The modules with which a script reaches the device, beyond its own memory and its screens. Each is a [`Device`] in a
//! file of its own, and the table [further down](Which) is the only place that knows which there are.
//!
//! Whoever brings another one writes that file, and puts its type in the place of [`Later`]. What it needs of the hardware
//! is a field of [`Ports`]. The page of a script says what it does with [`Use::of`](crate::Use::of), and
//! [`has_feature`](super::host::has_feature) knows what a script can ask for by a name.

use oxiflipper_script::{CallId, Class, ClassId, Classes, Fault, ScriptDoor, Value, Values};

use super::life::Reply;
use super::{Ports, host, signals, storage};
use crate::work::Refusal;

/// A function of a device that the script called.
#[derive(Clone, Copy)]
pub struct Called {
    pub id: CallId,
    /// Which of [`Device::CLASSES`], and which of its members.
    pub class: u8,
    pub item: u8,
    /// Milliseconds that the script was not paused.
    pub now: u64,
    /// It is asked again after a [`Reply::Tidies`].
    pub is_tidy: bool,
}

/// Work that takes a while, such as with the card.
pub struct Needs {
    /// The bytes and the values that the next part of it may make, if it touches the script.
    pub room: Option<(usize, usize)>,
    /// It can take so long that what the script printed has to be told before.
    pub is_long: bool,
}

/// What a module does with the device.
///
/// It lives as long as its script, also while that is paused. What it has of the hardware does not: that is in
/// [`Self::Held`]. A job can be dropped at any point, so whatever an `async` function here waits for has to be in `self`
/// first, and is begun again by the next job.
pub trait Device {
    /// Its functions, and those of what it gives: see [`things`](super::things).
    const CLASSES: &'static [Class];

    /// What it has of the hardware for one job. To drop it lets go of all of it: a key that is down, a carrier, a pin. The
    /// person paused the script then, or it is over, or somebody else needs its place.
    type Held<'p>;

    /// A job begins. Nothing is taken before the script asks for it.
    fn holds<'p>(ports: &Ports<'p>) -> Self::Held<'p>;

    /// `script` is the name of the one that it is for.
    fn new(script: &str) -> Self;

    /// What `require` gives, once for each script.
    fn module(&mut self, values: &mut dyn Values) -> Result<Value, Fault>;

    /// The script called a function, and there is room for a few small things. What takes a while is kept, answered with
    /// [`Reply::Later`] and then done by [`Self::does`].
    fn call(&mut self, values: &mut dyn Values, called: Called, held: &mut Self::Held<'_>) -> Result<Reply, Fault>;

    /// No script reaches the thing with this number any more, which is of a class that is owned.
    fn gone(&mut self, _number: u32) {}

    /// The script does not wait for this call any more.
    fn left(&mut self, _call: CallId) {}

    /// Does what is due by now, and gives the time of what comes next.
    fn passes(&mut self, _now: u64, _held: &mut Self::Held<'_>) -> Option<u64> {
        None
    }

    /// The script came to its end. Until when it has to stay for what it began.
    fn stays(&self, _now: u64) -> Option<u64> {
        None
    }

    /// Whether [`Self::does`] has something to do. There are no values in the middle of a step of the script.
    fn needs(&self, _values: Option<&dyn Values>) -> Option<Needs> {
        None
    }

    /// Does a part of it, and answers the call after the last one. A part is short, because no key is heard meanwhile.
    async fn does(&mut self, _script: &mut dyn ScriptDoor, _held: &mut Self::Held<'_>, _ports: &mut Ports<'_>) {}

    /// There is no memory for what it came to. Gives the call that waits for it.
    fn gives_up(&mut self) -> Option<CallId> {
        None
    }

    /// The job is over. The script may go on in another one.
    async fn rests(&mut self, _ports: &mut Ports<'_>) {}

    /// The script is over, with an error or without one.
    async fn ends(&mut self, _has_failed: bool, _ports: &mut Ports<'_>) {}
}

/// Momentum has it, and nothing here does what it needs yet.
pub struct Later;

impl Device for Later {
    const CLASSES: &'static [Class] = &[];
    type Held<'p> = ();

    fn holds<'p>(_: &Ports<'p>) {}

    fn new(_: &str) -> Self {
        Self
    }

    fn module(&mut self, _: &mut dyn Values) -> Result<Value, Fault> {
        Err(Refusal::Later.fault())
    }

    fn call(&mut self, _: &mut dyn Values, _: Called, (): &mut ()) -> Result<Reply, Fault> {
        Err(Refusal::Later.fault())
    }
}

/// Makes [`Which`] and [`Devices`], which hands what a [`Device`] does on to the one that is meant.
macro_rules! devices {
    ($($(#[$note:meta])* $name:literal $which:ident $field:ident: $device:ty,)*) => {
        #[derive(Clone, Copy, PartialEq, Eq)]
        pub enum Which {
            $($(#[$note])* $which,)*
        }

        impl Which {
            pub const ALL: &'static [Self] = &[$(Self::$which),*];
            const NAMES: &'static [&'static str] = &[$($name),*];
            /// Their classes come after those of [`host`], in this order.
            pub const TABLES: &'static [&'static [Class]] = &[$(<$device as Device>::CLASSES),*];
        }

        /// All of them, for one script.
        pub struct Devices {
            $($field: $device,)*
        }

        /// What they have of the hardware for one job.
        pub struct Held<'p> {
            $($field: <$device as Device>::Held<'p>,)*
        }

        impl<'p> Held<'p> {
            pub fn new(ports: &Ports<'p>) -> Self {
                Self { $($field: <$device as Device>::holds(ports),)* }
            }
        }

        impl Devices {
            pub fn new(script: &str) -> Self {
                Self { $($field: <$device as Device>::new(script),)* }
            }

            pub fn module(&mut self, which: Which, values: &mut dyn Values) -> Result<Value, Fault> {
                match which { $(Which::$which => self.$field.module(values),)* }
            }

            pub fn call(
                &mut self,
                which: Which,
                values: &mut dyn Values,
                called: Called,
                held: &mut Held<'_>,
            ) -> Result<Reply, Fault> {
                match which { $(Which::$which => self.$field.call(values, called, &mut held.$field),)* }
            }

            pub fn gone(&mut self, which: Which, number: u32) {
                match which { $(Which::$which => self.$field.gone(number),)* }
            }

            pub fn left(&mut self, call: CallId) {
                $(self.$field.left(call);)*
            }

            pub fn passes(&mut self, now: u64, held: &mut Held<'_>) -> Option<u64> {
                [$(self.$field.passes(now, &mut held.$field)),*].into_iter().flatten().min()
            }

            pub fn stays(&self, now: u64) -> Option<u64> {
                [$(self.$field.stays(now)),*].into_iter().flatten().max()
            }

            pub fn needs(&self, values: Option<&dyn Values>) -> Option<(Which, Needs)> {
                None$(.or_else(|| Some((Which::$which, self.$field.needs(values)?))))*
            }

            pub async fn does(
                &mut self,
                which: Which,
                script: &mut dyn ScriptDoor,
                held: &mut Held<'_>,
                ports: &mut Ports<'_>,
            ) {
                match which { $(Which::$which => self.$field.does(script, &mut held.$field, ports).await,)* }
            }

            pub fn gives_up(&mut self, which: Which) -> Option<CallId> {
                match which { $(Which::$which => self.$field.gives_up(),)* }
            }

            pub async fn rests(&mut self, ports: &mut Ports<'_>) {
                $(self.$field.rests(ports).await;)*
            }

            pub async fn ends(&mut self, has_failed: bool, ports: &mut Ports<'_>) {
                $(self.$field.ends(has_failed, ports).await;)*
            }
        }
    };
}

devices! {
    /// A keyboard and a mouse for a computer.
    "badusb" BadUsb badusb: Later,

    /// What the Bluetooth of the device says to everybody.
    "blebeacon" BleBeacon blebeacon: Later,

    /// The pins, one at a time.
    "gpio" Gpio gpio: Later,

    /// Chips on two pins.
    "i2c" I2c i2c: Later,

    /// Light, sound and vibration.
    "notification" Notification notification: signals::Signals,

    /// Another device on the pins of a serial port.
    "serial" Serial serial: Later,

    /// Chips on four pins.
    "spi" Spi spi: Later,

    /// Files of the card and of a disk image.
    "storage" Storage storage: storage::Storage,

    /// Signals below 1 GHz.
    "subghz" SubGhz subghz: Later,

    /// A disk image as the drive of a computer.
    "usbdisk" UsbDisk usbdisk: Later,

    /// The sensors of the video game module.
    "vgm" Vgm vgm: Later,
}

impl Which {
    pub fn find(name: &str) -> Option<Self> {
        Self::ALL.iter().zip(Self::NAMES).find(|one| *one.1 == name).map(|one| *one.0)
    }

    pub const fn is_here(self) -> bool {
        !self.classes().is_empty()
    }

    const fn classes(self) -> &'static [Class] {
        Self::TABLES[self as usize]
    }

    /// The first of its classes.
    pub const fn first(self) -> ClassId {
        let (mut places, mut at) = (host::CLASSES.len(), 0);
        while at < self as usize {
            places += Self::TABLES[at].len();
            at += 1;
        }
        Classes::FIRST.plus(places as u8)
    }

    /// The one that has this class, and its place there.
    pub fn of(class: ClassId) -> Option<(Self, u8)> {
        Self::ALL.iter().find_map(|one| {
            let place = one.first().places_to(class)?;
            (usize::from(place) < one.classes().len()).then_some((*one, place))
        })
    }
}
