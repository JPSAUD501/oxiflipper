// SPDX-License-Identifier: GPL-3.0-only

//! Scripts, pins and names against SWD Probe, each with the same chip on the wire. `tools/codes/debug` made the recorded
//! files.

#![allow(clippy::unwrap_used, reason = "a test that cannot go on has failed")]

mod chip;

use std::collections::HashMap;

use chip::{Chip, RAM};
use oxiflipper_golden::{Case, open, unquote};
use oxiflipper_swd::rom::{Component, Entry, Look, entry_address};
use oxiflipper_swd::script::{Ask, Reply, Said, Script, Tune};
use oxiflipper_swd::{
    DebugId, Designer, Finder, Found, Job, KNOCK, KNOCKS, LISTENED, MAKERS, PARTS, PortBase, PortClass, PortId,
    PortKind, Probe, Search, Unit, Want, access, maker, part,
};

/// A chip that was found and has power.
fn connect() -> (Chip, Probe) {
    let (mut chip, mut probe) = (Chip::new(), Probe::default());
    assert_eq!(chip.work(&mut probe, Job::Connect), Ok(0x2BA0_1477));
    assert_eq!(chip.work(&mut probe, Job::PowerUp), Ok(0xF000_0000));
    (chip, probe)
}

/// As SWD Probe writes it.
fn written(said: Said) -> Option<String> {
    Some(match said {
        Said::Word { value, .. } => format!("{value:08X}"),
        Said::Debug { value, .. } => format!("result: 0x{value:08X}"),
        Said::Port { port, register, value } => format!("AP{port} {register:02X}: {value:08X}"),
        Said::Register(_, value) => format!("0x{:08X}", value?),
        Said::Core(value) => format!("0x{value:08X}"),
        Said::Halted => "Core halted".to_owned(),
        Said::Stepped => "Core stepped".to_owned(),
        Said::Resumed => "Core continued".to_owned(),
        Said::Found { .. } | Said::Trouble(_) => return None,
    })
}

/// What a script does, line by line as it was recorded, with a chip that is busy so often before each word.
fn run(case: &Case, busy: u32) -> Vec<String> {
    let (is_yes, has_float) = case.get("setup").split_once(' ').unwrap();
    let files: HashMap<_, _> = case
        .all("script")
        .map(|script| {
            let (name, text) = script.split_at(script.find('"').unwrap());
            (format!("/ext/{}", name.trim()), unquote(text))
        })
        .collect();
    let (mut chip, probe) = connect();
    chip.busy = busy;
    if has_float == "0" {
        chip.coprocessors = 0;
    }

    let mut script = Script::file(probe, "/ext/a.swd").unwrap();
    let (mut lines, mut dump, mut clock) = (Vec::new(), None, 0);
    let mut reply = Reply::Nothing;
    loop {
        match script.next(core::mem::take(&mut reply)) {
            Ask::Pulses(pulses) => reply = Reply::Heard(chip.pulses(pulses)),
            Ask::Wait(wait) => lines.push(format!("wait: {wait}")),
            Ask::ClockDelay(delay) => clock = delay,
            Ask::File { path, from } => {
                let rest = files.get(path).map(|text| &text[from as usize..]);
                reply = rest.map_or(Reply::NoFile, |rest| Reply::Text(&rest[..rest.len().min(7)]));
            }
            Ask::Status(_) => {}
            Ask::Message { text, milliseconds, asks } => {
                lines.push(format!("message: {text}"));
                lines.push(format!("wait: {milliseconds}"));
                if asks {
                    lines.push(format!("asks: {text}"));
                    reply = if is_yes == "1" { Reply::Yes } else { Reply::No };
                }
            }
            Ask::Beep(tune) => lines.push(format!("beep: {}", u8::from(tune == Tune::Bad))),
            Ask::Create(path) => {
                dump = Some((path.to_owned(), Vec::new()));
                reply = Reply::Yes;
            }
            Ask::Append(bytes) => {
                dump.as_mut().unwrap().1.extend_from_slice(bytes);
                reply = Reply::Yes;
            }
            Ask::Said(said) => lines.extend(written(said).map(|text| format!("said: {text}"))),
            Ask::Failed { line, .. } => lines.push(format!("failed: {line}")),
            Ask::End(is_good) => {
                lines.push(format!("good: {}", u8::from(is_good)));
                break;
            }
        }
    }

    lines.push(format!("clock: {clock} {}", script.probe.habits.idle));
    for (place, word) in chip.ram.iter().enumerate().filter(|(_, word)| **word != 0) {
        lines.push(format!("ram: {:08x} {word:08x}", RAM as usize + place * 4));
    }
    lines.push(format!("core: {} {:08x} {:08x}", u8::from(chip.is_halted), chip.halting, chip.registers[15]));
    if let Some((path, bytes)) = dump {
        lines.push(format!("file: {path}"));
        let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        lines.extend((!hex.is_empty()).then(|| format!("bytes: {hex}")));
    }
    lines
}

#[test]
fn scripts_do_what_they_do_in_swd_probe() {
    // A chip that is busy stops SWD Probe, and here it is asked again.
    for busy in [0, 2] {
        for case in open("apps/swd_scripts").cases() {
            let recorded = case.fields().filter(|(key, _)| !matches!(*key, "setup" | "script")).map(|(key, value)| {
                // The registers come with their names, which are not ours.
                let value = if key == "said" && !value.starts_with("result") && value.contains("0x") {
                    value.rsplit(' ').next().unwrap()
                } else {
                    value
                };
                format!("{key}: {value}").trim_end().to_owned()
            });
            // It also waits after the last time that it tried, when nothing comes after it.
            let is_rest = |line: &String| line == "wait: 100";
            let recorded: Vec<_> = recorded.filter(|line| !is_rest(line)).collect();
            let ours: Vec<_> = run(case, busy).into_iter().filter(|line| !is_rest(line)).collect();
            assert_eq!(ours, recorded, "{} with a chip that is busy {busy} times", case.name());
        }
    }
}

#[test]
fn a_typed_line_is_done_at_once() {
    let (mut chip, probe) = connect();
    let mut script = Script::typed(probe);
    let mut type_line = |line: &str| {
        script.enter(line);
        let (mut reply, mut said) = (Reply::Nothing, Vec::new());
        loop {
            match script.next(core::mem::take(&mut reply)) {
                Ask::Pulses(pulses) => reply = Reply::Heard(chip.pulses(pulses)),
                Ask::Said(what) => said.push(what),
                Ask::Status(_) => {}
                Ask::End(is_good) => return (said, is_good),
                ask => panic!("{ask:?}"),
            }
        }
    };
    assert_eq!(type_line("mem_write 0x20000010 0x1234"), (vec![], true));
    assert_eq!(type_line("mem_read 0x20000010").0, [Said::Word { address: 0x2000_0010, value: 0x1234 }]);
    // One that nothing takes is an error, and so is one that says nothing.
    assert!(!type_line("mem_write 0x40000000 1").1);
    assert!(!type_line("mem_write 0x20000010").1);
    assert_eq!(type_line("mem_read 0x20000010").0, [Said::Word { address: 0x2000_0010, value: 0x1234 }]);
    let (found, is_good) = type_line("ap_scan");
    let port = |port, id, base: u32| Said::Found { port, id: PortId(id), base: Some(PortBase(base)) };
    assert_eq!((&found[..2], is_good), (&[port(0, 0x2477_0011, 0xE00F_F003), port(1, 0x4477_0001, !0)][..], true));
    // What is chosen stays so for the next line.
    assert!(type_line("ap_select 1").1);
    assert_eq!(type_line("ap_read 0xFC").0, [Said::Port { port: 1, register: 0xFC, value: 0x4477_0001 }]);
}

/// The eight pins, of which two touch the chip.
struct Pins {
    chip: Chip,
    clock: u8,
    data: u8,
    last: bool,
}

impl Pins {
    /// What a pin has, when the clocks and the data pins have these.
    fn level(&self, pin: u8, clocks: u8, data: u8, clock_level: bool, bit: bool) -> bool {
        match pin {
            _ if clocks >> pin & 1 == 1 => clock_level,
            _ if data >> pin & 1 == 1 && !bit => false,
            _ if pin == self.data => self.chip.out.unwrap_or(true),
            _ => true,
        }
    }

    /// One pulse, and what all pins had before the clock went up again.
    fn pulse(&mut self, clocks: u8, data: u8, bit: bool) -> u8 {
        let mut heard = 0;
        for clock_level in [false, true] {
            let clock = self.level(self.clock, clocks, data, clock_level, bit);
            if clock && !core::mem::replace(&mut self.last, clock) {
                self.chip.edge(self.level(self.data, clocks, data, clock_level, bit));
            }
            self.last = clock;
            if !clock_level {
                heard = (0..8).fold(0, |all, pin| all | u8::from(self.level(pin, clocks, data, false, bit)) << pin);
            }
        }
        heard
    }

    fn look(&mut self, finder: &mut Finder, now: u32) -> Option<Found> {
        let turn = finder.next_try(now);
        for place in 0..KNOCKS {
            self.pulse(turn.clocks, turn.data, KNOCK[place / 8] >> (place % 8) & 1 == 1);
        }
        self.pulse(turn.clocks, turn.data, true);
        let heard: [u8; LISTENED] = core::array::from_fn(|_| self.pulse(turn.clocks, turn.data, true));
        finder.heard(now, &heard)
    }
}

#[test]
fn any_two_pins_are_found() {
    let golden = open("apps/swd_chips");
    let cases: Vec<_> = golden.cases().iter().filter(|case| case.name().starts_with("find")).collect();
    assert_eq!(cases.len(), 56);
    for case in cases {
        let pins: Vec<u8> = case.name().split(' ').skip(1).map(|pin| pin.parse().unwrap()).collect();
        let mut pins = Pins { chip: Chip::new(), clock: pins[0], data: pins[1], last: true };
        let mut finder = Finder::new();
        let found = (0..12).find_map(|now| pins.look(&mut finder, now * 40).filter(|found| found.clock.is_some()));
        let found = found.unwrap_or_else(|| panic!("{}: nothing", case.name()));
        assert_eq!(format!("1 {} {}", found.clock.unwrap(), found.data), case.get("pins"));
        assert_eq!(format!("{:08x}", found.id.0), case.get("id"));

        // It is still there for a while when the needles slip.
        pins.chip.is_missing = true;
        assert!(pins.look(&mut finder, 2000).is_some());
        assert_eq!(pins.look(&mut finder, 4000), None);
    }
}

/// What SWD Probe says about a unit.
fn described(unit: Unit) -> &'static [&'static str] {
    match unit {
        Unit::SystemControl => &["(System Control Space)"],
        Unit::InstrumentationTrace => &["(Instrumentation Trace Module)", "(Instrumentation Trace Macrocell)"],
        Unit::Watchpoints => &["(Data Watchpoint and Trace)"],
        Unit::FlashPatch => &["(Flash Patch and Breakpoint)"],
        Unit::Breakpoints => &["(Breakpoint Unit)"],
        Unit::EmbeddedTrace => &["(Embedded Trace)", "(Denver Embedded Trace)"],
        Unit::Timestamps => &["(Timestamp Generator)"],
        Unit::RomTable => &["(ROM Table)"],
        Unit::InterruptController => &["(Generic Interrupt Controller)"],
        Unit::InterruptDistributor => &["(Distributor)"],
        Unit::InterruptRedistributor => &["(Redistributor)"],
        Unit::RomTableV8 => &["(v8 Memory Map ROM Table)"],
        Unit::RomTableV7 => &["(v7 Memory Map ROM Table)"],
        Unit::PrivateRomTable => &["(Private Peripheral Bus ROM Table)"],
        Unit::CrossTrigger => &["(Cross Trigger)"],
        Unit::TraceBuffer => &["(Trace Buffer)", "(Embedded Trace Buffer)"],
        Unit::TraceFunnel => &["(Trace Funnel)"],
        Unit::TraceReplicator => &["(Advanced Trace Bus Replicator)", "(Trace Replicator)"],
        Unit::TracePort => &["(Trace Port Interface Unit)"],
        Unit::SingleWireOutput => &["(Single Wire Output)"],
        Unit::BusTrace => &["(AHB Trace Macrocell)"],
        Unit::MicroTraceBuffer => &["(Micro Trace Buffer)"],
        Unit::ProgramTrace => &["(Program Trace Macrocell)"],
        Unit::TraceMemory => &["(Trace Memory Controller)"],
        Unit::SystemTrace => &["(System Trace Macrocell)"],
        Unit::Performance => &["(Performance Monitor Unit)", "(Performance Monitoring Unit)"],
        Unit::PowerRequests => &["(Granular Power Requester)"],
        Unit::PerformanceTriggerTrace => &["(Performance Monitor Unit/Cross Trigger/ETM)"],
        Unit::Apb4Port => &["(APB4 Memory Access Port)"],
        Unit::Ahb5Port => &["(AHB5 Memory Access Port)"],
        Unit::AxiPort => &["(AXI Memory Access Port)"],
        Unit::PortAdapter => &["(Access Port v1 Adapter)"],
        Unit::JtagPort => &["(JTAG Access Port)"],
        Unit::TraceRouter => &["(Embedded Trace Router/Streamer)"],
        Unit::TraceFifo => &["(Embedded Trace FIFO)"],
        Unit::AddressTranslation => &["(Address Translation Unit)"],
        Unit::Debug => &["(Debug Unit)"],
        Unit::SystemDebugTrace => &["(System Debug Trace Interface)"],
        Unit::Unnamed => &[""],
        Unit::Processor => &["(CPU)"],
        Unit::QualcommComponent => &["(Qualcomm Designed CoreSight Component v1)"],
    }
}

#[test]
fn a_chip_says_what_is_inside() {
    let (mut chip, mut probe) = connect();
    let base = chip.work(&mut probe, Job::ReadPort { port: 0, register: access::BASE }).unwrap();
    let base = PortBase(base).address().unwrap();
    let mut read = |address| chip.work(&mut probe, Job::ReadWord { port: 0, address }).unwrap();
    let mut parts = vec![base];
    for place in 0.. {
        match Entry::new(base, read(entry_address(base, place))) {
            Entry::At(address) => parts.push(address),
            Entry::Missing => {}
            Entry::End => break,
        }
    }
    let mut look = |address| {
        let (mut look, mut word) = (Look::new(address), 0);
        loop {
            match look.next(word) {
                Want::Read(address) => word = read(address),
                Want::Write { .. } => panic!("nothing is to be written"),
                Want::Done(component) => return component.unwrap(),
            }
        }
    };
    let ours: Vec<(u32, Component)> = parts.into_iter().map(|address| (address, look(address))).collect();

    let golden = open("apps/swd_chips");
    let case = golden.cases().iter().find(|case| case.name() == "inside").unwrap();
    assert_eq!(format!("{base:08x}"), case.get("base"));
    assert_eq!(case.all("part").count(), ours.len());
    for ((address, component), recorded) in ours.into_iter().zip(case.all("part")) {
        let part = component.part().unwrap();
        let line = format!("{address:08x} {} {} | ", u8::from(component.is_list()), part.name);
        let description = recorded.strip_prefix(&line).unwrap_or_else(|| panic!("{line} is not {recorded}"));
        assert!(described(part.unit).contains(&description), "{recorded}");
    }
}

#[test]
fn numbers_have_the_names_of_swd_probe() {
    let golden = open("apps/swd_chips");
    let case = golden.cases().iter().find(|case| case.name() == "names").unwrap();
    assert_eq!(case.all("part").count(), PARTS.len());
    for recorded in case.all("part") {
        let (numbers, names) = recorded.split_at(8);
        let (name, description) = names.split_once(" |").unwrap();
        let designer = Designer(u16::from_str_radix(&numbers[..3], 16).unwrap());
        let ours = part(designer, u16::from_str_radix(&numbers[4..7], 16).unwrap()).unwrap();
        assert_eq!(ours.name, name.trim());
        assert!(described(ours.unit).contains(&description.trim()), "{recorded}");
    }
    for recorded in case.all("maker") {
        let (number, name) = recorded.split_once(' ').unwrap();
        let designer = Designer(u16::from_str_radix(number, 16).unwrap());
        assert_eq!(maker(designer), Some(name));
        let mut search = Search::new(designer);
        let _ = MAKERS.as_bytes().chunks(100).try_for_each(|piece| search.feed(piece));
        assert_eq!(search.name(), Some(name));
    }
}

/// The identities that the page of SWD Probe shows as examples.
#[test]
fn an_identity_is_read_field_by_field() {
    for (id, part, revision) in
        [(0x1BA0_1477, 0xBA, 1), (0x2BA0_1477, 0xBA, 2), (0x0BB1_1477, 0xBB, 0), (0x0BC1_1477, 0xBC, 0)]
    {
        let id = DebugId(id);
        assert_eq!((id.part(), id.revision(), id.version()), (part, revision, 1));
        assert_eq!(id.designer(), Designer::ARM);
    }
    assert_eq!(maker(Designer::ARM), Some("ARM Ltd"));
    let port = PortId(0x2477_0011);
    assert_eq!((port.revision(), port.designer(), port.variant()), (2, Designer::ARM, 1));
    assert_eq!((port.class(), port.kind()), (PortClass::Memory, PortKind::Ahb3));
}
