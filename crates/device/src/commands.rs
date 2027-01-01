// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_console::{
    Arguments, Around, Command, Commands, Effect, Ends, Heard, Hears, List, Next, Operation, Page, Wrong,
};
use oxiflipper_protocol::gui::{InputKey, InputType};

use crate::{
    Device, End, HeapTrack, Light, Moment, Setting, Still, Task,
    basics::{CANNOT, LOG_LEVELS, LOOK_EVERY, ON_OFF, SWITCH, level_name},
};

const CTRL_C: u8 = 0x03;
const END_LINE: &str = "\x1b[0K\r\n";
/// The most that one line about a task takes.
const TASK: usize = 200;

const LED: &str = "<r|g|b|bl> <0-255>";
const TRACKS: &str = "<none|main|tree|all>";
const SLEEPS: &str = "<default|legacy>";
const LEVELS: &str = "<error|warn|info|default|debug|trace>";
const SLEEP: &str = "[<0-...>[<ms|s|m|h>]]";

pub const LIST: List = List::These(&[
    Command::new("clear", "", "Clears the terminal"),
    Command::new("date", "[YYYY-MM-DD hh:mm:ss weekday]", "Shows the date and the time, or sets them. Monday is 1"),
    Command::new("echo", "", "Repeats what is typed, until Ctrl+C"),
    Command::new("factory_reset", "", "Forgets all that was set"),
    Command::new("free", "", "Shows how much memory is free"),
    Command::new("free_blocks", "", "Shows where memory is free"),
    Command::new("input", "<dump|keyboard|send>", "Presses the keys of the device, or shows them")
        .words(&["dump", "keyboard", "send"]),
    Command::new("led", LED, "Sets the light, or that of the display").words(&["b", "bl", "g", "r"]).alone(),
    Command::new("sleep", SLEEP, "Waits"),
    Command::new("src", "", "Shows where the source is"),
    Command::new("sysctl", "<cmd> <args>", "Changes how the system works")
        .words(&["debug", "heap_track", "log_level", "sleep_mode"])
        .alone(),
    Command::new("top", "[interval]", "Shows what runs, until Ctrl+C"),
    Command::new("uptime", "", "Shows how long the device is on").alone(),
    Command::new("vibro", ON_OFF, "Vibrates, or stops").words(&["0", "1"]).alone(),
]);

const SYSCTL_USAGE: Wrong = Wrong::Say(
    "Usage:\r\n\
    sysctl <cmd> <args>\r\n\
    Cmd list:\r\n\
    \tdebug <0|1>\t - Enable or disable system debug\r\n\
    \theap_track <none|main|tree|all>\t - Set heap allocation tracking mode\r\n\
    \tsleep_mode <default|legacy>\t - Enable or disable deep sleep\r\n\
    \tlog_level <error|warn|info|default|debug|trace>\t - Set system log level\r\n",
);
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

/// What a computer asks of the device itself, beside the [`BasicCommands`](crate::BasicCommands).
pub struct DeviceCommands<D> {
    device: D,
}

/// A command about the device, and how far it is.
#[allow(clippy::large_enum_variant, reason = "there is only one, and no heap for it")]
pub enum Run {
    Say(&'static str),
    Uptime,
    Date(Option<Moment>),
    Set(Setting),
    Vibrate(bool),
    Light(Light, u8),
    Top { every: u32, task: Option<usize> },
    Free,
    FreeBlocks(usize),
    Echo,
    Sleep { length: u32, until: Option<u64> },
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

impl<D: Device> Commands for DeviceCommands<D> {
    type Run = Run;

    const LIST: &'static List = &LIST;

    async fn start(&mut self, command: &Command, arguments: &mut Arguments<'_>) -> Result<Run, Wrong> {
        Ok(match command.name {
            "uptime" => Run::Uptime,
            "date" if arguments.is_empty() => Run::Date(None),
            "date" => Run::Date(Some(read_date(arguments)?)),
            "src" => Run::Say(env!("CARGO_PKG_REPOSITORY")),
            "clear" => Run::Say("\x1b[2J\x1b[H"),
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
            "factory_reset" => Run::Reset { is_asked: false },
            _ => start_input(arguments)?,
        })
    }

    fn effect(run: &Run) -> Effect {
        match run {
            Run::Dump { .. } => Effect::Reads,
            Run::Date(Some(_)) | Run::Set(_) | Run::Vibrate(_) | Run::Light(..) => Effect::Changes,
            Run::Keyboard(_) | Run::Press(..) => Effect::Sends,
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
            Run::Dump { .. } | Run::Top { .. } | Run::Sleep { .. } => Hears::OnlyStop,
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
            Run::Uptime => uptime(page, self.device.uptime()),
            Run::Date(new) => {
                if let Some(new) = new {
                    self.device.set_clock(*new);
                    page.text("New datetime is: ");
                }
                say_moment(page, &self.device.clock());
            }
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
        if let Run::Dump { is_on: true } = run {
            self.device.follow_keys(false);
        }
    }
}
