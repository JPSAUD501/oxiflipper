// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Signal, Text};
use oxiflipper_ports::codes::{Group, Hidden, Name, Preset, Selection, Settings, Step, Strength, is_frequency};
use oxiflipper_ports::{Copies, Limits, SerialPins};
use oxiflipper_ui::{
    Both, Choice, Stays, options,
    options::{Kind, Number, Value},
};

use crate::{Brand, Serial, words};

options! {
    /// What a person chose for listening, for recordings and for the radio itself.
    pub struct Options {
        pub frequency: Hertz = Hertz(433_920_000) => words::FREQUENCY,
        pub modulation: Chosen = Chosen::Ours(Modulation::Am650) => words::MODULATION,
        /// It goes from one frequency to the next until something is louder than this.
        pub hop: Loud<0> = Loud(0) => words::HOP,
        /// The bits of what no protocol knows are listed too.
        pub unknown: bool = false => words::UNKNOWN_ONES,
        /// The groups of remotes that are not listed.
        pub ignore_cars: bool = false => Both("Ignore cars", "Ignorar carros"),
        pub ignore_alarms: bool = false => Both("Ignore alarms", "Ignorar alarmes"),
        pub ignore_sensors: bool = false => Both("Ignore sensors", "Ignorar sensores"),
        pub ignore_princeton: bool = false => Both("Ignore Princeton", "Ignorar Princeton"),
        pub ignore_nice_flor_s: bool = false => Both("Ignore Nice Flor-S", "Ignorar Nice Flor-S"),
        /// Neither are weather sensors and those of tires.
        pub ignore_weather: bool = false => Both("Ignore weather", "Ignorar clima"),
        pub ignore_tires: bool = false => Both("Ignore tires", "Ignorar pneus"),
        pub repeats: Repeats = Repeats::OneRow => words::REPEATS,
        pub when_full: WhenFull = WhenFull::Stop => words::LIST_FULL,
        pub save_all: bool = false => words::SAVE_ALL,
        pub sound: bool = false => words::SOUND,
        /// Only what is louder than this goes into a recording.
        pub above: Loud<1> = Loud(0) => words::ABOVE,
        /// A new listening begins where the last one was, and not always at the same frequency.
        pub begin_with_last: bool = true => Both("Begin with the last one", "Começar na última"),
        pub begin_with: Hertz = Hertz(433_920_000) => words::BEGIN_WITH,
        /// In dBm. From here on something counts when its frequency is looked for.
        pub find_above: FindAbove = Number::near(-93) => Both("Find at least", "Mínimo ao procurar"),
        pub tell_by: TellBy = TellBy::All => words::TELL_BY,
        pub repeat_each: Each = Each::Normal => words::EACH_FOR,
        pub module: Module = Module::Automatic => words::MODULE,
        pub module_pin: ModulePin = ModulePin::Four => words::MODULE_PIN,
        pub gps: Gps = Gps::Off => words::GPS,
        pub gps_pins: GpsPins = GpsPins::Thirteen => words::GPS_PINS,
        pub counter_step: CounterStep = CounterStep::One => words::COUNTER_STEP,
        /// Whose remote was made last.
        pub new_maker: Brand = Brand::FIRST => Both("Last maker", "Última marca"),
        pub name_by_kind: bool = false => words::TYPE_IN_NAME,
        pub data_pin: bool = false => words::DATA_ON_17,
        /// To send outside of what the region allows, in the usual bands.
        pub beyond: bool = false => @person words::BEYOND,
        /// To send wherever the radio can be tuned.
        pub wider: bool = false => @person words::WIDER,
    }
}

impl Options {
    /// Those of [`Options::ignored`] that are groups of remotes, which come first.
    const IGNORED: [Group; 5] = [Group::Cars, Group::Alarms, Group::Sensors, Group::Princeton, Group::NiceFlorS];
    pub(crate) const GROUPS: usize = 7;

    /// How far the person let the device send.
    pub fn limits(&self) -> Limits {
        match (self.beyond, self.wider) {
            (_, true) => Limits::Wider,
            (true, false) => Limits::Beyond,
            (false, false) => Limits::Region,
        }
    }

    pub(crate) const fn copies(&self) -> Copies {
        Copies { on_speaker: self.sound, on_pin: self.data_pin }
    }

    /// Where and how fast the GPS speaks. None while it is off.
    pub(crate) fn serial(&self) -> Option<Serial> {
        let speed = match self.gps {
            Gps::Off => return None,
            Gps::Automatic => None,
            speed => speed.key().parse().ok(),
        };
        Some(Serial { pins: self.gps_pins.pins(), speed })
    }

    /// Each group that can be left out of the list, and whether it is.
    pub(crate) const fn ignored(&mut self) -> [&mut bool; Self::GROUPS] {
        [
            &mut self.ignore_cars,
            &mut self.ignore_alarms,
            &mut self.ignore_sensors,
            &mut self.ignore_princeton,
            &mut self.ignore_nice_flor_s,
            &mut self.ignore_weather,
            &mut self.ignore_tires,
        ]
    }

    /// The same, only to look at.
    pub(crate) const fn is_ignored(&self) -> [bool; Self::GROUPS] {
        [
            self.ignore_cars,
            self.ignore_alarms,
            self.ignore_sensors,
            self.ignore_princeton,
            self.ignore_nice_flor_s,
            self.ignore_weather,
            self.ignore_tires,
        ]
    }

    /// The frequency that a new listening begins with. None is the one of the last listening.
    pub(crate) fn first(&self) -> Option<Hertz> {
        (!self.begin_with_last).then_some(self.begin_with)
    }

    pub(crate) fn selection(&self) -> Selection {
        let groups = Self::IGNORED.into_iter().zip(self.is_ignored());
        groups.fold(Hidden::default(), |hidden, (group, is_ignored)| hidden.set(group, is_ignored)).selection()
    }

    /// Puts back what the page of listening has, and nothing of the page of the radio.
    pub(crate) fn listen_as_new(&mut self) {
        let new = Self::default();
        self.frequency = new.frequency;
        self.modulation = new.modulation;
        self.hop = new.hop;
        self.unknown = new.unknown;
        self.ignored().into_iter().for_each(|is_ignored| *is_ignored = false);
        self.repeats = new.repeats;
        self.when_full = new.when_full;
        self.save_all = new.save_all;
        self.sound = new.sound;
    }
}

/// A frequency that the radio can be tuned to.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Hertz(u32);

impl Hertz {
    pub fn new(hertz: u32) -> Option<Self> {
        is_frequency(hertz).then_some(Self(hertz))
    }

    pub const fn get(self) -> u32 {
        self.0
    }
}

impl Value for Hertz {
    const KIND: Kind = Kind::Number { least: 281_000_000, most: 962_000_000, step: 1_000 };

    fn say(&self, give: &mut dyn FnMut(&str)) {
        give(Text::<12>::from_format(format_args!("{}", self.0)).as_str());
    }

    fn read(text: &str) -> Option<Self> {
        text.parse().ok().filter(|hertz: &u32| hertz.is_multiple_of(1_000)).and_then(Self::new)
    }
}

/// How loud something has to be. The first choice takes whatever there is, and `LEFT_OUT` of the quietest ones are not
/// there.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Loud<const LEFT_OUT: usize>(u8);

const LOUD: [(&str, &str); 11] = [
    ("-90", "-90 dBm"),
    ("-85", "-85 dBm"),
    ("-80", "-80 dBm"),
    ("-75", "-75 dBm"),
    ("-70", "-70 dBm"),
    ("-65", "-65 dBm"),
    ("-60", "-60 dBm"),
    ("-55", "-55 dBm"),
    ("-50", "-50 dBm"),
    ("-45", "-45 dBm"),
    ("-40", "-40 dBm"),
];

impl<const LEFT_OUT: usize> Loud<LEFT_OUT> {
    pub const OFF: Self = Self(0);

    const EACH: [Self; LOUD.len() + 1] = {
        let mut each = [Self(0); LOUD.len() + 1];
        let mut at = 1;
        while at < each.len() {
            each[at] = Self(at as u8);
            at += 1;
        }
        each
    };

    /// Its place in [`LOUD`].
    fn place(self) -> Option<usize> {
        usize::from(self.0).checked_sub(1).map(|at| at + LEFT_OUT)
    }

    pub fn strength(self) -> Option<Strength> {
        self.place().map(|at| Strength(50 * at as i16 - 900))
    }
}

impl<const LEFT_OUT: usize> Choice for Loud<LEFT_OUT> {
    const ALL: &'static [Self] = Self::EACH.split_at(LOUD.len() + 1 - LEFT_OUT).0;

    fn key(self) -> &'static str {
        self.place().and_then(|at| LOUD.get(at)).map_or("off", |(key, _)| key)
    }

    fn words(self) -> Both {
        let nothing = if LEFT_OUT == 0 { words::OFF } else { words::ALL_OF_IT };
        self.place().and_then(|at| LOUD.get(at)).map_or(nothing, |(_, words)| Both(words, words))
    }
}

/// A choice from its keys and words, in the order in which the person goes through them.
macro_rules! choice {
    ($(#[$note:meta])* $name:ident { $($each:ident = $key:literal => $words:expr),* $(,)? }) => {
        $(#[$note])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
        pub enum $name { $($each),* }

        impl $name {
            /// Its key, also where a table is made.
            pub(crate) const fn name(self) -> &'static str {
                match self { $(Self::$each => $key),* }
            }
        }

        impl Choice for $name {
            const ALL: &'static [Self] = &[$(Self::$each),*];

            fn key(self) -> &'static str {
                self.name()
            }

            fn words(self) -> Both {
                match self { $(Self::$each => $words),* }
            }
        }
    };
    // Those that are the same in both languages, and as a key.
    ($(#[$note:meta])* $name:ident { $($each:ident = $key:literal),* $(,)? }) => {
        choice! { $(#[$note])* $name { $($each = $key => Both($key, $key)),* } }
    };
}

choice! {
    /// It is kept by its name and not by its place, so that one more never changes what was chosen.
    Modulation {
        Am650 = "AM650", Am270 = "AM270", Fm238 = "FM238", Fm476 = "FM476", Fm95 = "FM95", Fm15k = "FM15k",
        Pagers = "Pagers",
    }
}

impl Modulation {
    pub fn preset(self) -> Preset {
        let settings = Settings::<0, 0>::new();
        settings.presets().find(|(name, _)| *name == self.key()).map_or(Preset::Am650, |(_, preset)| preset)
    }

    /// None for one that was made for a file.
    pub fn of(preset: &Preset) -> Option<Self> {
        Self::ALL.iter().copied().find(|modulation| modulation.preset() == *preset)
    }
}

/// A modulation to listen with.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Chosen {
    Ours(Modulation),
    /// One that the person has in `setting_user`, by its name there.
    Own(Name),
}

impl Chosen {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Ours(modulation) => modulation.key(),
            Self::Own(name) => name.as_str(),
        }
    }
}

impl Value for Chosen {
    const KIND: Kind = Kind::Text { least: 1, most: Name::LONGEST };

    fn say(&self, give: &mut dyn FnMut(&str)) {
        give(self.as_str());
    }

    fn read(text: &str) -> Option<Self> {
        let own = || Name::new(text).filter(|_| !text.is_empty() && !text.contains(char::is_control));
        Modulation::read(text).map(Self::Ours).or_else(|| own().map(Self::Own))
    }
}

choice! {
    Repeats { OneRow = "one_row" => words::ONE_ROW, EachOne = "each_one" => words::EACH_ONE }
}

choice! {
    WhenFull { Stop = "stop" => words::STOP_THERE, RemoveOld = "remove_old" => words::REMOVE_OLD }
}

choice! {
    Module {
        Automatic = "automatic" => words::AUTOMATIC,
        Inside = "inside" => words::INSIDE,
        Outside = "outside" => words::OUTSIDE,
    }
}

choice! {
    /// What selects the radio outside.
    ModulePin { Four = "4", Seven = "7" }
}

choice! {
    /// How fast the receiver speaks.
    Gps {
        Off = "off" => words::OFF,
        Automatic = "automatic" => words::AUTOMATIC,
        B9600 = "9600" => Both("9600", "9600"),
        B19200 = "19200" => Both("19200", "19200"),
        B38400 = "38400" => Both("38400", "38400"),
        B57600 = "57600" => Both("57600", "57600"),
        B115200 = "115200" => Both("115200", "115200"),
    }
}

choice! {
    GpsPins { Thirteen = "13, 14", Fifteen = "15, 16" }
}

impl GpsPins {
    const fn pins(self) -> SerialPins {
        match self {
            Self::Thirteen => SerialPins::Pins13And14,
            Self::Fifteen => SerialPins::Pins15And16,
        }
    }
}

pub type FindAbove = Number<-97, -60>;

choice! {
    /// How a frequency that was found is told.
    TellBy {
        All = "all" => Both("Buzz, sound", "Tudo"),
        Buzz = "buzz" => Both("Buzz", "Vibração"),
        Light = "light" => Both("Light only", "Só luz"),
    }
}

impl TellBy {
    pub(crate) const fn signal(self) -> Signal {
        match self {
            Self::All => Signal::Done,
            Self::Buzz => Signal::DoneQuietly,
            Self::Light => Signal::DoneInLight,
        }
    }
}

choice! {
    /// How long the repeater sends each signal, in whole ones.
    Each {
        Short = "short" => Both("Short", "Curto"),
        Normal = "normal" => Both("Normal", "Normal"),
        Long = "long" => Both("Long", "Longo"),
    }
}

impl Each {
    /// About 300 ms, 900 ms and 1.8 s of a signal of 100 ms (Assumed, from what upstream means to do).
    pub(crate) const fn times(self) -> u32 {
        match self {
            Self::Short => 3,
            Self::Normal => 9,
            Self::Long => 18,
        }
    }
}

choice! {
    /// How far a rolling counter goes with each press.
    CounterStep {
        One = "+1" => Both("+1", "+1"),
        Two = "+2" => Both("+2", "+2"),
        Three = "+3" => Both("+3", "+3"),
        Four = "+4" => Both("+4", "+4"),
        Five = "+5" => Both("+5", "+5"),
        Ten = "+10" => Both("+10", "+10"),
        Fifty = "+50" => Both("+50", "+50"),
        ToTheTop = "to_the_top" => words::TO_THE_TOP,
        AtTheEnds = "at_the_ends" => words::AT_THE_ENDS,
        Still = "still" => words::STILL,
        LessOne = "-1" => Both("-1", "-1"),
        LessTwo = "-2" => Both("-2", "-2"),
        LessThree = "-3" => Both("-3", "-3"),
        LessFour = "-4" => Both("-4", "-4"),
        LessFive = "-5" => Both("-5", "-5"),
        LessTen = "-10" => Both("-10", "-10"),
        LessFifty = "-50" => Both("-50", "-50"),
    }
}

impl CounterStep {
    pub fn step(self) -> Step {
        match self {
            Self::ToTheTop => Step::By(0xFFFF),
            Self::AtTheEnds => Step::AroundZero,
            Self::Still => Step::By(0),
            _ => Step::By(self.key().parse().unwrap_or(1)),
        }
    }
}
