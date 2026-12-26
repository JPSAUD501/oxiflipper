// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;

/// One thing that a code says about its remote.
///
/// None of it is text: how it is put into words, and in which language, is up to the screen. Where a value came over the
/// air and means nothing that is known, it is there as a number.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Fact {
    /// The name on the remote, when another brand uses the signal of this protocol.
    Model(Model),
    /// Usually read in hexadecimal.
    Serial(Serial),
    /// A serial that is printed on the thing in decimal digits.
    PrintedSerial(u32),
    /// What came as the button, and what it does where that is known.
    Button(u8, Option<Action>),
    /// The buttons that are down on a remote that can say more than one. The first is the lowest bit.
    Buttons(u8),
    /// How often the remote was used, in the numbers of the remote.
    Counter(u32),
    /// How long the button is held, in codes or in what the remote counts.
    Held(u32),
    /// Here a person reads who made it, which [`Code::known_maker`](crate::Code::known_maker) says. A name in each fact would make
    /// all of them more than twice as long.
    Maker,
    /// None when it has one that is not known.
    Seed(Option<u32>),
    /// The part of a rolling code that stays the same.
    Fixed(u32),
    /// The part of a rolling code that is another one each time.
    Hopping(u32),
    /// The switches inside the remote, which a person sets by hand.
    Switches(Switches),
    /// Those that were set where the remote was made.
    FactorySwitches(Switches),
    /// The shortest pulse, in microseconds.
    Pulse(u32),
    /// The silence between two codes, in the shortest pulses.
    Guard(u8),
    /// None when the way to check it is not known.
    Checksum(u8, Option<bool>),
    Channel(Channel),
    /// How bright, in percent.
    Dim(u8),
    /// The building or the site, for remotes that are handed out by one.
    Facility(u8),
    /// What the thing calls its own kind.
    Kind(u8),
    Command(u16),
    Device(Device),
    Event(Event),
    State(State, bool),
    Alert(Alert),
    /// The number that a person typed.
    Pin(u16),
    /// The key that a person pressed after or instead of a number.
    PinKey(PinKey),
    /// The two numbers that tell a keypad from a remote in Security+ 1.0.
    Identity([u8; 2]),
    /// The remote is teaching a receiver, and does not open anything.
    Programming,
}

/// The number of a remote in two halves, which make every fact a quarter smaller than a whole one would.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Serial([u32; 2]);

impl Serial {
    pub const fn new(serial: u64) -> Self {
        Self([(serial >> 32) as u32, serial as u32])
    }

    pub const fn get(self) -> u64 {
        let Self([high, low]) = self;
        (high as u64) << 32 | low as u64
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Model {
    Prastel,
    Airforce,
    NiceOne,
    MagicCodeStatic,
    MagicCodeDynamic,
    MagicCodePro,
    MagicCodeResponse,
    MagicCodeProResponse,
    MagicarResponse,
}

/// What a button does.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Action {
    On,
    Off,
    OnOff,
    Bright,
    Dim,
    Up,
    UpShort,
    UpLong,
    Down,
    DownShort,
    DownLong,
    Stop,
    UpDown,
    UpStop,
    DownStop,
    /// The place that a person chose for their blind.
    My,
    MyUp,
    MyDown,
    Sun,
    SunWind,
    Wind,
    Program,
    Key(u8),
    Left,
    Middle,
    Right,
    Mode,
    Hold,
    Arm,
    Disarm,
    Alarm,
    Ring,
    RingOrAlarm,
    Settings,
    LeaveSettings,
    SetRingtone,
    SetVolume,
    SetVibration,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Channel {
    Number(u8),
    /// From 0 for A.
    Letter(u8),
    /// The remote has only one.
    Single,
    All,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Device {
    Door,
    Motion,
    Smoke,
    Doorbell,
    Remote(u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Event {
    Sealed,
    Alarm,
    Tamper,
    AlarmAndTamper,
    Reset,
    LowBattery,
    BatteryGood,
    Learn,
    Arm,
    Off,
    Button(u8),
}

/// What a sensor says about itself, which is or is not so.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum State {
    /// What the sensor is on, such as a window.
    Open,
    ReedOpen,
    Alarm,
    Tampered,
    LowBattery,
    /// It only says that it is still there.
    Heartbeat,
    /// It passes on what another one said.
    Relayed,
    /// Someone rang the way that only friends know.
    SecretKnock,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Alert {
    Normal,
    High,
    Full,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum PinKey {
    Enter,
    Hash,
    Star,
}

/// A row of switches with two or three positions.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Switches {
    pub count: u8,
    /// The first switch is the lowest bit of each of these. One that is in none of them is where no switch can be, so
    /// something else sent the code.
    pub on: u16,
    pub middle: u16,
    pub off: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Switch {
    On,
    Middle,
    Off,
}

impl Fact {
    /// How many a code has at the most.
    pub const MOST: usize = 8;

    pub const fn serial(serial: u64) -> Self {
        Self::Serial(Serial::new(serial))
    }
}

impl Switches {
    /// Up to 16 switches with two positions.
    pub const fn two(count: u8, on: u16) -> Self {
        let all = ((1_u32 << count) - 1) as u16;
        Self { count, on: on & all, middle: 0, off: !on & all }
    }

    /// Up to 16 switches with three positions, of two bits each. The first one is the highest.
    pub fn three(count: u8, pairs: u32) -> Self {
        (0..count).fold(Self { count, on: 0, middle: 0, off: 0 }, |mut switches, switch| {
            let bit = 1 << switch;
            match pairs >> ((count - 1 - switch) * 2) & 3 {
                0b11 => switches.on |= bit,
                0b10 => switches.middle |= bit,
                0b00 => switches.off |= bit,
                _ => {}
            }
            switches
        })
    }

    /// The first switch is 0. None when it is where no switch can be.
    pub fn position(&self, switch: u8) -> Option<Switch> {
        let rows = [(self.on, Switch::On), (self.middle, Switch::Middle), (self.off, Switch::Off)];
        let is_in = |row: u16| u32::from(row).checked_shr(switch.into()).is_some_and(|rest| rest & 1 == 1);
        rows.into_iter().find(|(row, _)| is_in(*row)).map(|(_, position)| position)
    }
}
