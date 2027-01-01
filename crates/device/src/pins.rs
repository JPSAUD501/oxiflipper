// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_console::{Arguments, Around, Command, Commands, Effect, Hears, List, Next, Page, Row, Wrong, commands};
use oxiflipper_protocol::{
    gpio::{self, GpioInputPull, GpioOtgMode, GpioPin, GpioPinMode},
    pb::{CommandStatus, HeardMainContent, SaidMainContent},
};

/// The pins that a person can put something on, for one who asks: the command line, or a program. A pin stays as they made
/// it until they let go of it, until the person presses Back, or until something else on the device takes it.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Pins {
    /// Whether the person looks for what is wrong with the device, which shows the pins that can damage it too.
    fn is_debug(&self) -> bool;

    fn pin(&self, number: usize) -> Option<Pin>;

    /// What this one made of it. Anything else is [`PinMode::Other`].
    fn mode(&self, number: usize) -> PinMode;

    /// An output starts low, and nothing pulls an input. [`PinMode::Other`] is never asked for.
    async fn set_mode(&mut self, number: usize, mode: PinMode) -> Result<(), NotSet>;

    /// Only of an input.
    async fn set_pull(&mut self, number: usize, pull: Pull) -> Result<(), NotSet>;

    /// Only of an input.
    async fn is_high(&mut self, number: usize) -> Result<bool, NotSet>;

    /// Only of an output.
    async fn set_high(&mut self, number: usize, is_high: bool) -> Result<(), NotSet>;

    /// The 5 V of pin 1, whoever turned them on.
    async fn has_power(&mut self) -> bool;

    /// They stay so when this one leaves.
    async fn set_power(&mut self, is_on: bool) -> Result<(), NotSet>;

    /// Every pin of this one is free again. The 5 V stay.
    fn let_go(&mut self);
}

/// The wires of the pins 15 and 16.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Bus {
    /// The addresses of the chips on the I2C bus of the pins, which have 7 bits, with a bit for each. `None` when data or
    /// clock never goes up, so that nobody can answer.
    async fn find_chips(&mut self) -> Option<u128>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pin {
    /// As ST calls it: `PA7`.
    pub name: &'static str,
    /// It is for something in the device, and what is done to it can damage that.
    pub is_risky: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinMode {
    Input,
    Output,
    /// Nobody asked for it, or something else in the device uses it.
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pull {
    None,
    Up,
    Down,
}

/// Why a pin, or the 5 V, is not what was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotSet {
    /// Something else on the device has it, or another program.
    InUse,
    /// The person pressed Back.
    Stopped,
    /// The device is locked.
    Locked,
    /// The 5 V did not come.
    NoPower,
}

impl NotSet {
    const fn text(self) -> &'static str {
        match self {
            Self::InUse => "something else on the device uses it",
            Self::Stopped => "somebody pressed Back on the device, so ask them before you go on",
            Self::Locked => "the device is locked",
            Self::NoPower => "there is no power",
        }
    }

    const fn status(self) -> CommandStatus {
        match self {
            Self::InUse => CommandStatus::ErrorBusy,
            Self::Stopped | Self::Locked | Self::NoPower => CommandStatus::Error,
        }
    }
}

type Answer = Result<SaidMainContent<'static>, CommandStatus>;

/// Carries out the old messages about pins, and gives the answer. `None` is for a message about anything else.
///
/// Each program has pins of its own, and whoever has its session lets go of them with [`Pins::let_go`] when it is gone.
/// This can be dropped where it waits, when nobody wants the answer any more.
pub async fn hear<P: Pins>(
    pins: &mut P,
    asked: &HeardMainContent<'_>,
) -> Option<(CommandStatus, SaidMainContent<'static>)> {
    let pin = match asked {
        HeardMainContent::GpioSetPinMode(asked) => asked.pin,
        HeardMainContent::GpioSetInputPull(asked) => asked.pin,
        HeardMainContent::GpioGetPinMode(asked) => asked.pin,
        HeardMainContent::GpioReadPin(asked) => asked.pin,
        HeardMainContent::GpioWritePin(asked) => asked.pin,
        HeardMainContent::GpioGetOtgMode => {
            let mode = if pins.has_power().await { GpioOtgMode::On } else { GpioOtgMode::Off };
            return say(Ok(SaidMainContent::GpioGetOtgModeResponse(gpio::GetOtgModeResponse { mode })));
        }
        HeardMainContent::GpioSetOtgMode(asked) => {
            return say(done(pins.set_power(asked.mode == GpioOtgMode::On).await));
        }
        _ => return None,
    };
    let mut every = (0..).map_while(|number| Some((number, pins.pin(number)?.name)));
    let Some((number, _)) = every.find(|(_, name)| *name == name_of(pin)) else {
        return say(Err(CommandStatus::ErrorInvalidParameters));
    };
    let mode = pins.mode(number);
    say(match asked {
        HeardMainContent::GpioSetPinMode(asked) => {
            let mode = if asked.mode == GpioPinMode::Output { PinMode::Output } else { PinMode::Input };
            done(pins.set_mode(number, mode).await)
        }
        HeardMainContent::GpioGetPinMode(_) => {
            let is = |mode| SaidMainContent::GpioGetPinModeResponse(gpio::GetPinModeResponse { mode });
            match mode {
                PinMode::Output => Ok(is(GpioPinMode::Output)),
                PinMode::Input => Ok(is(GpioPinMode::Input)),
                // Upstream says beside the error that it is an input.
                PinMode::Other => return Some((CommandStatus::ErrorGpioUnknownPinMode, is(GpioPinMode::Input))),
            }
        }
        HeardMainContent::GpioSetInputPull(asked) if mode == PinMode::Input => {
            let pull = match asked.pull_mode {
                GpioInputPull::No => Pull::None,
                GpioInputPull::Up => Pull::Up,
                GpioInputPull::Down => Pull::Down,
            };
            done(pins.set_pull(number, pull).await)
        }
        HeardMainContent::GpioReadPin(_) if mode == PinMode::Input => match pins.is_high(number).await {
            Ok(is_high) => Ok(SaidMainContent::GpioReadPinResponse(gpio::ReadPinResponse { value: is_high.into() })),
            Err(why) => Err(why.status()),
        },
        HeardMainContent::GpioWritePin(asked) if mode == PinMode::Output => {
            done(pins.set_high(number, asked.value != 0).await)
        }
        _ => Err(CommandStatus::ErrorGpioModeIncorrect),
    })
}

fn done(result: Result<(), NotSet>) -> Answer {
    result.map(|()| SaidMainContent::Empty).map_err(NotSet::status)
}

fn say(answer: Answer) -> Option<(CommandStatus, SaidMainContent<'static>)> {
    Some(match answer {
        Ok(content) => (CommandStatus::Ok, content),
        Err(status) => (status, SaidMainContent::Empty),
    })
}

const fn name_of(pin: GpioPin) -> &'static str {
    match pin {
        GpioPin::Pc0 => "PC0",
        GpioPin::Pc1 => "PC1",
        GpioPin::Pc3 => "PC3",
        GpioPin::Pb2 => "PB2",
        GpioPin::Pb3 => "PB3",
        GpioPin::Pa4 => "PA4",
        GpioPin::Pa6 => "PA6",
        GpioPin::Pa7 => "PA7",
    }
}

pub const LIST: List = commands![
    Row::new("gpio", "<cmd> <args>", "Reads the pins, or sets them").words(&["mode", "read", "set"]).alone(),
    Row::new("i2c", "", "Looks for chips on the pins 15 and 16").alone(),
];

const USAGE: Wrong = Wrong::Say(
    "Usage:\r\n\
    gpio <cmd> <args>\r\n\
    Cmd list:\r\n\
    \tmode <pin_name> <0|1>\t - Set gpio mode: 0 - input, 1 - output\r\n\
    \tset <pin_name> <0|1>\t - Set gpio value\r\n\
    \tread <pin_name>\t - Read gpio value\r\n",
);
const PIN_USAGE: &str = "<pin_name> <0|1>";
const BUS: &str = "Scanning external i2c on PC0(SCL)/PC1(SDA)\r\n\
    Clock: 100khz, 7bit address\r\n\
    \r\n  | 0 1 2 3 4 5 6 7 8 9 A B C D E F\r\n\
    --+--------------------------------\r\n";

/// `gpio` and `i2c`.
pub struct PinCommands<P, B> {
    pins: P,
    bus: B,
}

pub enum Run {
    Names,
    Read(usize),
    Change { number: usize, to: Change, is_sure: bool },
    Bus { is_on: bool },
}

#[derive(Clone, Copy)]
pub enum Change {
    Mode(PinMode),
    High(bool),
}

impl<P: Pins, B: Bus> PinCommands<P, B> {
    pub const fn new(pins: P, bus: B) -> Self {
        Self { pins, bus }
    }

    fn shown(&self) -> impl Iterator<Item = (usize, Pin)> + '_ {
        let is_debug = self.pins.is_debug();
        (0..)
            .map_while(|number| Some((number, self.pins.pin(number)?)))
            .filter(move |(_, pin)| is_debug || !pin.is_risky)
    }

    fn find(&self, name: &str) -> Option<usize> {
        self.shown().find(|(_, pin)| pin.name == name).map(|(number, _)| number)
    }

    fn name(&self, number: usize) -> &'static str {
        self.pins.pin(number).map_or("", |pin| pin.name)
    }

    async fn change(&mut self, number: usize, to: Change, page: &mut Page<'_>) {
        let done = match to {
            Change::Mode(mode) => self.pins.set_mode(number, mode).await,
            Change::High(is_high) => self.pins.set_high(number, is_high).await,
        };
        if let Err(why) = done {
            return self.say_not_set(number, why, page);
        }
        page.text("Pin ").text(self.name(number));
        match to {
            Change::Mode(PinMode::Output) => page.text(" is now an output (low)"),
            Change::Mode(_) => page.text(" is now an input"),
            Change::High(is_high) => page.text(" => ").number(is_high.into()),
        };
    }

    fn say_not_set(&self, number: usize, why: NotSet, page: &mut Page<'_>) {
        page.text("Err: pin ").text(self.name(number)).text(": ").text(why.text()).text(".");
    }
}

impl<P: Pins, B: Bus> Commands for PinCommands<P, B> {
    type Run = Run;

    const LIST: &'static List = &LIST;

    async fn start(&mut self, command: Command, arguments: &mut Arguments<'_>) -> Result<Run, Wrong> {
        if command.name() == "i2c" {
            return Ok(Run::Bus { is_on: false });
        }
        let is_mode = match arguments.word() {
            Some("read") => return Ok(self.find(arguments.rest()).map_or(Run::Names, Run::Read)),
            Some("mode") => true,
            Some("set") => false,
            _ => return Err(USAGE),
        };
        let wrong = Wrong::Argument(if is_mode { "gpio mode" } else { "gpio set" }, PIN_USAGE);
        let Some(number) = self.find(arguments.word().ok_or(wrong)?) else { return Ok(Run::Names) };
        let is_one = match (arguments.number(), is_mode) {
            (Some(value @ (0 | 1)), _) => value == 1,
            (_, true) => return Err(Wrong::Say("Value is invalid. Enter 1 for output or 0 for input")),
            (_, false) => return Err(Wrong::Say("Value is invalid. Enter 1 for high or 0 for low")),
        };
        let to = match (is_mode, is_one) {
            (true, true) => Change::Mode(PinMode::Output),
            (true, false) => Change::Mode(PinMode::Input),
            (false, is_high) => Change::High(is_high),
        };
        Ok(Run::Change { number, to, is_sure: self.pins.pin(number).is_some_and(|pin| !pin.is_risky) })
    }

    fn effect(run: &Run) -> Effect {
        match run {
            Run::Names => Effect::Open,
            Run::Read(_) => Effect::Reads,
            Run::Change { .. } | Run::Bus { .. } => Effect::Sends,
        }
    }

    fn hears(run: &Run) -> Hears {
        match run {
            Run::Change { is_sure: false, .. } => Hears::All,
            _ => Hears::Stop,
        }
    }

    async fn next(&mut self, run: &mut Run, around: Around<'_, '_>) -> Next {
        let Around { heard, page, .. } = around;
        match run {
            Run::Names => {
                page.text("Wrong pin name. Available pins: ");
                for (_, pin) in self.shown() {
                    page.text(pin.name).text(" ");
                }
            }
            Run::Read(number) if self.pins.mode(*number) != PinMode::Input => {
                page.text("Err: pin ").text(self.name(*number)).text(" is not set as an input.");
            }
            Run::Read(number) => match self.pins.is_high(*number).await {
                Ok(is_high) => _ = page.text("Pin ").text(self.name(*number)).text(" <= ").number(is_high.into()),
                Err(why) => self.say_not_set(*number, why, page),
            },
            Run::Change { number, to: Change::High(_), .. } if self.pins.mode(*number) != PinMode::Output => {
                page.text("Err: pin ").text(self.name(*number)).text(" is not set as an output.");
            }
            Run::Change { number, to, is_sure: true } => self.change(*number, *to, page).await,
            Run::Change { number, to, is_sure: false } => match heard.byte() {
                Some(b'y' | b'Y') => self.change(*number, *to, page).await,
                Some(_) => _ = page.text("Cancelled.\r\n"),
                None => {
                    page.text(match to {
                        Change::Mode(_) => "Changing this pin mode",
                        Change::High(_) => "Setting this pin",
                    });
                    page.text(" may damage hardware. Are you sure you want to continue? (y/n)?\r\n");
                    return Next::Listen;
                }
            },
            Run::Bus { is_on: is_on @ false } => {
                page.text(BUS);
                *is_on = true;
                return Next::More;
            }
            Run::Bus { is_on: true } => {
                let chips = self.bus.find_chips().await;
                for row in 0..8u8 {
                    page.digits(row.into(), 16, 1).text(" | ");
                    for column in 0..16 {
                        let is_there = chips.is_some_and(|chips| chips >> (row << 4 | column) & 1 != 0);
                        page.text(if is_there { "# " } else { "- " });
                    }
                    page.text("\r\n");
                }
                if chips.is_none() {
                    page.text("Data or clock never goes up. Look at the wires.\r\n");
                }
            }
        }
        Next::Done
    }

    async fn leave(&mut self) {
        self.pins.let_go();
    }
}
