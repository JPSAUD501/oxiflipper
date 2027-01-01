// SPDX-License-Identifier: GPL-3.0-only

//! What a program reads about the device, one fact after the other, by the names that all of them know.

use oxiflipper_console::Page;

use crate::door::{Facts, Power, PowerDebug, State};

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
    Device(Facts<'a>),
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
            Self::PowerDebug(power) => power_debug(power, at, page),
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
        for (at, name) in source.names().as_bytes().split(|byte| *byte == b'\n').enumerate() {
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
            found = Some((name, page.len()));
        }
        let (name, length) = found?;
        let mut count = 0;
        for byte in name {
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
/// the first form, where that is not the same with `_` for the dots.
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
        "hardware.uid" => hex(page, &facts.chip),
        "hardware.otp.ver" => number(page, facts.record),
        "hardware.timestamp" => number(page, facts.made_at),
        "hardware.ver" => number(page, facts.board),
        "hardware.target" => number(page, facts.target),
        "hardware.body" => number(page, facts.body),
        "hardware.connect" => number(page, facts.connect),
        "hardware.display" => number(page, facts.display),
        "hardware.color" => number(page, facts.color),
        "hardware.region.builtin=hardware_region" => number(page, facts.region),
        "hardware.region.provisioned" => text(page, facts.country),
        "hardware.name" => facts.name.as_ref().is_some_and(|name| text(page, name.as_str())),
        "firmware.commit.hash=firmware_commit" => text(page, facts.firmware.commit),
        "firmware.commit.dirty" => yes(page, facts.firmware.is_dirty),
        "firmware.branch.name=firmware_branch" => text(page, facts.firmware.branch),
        "firmware.branch.num" => text(page, facts.firmware.branch_number),
        "firmware.version" => text(page, facts.firmware.version),
        "firmware.build.date" => text(page, facts.firmware.built),
        "firmware.target" => number(page, facts.target),
        "firmware.api.major" => number(page, facts.firmware.api.0),
        "firmware.api.minor" => number(page, facts.firmware.api.1),
        "firmware.origin.fork" => text(page, facts.firmware.origin),
        "firmware.origin.git" => text(page, facts.firmware.source),
        "radio.alive" => yes(page, facts.radio.is_some()),
        "radio.mode" => radio.is_some_and(|radio| text(page, if radio.is_updating { "FUS" } else { "Stack" })),
        "radio.fus.major" => radio.is_some_and(|radio| number(page, radio.updater[0])),
        "radio.fus.minor" => radio.is_some_and(|radio| number(page, radio.updater[1])),
        "radio.fus.sub" => radio.is_some_and(|radio| number(page, radio.updater[2])),
        "radio.fus.sram2b" => radio.is_some_and(|radio| kilobytes(page, radio.updater_ram_2b.into())),
        "radio.fus.sram2a" => radio.is_some_and(|radio| kilobytes(page, radio.updater_ram_2a.into())),
        "radio.fus.flash" => radio.is_some_and(|radio| kilobytes(page, u16::from(radio.updater_flash) * 4)),
        "radio.stack.type" => radio.is_some_and(|radio| number(page, radio.kind)),
        "radio.stack.major" => radio.is_some_and(|radio| number(page, radio.stack[0])),
        "radio.stack.minor" => radio.is_some_and(|radio| number(page, radio.stack[1])),
        "radio.stack.sub" => radio.is_some_and(|radio| number(page, radio.stack[2])),
        "radio.stack.branch" => radio.is_some_and(|radio| number(page, radio.stack[3])),
        "radio.stack.release" => radio.is_some_and(|radio| number(page, radio.stack[4])),
        "radio.stack.sram2b" => radio.is_some_and(|radio| kilobytes(page, radio.ram_2b.into())),
        "radio.stack.sram2a" => radio.is_some_and(|radio| kilobytes(page, radio.ram_2a.into())),
        "radio.stack.sram1" => radio.is_some_and(|radio| kilobytes(page, radio.ram_1.into())),
        "radio.stack.flash" => radio.is_some_and(|radio| kilobytes(page, u16::from(radio.flash) * 4)),
        "radio.ble.mac" => radio.is_some_and(|radio| hex(page, &radio.address)),
        "enclave.keys.valid=enclave_valid_keys" => radio.is_some_and(|radio| radio.keys.is_some_and(|keys| number(page, keys.good))),
        "enclave.valid" => radio.is_some_and(|radio| radio.keys.is_some_and(|keys| yes(page, keys.is_all))),
        "system.debug" => number(page, facts.settings.is_debug),
        "system.lock" => number(page, facts.settings.is_locked),
        "system.orient" => number(page, facts.settings.is_left_handed),
        "system.sleep.legacy" => number(page, facts.settings.sleeps_lightly),
        "system.stealth" => number(page, facts.settings.is_silent),
        "system.heap.track" => number(page, facts.settings.heap_track as u8),
        "system.boot" => number(page, facts.settings.boot as u8),
        "system.locale.time" => number(page, facts.settings.hours as u8),
        "system.locale.date" => number(page, facts.settings.dates as u8),
        "system.locale.unit" => number(page, facts.settings.units as u8),
        "system.log.level" => number(page, facts.settings.log as u8),
        "protobuf.version.major" => number(page, 0u8),
        "protobuf.version.minor" => number(page, 25u8),
    }
}

facts! {
    POWER, power(power: &Power; page) {
        "+format.major" => number(page, 2u8),
        "+format.minor" => number(page, 1u8),
        "-power.info.major" => number(page, 2u8),
        "-power.info.minor" => number(page, 1u8),
        "charge.level" => number(page, power.percent),
        "charge.state" => {
        text(
            page,
            match power.state {
                State::Charging => "charging",
                State::Charged => "charged",
                State::Discharging => "discharging",
            },
        )
    },
        "charge.voltage.limit" => number(page, power.charge_limit),
        "battery.voltage" => number(page, power.voltage),
        "battery.current" => signed(page, power.current),
        "battery.temp" => signed(page, power.celsius),
        "battery.health" => number(page, power.health),
        "capacity.remain" => number(page, power.remaining),
        "capacity.full" => number(page, power.full),
        "capacity.design" => number(page, power.design),
    }
}

facts! {
    POWER_DEBUG, power_debug(power: &PowerDebug, gauge = power.gauge.as_ref(); page) {
        "format.major" => number(page, 1u8),
        "format.minor" => number(page, 0u8),
        "charger.vbus" => number(page, power.charger[0]),
        "charger.vsys" => number(page, power.charger[1]),
        "charger.vbat" => number(page, power.charger[2]),
        "charger.vreg" => number(page, power.charger[3]),
        "charger.current" => number(page, power.charge_current),
        "charger.ntc" => number(page, power.charger_heat),
        "gauge.calmd" => gauge.is_some_and(|gauge| number(page, gauge.operation >> 0 & 1)),
        "gauge.sec" => gauge.is_some_and(|gauge| number(page, gauge.operation >> 1 & 3)),
        "gauge.edv2" => gauge.is_some_and(|gauge| number(page, gauge.operation >> 3 & 1)),
        "gauge.vdq" => gauge.is_some_and(|gauge| number(page, gauge.operation >> 4 & 1)),
        "gauge.initcomp" => gauge.is_some_and(|gauge| number(page, gauge.operation >> 5 & 1)),
        "gauge.smth" => gauge.is_some_and(|gauge| number(page, gauge.operation >> 6 & 1)),
        "gauge.btpint" => gauge.is_some_and(|gauge| number(page, gauge.operation >> 7 & 1)),
        "gauge.cfgupdate" => gauge.is_some_and(|gauge| number(page, gauge.operation >> 10 & 1)),
        "gauge.chginh" => gauge.is_some_and(|gauge| number(page, gauge.battery >> 8 & 1)),
        "gauge.fc" => gauge.is_some_and(|gauge| number(page, gauge.battery >> 9 & 1)),
        "gauge.otd" => gauge.is_some_and(|gauge| number(page, gauge.battery >> 10 & 1)),
        "gauge.otc" => gauge.is_some_and(|gauge| number(page, gauge.battery >> 11 & 1)),
        "gauge.sleep" => gauge.is_some_and(|gauge| number(page, gauge.battery >> 12 & 1)),
        "gauge.ocvfail" => gauge.is_some_and(|gauge| number(page, gauge.battery >> 13 & 1)),
        "gauge.ocvcomp" => gauge.is_some_and(|gauge| number(page, gauge.battery >> 14 & 1)),
        "gauge.fd" => gauge.is_some_and(|gauge| number(page, gauge.battery >> 15 & 1)),
        "gauge.dsg" => gauge.is_some_and(|gauge| number(page, gauge.battery >> 0 & 1)),
        "gauge.sysdwn" => gauge.is_some_and(|gauge| number(page, gauge.battery >> 1 & 1)),
        "gauge.tda" => gauge.is_some_and(|gauge| number(page, gauge.battery >> 2 & 1)),
        "gauge.battpres" => gauge.is_some_and(|gauge| number(page, gauge.battery >> 3 & 1)),
        "gauge.authgd" => gauge.is_some_and(|gauge| number(page, gauge.battery >> 4 & 1)),
        "gauge.ocvgd" => gauge.is_some_and(|gauge| number(page, gauge.battery >> 5 & 1)),
        "gauge.tca" => gauge.is_some_and(|gauge| number(page, gauge.battery >> 6 & 1)),
        "gauge.rsvd" => gauge.is_some_and(|gauge| number(page, gauge.battery >> 7 & 1)),
        "gauge.capacity.full" => gauge.is_some_and(|gauge| number(page, gauge.full)),
        "gauge.capacity.design" => gauge.is_some_and(|gauge| number(page, gauge.design)),
        "gauge.capacity.remain" => gauge.is_some_and(|gauge| number(page, gauge.remaining)),
        "gauge.state.charge" => gauge.is_some_and(|gauge| number(page, gauge.percent)),
        "gauge.state.health" => gauge.is_some_and(|gauge| number(page, gauge.health)),
        "gauge.voltage" => gauge.is_some_and(|gauge| number(page, gauge.voltage)),
        "gauge.current" => gauge.is_some_and(|gauge| signed(page, gauge.current)),
        "gauge.temperature" => gauge.is_some_and(|gauge| signed(page, gauge.celsius)),
    }
}
