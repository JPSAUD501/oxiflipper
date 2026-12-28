// SPDX-License-Identifier: GPL-3.0-only

//! What a program reads about the device, one fact after the other, by the names that all of them know.

use oxiflipper_console::Page;

use crate::door::{Facts, Firmware, Gauge, Power, PowerDebug, Radio, Settings, State};

/// What a list of facts is read from.
pub(crate) trait Source {
    type Read<'a>;
}

/// Writes a fact, and is false when the device has nothing to say about it.
type Write<S> = fn(&<S as Source>::Read<'_>, &mut Page<'_>) -> bool;

/// A fact by its name.
pub(crate) struct Row<S: Source> {
    /// With dots.
    name: &'static str,
    /// The name in the first form, where it is not the same with `_` for the dots.
    old: Option<&'static str>,
    /// Only one of the forms has it.
    only: Option<Form>,
    write: Write<S>,
}

const fn row<S: Source>(name: &'static str, write: Write<S>) -> Row<S> {
    Row { name, old: None, only: None, write }
}

const fn renamed<S: Source>(name: &'static str, old: &'static str, write: Write<S>) -> Row<S> {
    Row { name, old: Some(old), only: None, write }
}

/// The version of the names, which each form counts for itself.
const fn version<S: Source>(form: Form, name: &'static str, write: Write<S>) -> Row<S> {
    Row { name, old: None, only: Some(form), write }
}

/// How the names are written.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// `hardware_model`, which is how the first programs asked.
    Old,
    /// `hardware.model`.
    Dots,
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
    pub fn write<S: Source>(
        &mut self,
        rows: &[Row<S>],
        from: usize,
        source: &S::Read<'_>,
        form: Form,
    ) -> Option<Fact<'_>> {
        let mut scratch = [0; LONGEST_VALUE];
        let mut applies = |at: &usize| {
            let row = &rows[*at];
            row.only.is_none_or(|only| only == form) && (row.write)(source, &mut Page::new(&mut scratch))
        };
        let at = (from..rows.len()).find(&mut applies)?;
        let next = (at + 1..rows.len()).find(&mut applies);
        let row = &rows[at];
        let mut name = Page::new(&mut self.name);
        name.text(row.old.filter(|_| form == Form::Old).unwrap_or(row.name));
        let length = name.len();
        if form == Form::Old {
            self.name[..length].iter_mut().filter(|byte| **byte == b'.').for_each(|byte| *byte = b'_');
        }
        let mut value = Page::new(&mut self.value);
        (row.write)(source, &mut value);
        let end = value.len();
        Some(Fact {
            name: str::from_utf8(&self.name[..length]).unwrap_or_default(),
            value: str::from_utf8(&self.value[..end]).unwrap_or_default(),
            next,
        })
    }
}

fn number(page: &mut Page<'_>, number: impl Into<u64>) -> bool {
    page.number(number.into());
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

macro_rules! of {
    ($from:ident: $type:ty, $page:ident => $write:expr) => {
        |facts, $page| {
            let $from: &$type = &facts.$from;
            $write
        }
    };
}

/// A fact about the radio, for when there is one.
macro_rules! radio {
    ($radio:ident, $page:ident => $write:expr) => {
        |facts, $page| facts.radio.is_some_and(|$radio: Radio| $write)
    };
}

pub(crate) enum OfDevice {}

impl Source for OfDevice {
    type Read<'a> = Facts<'a>;
}

impl Source for Power {
    type Read<'a> = Self;
}

impl Source for PowerDebug {
    type Read<'a> = Self;
}

pub(crate) const DEVICE: &[Row<OfDevice>] = &[
    version(Form::Dots, "format.major", |_, page| number(page, 3u8)),
    version(Form::Dots, "format.minor", |_, page| number(page, 3u8)),
    version(Form::Old, "device.info.major", |_, page| number(page, 2u8)),
    version(Form::Old, "device.info.minor", |_, page| number(page, 4u8)),
    row("hardware.model", |_, page| text(page, "Flipper Zero")),
    row("hardware.uid", |facts, page| hex(page, &facts.chip)),
    row("hardware.otp.ver", |facts, page| number(page, facts.record)),
    row("hardware.timestamp", |facts, page| number(page, facts.made_at)),
    row("hardware.ver", |facts, page| number(page, facts.board)),
    row("hardware.target", |facts, page| number(page, facts.target)),
    row("hardware.body", |facts, page| number(page, facts.body)),
    row("hardware.connect", |facts, page| number(page, facts.connect)),
    row("hardware.display", |facts, page| number(page, facts.display)),
    row("hardware.color", |facts, page| number(page, facts.color)),
    renamed("hardware.region.builtin", "hardware_region", |facts, page| number(page, facts.region)),
    row("hardware.region.provisioned", |facts, page| text(page, facts.country)),
    row("hardware.name", |facts, page| facts.name.as_ref().is_some_and(|name| text(page, name.as_str()))),
    renamed(
        "firmware.commit.hash",
        "firmware_commit",
        of!(firmware: Firmware<'_>, page => text(page, firmware.commit)),
    ),
    row("firmware.commit.dirty", of!(firmware: Firmware<'_>, page => yes(page, firmware.is_dirty))),
    renamed(
        "firmware.branch.name",
        "firmware_branch",
        of!(firmware: Firmware<'_>, page => text(page, firmware.branch)),
    ),
    row("firmware.branch.num", of!(firmware: Firmware<'_>, page => text(page, firmware.branch_number))),
    row("firmware.version", of!(firmware: Firmware<'_>, page => text(page, firmware.version))),
    row("firmware.build.date", of!(firmware: Firmware<'_>, page => text(page, firmware.built))),
    row("firmware.target", |facts, page| number(page, facts.target)),
    row("firmware.api.major", of!(firmware: Firmware<'_>, page => number(page, firmware.api.0))),
    row("firmware.api.minor", of!(firmware: Firmware<'_>, page => number(page, firmware.api.1))),
    row("firmware.origin.fork", of!(firmware: Firmware<'_>, page => text(page, firmware.origin))),
    row("firmware.origin.git", of!(firmware: Firmware<'_>, page => text(page, firmware.source))),
    row("radio.alive", |facts, page| yes(page, facts.radio.is_some())),
    row("radio.mode", radio!(radio, page => text(page, if radio.is_updating { "FUS" } else { "Stack" }))),
    row("radio.fus.major", radio!(radio, page => number(page, radio.updater[0]))),
    row("radio.fus.minor", radio!(radio, page => number(page, radio.updater[1]))),
    row("radio.fus.sub", radio!(radio, page => number(page, radio.updater[2]))),
    row("radio.fus.sram2b", radio!(radio, page => kilobytes(page, radio.updater_ram_2b.into()))),
    row("radio.fus.sram2a", radio!(radio, page => kilobytes(page, radio.updater_ram_2a.into()))),
    row("radio.fus.flash", radio!(radio, page => kilobytes(page, u16::from(radio.updater_flash) * 4))),
    row("radio.stack.type", radio!(radio, page => number(page, radio.kind))),
    row("radio.stack.major", radio!(radio, page => number(page, radio.stack[0]))),
    row("radio.stack.minor", radio!(radio, page => number(page, radio.stack[1]))),
    row("radio.stack.sub", radio!(radio, page => number(page, radio.stack[2]))),
    row("radio.stack.branch", radio!(radio, page => number(page, radio.stack[3]))),
    row("radio.stack.release", radio!(radio, page => number(page, radio.stack[4]))),
    row("radio.stack.sram2b", radio!(radio, page => kilobytes(page, radio.ram_2b.into()))),
    row("radio.stack.sram2a", radio!(radio, page => kilobytes(page, radio.ram_2a.into()))),
    row("radio.stack.sram1", radio!(radio, page => kilobytes(page, radio.ram_1.into()))),
    row("radio.stack.flash", radio!(radio, page => kilobytes(page, u16::from(radio.flash) * 4))),
    row("radio.ble.mac", radio!(radio, page => hex(page, &radio.address))),
    renamed(
        "enclave.keys.valid",
        "enclave_valid_keys",
        radio!(radio, page => radio.keys.is_some_and(|keys| number(page, keys.good))),
    ),
    row("enclave.valid", radio!(radio, page => radio.keys.is_some_and(|keys| yes(page, keys.is_all)))),
    row("system.debug", of!(settings: Settings, page => number(page, settings.is_debug))),
    row("system.lock", of!(settings: Settings, page => number(page, settings.is_locked))),
    row("system.orient", of!(settings: Settings, page => number(page, settings.is_left_handed))),
    row("system.sleep.legacy", of!(settings: Settings, page => number(page, settings.sleeps_lightly))),
    row("system.stealth", of!(settings: Settings, page => number(page, settings.is_silent))),
    row("system.heap.track", of!(settings: Settings, page => number(page, settings.heap_track as u8))),
    row("system.boot", of!(settings: Settings, page => number(page, settings.boot as u8))),
    row("system.locale.time", of!(settings: Settings, page => number(page, settings.hours as u8))),
    row("system.locale.date", of!(settings: Settings, page => number(page, settings.dates as u8))),
    row("system.locale.unit", of!(settings: Settings, page => number(page, settings.units as u8))),
    row("system.log.level", of!(settings: Settings, page => number(page, settings.log as u8))),
    row("protobuf.version.major", |_, page| number(page, 0u8)),
    row("protobuf.version.minor", |_, page| number(page, 25u8)),
];

pub(crate) const POWER: &[Row<Power>] = &[
    version(Form::Dots, "format.major", |_, page| number(page, 2u8)),
    version(Form::Dots, "format.minor", |_, page| number(page, 1u8)),
    version(Form::Old, "power.info.major", |_, page| number(page, 2u8)),
    version(Form::Old, "power.info.minor", |_, page| number(page, 1u8)),
    row("charge.level", |power, page| number(page, power.percent)),
    row("charge.state", |power, page| {
        text(
            page,
            match power.state {
                State::Charging => "charging",
                State::Charged => "charged",
                State::Discharging => "discharging",
            },
        )
    }),
    row("charge.voltage.limit", |power, page| number(page, power.charge_limit)),
    row("battery.voltage", |power, page| number(page, power.voltage)),
    row("battery.current", |power, page| signed(page, power.current)),
    row("battery.temp", |power, page| signed(page, power.celsius)),
    row("battery.health", |power, page| number(page, power.health)),
    row("capacity.remain", |power, page| number(page, power.remaining)),
    row("capacity.full", |power, page| number(page, power.full)),
    row("capacity.design", |power, page| number(page, power.design)),
];

/// Some bits of a register of the gauge.
macro_rules! bits {
    ($register:ident >> $shift:literal & $mask:literal) => {
        |power, page| power.gauge.is_some_and(|gauge| number(page, gauge.$register >> $shift & $mask))
    };
}

macro_rules! gauge {
    ($gauge:ident, $page:ident => $write:expr) => {
        |power, $page| power.gauge.is_some_and(|$gauge: Gauge| $write)
    };
}

pub(crate) const POWER_DEBUG: &[Row<PowerDebug>] = &[
    row("format.major", |_, page| number(page, 1u8)),
    row("format.minor", |_, page| number(page, 0u8)),
    row("charger.vbus", |power, page| number(page, power.charger[0])),
    row("charger.vsys", |power, page| number(page, power.charger[1])),
    row("charger.vbat", |power, page| number(page, power.charger[2])),
    row("charger.vreg", |power, page| number(page, power.charger[3])),
    row("charger.current", |power, page| number(page, power.charge_current)),
    row("charger.ntc", |power, page| number(page, power.charger_heat)),
    row("gauge.calmd", bits!(operation >> 0 & 1)),
    row("gauge.sec", bits!(operation >> 1 & 3)),
    row("gauge.edv2", bits!(operation >> 3 & 1)),
    row("gauge.vdq", bits!(operation >> 4 & 1)),
    row("gauge.initcomp", bits!(operation >> 5 & 1)),
    row("gauge.smth", bits!(operation >> 6 & 1)),
    row("gauge.btpint", bits!(operation >> 7 & 1)),
    row("gauge.cfgupdate", bits!(operation >> 10 & 1)),
    row("gauge.chginh", bits!(battery >> 8 & 1)),
    row("gauge.fc", bits!(battery >> 9 & 1)),
    row("gauge.otd", bits!(battery >> 10 & 1)),
    row("gauge.otc", bits!(battery >> 11 & 1)),
    row("gauge.sleep", bits!(battery >> 12 & 1)),
    row("gauge.ocvfail", bits!(battery >> 13 & 1)),
    row("gauge.ocvcomp", bits!(battery >> 14 & 1)),
    row("gauge.fd", bits!(battery >> 15 & 1)),
    row("gauge.dsg", bits!(battery >> 0 & 1)),
    row("gauge.sysdwn", bits!(battery >> 1 & 1)),
    row("gauge.tda", bits!(battery >> 2 & 1)),
    row("gauge.battpres", bits!(battery >> 3 & 1)),
    row("gauge.authgd", bits!(battery >> 4 & 1)),
    row("gauge.ocvgd", bits!(battery >> 5 & 1)),
    row("gauge.tca", bits!(battery >> 6 & 1)),
    row("gauge.rsvd", bits!(battery >> 7 & 1)),
    row("gauge.capacity.full", gauge!(gauge, page => number(page, gauge.full))),
    row("gauge.capacity.design", gauge!(gauge, page => number(page, gauge.design))),
    row("gauge.capacity.remain", gauge!(gauge, page => number(page, gauge.remaining))),
    row("gauge.state.charge", gauge!(gauge, page => number(page, gauge.percent))),
    row("gauge.state.health", gauge!(gauge, page => number(page, gauge.health))),
    row("gauge.voltage", gauge!(gauge, page => number(page, gauge.voltage))),
    row("gauge.current", gauge!(gauge, page => signed(page, gauge.current))),
    row("gauge.temperature", gauge!(gauge, page => signed(page, gauge.celsius))),
];
