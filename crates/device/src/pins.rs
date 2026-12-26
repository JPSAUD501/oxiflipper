// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_console::{Arguments, Around, Command, Commands, Effect, Hears, List, Next, Page, Wrong};

/// The pins that a person can put something on.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Pins {
    /// Whether the person looks for what is wrong with the device, which shows the pins that can damage it too.
    fn is_debug(&self) -> bool;

    fn pin(&self, number: usize) -> Option<Pin>;
    fn mode(&self, number: usize) -> PinMode;
    /// An output starts low. [`PinMode::Other`] is never asked for.
    fn set_mode(&mut self, number: usize, mode: PinMode);
    fn is_high(&self, number: usize) -> bool;
    fn set_high(&mut self, number: usize, is_high: bool);

    /// Asks on the I2C bus of the pins if there is a chip with this address, which has 7 bits.
    async fn answers(&mut self, address: u8) -> bool;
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
    /// Something else in the device uses it.
    Other,
}

const LIST: List = List::These(&[
    Command::new("gpio", "<cmd> <args>", "Reads the pins, or sets them").words(&["mode", "read", "set"]).alone(),
    Command::new("i2c", "", "Looks for chips on the pins 15 and 16").alone(),
]);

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
pub struct PinCommands<P> {
    pins: P,
}

pub enum Run {
    Names,
    Read(usize),
    Change { number: usize, to: Change, is_sure: bool },
    Bus { row: u8 },
}

#[derive(Clone, Copy)]
pub enum Change {
    Mode(PinMode),
    High(bool),
}

impl<P: Pins> PinCommands<P> {
    pub const fn new(pins: P) -> Self {
        Self { pins }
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

    fn change(&mut self, number: usize, to: Change, page: &mut Page<'_>) {
        page.text("Pin ").text(self.name(number));
        match to {
            Change::Mode(mode) => {
                self.pins.set_mode(number, mode);
                page.text(if mode == PinMode::Output { " is now an output (low)" } else { " is now an input" });
            }
            Change::High(is_high) => {
                self.pins.set_high(number, is_high);
                page.text(" => ").number(is_high.into());
            }
        }
    }
}

impl<P: Pins> Commands for PinCommands<P> {
    type Run = Run;

    const LIST: &'static List = &LIST;

    fn start(&mut self, command: &Command, arguments: &mut Arguments<'_>) -> Result<Run, Wrong> {
        if command.name == "i2c" {
            return Ok(Run::Bus { row: 0 });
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
            Run::Read(number) => {
                let is_high = self.pins.is_high(*number);
                page.text("Pin ").text(self.name(*number)).text(" <= ").number(is_high.into());
            }
            Run::Change { number, to: Change::High(_), .. } if self.pins.mode(*number) != PinMode::Output => {
                page.text("Err: pin ").text(self.name(*number)).text(" is not set as an output.");
            }
            Run::Change { number, to, is_sure: true } => self.change(*number, *to, page),
            Run::Change { number, to, is_sure: false } => match heard.byte() {
                Some(b'y' | b'Y') => self.change(*number, *to, page),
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
            Run::Bus { row } => {
                if *row == 0 {
                    page.text(BUS);
                }
                page.digits((*row).into(), 16, 1).text(" | ");
                for column in 0..16 {
                    page.text(if self.pins.answers(*row << 4 | column).await { "# " } else { "- " });
                }
                page.text("\r\n");
                *row += 1;
                if *row < 8 {
                    return Next::More;
                }
            }
        }
        Next::Done
    }
}
