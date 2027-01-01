// SPDX-License-Identifier: GPL-3.0-only

//! What a program reads about the device, one fact after the other, by the names that all of them know.

use oxiflipper_console::Page;

use crate::door::{Facts, Gauge, Power, PowerDebug, State};

/// How the names are written.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// `hardware_model`, which is how the first programs asked.
    Old,
    /// `hardware.model`.
    Dots,
}

/// What a list of facts is read from.
pub(crate) enum Source<'a> {
    Device(&'a Facts<'a>),
    Power(&'a Power),
    PowerDebug(&'a PowerDebug),
}

impl Source<'_> {
    const fn names(&self) -> &'static str {
        match self {
            Self::Device(_) => DEVICE,
            Self::Power(_) => POWER,
            Self::PowerDebug(_) => POWER_DEBUG,
        }
    }

    fn write(&self, at: usize, page: &mut Page<'_>) -> bool {
        match self {
            Self::Device(facts) => device(facts, at, page),
            Self::Power(power) => self::power(power, at, page),
            Self::PowerDebug(power) => match FLAGS.get(at.wrapping_sub(FIRST_FLAG)) {
                Some(place) => power.gauge.as_ref().is_some_and(|gauge| number(page, gauge.flag(*place))),
                None => power_debug(power, at, page),
            },
        }
    }
}

pub(crate) const LONGEST_NAME: usize = 32;
pub(crate) const LONGEST_VALUE: usize = 128;

/// One fact, ready to be sent.
pub(crate) struct Fact<'a> {
    pub name: &'a str,
    pub value: &'a str,
    /// Which one to ask for next, or none after the last.
    pub next: Option<usize>,
}

/// Where a fact is written.
pub(crate) struct Paper {
    name: [u8; LONGEST_NAME],
    value: [u8; LONGEST_VALUE],
}

impl Paper {
    pub const fn new() -> Self {
        Self { name: [0; LONGEST_NAME], value: [0; LONGEST_VALUE] }
    }

    /// Writes the first fact from this one on that the device has something to say about.
    #[inline(never)]
    pub fn write(&mut self, source: &Source<'_>, from: usize, form: Form) -> Option<Fact<'_>> {
        let mut found = None;
        let mut next = None;
        let mut whole: &[u8] = &[];
        for (at, name) in source.names().as_bytes().split(|byte| *byte == b'\n').enumerate() {
            let dots = name.iter().take_while(|byte| **byte == b'.').count();
            if dots == 0 {
                whole = name;
            }
            let only = match name.first() {
                Some(b'+') => Form::Dots,
                Some(b'-') => Form::Old,
                _ => form,
            };
            if at < from || only != form {
                continue;
            }
            // Of the one after it, only whether there is something to say counts.
            let mut page = Page::new(if found.is_none() { &mut self.value } else { &mut [] });
            if !source.write(at, &mut page) {
                continue;
            }
            if found.is_some() {
                next = Some(at);
                break;
            }
            found = Some((whole.split_inclusive(|byte| *byte == b'.').take(dots), &name[dots..], page.len()));
        }
        let (words, rest, length) = found?;
        let mut count = 0;
        for byte in words.flatten().chain(rest) {
            match byte {
                b'+' | b'-' => continue,
                b'=' if form == Form::Dots => break,
                // What comes now is the name in the first form.
                b'=' => {
                    count = 0;
                    continue;
                }
                _ => {}
            }
            self.name[count % LONGEST_NAME] = if *byte == b'.' && form == Form::Old { b'_' } else { *byte };
            count += 1;
        }
        Some(Fact {
            name: str::from_utf8(&self.name[..count]).unwrap_or_default(),
            value: str::from_utf8(&self.value[..length]).unwrap_or_default(),
            next,
        })
    }
}

fn number(page: &mut Page<'_>, number: impl Into<u32>) -> bool {
    page.number(number.into().into());
    true
}

fn signed(page: &mut Page<'_>, number: i16) -> bool {
    page.signed(number.into());
    true
}

fn text(page: &mut Page<'_>, text: &str) -> bool {
    page.text(text);
    true
}

fn yes(page: &mut Page<'_>, is_true: bool) -> bool {
    text(page, if is_true { "true" } else { "false" })
}

fn hex(page: &mut Page<'_>, bytes: &[u8]) -> bool {
    for byte in bytes {
        for digit in [byte >> 4, byte & 15] {
            page.raw(&[b"0123456789ABCDEF"[usize::from(digit)]]);
        }
    }
    true
}

fn kilobytes(page: &mut Page<'_>, count: u16) -> bool {
    page.number(count.into()).text("K");
    true
}

/// A list of facts, in the order in which they are said: their names, and what writes the one at a place. It is false when
/// the device has nothing to say about it.
///
/// A name that begins with `+` is only said with dots, and one with `-` only in the first form. After `=` comes the name in
/// the first form, where that is not the same with `_` for the dots. Each dot at the start of a name is one more word of the
/// last name that is whole: after `radio.fus.major`, `..minor` is `radio.fus.minor`.
macro_rules! facts {
    ($names:ident, $write:ident($from:ident: &$type:ty $(, $part:ident = $of:expr)?; $page:ident) {
        $first:literal => $said:expr,
        $($name:literal => $says:expr,)*
    }) => {
        const $names: &str = concat!($first $(, "\n", $name)*);

        #[inline(never)]
        fn $write($from: &$type, at: usize, $page: &mut Page<'_>) -> bool {
            $(let $part = $of;)?
            if at == 0 {
                return $said;
            }
            let here = 0;
            $(
                let here = here + 1;
                if at == here {
                    return $says;
                }
            )*
            _ = here;
            false
        }
    };
}

facts! {
    DEVICE, device(facts: &Facts<'_>, radio = facts.radio.as_ref(); page) {
        "+format.major" => number(page, 3u8),
        "+format.minor" => number(page, 3u8),
        "-device.info.major" => number(page, 2u8),
        "-device.info.minor" => number(page, 4u8),
        "hardware.model" => text(page, "Flipper Zero"),
        ".uid" => hex(page, &facts.chip),
        ".otp.ver" => number(page, facts.record),
        ".timestamp" => number(page, facts.made_at),
        ".ver" => number(page, facts.board),
        ".target" => number(page, facts.target),
        ".body" => number(page, facts.body),
        ".connect" => number(page, facts.connect),
        ".display" => number(page, facts.display),
        ".color" => number(page, facts.color),
        "hardware.region.builtin=hardware_region" => number(page, facts.region),
        "..provisioned" => text(page, facts.country),
        ".name" => facts.name.as_ref().is_some_and(|name| text(page, name.as_str())),
        "firmware.commit.hash=firmware_commit" => text(page, facts.firmware.commit),
        "..dirty" => yes(page, facts.firmware.is_dirty),
        "firmware.branch.name=firmware_branch" => text(page, facts.firmware.branch),
        "..num" => text(page, facts.firmware.branch_number),
        ".version" => text(page, facts.firmware.version),
        "firmware.build.date" => text(page, facts.firmware.built),
        ".target" => number(page, facts.target),
        "firmware.api.major" => number(page, facts.firmware.api.0),
        "..minor" => number(page, facts.firmware.api.1),
        "firmware.origin.fork" => text(page, facts.firmware.origin),
        "..git" => text(page, facts.firmware.source),
        "radio.alive" => yes(page, facts.radio.is_some()),
        ".mode" => radio.is_some_and(|radio| text(page, if radio.is_updating { "FUS" } else { "Stack" })),
        ".fus.major" => radio.is_some_and(|radio| number(page, radio.updater[0])),
        ".fus.minor" => radio.is_some_and(|radio| number(page, radio.updater[1])),
        ".fus.sub" => radio.is_some_and(|radio| number(page, radio.updater[2])),
        ".fus.sram2b" => radio.is_some_and(|radio| kilobytes(page, radio.updater_ram_2b.into())),
        ".fus.sram2a" => radio.is_some_and(|radio| kilobytes(page, radio.updater_ram_2a.into())),
        ".fus.flash" => radio.is_some_and(|radio| kilobytes(page, u16::from(radio.updater_flash) * 4)),
        ".stack.type" => radio.is_some_and(|radio| number(page, radio.kind)),
        ".stack.major" => radio.is_some_and(|radio| number(page, radio.stack[0])),
        ".stack.minor" => radio.is_some_and(|radio| number(page, radio.stack[1])),
        ".stack.sub" => radio.is_some_and(|radio| number(page, radio.stack[2])),
        ".stack.branch" => radio.is_some_and(|radio| number(page, radio.stack[3])),
        ".stack.release" => radio.is_some_and(|radio| number(page, radio.stack[4])),
        ".stack.sram2b" => radio.is_some_and(|radio| kilobytes(page, radio.ram_2b.into())),
        ".stack.sram2a" => radio.is_some_and(|radio| kilobytes(page, radio.ram_2a.into())),
        ".stack.sram1" => radio.is_some_and(|radio| kilobytes(page, radio.ram_1.into())),
        ".stack.flash" => radio.is_some_and(|radio| kilobytes(page, u16::from(radio.flash) * 4)),
        ".ble.mac" => radio.is_some_and(|radio| hex(page, &radio.address)),
        "enclave.keys.valid=enclave_valid_keys" => radio.is_some_and(|radio| radio.keys.is_some_and(|keys| number(page, keys.good))),
        ".valid" => radio.is_some_and(|radio| radio.keys.is_some_and(|keys| yes(page, keys.is_all))),
        "system.debug" => number(page, facts.settings.is_debug),
        ".lock" => number(page, facts.settings.is_locked),
        ".orient" => number(page, facts.settings.is_left_handed),
        ".sleep.legacy" => number(page, facts.settings.sleeps_lightly),
        ".stealth" => number(page, facts.settings.is_silent),
        ".heap.track" => number(page, facts.settings.heap_track as u8),
        ".boot" => number(page, facts.settings.boot as u8),
        ".locale.time" => number(page, facts.settings.hours as u8),
        ".locale.date" => number(page, facts.settings.dates as u8),
        ".locale.unit" => number(page, facts.settings.units as u8),
        ".log.level" => number(page, facts.settings.log as u8),
        "protobuf.version.major" => number(page, 0u8),
        "..minor" => number(page, 25u8),
    }
}

facts! {
    POWER, power(power: &Power; page) {
        "+format.major" => number(page, 2u8),
        "+format.minor" => number(page, 1u8),
        "-power.info.major" => number(page, 2u8),
        "-power.info.minor" => number(page, 1u8),
        "charge.level" => number(page, power.percent),
        ".state" => {
        text(
            page,
            match power.state {
                State::Charging => "charging",
                State::Charged => "charged",
                State::Discharging => "discharging",
            },
        )
    },
        ".voltage.limit" => number(page, power.charge_limit),
        "battery.voltage" => number(page, power.voltage),
        ".current" => signed(page, power.current),
        ".temp" => signed(page, power.celsius),
        ".health" => number(page, power.health),
        "capacity.remain" => number(page, power.remaining),
        ".full" => number(page, power.full),
        ".design" => number(page, power.design),
    }
}

/// The first fact about the gauge that is a flag. The list below only has the names of those.
const FIRST_FLAG: usize = 8;

/// Where each of them is: first those of `operation`, and from 16 on those of `battery`. All have one bit, but for the one
/// at 1, which has two.
const FLAGS: [u8; 24] = [0, 1, 3, 4, 5, 6, 7, 10, 24, 25, 26, 27, 28, 29, 30, 31, 16, 17, 18, 19, 20, 21, 22, 23];

impl Gauge {
    fn flag(&self, place: u8) -> u32 {
        let most = if place == 1 { 3 } else { 1 };
        (u32::from(self.operation) | u32::from(self.battery) << 16) >> place & most
    }
}

facts! {
    POWER_DEBUG, power_debug(power: &PowerDebug, gauge = power.gauge.as_ref(); page) {
        "format.major" => number(page, 1u8),
        ".minor" => number(page, 0u8),
        "charger.vbus" => number(page, power.charger[0]),
        ".vsys" => number(page, power.charger[1]),
        ".vbat" => number(page, power.charger[2]),
        ".vreg" => number(page, power.charger[3]),
        ".current" => number(page, power.charge_current),
        ".ntc" => number(page, power.charger_heat),
        "gauge.calmd" => false,
        ".sec" => false,
        ".edv2" => false,
        ".vdq" => false,
        ".initcomp" => false,
        ".smth" => false,
        ".btpint" => false,
        ".cfgupdate" => false,
        ".chginh" => false,
        ".fc" => false,
        ".otd" => false,
        ".otc" => false,
        ".sleep" => false,
        ".ocvfail" => false,
        ".ocvcomp" => false,
        ".fd" => false,
        ".dsg" => false,
        ".sysdwn" => false,
        ".tda" => false,
        ".battpres" => false,
        ".authgd" => false,
        ".ocvgd" => false,
        ".tca" => false,
        ".rsvd" => false,
        ".capacity.full" => gauge.is_some_and(|gauge| number(page, gauge.full)),
        ".capacity.design" => gauge.is_some_and(|gauge| number(page, gauge.design)),
        ".capacity.remain" => gauge.is_some_and(|gauge| number(page, gauge.remaining)),
        ".state.charge" => gauge.is_some_and(|gauge| number(page, gauge.percent)),
        ".state.health" => gauge.is_some_and(|gauge| number(page, gauge.health)),
        ".voltage" => gauge.is_some_and(|gauge| number(page, gauge.voltage)),
        ".current" => gauge.is_some_and(|gauge| signed(page, gauge.current)),
        ".temperature" => gauge.is_some_and(|gauge| signed(page, gauge.celsius)),
    }
}
