// SPDX-License-Identifier: GPL-3.0-only

//! What a computer sends and gets back, against Free-DAP as DAP Link has it. `tools/codes/debug` made the recorded file,
//! and says what its signs mean.

#![allow(clippy::unwrap_used, reason = "a test that cannot go on has failed")]

use oxiflipper_golden::{Case, open};
use oxiflipper_swd::Pulses;
use oxiflipper_swd::dap::{Ask, Dap, Light, Names, Port, Version, pin, usb};

const NAMES: Names<'static> = Names { maker: "Flipper Zero", product: "Generic CMSIS-DAP Adapter", serial: "DAP_Test" };

/// Where a part of a JTAG chain goes from each of its states, with TMS low and high. It begins with the reset, and then
/// come the rest, the seven states of the data and the seven of the instruction.
const STATES: [[usize; 2]; 16] = [
    [1, 0],
    [1, 2],
    [3, 9],
    [4, 5],
    [4, 5],
    [6, 8],
    [6, 7],
    [4, 8],
    [1, 2],
    [10, 0],
    [11, 12],
    [11, 12],
    [13, 15],
    [13, 14],
    [11, 15],
    [1, 2],
];
/// The states in which a part takes over what came.
const UPDATES: [usize; 2] = [8, 15];

/// The wire as it was recorded.
struct Wire<'a> {
    signs: std::str::Bytes<'a>,
    port: Port,
    tdi: bool,
    state: usize,
}

impl Wire<'_> {
    /// Checks what we do, and says what was heard.
    fn pulses(&mut self, pulses: Pulses) -> u64 {
        let count = match pulses {
            Pulses::Drive { count, .. } | Pulses::Listen { count } | Pulses::Shift { count, .. } => count,
        };
        assert!((1..=64).contains(&count), "{pulses:?}");
        (0..count).fold(0, |heard, place| heard | u64::from(self.pulse(pulses, place)) << place)
    }

    fn pulse(&mut self, pulses: Pulses, place: u8) -> bool {
        let sign = self.signs.next().unwrap_or_else(|| panic!("there were no more pulses, and not {pulses:?}"));
        let is_one = |bits: u64| bits >> place & 1 == 1;
        match (self.port, pulses) {
            (Port::Swd, Pulses::Drive { bits, .. }) => {
                assert_eq!(sign, if is_one(bits) { b'1' } else { b'0' }, "{pulses:?} at {place}");
                false
            }
            (Port::Swd, Pulses::Listen { .. }) => {
                assert!(matches!(sign, b'l' | b'h'), "{} at {place} of {pulses:?}", sign as char);
                sign == b'h'
            }
            (Port::Jtag, Pulses::Drive { bits, .. }) => {
                self.check(sign, is_one(bits), pulses, place);
                false
            }
            (Port::Jtag, Pulses::Shift { tms, tdi, .. }) => {
                self.tdi = is_one(tdi);
                self.check(sign, tms, pulses, place);
                sign & 4 == 4
            }
            _ => panic!("{pulses:?} on {:?}", self.port),
        }
    }

    fn check(&mut self, sign: u8, tms: bool, pulses: Pulses, place: u8) {
        assert_eq!(sign & 1 == 1, tms, "TMS of {pulses:?} at {place}");
        // Free-DAP lifts TDI one pulse after us when it goes to rest, where nobody looks at it.
        if !UPDATES.contains(&self.state) {
            assert_eq!(sign & 2 == 2, self.tdi, "TDI of {pulses:?} at {place}");
        }
        self.state = STATES[self.state][usize::from(tms)];
    }
}

fn replay(case: &Case, version: Version) {
    let mut dap = Dap::new(NAMES);
    let mut fields = case.fields().filter(|(key, _)| *key != "chip").peekable();
    let mut wire = Wire { signs: "".bytes(), port: Port::Swd, tdi: true, state: 0 };
    while let Some((_, packet)) = fields.next_if(|(key, _)| *key == "request") {
        let mut events = Vec::new();
        while let Some(event) = fields.next_if(|(key, _)| !matches!(*key, "wire" | "answer")) {
            // The protocol has two lights, and what is said about others goes nowhere.
            if !event.1.starts_with("2 ") {
                events.push(format!("{}: {}", event.0, event.1));
            }
        }
        wire.signs = fields.next_if(|(key, _)| *key == "wire").map_or("", |(_, signs)| signs).bytes();
        let answer = fields.next().map(|(_, answer)| hex(answer)).unwrap();

        let mut request = hex(packet);
        let mut expected = answer;
        if version == Version::V1 {
            request.resize(64, 0);
            expected.resize(64, 0);
        }
        dap.take(version, &request);
        let mut happened = Vec::new();
        let mut heard = 0;
        loop {
            match dap.next(core::mem::take(&mut heard)) {
                Ask::Pulses(pulses) => heard = wire.pulses(pulses),
                Ask::Wait(wait) => happened.push(format!("wait: {wait}")),
                Ask::Connect(port) => {
                    (wire.port, wire.tdi) = (port, true);
                    happened.push(format!("connect: {}", port as u8));
                }
                Ask::Disconnect => happened.push("connect: 0".to_owned()),
                Ask::Light(light, is_on) => {
                    happened.push(format!("light: {} {}", u8::from(light == Light::Running), u8::from(is_on)));
                }
                Ask::Restart => happened.push("restart: 1".to_owned()),
                Ask::Clock(clock) => assert_eq!(clock, 4_000_000),
                ask @ Ask::Pins { .. } => panic!("{ask:?}"),
                Ask::Answer(answer) => {
                    assert_eq!(answer, expected, "{} of {}", packet, case.name());
                    break;
                }
            }
        }
        assert_eq!(happened, events, "{packet} of {}", case.name());
        assert_eq!(wire.signs.len(), 0, "{packet} of {}: there were more pulses", case.name());
    }
    assert!(fields.next().is_none());
}

fn hex(digits: &str) -> Vec<u8> {
    (0..digits.len()).step_by(2).map(|at| u8::from_str_radix(&digits[at..at + 2], 16).unwrap()).collect()
}

#[test]
fn packets_are_answered_as_free_dap_does() {
    for case in open("apps/dap").cases().iter().filter(|case| case.name() != "usb") {
        replay(case, Version::V2);
        replay(case, Version::V1);
    }
}

#[test]
fn the_computer_sees_the_device_of_dap_link() {
    let golden = open("apps/dap");
    let case = golden.cases().iter().find(|case| case.name() == "usb").unwrap();
    assert_eq!(usb::DEVICE[..], case.hex("device"));
    // It leaves out which interface has the data of the serial port, and so says that it is the first one.
    let mut configuration = case.hex("configuration");
    let calls = configuration.windows(5).position(|bytes| bytes == [5, 0x24, 1, 0, 0]).unwrap();
    configuration[calls + 4] = 3;
    assert_eq!(usb::CONFIGURATION[..], configuration);
    assert_eq!(usb::REPORT[..], case.hex("report"));
    assert_eq!(usb::CAPABILITIES[..], case.hex("capabilities"));
    assert_eq!(usb::WINDOWS[..], case.hex("windows"));
}

/// Everything that is asked for until the answer, with a chip that is not there.
fn answer(dap: &mut Dap<'_>, packet: &[u8]) -> (Vec<String>, Vec<u8>) {
    dap.take(Version::V2, packet);
    let mut asks = Vec::new();
    loop {
        match dap.next(!0) {
            Ask::Answer(answer) => return (asks, answer.to_vec()),
            ask => asks.push(format!("{ask:?}")),
        }
    }
}

#[test]
fn what_free_dap_gets_wrong_is_right() {
    let mut dap = Dap::new(NAMES);
    let (asks, reset) = answer(&mut dap, &[0x0A]);
    let pins = |levels| format!("{:?}", Ask::Pins { levels, chosen: pin::RESET, wait: 0 });
    assert_eq!((asks.first(), asks.last()), (Some(&pins(0)), Some(&pins(pin::RESET))));
    assert_eq!(reset, [0x0A, 0x00, 0x01]);

    let (asks, pins) = answer(&mut dap, &[0x10, 0x80, 0xA0, 0x40, 0x42, 0x0F, 0x00]);
    assert_eq!(asks, [format!("{:?}", Ask::Pins { levels: 0x80, chosen: 0x80, wait: 1_000_000 })]);
    assert_eq!(pins, [0x10, pin::ALL]);

    assert_eq!(answer(&mut dap, &[0x11, 0, 0, 0, 0]), (vec![], vec![0x11, 0xFF]));
    let mut whole = [0xFF; 34];
    whole[..2].copy_from_slice(&[0x12, 0]);
    assert_eq!(answer(&mut dap, &whole).0.len(), 4);

    // The word that should be written is not there, and nothing is written.
    answer(&mut dap, &[0x02, 1]);
    assert_eq!(answer(&mut dap, &[0x05, 0, 1, 0x08, 0xF0]), (vec![], vec![0x05, 0, 0]));
}

#[test]
fn a_computer_that_does_not_wait_any_longer_gets_its_answer() {
    let mut dap = Dap::new(NAMES);
    answer(&mut dap, &[0x02, 1]);
    dap.take(Version::V2, &[0x05, 0, 1, 0x02]);
    // The chip is always busy.
    let mut heard = 0;
    for pulse in 0.. {
        assert!(pulse < 100);
        if pulse == 20 {
            assert!(Dap::is_stop(&[0x07]));
            dap.stop();
        }
        match dap.next(heard) {
            Ask::Answer(answer) => {
                assert_eq!((pulse > 20, answer), (true, &[0x05, 0, 2][..]));
                break;
            }
            Ask::Pulses(Pulses::Listen { count: 4 }) => heard = 2 << 1,
            _ => heard = 0,
        }
    }
}
