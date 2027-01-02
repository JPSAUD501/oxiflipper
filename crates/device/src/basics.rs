// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_console::{
    Arguments, Around, Command, Commands, Effect, Ends, Heard, Hears, List, Next, Operation, Page, Wrong,
};

use crate::{
    Card, Device, End, Failure, LogLevel, Path, Power, PowerDebug, Rail,
    facts::{self, Form, LONGEST_NAME, LONGEST_VALUE, Paper, Row, Source},
};

/// How often it looks for news that nobody can wake it for.
pub(crate) const LOOK_EVERY: u64 = 20;
/// What upstream leaves for a person to read that it is safe to pull the cable out.
const OFF_AFTER: u64 = 666;

const INFO: &str = "<device|power|power_debug>";
pub(crate) const ON_OFF: &str = "<1|0>";

const LIST: List = List::These(&[
    Command::new("!", "", "The same as device_info"),
    Command::new("device_info", "", "Shows what the device is"),
    Command::new("info", INFO, "Shows what the device is, or its battery").words(&["device", "power", "power_debug"]),
    Command::new("log", "[level]", "Shows what the firmware says, until Ctrl+C")
        .words(&["debug", "default", "error", "info", "none", "trace", "warn"]),
    Command::new("power", "<cmd>", "Turns the device off, or starts it again").words(&[
        "5v",
        "off",
        "reboot",
        "reboot2dfu",
    ]),
]);

const LOG_USAGE: Wrong = Wrong::Say(
    "<log> — start logging using the current level from the system settings\r\n\
    <log error> — only critical errors and other important messages\r\n\
    <log warn> — non-critical errors and warnings including <log error>\r\n\
    <log info> — non-critical information including <log warn>\r\n\
    <log default> — the default system log level (equivalent to <log info>)\r\n\
    <log debug> — debug information including <log info> (may impact system performance)\r\n\
    <log trace> — system traces including <log debug> (may impact system performance)\r\n",
);
const POWER_USAGE: &str = "Usage:\r\n\
    power <cmd> <args>\r\n\
    Cmd list:\r\n\
    \toff\t - shutdown power\r\n\
    \treboot\t - reboot\r\n\
    \treboot2dfu\t - reboot to dfu bootloader\r\n\
    \t5v <0 or 1>\t - enable or disable 5v ext\r\n";
const RAIL_USAGE: &str = "\t3v3 <0 or 1>\t - enable or disable 3v3 ext\r\n";
/// It is only said when nothing happened.
pub(crate) const CANNOT: &str = "This firmware cannot do that yet.\r\n";
pub(crate) const SWITCH: [(&str, bool); 2] = [("0", false), ("1", true)];
pub(crate) const LOG_LEVELS: [(&str, LogLevel); 7] = [
    ("default", LogLevel::Default),
    ("none", LogLevel::None),
    ("error", LogLevel::Error),
    ("warn", LogLevel::Warn),
    ("info", LogLevel::Info),
    ("debug", LogLevel::Debug),
    ("trace", LogLevel::Trace),
];

/// What has to work without a card, so that somebody at a computer can find out what the device is and mend it: what it is,
/// its battery and its log, to turn it off or start it again, and to format its card.
pub struct BasicCommands<D, C> {
    device: D,
    card: C,
}

/// One of them, and how far it is.
#[allow(clippy::large_enum_variant, reason = "there is only one, and no heap for it")]
pub enum Run<F> {
    Facts { form: Form, at: usize },
    Power { read: Option<Power>, at: usize },
    PowerDebug { read: Option<PowerDebug>, at: usize },
    PowerUsage,
    Log { level: Option<LogLevel>, is_on: bool },
    Rail(Rail, bool),
    End { end: End, at: Option<u64> },
    Format(Formatting<F>),
}

#[allow(clippy::large_enum_variant, reason = "there is only one, and no heap for it")]
pub enum Formatting<F> {
    Asks,
    Waits,
    Begins,
    GoesOn(F),
}

impl<D: Device, C: Card> BasicCommands<D, C> {
    pub const fn new(device: D, card: C) -> Self {
        Self { device, card }
    }

    fn log(&mut self, level: Option<LogLevel>, is_on: &mut bool, now: u64, page: &mut Page<'_>) -> Next {
        if !*is_on {
            *is_on = true;
            let level = level.unwrap_or_else(|| self.device.facts().settings.log);
            self.device.follow_log(Some(level));
            page.text("Current log level: ").text(level_name(level));
            page.text("\r\nUse <log ?> to list available log levels\r\nPress CTRL+C to stop...\r\n");
        }
        let count = self.device.read_log(page.spare());
        page.keep(count);
        if count > 0 { Next::More } else { Next::At(now + LOOK_EVERY) }
    }

    fn start_power(&self, arguments: &mut Arguments<'_>) -> Result<Run<C::Format>, Wrong> {
        let end = |end| Run::End { end, at: None };
        let is_debug = self.device.facts().settings.is_debug;
        let (rail, name) = match arguments.word() {
            Some("off") => return Ok(end(End::Off)),
            Some("reboot") => return Ok(end(End::Restart)),
            Some("reboot2dfu") => return Ok(end(End::Dfu)),
            Some("5v") => (Rail::FiveVolts, "power 5v"),
            Some("3v3") if is_debug => (Rail::ThreeVolts, "power 3v3"),
            _ => return Ok(Run::PowerUsage),
        };
        Ok(Run::Rail(rail, arguments.exactly(&SWITCH).ok_or(Wrong::Argument(name, ON_OFF))?))
    }

    async fn format(
        &mut self,
        formatting: &mut Formatting<C::Format>,
        heard: &mut Heard,
        page: &mut Page<'_>,
    ) -> Result<Next, Failure> {
        match formatting {
            Formatting::Asks => {
                page.text("Formatting SD card, All data will be lost! Are you sure (y/n)?\r\n");
                *formatting = Formatting::Waits;
                Ok(Next::Listen)
            }
            Formatting::Waits => Ok(match heard.byte() {
                Some(b'y' | b'Y') => {
                    page.text("Formatting, please wait...\r\n");
                    *formatting = Formatting::Begins;
                    Next::More
                }
                Some(_) => {
                    page.text("Cancelled.\r\n");
                    Next::Done
                }
                None => Next::Listen,
            }),
            Formatting::Begins => {
                *formatting = Formatting::GoesOn(self.card.start_format().await?);
                Ok(Next::More)
            }
            // Of how much is done nothing is said, because programs take the next line for the end.
            Formatting::GoesOn(format) => {
                if !self.card.go_on_formatting(format).await? {
                    return Ok(Next::More);
                }
                page.text("SD card was successfully formatted.\r\n");
                Ok(Next::Done)
            }
        }
    }
}

/// `storage format /ext`. What else can be typed there, and is wrong, is said by the one who has `storage`.
fn is_format(mut arguments: Arguments<'_>) -> bool {
    let mut path = Path::EMPTY;
    arguments.word() == Some("format")
        && arguments.quoted().is_some_and(|text| path.set(text).is_ok())
        && path.shown() == ["/ext", ""]
}

pub(crate) fn level_name(level: LogLevel) -> &'static str {
    LOG_LEVELS.iter().find(|(_, one)| *one == level).map_or("unknown", |(name, _)| name)
}

/// Writes as many facts as there is room for. Its paper is off the stack while another command waits for the card.
#[inline(never)]
fn say_facts<S: Source>(
    page: &mut Page<'_>,
    rows: &[Row<S>],
    at: &mut usize,
    source: &S::Read<'_>,
    form: Form,
) -> Next {
    let mut paper = Paper::new();
    while page.room() > LONGEST_NAME + LONGEST_VALUE + 8 {
        let Some(fact) = paper.write(rows, *at, source, form) else { return Next::Done };
        page.padded(fact.name, 30).text(": ").text(fact.value).text("\r\n");
        let Some(next) = fact.next else { return Next::Done };
        *at = next;
    }
    Next::More
}

impl<D: Device, C: Card> Commands for BasicCommands<D, C> {
    type Run = Run<C::Format>;

    const LIST: &'static List = &LIST;

    fn takes(command: &Command, arguments: Arguments<'_>) -> bool {
        LIST.has(command) || command.name == "storage" && is_format(arguments)
    }

    async fn start(&mut self, command: &Command, arguments: &mut Arguments<'_>) -> Result<Self::Run, Wrong> {
        Ok(match command.name {
            "!" | "device_info" => Run::Facts { form: Form::Old, at: 0 },
            "info" => match arguments.rest() {
                "device" => Run::Facts { form: Form::Dots, at: 0 },
                "power" => Run::Power { read: None, at: 0 },
                "power_debug" => Run::PowerDebug { read: None, at: 0 },
                _ => return Err(Wrong::Argument("info", INFO)),
            },
            "log" if arguments.is_empty() => Run::Log { level: None, is_on: false },
            "log" => Run::Log { level: Some(arguments.exactly(&LOG_LEVELS).ok_or(LOG_USAGE)?), is_on: false },
            "power" => self.start_power(arguments)?,
            _ => Run::Format(Formatting::Asks),
        })
    }

    fn effect(run: &Self::Run) -> Effect {
        match run {
            Run::Facts { .. } | Run::Power { .. } | Run::PowerDebug { .. } | Run::PowerUsage => Effect::Open,
            Run::Log { .. } => Effect::Reads,
            Run::End { .. } => Effect::Changes,
            Run::Rail(..) => Effect::Sends,
            Run::Format(_) => Effect::Critical,
        }
    }

    fn needs_yes(run: &Self::Run) -> Option<Operation> {
        matches!(run, Run::Format(_)).then_some(Operation::CardFormat)
    }

    fn hears(run: &Self::Run) -> Hears {
        match run {
            Run::Format(Formatting::Asks | Formatting::Waits) => Hears::All,
            Run::Log { .. } => Hears::OnlyStop,
            _ => Hears::Stop,
        }
    }

    fn ends(run: &Self::Run) -> Ends {
        match run {
            // Before the yes there is nothing to break.
            Run::Format(Formatting::Asks | Formatting::Waits) => Ends::WithPort,
            _ => Ends::of(Self::effect(run), Self::hears(run)),
        }
    }

    async fn next(&mut self, run: &mut Self::Run, around: Around<'_, '_>) -> Next {
        let Around { now, heard, page } = around;
        match run {
            Run::Facts { form, at } => return say_facts(page, facts::DEVICE, at, &self.device.facts(), *form),
            Run::Power { read, at } => {
                let power = match read {
                    Some(power) => power,
                    None => read.insert(self.device.power().await),
                };
                return say_facts(page, facts::POWER, at, power, Form::Dots);
            }
            Run::PowerDebug { read, at } => {
                let power = match read {
                    Some(power) => power,
                    None => read.insert(self.device.power_debug().await),
                };
                return say_facts(page, facts::POWER_DEBUG, at, power, Form::Dots);
            }
            Run::PowerUsage => {
                page.text(POWER_USAGE);
                if self.device.facts().settings.is_debug {
                    page.text(RAIL_USAGE);
                }
            }
            Run::Log { level, is_on } => return self.log(*level, is_on, now, page),
            Run::Rail(rail, is_on) => self.device.set_rail(*rail, *is_on).await,
            Run::End { end, at } => match *at {
                None if *end == End::Off => {
                    page.text("It's now safe to disconnect USB from your flipper\r\n");
                    *at = Some(now + OFF_AFTER);
                    return Next::At(now + OFF_AFTER);
                }
                Some(at) if now < at => return Next::At(at),
                _ if self.device.end(*end) => {}
                _ => _ = page.text(CANNOT),
            },
            Run::Format(formatting) => {
                let result = self.format(formatting, heard, page).await;
                if let Formatting::GoesOn(_) = formatting {
                    self.card.changed();
                }
                return result.unwrap_or_else(|failure| {
                    page.text("Storage error: ").text(failure.text()).text("\r\n");
                    Next::Done
                });
            }
        }
        Next::Done
    }

    async fn stop(&mut self, run: &mut Self::Run) {
        match run {
            Run::Log { is_on: true, .. } => self.device.follow_log(None),
            Run::Format(Formatting::GoesOn(_)) => self.card.changed(),
            _ => {}
        }
    }
}
