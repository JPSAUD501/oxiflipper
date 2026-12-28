// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_console::{
    Arguments, Around, Command, Commands, Effect, Ends, Heard, Hears, List, Next, Operation, Page, Wrong,
};
use oxiflipper_protocol::gui::{InputKey, InputType};

use crate::{
    Device, End, HeapTrack, Light, LogLevel, Moment, Power, PowerDebug, Rail, Setting, Still, Task,
    facts::{self, Form, LONGEST_NAME, LONGEST_VALUE, Paper, Row, Source},
};

const CTRL_C: u8 = 0x03;
/// How often it looks for news that nobody can wake it for.
const LOOK_EVERY: u64 = 20;
/// What upstream leaves for a person to read that it is safe to pull the cable out.
const OFF_AFTER: u64 = 666;
const END_LINE: &str = "\x1b[0K\r\n";
/// The most that one line about a task takes.
const TASK: usize = 200;

const INFO: &str = "<device|power|power_debug>";
const ON_OFF: &str = "<1|0>";
const LED: &str = "<r|g|b|bl> <0-255>";
const TRACKS: &str = "<none|main|tree|all>";
const SLEEPS: &str = "<default|legacy>";
const LEVELS: &str = "<error|warn|info|default|debug|trace>";
const SLEEP: &str = "[<0-...>[<ms|s|m|h>]]";

const LIST: List = List::These(&[
    Command::new("!", "", "The same as device_info"),
    Command::new("clear", "", "Clears the terminal"),
    Command::new("date", "[YYYY-MM-DD hh:mm:ss weekday]", "Shows the date and the time, or sets them. Monday is 1"),
    Command::new("device_info", "", "Shows what the device is"),
    Command::new("echo", "", "Repeats what is typed, until Ctrl+C"),
    Command::new("factory_reset", "", "Forgets all that was set"),
    Command::new("free", "", "Shows how much memory is free"),
    Command::new("free_blocks", "", "Shows where memory is free"),
    Command::new("info", INFO, "Shows what the device is, or its battery").words(&["device", "power", "power_debug"]),
    Command::new("input", "<dump|keyboard|send>", "Presses the keys of the device, or shows them")
        .words(&["dump", "keyboard", "send"]),
    Command::new("led", LED, "Sets the light, or that of the display").words(&["b", "bl", "g", "r"]).alone(),
    Command::new("log", "[level]", "Shows what the firmware says, until Ctrl+C")
        .words(&["debug", "default", "error", "info", "none", "trace", "warn"]),
    Command::new("power", "<cmd>", "Turns the device off, or starts it again").words(&[
        "5v",
        "off",
        "reboot",
        "reboot2dfu",
    ]),
    Command::new("sleep", SLEEP, "Waits"),
    Command::new("src", "", "Shows where the source is"),
    Command::new("sysctl", "<cmd> <args>", "Changes how the system works")
        .words(&["debug", "heap_track", "log_level", "sleep_mode"])
        .alone(),
    Command::new("top", "[interval]", "Shows what runs, until Ctrl+C"),
    Command::new("uptime", "", "Shows how long the device is on").alone(),
    Command::new("vibro", ON_OFF, "Vibrates, or stops").words(&["0", "1"]).alone(),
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
const SYSCTL_USAGE: Wrong = Wrong::Say(
    "Usage:\r\n\
    sysctl <cmd> <args>\r\n\
    Cmd list:\r\n\
    \tdebug <0|1>\t - Enable or disable system debug\r\n\
    \theap_track <none|main|tree|all>\t - Set heap allocation tracking mode\r\n\
    \tsleep_mode <default|legacy>\t - Enable or disable deep sleep\r\n\
    \tlog_level <error|warn|info|default|debug|trace>\t - Set system log level\r\n",
);
const POWER_USAGE: &str = "Usage:\r\n\
    power <cmd> <args>\r\n\
    Cmd list:\r\n\
    \toff\t - shutdown power\r\n\
    \treboot\t - reboot\r\n\
    \treboot2dfu\t - reboot to dfu bootloader\r\n\
    \t5v <0 or 1>\t - enable or disable 5v ext\r\n";
const RAIL_USAGE: &str = "\t3v3 <0 or 1>\t - enable or disable 3v3 ext\r\n";
const INPUT_USAGE: Wrong = Wrong::Say(
    "Usage:\r\n\
    input <cmd> <args>\r\n\
    Cmd list:\r\n\
    \tdump\t\t\t - dump input events\r\n\
    \tkeyboard\t\t - use keyboard feedback to control flipper\r\n\
    \tsend <key> <type>\t - send input event\r\n",
);
const SEND_USAGE: Wrong = Wrong::Say(
    "Invalid arguments. Usage:\r\n\
    \tinput send <key> <type>\r\n\
    \t\t <key>\t - one of 'up', 'down', 'left', 'right', 'back', 'ok'\r\n\
    \t\t <type>\t - one of 'press', 'release', 'short', 'long'\r\n",
);
const KEYBOARD: &str = "Using console keyboard feedback for flipper input\r\n\
    \r\nUsage:\r\n\
    \tMove = Arrows\r\n\
    \tOk = Enter\r\n\
    \tBack = Backspace/Ctrl + Q\r\n\
    \tEnable hold for next key = Space (press twice to send space key)\r\n\
    \r\nPress CTRL+C to stop\r\n";

/// It is only said when nothing happened.
const CANNOT: &str = "This firmware cannot do that yet.\r\n";
const SWITCH: [(&str, bool); 2] = [("0", false), ("1", true)];
const LOG_LEVELS: [(&str, LogLevel); 7] = [
    ("default", LogLevel::Default),
    ("none", LogLevel::None),
    ("error", LogLevel::Error),
    ("warn", LogLevel::Warn),
    ("info", LogLevel::Info),
    ("debug", LogLevel::Debug),
    ("trace", LogLevel::Trace),
];

/// All that a computer asks of the device itself.
pub struct DeviceCommands<D> {
    device: D,
}

/// A command about the device, and how far it is.
#[allow(clippy::large_enum_variant, reason = "there is only one, and no heap for it")]
pub enum Run {
    Say(&'static str),
    Facts { form: Form, at: usize },
    Power { read: Option<Power>, at: usize },
    PowerDebug { read: Option<PowerDebug>, at: usize },
    PowerUsage,
    Uptime,
    Date(Option<Moment>),
    Log { level: Option<LogLevel>, is_on: bool },
    Set(Setting),
    Vibrate(bool),
    Light(Light, u8),
    Top { every: u32, task: Option<usize> },
    Free,
    FreeBlocks(usize),
    Echo,
    Sleep { length: u32, until: Option<u64> },
    Rail(Rail, bool),
    End { end: End, at: Option<u64> },
    Reset { is_asked: bool },
    Dump { is_on: bool },
    Keyboard(Option<Typed>),
    Press(InputKey, InputType),
}

/// What was typed before, when it changes what comes after it.
#[derive(Clone, Copy, Default)]
pub struct Typed {
    /// The next key is held.
    holds: bool,
    /// How much there is of `ESC [`, which starts an arrow.
    escape: u8,
}

impl<D: Device> DeviceCommands<D> {
    pub const fn new(device: D) -> Self {
        Self { device }
    }

    #[inline(never)]
    fn say_device(&self, form: Form, at: &mut usize, page: &mut Page<'_>) -> Next {
        say_facts(page, facts::DEVICE, at, &self.device.facts(), form)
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

    fn set(&mut self, setting: Setting, page: &mut Page<'_>) {
        self.device.set(setting);
        page.text(match setting {
            Setting::Debug(true) => "Debug enabled.",
            Setting::Debug(false) => "Debug disabled.",
            Setting::HeapTrack(HeapTrack::None) => "Heap tracking disabled",
            Setting::HeapTrack(HeapTrack::Main) => "Heap tracking enabled for application main thread",
            Setting::HeapTrack(HeapTrack::Tree) => "Heap tracking enabled for application main and child threads",
            Setting::HeapTrack(HeapTrack::All) => "Heap tracking enabled for all threads",
            Setting::LightSleep(false) => "Deep sleep enabled",
            Setting::LightSleep(true) => "Deep sleep disabled",
            Setting::Log(_) => "Set log level to ",
        });
        if let Setting::Log(level) = setting {
            page.text(level_name(level));
        }
    }

    fn top(&mut self, every: u32, task: &mut Option<usize>, now: u64, page: &mut Page<'_>) -> Next {
        let mut number = match *task {
            Some(number) => number,
            None => {
                let (count, interrupts) = self.device.look_at_tasks();
                if every > 0 {
                    page.text("\x1b[1;1H");
                }
                page.text("Threads: ").number(count as u64).text(", ISR Time: ");
                page.number((interrupts / 100).into()).text(".").digits((interrupts % 100).into(), 10, 2).text("%, ");
                uptime(page, self.device.uptime());
                let memory = self.device.memory();
                page.text(END_LINE).text("Heap: total ").number(memory.total.into());
                page.text(", free ").number(memory.free.into()).text(", minimum ").number(memory.least.into());
                page.text(", max block ").number(memory.largest.into()).text(END_LINE).text(END_LINE);
                page.text("AppID             Name                 State       Prio  Stack start  Stack  Stack Min");
                page.text("    Heap  %CPU").text(END_LINE);
                0
            }
        };
        while page.room() > TASK {
            let Some(one) = self.device.task(number) else {
                page.text("\x1b[0J");
                *task = None;
                return if every > 0 { Next::At(now + u64::from(every)) } else { Next::Done };
            };
            say_task(page, &one);
            number += 1;
        }
        *task = Some(number);
        Next::More
    }

    fn free(&self, page: &mut Page<'_>) {
        let memory = self.device.memory();
        for (what, bytes) in [
            ("Free heap size: ", memory.free),
            ("Total heap size: ", memory.total),
            ("Minimum heap size: ", memory.least),
            ("Maximum heap block: ", memory.largest),
            ("Pool free: ", memory.pool_free),
            ("Maximum pool block: ", memory.pool_largest),
        ] {
            page.text(what).number(bytes.into()).text("\r\n");
        }
    }

    fn free_blocks(&self, number: &mut usize, page: &mut Page<'_>) -> Next {
        while page.room() > 32 {
            let Some((start, length)) = self.device.free_block(*number) else { return Next::Done };
            page.text("A 0x").digits(start.into(), 16, 8).text(" S ").number(length.into()).text("\r\n");
            *number += 1;
        }
        Next::More
    }

    fn dump(&mut self, is_on: &mut bool, now: u64, page: &mut Page<'_>) -> Next {
        if !*is_on {
            *is_on = true;
            self.device.follow_keys(true);
            page.text("Press CTRL+C to stop\r\n");
        }
        while page.room() > 32
            && let Some((key, r#type)) = self.device.next_key()
        {
            page.text("key: ").text(key_name(key)).text(" type: ").text(type_name(r#type)).text("\r\n");
        }
        Next::At(now + LOOK_EVERY)
    }

    /// True once Ctrl+C was typed.
    fn type_for(&mut self, typed: &mut Typed, heard: &mut Heard) -> bool {
        while let Some(byte) = heard.byte() {
            let escape = core::mem::take(&mut typed.escape);
            // Each as a key that is held, and as what it is for a text.
            let (key, letter) = match (escape, byte) {
                (_, CTRL_C) => return true,
                (0, 0x1b) => {
                    typed.escape = 1;
                    continue;
                }
                (1, b'[') => {
                    typed.escape = 2;
                    continue;
                }
                (2, b'A') => (InputKey::Up, 0x11),
                (2, b'B') => (InputKey::Down, 0x12),
                (2, b'C') => (InputKey::Right, 0x13),
                (2, b'D') => (InputKey::Left, 0x14),
                (1.., _) => continue,
                (_, 0x08 | 0x7f) => (InputKey::Back, 0x08),
                (_, 0x11) => (InputKey::Back, 0x1b),
                (_, b'\r') => (InputKey::Ok, b'\r'),
                (_, b' ') if !typed.holds => {
                    typed.holds = true;
                    continue;
                }
                (_, letter) => {
                    self.device.letter(letter);
                    typed.holds = false;
                    continue;
                }
            };
            if typed.holds {
                self.press(key, InputType::Long);
            } else {
                self.device.letter(letter);
            }
            typed.holds = false;
        }
        false
    }

    /// A key that is only touched is pressed and let go too.
    fn press(&mut self, key: InputKey, r#type: InputType) {
        let is_whole = matches!(r#type, InputType::Short | InputType::Long);
        if is_whole {
            self.device.press(key, InputType::Press);
        }
        self.device.press(key, r#type);
        if is_whole {
            self.device.press(key, InputType::Release);
        }
    }

    fn start_power(&self, arguments: &mut Arguments<'_>) -> Result<Run, Wrong> {
        let end = |end| Run::End { end, at: None };
        let is_debug = self.device.facts().settings.is_debug;
        Ok(match arguments.word() {
            Some("off") => end(End::Off),
            Some("reboot") => end(End::Restart),
            Some("reboot2dfu") => end(End::Dfu),
            Some("5v") => {
                Run::Rail(Rail::FiveVolts, arguments.exactly(&SWITCH).ok_or(Wrong::Argument("power 5v", ON_OFF))?)
            }
            Some("3v3") if is_debug => {
                Run::Rail(Rail::ThreeVolts, arguments.exactly(&SWITCH).ok_or(Wrong::Argument("power 3v3", ON_OFF))?)
            }
            _ => Run::PowerUsage,
        })
    }
}

fn start_sysctl(arguments: &mut Arguments<'_>) -> Result<Run, Wrong> {
    const TRACKED: [(&str, HeapTrack); 4] =
        [("none", HeapTrack::None), ("main", HeapTrack::Main), ("tree", HeapTrack::Tree), ("all", HeapTrack::All)];
    const SLEEPS_LIGHTLY: [(&str, bool); 2] = [("default", false), ("legacy", true)];
    let setting = match arguments.word() {
        Some("debug") => arguments.exactly(&SWITCH).map(Setting::Debug).ok_or(("sysctl debug", ON_OFF)),
        Some("heap_track") => arguments.exactly(&TRACKED).map(Setting::HeapTrack).ok_or(("sysctl heap_track", TRACKS)),
        Some("sleep_mode") => {
            arguments.exactly(&SLEEPS_LIGHTLY).map(Setting::LightSleep).ok_or(("sysctl sleep_mode", SLEEPS))
        }
        Some("log_level") => arguments.exactly(&LOG_LEVELS).map(Setting::Log).ok_or(("sysctl log_level", LEVELS)),
        _ => return Err(SYSCTL_USAGE),
    };
    setting.map(Run::Set).map_err(|(name, usage)| Wrong::Argument(name, usage))
}

fn start_input(arguments: &mut Arguments<'_>) -> Result<Run, Wrong> {
    const KEYS: [(&str, InputKey); 6] = [
        ("up", InputKey::Up),
        ("down", InputKey::Down),
        ("left", InputKey::Left),
        ("right", InputKey::Right),
        ("ok", InputKey::Ok),
        ("back", InputKey::Back),
    ];
    const TYPES: [(&str, InputType); 4] = [
        ("press", InputType::Press),
        ("release", InputType::Release),
        ("short", InputType::Short),
        ("long", InputType::Long),
    ];
    Ok(match arguments.word() {
        Some("dump") => Run::Dump { is_on: false },
        Some("keyboard") => Run::Keyboard(None),
        Some("send") => {
            let key = arguments.one_of(&KEYS).ok_or(SEND_USAGE)?;
            Run::Press(key, arguments.exactly(&TYPES).ok_or(SEND_USAGE)?)
        }
        _ => return Err(INPUT_USAGE),
    })
}

/// `2026-12-25 18:30:00 5`.
fn read_date(arguments: &mut Arguments<'_>) -> Result<Moment, Wrong> {
    let mut parts = [0; 7];
    let mut rest = arguments.rest();
    for (number, part) in parts.iter_mut().enumerate() {
        let length = rest.bytes().take_while(u8::is_ascii_digit).count();
        let after = ["-", "-", " ", ":", ":", " ", ""][number];
        let ends = rest[length..].strip_prefix(after).filter(|_| length > 0);
        *part = rest[..length].parse().unwrap_or(u16::MAX);
        rest = ends.ok_or(Wrong::Say("Invalid datetime format, use `%Y-%m-%d %H:%M:%S %u`."))?.trim_start();
    }
    let [year, month, day, hour, minute, second, weekday] = parts;
    let small = |part: u16| u8::try_from(part).unwrap_or(u8::MAX);
    let moment = Moment {
        year,
        month: small(month),
        day: small(day),
        weekday: small(weekday),
        hour: small(hour),
        minute: small(minute),
        second: small(second),
    };
    if moment.is_valid() { Ok(moment) } else { Err(Wrong::Say("Invalid datetime data")) }
}

fn level_name(level: LogLevel) -> &'static str {
    LOG_LEVELS.iter().find(|(_, one)| *one == level).map_or("unknown", |(name, _)| name)
}

fn key_name(key: InputKey) -> &'static str {
    match key {
        InputKey::Up => "Up",
        InputKey::Down => "Down",
        InputKey::Right => "Right",
        InputKey::Left => "Left",
        InputKey::Ok => "OK",
        InputKey::Back => "Back",
    }
}

fn type_name(r#type: InputType) -> &'static str {
    match r#type {
        InputType::Press => "Press",
        InputType::Release => "Release",
        InputType::Short => "Short",
        InputType::Long => "Long",
        InputType::Repeat => "Repeat",
    }
}

fn uptime(page: &mut Page<'_>, milliseconds: u64) {
    let seconds = milliseconds / 1_000;
    page.text("Uptime: ").number(seconds / 3_600).text("h").number(seconds / 60 % 60);
    page.text("m").number(seconds % 60).text("s");
}

fn say_moment(page: &mut Page<'_>, now: &Moment) {
    page.digits(now.year.into(), 10, 4);
    for (mark, part) in [("-", now.month), ("-", now.day), (" ", now.hour), (":", now.minute), (":", now.second)] {
        page.text(mark).digits(part.into(), 10, 2);
    }
    page.text(" ").number(now.weekday.into());
}

fn say_task(page: &mut Page<'_>, task: &Task<'_>) {
    page.padded(task.owner, 17).text(" ").padded(task.name, 20).text(" ").padded(task.state, 10).text(" ");
    right(page, 5, |page| _ = page.number(task.priority.into()));
    page.text("   0x").digits(task.stack_start.into(), 16, 8);
    for (number, width) in [(task.stack, 6), (task.stack_left, 10), (task.heap, 7)] {
        page.text(" ");
        right(page, width, |page| _ = page.number(number.into()));
    }
    page.text(" ");
    right(page, 5, |page| _ = page.number((task.time / 10).into()).text(".").number((task.time % 10).into()));
    page.text(END_LINE);
}

/// Writes a number with spaces before it.
fn right(page: &mut Page<'_>, width: usize, write: impl FnOnce(&mut Page<'_>)) {
    let mut bytes = [0; 16];
    let mut number = Page::new(&mut bytes);
    write(&mut number);
    page.spaces(width.saturating_sub(number.len())).raw(number.written());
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

impl<D: Device> Commands for DeviceCommands<D> {
    type Run = Run;

    const LIST: &'static List = &LIST;

    async fn start(&mut self, command: &Command, arguments: &mut Arguments<'_>) -> Result<Run, Wrong> {
        Ok(match command.name {
            "!" | "device_info" => Run::Facts { form: Form::Old, at: 0 },
            "info" => match arguments.rest() {
                "device" => Run::Facts { form: Form::Dots, at: 0 },
                "power" => Run::Power { read: None, at: 0 },
                "power_debug" => Run::PowerDebug { read: None, at: 0 },
                _ => return Err(Wrong::Argument("info", INFO)),
            },
            "uptime" => Run::Uptime,
            "date" if arguments.is_empty() => Run::Date(None),
            "date" => Run::Date(Some(read_date(arguments)?)),
            "src" => Run::Say(env!("CARGO_PKG_REPOSITORY")),
            "clear" => Run::Say("\x1b[2J\x1b[H"),
            "log" if arguments.is_empty() => Run::Log { level: None, is_on: false },
            "log" => Run::Log { level: Some(arguments.exactly(&LOG_LEVELS).ok_or(LOG_USAGE)?), is_on: false },
            "sysctl" => start_sysctl(arguments)?,
            "vibro" => Run::Vibrate(arguments.exactly(&SWITCH).ok_or(Wrong::Argument("vibro", ON_OFF))?),
            "led" => {
                const LIGHTS: [(&str, Light); 4] =
                    [("r", Light::Red), ("g", Light::Green), ("b", Light::Blue), ("bl", Light::Display)];
                let wrong = Wrong::Argument("led", LED);
                let light = arguments.one_of(&LIGHTS).ok_or(wrong)?;
                let mut after = *arguments;
                let level = after.any_number().and_then(|level| u8::try_from(level).ok()).ok_or(wrong)?;
                Run::Light(light, level)
            }
            "top" => Run::Top { every: arguments.duration(1).unwrap_or(1_000), task: None },
            "free" => Run::Free,
            "free_blocks" => Run::FreeBlocks(0),
            "echo" => Run::Echo,
            "sleep" => {
                let length = arguments.duration(1_000).ok_or(Wrong::Argument("sleep", SLEEP))?;
                Run::Sleep { length, until: None }
            }
            "power" => self.start_power(arguments)?,
            "factory_reset" => Run::Reset { is_asked: false },
            _ => start_input(arguments)?,
        })
    }

    fn effect(run: &Run) -> Effect {
        match run {
            Run::Log { .. } | Run::Dump { .. } => Effect::Reads,
            Run::Date(Some(_)) | Run::Set(_) | Run::Vibrate(_) | Run::Light(..) | Run::End { .. } => Effect::Changes,
            Run::Rail(..) | Run::Keyboard(_) | Run::Press(..) => Effect::Sends,
            Run::Reset { .. } => Effect::Critical,
            _ => Effect::Open,
        }
    }

    fn needs_yes(run: &Run) -> Option<Operation> {
        matches!(run, Run::Reset { .. }).then_some(Operation::DeviceReset)
    }

    fn hears(run: &Run) -> Hears {
        match run {
            Run::Echo | Run::Keyboard(_) | Run::Reset { .. } => Hears::All,
            Run::Log { .. } | Run::Dump { .. } | Run::Top { .. } | Run::Sleep { .. } => Hears::OnlyStop,
            _ => Hears::Stop,
        }
    }

    fn ends(run: &Run) -> Ends {
        match run {
            // It is over with the yes.
            Run::Reset { .. } => Ends::WithPort,
            _ => Ends::of(Self::effect(run), Self::hears(run)),
        }
    }

    async fn next(&mut self, run: &mut Run, around: Around<'_, '_>) -> Next {
        let Around { now, heard, page } = around;
        match run {
            Run::Say(text) => {
                page.text(text);
            }
            Run::Facts { form, at } => return self.say_device(*form, at, page),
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
            Run::Uptime => uptime(page, self.device.uptime()),
            Run::Date(new) => {
                if let Some(new) = new {
                    self.device.set_clock(*new);
                    page.text("New datetime is: ");
                }
                say_moment(page, &self.device.clock());
            }
            Run::Log { level, is_on } => return self.log(*level, is_on, now, page),
            Run::Set(setting) => self.set(*setting, page),
            Run::Vibrate(is_on) => match self.device.vibrate(*is_on).await {
                Ok(()) => {}
                Err(Still::Silent) => {
                    page.text("Flipper is in stealth mode. Unmute the device to control vibration.");
                }
                Err(Still::TurnedOff) => {
                    page.text("Vibro is disabled in settings. Enable it to control vibration.");
                }
            },
            Run::Light(light, level) => self.device.light(*light, *level),
            Run::Top { every, task } => return self.top(*every, task, now, page),
            Run::Free => self.free(page),
            Run::FreeBlocks(number) => return self.free_blocks(number, page),
            Run::Echo => {
                let count = heard.take(page.spare());
                if page.spare()[..count].contains(&CTRL_C) {
                    return Next::Done;
                }
                page.keep(count);
                return Next::Listen;
            }
            Run::Sleep { length, until } => {
                let until = *until.get_or_insert(now + u64::from(*length));
                if now < until {
                    return Next::At(until);
                }
            }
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
            Run::Reset { is_asked: false } => {
                page.text("All data will be lost! Are you sure (y/n)?\r\n");
                *run = Run::Reset { is_asked: true };
                return Next::Listen;
            }
            Run::Reset { is_asked: true } => match heard.byte() {
                Some(b'y' | b'Y') => {
                    let is_done = self.device.end(End::FactoryReset);
                    page.text(if is_done { "Data will be wiped after reboot.\r\n" } else { CANNOT });
                }
                Some(_) => {
                    page.text("Safe choice.\r\n");
                }
                None => return Next::Listen,
            },
            Run::Dump { is_on } => return self.dump(is_on, now, page),
            Run::Keyboard(typed) => {
                let typed = typed.get_or_insert_with(|| {
                    page.text(KEYBOARD);
                    Typed::default()
                });
                if !self.type_for(typed, heard) {
                    return Next::Listen;
                }
            }
            Run::Press(key, r#type) => self.press(*key, *r#type),
        }
        Next::Done
    }

    async fn stop(&mut self, run: &mut Run) {
        match run {
            Run::Log { is_on: true, .. } => self.device.follow_log(None),
            Run::Dump { is_on: true } => self.device.follow_keys(false),
            _ => {}
        }
    }
}
