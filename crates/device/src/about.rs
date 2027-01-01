// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_console::{Arguments, Around, Command, Commands, Effect, List, Next, Page, Wrong, Row, commands};
use oxiflipper_design::Text;

use crate::{Card, Device, State};

pub const LIST: List = commands![Row::new("neofetch", "", "Shows what the device is, with a picture")];

const PICTURE: [&str; 10] = [
    r#"            _.-------.._                    -,"#,
    r#"        .-"```"--..,,_/ /`-,               -,  \ "#,
    r#"     .:"          /:/  /'\  \     ,_...,  `. |  |"#,
    r#"    /       ,----/:/  /`\ _\~`_-"`     _;"#,
    r#"   '      / /`"""'\ \ \.~`_-'      ,-"'/ "#,
    r#"  |      | |  0    | | .-'      ,/`  /"#,
    r#" |    ,..\ \     ,.-"`       ,/`    /"#,
    r#";    :    `/`""\`           ,/--==,/-----,"#,
    r#"|    `-...|        -.___-Z:_______J...---;"#,
    r#":         `                           _-'"#,
];
/// Of the picture, with what is between it and the text.
const WIDTH: usize = 53;
const LINES: usize = 16;
const COLOR: &str = "\x1b[38;2;255;130;0m";
const PLAIN: &str = "\x1b[0m";
const MEBIBYTE: u64 = 1_024 * 1_024;

/// `neofetch`, out of what the device says of itself and of its card.
pub struct AboutCommands<D, C> {
    device: D,
    card: C,
}

pub struct Run {
    line: usize,
}

impl<D: Device, C: Card> AboutCommands<D, C> {
    pub const fn new(device: D, card: C) -> Self {
        Self { device, card }
    }

    #[inline(never)]
    fn say(&self, line: usize, page: &mut Page<'_>) {
        let facts = self.device.facts();
        let firmware = facts.firmware;
        let name = facts.name.as_ref().map_or("Flipper", Text::as_str);
        match line {
            0 => _ = page.text("you").text(PLAIN).text("@").text(COLOR).text(name),
            1 => {
                page.text(PLAIN);
                (0.."you@".len() + name.chars().count()).for_each(|_| _ = page.text("-"));
            }
            2 => {
                title(page, "OS").text(firmware.origin);
                for part in [firmware.version, firmware.branch, firmware.commit] {
                    page.text(" ").text(part);
                }
                page.text(" (SDK ").number(firmware.api.0.into()).text(".").number(firmware.api.1.into()).text(")");
            }
            3 => _ = title(page, "Host").text("Flipper Zero ").text(name),
            4 => _ = title(page, "Kernel").text("Embassy"),
            5 => {
                let seconds = self.device.uptime() / 1_000;
                title(page, "Uptime").number(seconds / 3_600).text("h");
                page.number(seconds / 60 % 60).text("m").number(seconds % 60).text("s");
            }
            6 => _ = title(page, "Display").text("ST7567 128x64 @ 1 bpp in 1.4\""),
            7 => _ = title(page, "Language").text("Rust"),
            8 => _ = title(page, "Shell").text(firmware.origin),
            9 => _ = title(page, "CPU").text("STM32WB55RG @ 64 MHz"),
            10 => {
                let memory = self.device.memory();
                let (used, total) = (memory.total.saturating_sub(memory.free), memory.total);
                title(page, "Memory");
                part(page, used.into(), total.into(), 1, " B");
            }
            14 | 15 => {
                let first = if line == 14 { 30 } else { 90 };
                for color in first..first + 8 {
                    page.text("\x1b[").number(color).text("m███");
                }
            }
            _ => {}
        }
    }
}

fn title<'t, 'p>(page: &'t mut Page<'p>, title: &str) -> &'t mut Page<'p> {
    page.text(title).text(PLAIN).text(": ")
}

fn part(page: &mut Page<'_>, used: u64, total: u64, one: u64, unit: &str) {
    page.number(used / one).text(" / ").number(total / one).text(unit);
    page.text(" (").number((100 * used).checked_div(total).unwrap_or(0)).text("%)");
}

impl<D: Device, C: Card> Commands for AboutCommands<D, C> {
    type Run = Run;

    const LIST: &'static List = &LIST;

    async fn start(&mut self, _: Command, _: &mut Arguments<'_>) -> Result<Run, Wrong> {
        Ok(Run { line: 0 })
    }

    fn effect(_: &Run) -> Effect {
        Effect::Open
    }

    async fn next(&mut self, run: &mut Run, around: Around<'_, '_>) -> Next {
        let page = around.page;
        page.text(COLOR).padded(PICTURE.get(run.line).unwrap_or(&""), WIDTH);
        match run.line {
            11 => {
                let space = match self.card.storage().await {
                    Ok(mut storage) => storage.space().await,
                    Err(error) => Err(error),
                };
                match space {
                    Ok(space) => {
                        title(page, "Disk (/ext)");
                        part(page, space.total - space.free, space.total, MEBIBYTE, " MiB");
                    }
                    Err(_) => _ = title(page, "Disk (/ext)").text("none"),
                }
            }
            12 => {
                let power = self.device.power().await;
                title(page, "Battery").number(power.percent.into()).text("% (").text(match power.state {
                    State::Charging => "charging",
                    State::Charged => "charged",
                    State::Discharging => "discharging",
                });
                page.text(")").text(PLAIN);
            }
            line => self.say(line, page),
        }
        page.text("\r\n");
        run.line += 1;
        if run.line < LINES {
            return Next::More;
        }
        page.text(PLAIN);
        Next::Done
    }
}
