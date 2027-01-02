// SPDX-License-Identifier: GPL-3.0-only

use core::ops::DerefMut;

use oxiflipper_design::Text;
use oxiflipper_protocol::gui::{InputKey, InputType};
use oxiflipper_storage::{Blocks, Error, Storage, Volume, sd};

use crate::Failure;

/// The files, which the firmware lends to one at a time.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Card {
    type Blocks: Blocks;
    type Guard<'a>: DerefMut<Target = Storage<Self::Blocks>>
    where
        Self: 'a;
    /// A format that goes on. When it is dropped before its end, the card is looked at again.
    type Format;

    /// It is given back after a short piece of work, so a long one never keeps the card from the rest of the device. When
    /// somebody else has it for too long this is [`Error::InUse`], as a program would take a longer silence for a broken
    /// link.
    async fn storage(&mut self) -> Result<Self::Guard<'_>, Error>;

    /// A file or folder is not what it was. Whoever else changes one says so to the same place.
    fn changed(&mut self);

    /// When that was the last time, or when the card was mounted, in seconds since 1970. Programs that keep a copy of the
    /// files look at it to know if they have to read them again.
    fn changed_at(&self) -> u32;

    /// What the card says about itself.
    async fn identity(&mut self) -> Option<sd::Identity>;

    /// The name of the device, which is what the old internal memory is called.
    fn device_name(&self) -> Option<Text<8>>;

    /// Deletes everything on the card, and makes it ready for files. It is refused while somebody holds a file.
    async fn start_format(&mut self) -> Result<Self::Format, Error>;

    /// Does the next piece of it. True after the last one.
    async fn go_on_formatting(&mut self, format: &mut Self::Format) -> Result<bool, Error>;

    /// Starts to take the files out of an archive and put them into a folder. Both are paths on the card. How it is packed
    /// is in the name of the archive. Nothing began when it says why not, or when it is dropped.
    ///
    /// The one who opens this door does it, because what is packed takes more memory than a session has.
    async fn unpack(&mut self, archive: &str, folder: &str) -> Result<(), NotOpen>;
    /// Does a short piece of that, and says what comes out next, before it is on the card. Its name goes into `name`. An
    /// archive with a name that leads out of the folder fails there.
    async fn go_on_unpacking(&mut self, name: &mut [u8]) -> Unpacked;
    /// What is out stays. It can also come when there is nothing to stop.
    async fn stop_unpacking(&mut self);
}

/// A piece of work with the files. What it finds goes into what it borrows.
type Work<'w, B> = dyn FnMut(&mut Volume<B>) -> Result<(), Failure> + 'w;

/// Does a piece of work with the files as plain code, in one go.
///
/// When this is dropped the work goes on at once, and each call to the card fails as [`Failure::NotReady`]. So it gives that
/// back where it gets it, and what it borrows is then as it was before that call.
pub(crate) async fn with_files<C: Card>(card: &mut C, work: &mut Work<'_, C::Blocks>) -> Result<(), Failure> {
    let mut result = Ok(());
    card.storage()
        .await?
        .run(&mut |files| {
            result = work(files);
            Ok(())
        })
        .await?;
    result
}

/// Why an archive is not taken apart.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotOpen {
    /// It is none, or another one is taken apart now.
    NoArchive,
    /// The code for it is not there. The sentence says why.
    NoCode(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unpacked {
    /// Nothing new.
    More,
    /// The name is this long.
    File(usize),
    Folder(usize),
    Done,
    Failed,
}

/// What the device is, and what it does that has no file. All of it answers at once, except for the chips on a bus.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Device {
    fn facts(&self) -> Facts<'_>;

    /// Asks the gauge and the charger.
    async fn power(&mut self) -> Power;
    async fn power_debug(&mut self) -> PowerDebug;
    /// Takes or gives the 5 V or the 3.3 V of the pins.
    async fn set_rail(&mut self, rail: Rail, is_on: bool);

    /// In milliseconds since it started.
    fn uptime(&self) -> u64;
    fn clock(&self) -> Moment;
    /// `now` is one that [`Moment::is_valid`].
    fn set_clock(&mut self, now: Moment);
    fn set(&mut self, setting: Setting);

    /// Off, on again, or empty. It happens a moment later, once the answer was sent and the card was unmounted. False when
    /// the device cannot do this one, and then nothing happens.
    fn end(&mut self, end: End) -> bool;

    fn light(&mut self, light: Light, level: u8);
    /// It lasts until it is ended, so it waits for whatever vibrates now.
    async fn vibrate(&mut self, is_on: bool) -> Result<(), Still>;
    /// "Here I am", with light, sound and vibration.
    fn alert(&mut self);

    /// As if the person did it. A key that is pressed stays so until it is let go.
    fn press(&mut self, key: InputKey, r#type: InputType);
    /// A letter for a screen that takes text. On the others an arrow (0x11 to 0x14: up, down, right, left), Enter (0x0d)
    /// and Backspace or Escape (0x08, 0x1b) are a touch of the key that does the same.
    fn letter(&mut self, letter: u8);
    fn unlock(&mut self);

    /// From here on [`Device::next_key`] has what is pressed, or not any more.
    fn follow_keys(&mut self, follows: bool);
    fn next_key(&mut self) -> Option<(InputKey, InputType)>;

    /// From here on [`Device::read_log`] has what the firmware says, down to this level, or not any more.
    fn follow_log(&mut self, level: Option<LogLevel>);
    fn read_log(&mut self, into: &mut [u8]) -> usize;

    fn memory(&self) -> Memory;
    /// A block of memory that nobody uses, where it starts and how long it is.
    fn free_block(&self, number: usize) -> Option<(u32, u32)>;
    /// Looks at the tasks again. Gives how many there are, and the part of the time that went to interrupts, in
    /// hundredths of a percent.
    fn look_at_tasks(&mut self) -> (usize, u16);
    fn task(&self, number: usize) -> Option<Task<'_>>;
}

/// Who the device is, and how it is set.
#[derive(Clone, Debug)]
pub struct Facts<'a> {
    /// The number that ST gave to the chip.
    pub chip: [u8; 8],
    /// The version of what the factory wrote.
    pub record: u8,
    pub made_at: u32,
    pub board: u8,
    pub target: u8,
    pub body: u8,
    pub connect: u8,
    pub display: u8,
    pub color: u8,
    pub region: u8,
    /// The country that the person set, in letters.
    pub country: &'a str,
    pub name: Option<Text<8>>,
    pub firmware: Firmware<'a>,
    /// None while the second core does not answer.
    pub radio: Option<Radio>,
    pub settings: Settings,
}

#[derive(Clone, Copy, Debug)]
pub struct Firmware<'a> {
    pub commit: &'a str,
    pub is_dirty: bool,
    pub branch: &'a str,
    pub branch_number: &'a str,
    pub version: &'a str,
    /// Day, month and year, as `25-12-2026`.
    pub built: &'a str,
    /// Of the functions for apps.
    pub api: (u16, u16),
    pub origin: &'a str,
    pub source: &'a str,
}

/// What the second core says about its two programs. Memory is in KB, and flash in pages of 4 KB.
#[derive(Clone, Copy, Debug)]
pub struct Radio {
    pub is_updating: bool,
    pub updater: [u8; 3],
    pub updater_ram_2b: u8,
    pub updater_ram_2a: u8,
    pub updater_flash: u8,
    pub kind: u8,
    pub stack: [u8; 5],
    pub ram_2b: u8,
    pub ram_2a: u8,
    pub ram_1: u8,
    pub flash: u8,
    pub address: [u8; 6],
    /// None when nobody tried them.
    pub keys: Option<Keys>,
}

/// The secret keys that come with the device.
#[derive(Clone, Copy, Debug)]
pub struct Keys {
    pub good: u8,
    /// All that there have to be.
    pub is_all: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub is_debug: bool,
    pub is_locked: bool,
    pub is_left_handed: bool,
    pub sleeps_lightly: bool,
    pub is_silent: bool,
    pub heap_track: HeapTrack,
    pub boot: Boot,
    pub hours: Hours,
    pub dates: DateOrder,
    pub units: Units,
    pub log: LogLevel,
}

/// Something that a person sets, and that stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Debug(bool),
    HeapTrack(HeapTrack),
    LightSleep(bool),
    Log(LogLevel),
}

// The numbers of all of these are what programs read.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeapTrack {
    None,
    Main,
    Tree,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Boot {
    Normal,
    Dfu,
    BeforeUpdate,
    Update,
    AfterUpdate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hours {
    TwentyFour,
    Twelve,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateOrder {
    DayFirst,
    MonthFirst,
    YearFirst,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Units {
    Metric,
    Imperial,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogLevel {
    Default,
    None,
    Error,
    Warn,
    Info,
    Debug,
    Trace,
}

/// The battery and the charger. Voltages are in mV, currents in mA, and charges in mAh.
#[derive(Clone, Copy, Debug)]
pub struct Power {
    pub percent: u8,
    pub state: State,
    pub charge_limit: u16,
    pub voltage: u16,
    pub current: i16,
    pub celsius: i16,
    pub health: u8,
    pub remaining: u32,
    pub full: u32,
    pub design: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Charging,
    Charged,
    Discharging,
}

/// What the chips say, for whoever repairs one.
#[derive(Clone, Copy, Debug)]
pub struct PowerDebug {
    /// What comes from the cable, what goes to the device, the battery, and the limit, in mV.
    pub charger: [u16; 4],
    pub charge_current: u16,
    /// In thousandths of a percent of the reference.
    pub charger_heat: u32,
    /// None while the gauge does not answer.
    pub gauge: Option<Gauge>,
}

#[derive(Clone, Copy, Debug)]
pub struct Gauge {
    /// The two registers as they are.
    pub operation: u16,
    pub battery: u16,
    pub full: u16,
    pub design: u16,
    pub remaining: u16,
    pub percent: u16,
    pub health: u16,
    pub voltage: u16,
    pub current: i16,
    pub celsius: i16,
}

/// The date and the time, where Monday is 1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moment {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub weekday: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl Moment {
    /// Whether there is such a day, and the clock can hold it.
    pub fn is_valid(&self) -> bool {
        let days = match self.month {
            // Every fourth of these years is a long one, 2000 too.
            2 => 28 + u8::from(self.year.is_multiple_of(4)),
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        matches!(self.year, 2000..=2099)
            && matches!(self.month, 1..=12)
            && matches!(self.day, 1..)
            && self.day <= days
            && matches!(self.weekday, 1..=7)
            && self.hour <= 23
            && self.minute <= 59
            && self.second <= 59
    }

    /// The day of the week that the date falls on.
    pub(crate) fn weekday_of_date(&self) -> u8 {
        // By Sakamoto: how far each month moves the weekday, with the year starting in March.
        const MONTHS: [u8; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
        let month = usize::from(self.month.clamp(1, 12));
        let year = u32::from(self.year).saturating_sub(u32::from(month < 3));
        let sum = year + year / 4 - year / 100 + year / 400 + u32::from(MONTHS[month - 1]) + u32::from(self.day);
        match (sum % 7) as u8 {
            0 => 7,
            day => day,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Off,
    Restart,
    /// Into the loader of the chip, for a computer to write the firmware.
    Dfu,
    /// To install the update that is ready.
    Update,
    /// All that the person set is forgotten.
    FactoryReset,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light {
    Red,
    Green,
    Blue,
    Display,
}

/// Why it does not vibrate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Still {
    Silent,
    TurnedOff,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rail {
    FiveVolts,
    ThreeVolts,
}

/// In bytes. Without a heap it is what no one was given when the device started.
#[derive(Clone, Copy, Debug)]
pub struct Memory {
    pub total: u32,
    pub free: u32,
    /// The least that there was.
    pub least: u32,
    /// The largest that is in one place.
    pub largest: u32,
    /// The same two in the memory that is shared with the radio.
    pub pool_free: u32,
    pub pool_largest: u32,
}

/// Something that runs beside the rest.
#[derive(Clone, Copy, Debug)]
pub struct Task<'a> {
    pub owner: &'a str,
    pub name: &'a str,
    pub state: &'a str,
    pub priority: u8,
    pub stack_start: u32,
    pub stack: u32,
    /// The least that was left of it.
    pub stack_left: u32,
    pub heap: u32,
    /// Its part of the time, in tenths of a percent.
    pub time: u16,
}
