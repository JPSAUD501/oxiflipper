// SPDX-License-Identifier: GPL-3.0-only

//! The remotes that always send the same, and the sensors, lamps and blinds that do.

use oxiflipper_signal::Crc;
use oxiflipper_subghz::{Action, Alert, Channel, Code, Device, Event, Fact, Model, Protocol, State, Switch, Switches};

use super::harness::{Tested, find};

/// The only fact of its kind, if there is one.
macro_rules! any {
    (Serial in $facts:expr) => {
        find($facts, |fact| if let Fact::Serial(serial) = *fact { Some(serial.get()) } else { None })
    };
    ($fact:ident in $facts:expr) => {
        find($facts, |fact| if let Fact::$fact(value) = *fact { Some(value) } else { None })
    };
}

macro_rules! the {
    ($fact:ident in $facts:expr) => {
        any!($fact in $facts).expect("it has one")
    };
}

fn title(code: &Code) -> String {
    format!("{} {}bit\r\n", code.protocol().name(), code.bits())
}

fn short_title(code: &Code) -> String {
    format!("{} {}b\r\n", code.protocol().name(), code.bits())
}

/// Upstream shows a 0 where there is none.
fn button(facts: &[Fact]) -> (u8, Option<Action>) {
    let is_it = |fact: &Fact| if let Fact::Button(button, action) = *fact { Some((button, action)) } else { None };
    find(facts, is_it).unwrap_or_default()
}

fn state(facts: &[Fact], which: State) -> u8 {
    let is_it = |fact: &Fact| if let Fact::State(state, is) = *fact { (state == which).then_some(is) } else { None };
    find(facts, is_it).expect("it has one").into()
}

fn checksum(facts: &[Fact]) -> (u8, Option<bool>) {
    let is_it = |fact: &Fact| if let Fact::Checksum(sum, is_right) = *fact { Some((sum, is_right)) } else { None };
    find(facts, is_it).expect("it has one")
}

/// A number in two halves, as it is written where the first one is not filled up.
fn halves(number: u64) -> String {
    format!("0x{:X}{:08X}", number >> 32, number as u32)
}

/// A row of switches with two positions.
fn row(switches: Switches) -> String {
    let letter = |switch| match switches.position(switch) {
        Some(Switch::On) => '1',
        Some(Switch::Off) => '0',
        _ => 'x',
    };
    (0..switches.count).map(letter).collect()
}

/// Which of the switches are in one of three positions.
fn row_of(switches: Switches, position: Switch) -> String {
    let letter = |switch| if switches.position(switch) == Some(position) { '*' } else { '_' };
    (0..switches.count).map(letter).collect()
}

fn rows(switches: Switches) -> String {
    let [on, middle, off] = [Switch::On, Switch::Middle, Switch::Off].map(|position| row_of(switches, position));
    format!("  +:   {on}\r\n  o:   {middle}\r\n  -:   {off}\r\n")
}

/// The buttons that are down, as a chip with four of them has them.
fn held(buttons: u8) -> String {
    (0..4).filter(|button| buttons >> button & 1 == 1).map(|button| format!("B{} ", button + 1)).collect()
}

fn princeton(code: &Code, facts: &[Fact]) -> String {
    let button = match button(facts).0 {
        button @ (0xF3 | 0xFC) => format!("{:02X} (8b)", button & 0xF),
        button @ (0x30 | 0xC0) => format!("{button:02X} (8b)"),
        button => format!("{button:X} (4b)"),
    };
    format!(
        "{}Key:0x{:08X}\r\nYek:0x{:08X}\r\nSn:0x{:05X} Btn:{button}\r\nTe:{}us  GT:Te*{}\r\n",
        title(code),
        code.key(),
        code.reversed(),
        the!(Serial in facts),
        the!(Pulse in facts),
        the!(Guard in facts),
    )
}

fn ansonic(code: &Code, facts: &[Fact]) -> String {
    let switches = row(the!(Switches in facts));
    format!("{}Key:{:03X}\r\nBtn:{:X}\r\nDIP:{switches}\r\n", title(code), code.key(), button(facts).0)
}

fn bett(code: &Code, facts: &[Fact]) -> String {
    format!("{}Key:{:05X}\r\n{}", title(code), code.key(), rows(the!(Switches in facts)))
}

fn came(code: &Code, facts: &[Fact]) -> String {
    let model = any!(Model in facts);
    let name = match model {
        Some(Model::Airforce) => "Airforce",
        Some(Model::Prastel) => "Prastel",
        _ => code.protocol().name(),
    };
    // It only has room for the lowest 32 bits.
    let (key, reversed) = (code.key() as u32, code.reversed() as u32);
    format!("{name} {}bit\r\nKey:0x{key:08X}\r\nYek:0x{reversed:08X}\r\n", code.bits())
}

fn cham_code(code: &Code, facts: &[Fact]) -> String {
    let switches = row(the!(Switches in facts));
    let (key, reversed) = (code.key(), code.reversed());
    format!("{}Key:0x{key:03X}\r\nYek:0x{reversed:03X}\r\nDIP:{switches}\r\n", short_title(code))
}

fn clemsa(code: &Code, facts: &[Fact]) -> String {
    let switches = rows(the!(Switches in facts));
    format!("{}Key:{:05X}   Btn {:X}\r\n{switches}", title(code), code.key(), button(facts).0)
}

fn doitrand(code: &Code, facts: &[Fact]) -> String {
    let switches = row(the!(Switches in facts));
    format!("{}Key:{:010X}\r\nBtn:{:X}\r\nDIP:{switches}\r\n", title(code), code.key(), button(facts).0)
}

fn dooya(code: &Code, facts: &[Fact]) -> String {
    let action = match button(facts).1 {
        Some(Action::UpLong) => "Up_Long",
        Some(Action::UpShort) => "Up_Short",
        Some(Action::DownLong) => "Down_Long",
        Some(Action::DownShort) => "Down_Short",
        Some(Action::Stop) => "Stop",
        Some(Action::UpDown) => "Up+Down",
        Some(Action::UpStop) => "Up+Stop",
        Some(Action::DownStop) => "Down+Stop",
        Some(Action::Program) => "P2",
        _ => "Unknown",
    };
    let channel = match the!(Channel in facts) {
        Channel::Number(channel) => channel.to_string(),
        _ => "Single".to_owned(),
    };
    let serial = the!(Serial in facts);
    format!("{}Key:0x{:010X}\r\nSn:0x{serial:08X}\r\nBtn:{action}\r\nCh:{channel}\r\n", title(code), code.key())
}

fn elplast(code: &Code, _: &[Fact]) -> String {
    format!("{}Key: 0x{:05X}\r\nYek: 0x{:05X}", short_title(code), code.key(), code.reversed())
}

fn feron(code: &Code, facts: &[Fact]) -> String {
    let (serial, command) = (the!(Serial in facts), the!(Command in facts));
    let title = short_title(code);
    format!("{title}Key: 0x{:08X}\r\nSerial: 0x{serial:04X}\r\nCommand: 0x{command:04X}\r\n", code.key())
}

fn gang_qi(code: &Code, facts: &[Fact]) -> String {
    let (button, action) = button(facts);
    let action = match action {
        Some(Action::LeaveSettings) => "Exit settings".to_owned(),
        Some(Action::SetVolume) => "Volume setting".to_owned(),
        Some(Action::SetVibration) => "Vibro sens. setting".to_owned(),
        Some(Action::Settings) => "Settings mode".to_owned(),
        Some(Action::SetRingtone) => "Ringtone setting".to_owned(),
        Some(Action::Ring) => "Ring".to_owned(),
        Some(Action::Alarm) => "Alarm".to_owned(),
        Some(Action::Arm) => "Arm".to_owned(),
        Some(Action::Disarm) => "Disarm".to_owned(),
        _ if button == 0 => "Unknown".to_owned(),
        _ => format!("0x{button:X}"),
    };
    let serial = the!(Serial in facts);
    // It shows the two that a receiver takes, and not the one that came.
    let sums = [
        0xF8 - (serial >> 10) as i32 - (serial >> 2) as i32 - button as i32,
        (serial >> 10) as i32 + (serial >> 2) as i32 + button as i32 + 0xD2,
    ];
    let [first, second] = sums.map(|sum| sum as u8);
    let (sum, is_right) = checksum(facts);
    assert_eq!(is_right, Some(sum == first || sum == second));
    format!(
        "{}Key: {}\r\nSerial: 0x{serial:05X}\r\nSum: 0x{first:02X}   Sum2: 0x{second:02X}\r\nBtn: 0x{button:X} - {action}\r\n",
        short_title(code),
        halves(code.key()),
    )
}

fn gate_tx(code: &Code, facts: &[Fact]) -> String {
    let serial = the!(Serial in facts);
    format!("{}Key:{:06X}\r\nSn:{serial:05X}  Btn:{:X}\r\n", title(code), code.key(), button(facts).0)
}

fn hay21(code: &Code, facts: &[Fact]) -> String {
    let (button, action) = button(facts);
    let action = match action {
        Some(Action::OnOff) => "On/Off",
        Some(Action::Mode) => "Mode",
        Some(Action::Hold) => "Hold",
        _ => "Unknown",
    };
    format!(
        "Hay21 - {}bit\r\nKey:0x{:06X}\r\nSerial:0x{:02X}\r\nBtn:0x{button:X} - {action}\r\nCnt:{:X}\r\n",
        code.bits(),
        code.key(),
        the!(Serial in facts),
        the!(Counter in facts),
    )
}

fn hollarm(code: &Code, facts: &[Fact]) -> String {
    let (button, action) = button(facts);
    let action = match action {
        Some(Action::Disarm) => "Disarm".to_owned(),
        Some(Action::Arm) => "Arm".to_owned(),
        Some(Action::RingOrAlarm) => "Ringtone/Alarm".to_owned(),
        Some(Action::Ring) => "Ring".to_owned(),
        Some(Action::Settings) => "Settings mode".to_owned(),
        Some(Action::LeaveSettings) => "Exit settings".to_owned(),
        Some(Action::SetVibration) => "Vibro sens. setting".to_owned(),
        Some(Action::SetVolume) => "Volume setting".to_owned(),
        _ if button == 0 => "Unknown".to_owned(),
        _ if button == 0xC => "Not used\n(in settings)".to_owned(),
        _ => format!("0x{button:X}"),
    };
    let (title, key, serial, (sum, _)) = (short_title(code), code.key(), the!(Serial in facts), checksum(facts));
    format!("{title}Key: 0x{key:010X}\r\nSerial: 0x{serial:06X}  Sum: {sum:02X}\r\nBtn: 0x{button:X} - {action}\r\n")
}

fn holtek(code: &Code, facts: &[Fact]) -> String {
    let (button, action) = button(facts);
    let action = match action {
        Some(Action::On) => "ON\r\n",
        Some(Action::Off) => "OFF\r\n",
        _ => "",
    };
    let serial = any!(Serial in facts).unwrap_or(0);
    format!("{}Key:{}\r\nSn:0x{serial:05X} Btn:{button} {action}", title(code), halves(code.key()))
}

fn holtek_ht12x(code: &Code, facts: &[Fact]) -> String {
    let (buttons, switches) = (held(the!(Buttons in facts)), row(the!(Switches in facts)));
    let (title, pulse) = (short_title(code), the!(Pulse in facts));
    format!("{title}Key:0x{:03X}\r\nBtn: {buttons}\r\nDIP:{switches}\r\nTe:{pulse}us\r\n", code.key())
}

fn honeywell(code: &Code, facts: &[Fact]) -> String {
    let device = any!(Device in facts);
    let device = match device {
        Some(Device::Doorbell) => "Doorbell",
        Some(Device::Motion) => "PIR-Motion",
        _ => "Unknown",
    };
    let alert = match the!(Alert in facts) {
        Alert::Normal => "Normal",
        Alert::High => "High",
        Alert::Full => "Full",
    };
    format!(
        "{}Key:{}\r\nSn:0x{:05X}\r\nDT:{device}  Al:{alert}\r\nSK:{} R:{} LBat:{}\r\n",
        title(code),
        halves(code.key()),
        the!(Serial in facts),
        state(facts, State::SecretKnock),
        state(facts, State::Relayed),
        state(facts, State::LowBattery),
    )
}

fn honeywell_sec(code: &Code, facts: &[Fact]) -> String {
    let Channel::Number(channel) = the!(Channel in facts) else { panic!("it is a number") };
    let is = |which| state(facts, which);
    format!(
        "Honeywell Sec\r\n{}bit  Sn:{:07}  Ch:{channel}\r\nLowBat:{}  HB: {}  Cont: {}\r\nKey:{:016X}\r\n\
         State: L1:{}  L2:{}  L3:{}  L4:{}",
        code.bits(),
        the!(PrintedSerial in facts),
        is(State::LowBattery),
        is(State::Heartbeat),
        if is(State::Open) == 1 { "open" } else { "closed" },
        code.key(),
        is(State::Open),
        is(State::ReedOpen),
        is(State::Alarm),
        is(State::Tampered),
    )
}

fn hormann_hsm(code: &Code, facts: &[Fact]) -> String {
    format!("Hormann HSM\r\n{}bit\r\nKey:0x{:011X}\r\nBtn:0x{:X}\r\n", code.bits(), code.key(), button(facts).0)
}

fn ido(code: &Code, facts: &[Fact]) -> String {
    format!(
        "{}Key:{}\r\nFix:{:06X} \r\nHop:{:06X} \r\nSn:{:05X} Btn:{:X}\r\n",
        title(code),
        halves(code.key()),
        the!(Fixed in facts),
        the!(Hopping in facts),
        the!(Serial in facts),
        button(facts).0,
    )
}

fn intertechno_v3(code: &Code, facts: &[Fact]) -> String {
    let dim = any!(Dim in facts);
    let says = match (the!(Channel in facts), dim) {
        // It does not say that a brightness is for all of them.
        (Channel::Number(channel), Some(dim)) => format!("Ch:{channel:04b} Dimm:{dim}%"),
        (_, Some(dim)) => format!("Ch:0000 Dimm:{dim}%"),
        (channel, None) => {
            let action = if button(facts).1 == Some(Action::On) { "On" } else { "Off" };
            match channel {
                Channel::Number(channel) => format!("Ch:{channel:04b} Btn:{action}"),
                _ => format!("Ch: All Btn:{action}"),
            }
        }
    };
    let serial = the!(Serial in facts);
    format!("Intertechno {}b\r\nKey:0x{:08X}\r\nSn:{serial:07X}\r\n{says}\r\n", code.bits(), code.key())
}

fn legrand(code: &Code, facts: &[Fact]) -> String {
    format!("{}Key:0x{:05X}\r\nTe:{}us\r\n", title(code), code.key(), the!(Pulse in facts))
}

fn linear(code: &Code, facts: &[Fact]) -> String {
    let switches = the!(Switches in facts);
    // The first switch is the highest bit of the number.
    let number = switches.on.reverse_bits() >> 6;
    format!("{}Key:0x{number:03X}\r\nYek:0x{:03X}\r\nDIP:{}\r\n", title(code), switches.on, row(switches))
}

fn linear_delta3(code: &Code, facts: &[Fact]) -> String {
    format!("{}Key:0x{:X}\r\nDIP:{}\r\n", title(code), code.key(), row(the!(Switches in facts)))
}

fn magellan(code: &Code, facts: &[Fact]) -> String {
    let what = the!(Command in facts);
    let device = any!(Device in facts);
    let device = match device {
        Some(Device::Door) => "Door",
        Some(Device::Motion) => "Motion",
        Some(Device::Smoke) => "Smoke Alarm",
        Some(Device::Remote(1)) => "REM1",
        Some(Device::Remote(2)) => "REM2",
        _ if what >> 4 == 0 => "Nothing",
        _ => "Unknown",
    };
    let event = any!(Event in facts);
    let event = match event {
        Some(Event::Sealed) => "Sealed",
        Some(Event::Alarm) => "Alarm",
        Some(Event::Tamper) => "Tamper",
        Some(Event::AlarmAndTamper) => "Alarm + Tamper",
        Some(Event::Reset) => "Reset",
        Some(Event::LowBattery) => "LowBatt",
        Some(Event::BatteryGood) => "BattOk",
        Some(Event::Learn) => "Learn",
        Some(Event::Arm) => "Arm1",
        Some(Event::Off) => "Off1",
        Some(Event::Button(1)) => "Btn1",
        Some(Event::Button(2)) => "Btn2",
        Some(Event::Button(3)) => "Btn3",
        _ => "Unknown",
    };
    let (title, serial) = (title(code), the!(PrintedSerial in facts));
    format!("{title}Key:0x{:08X}\r\nSn:{serial:06}, Event:0x{what:02X}\r\nStat:{device} - {event}", code.key())
}

fn marantec(code: &Code, facts: &[Fact]) -> String {
    let (sum, is_right) = checksum(facts);
    // It shows the one that would be right, and not the one that came.
    let [_, data @ .., _] = code.key().to_be_bytes();
    let right = Crc { width: 8, polynomial: 0x1D, start: 1, is_reflected: false, flip: 0 }.of(&data);
    assert_eq!(is_right, Some(right == u16::from(sum)));
    format!(
        "{}Key: {}\r\nSn: 0x{:07X} \r\nCRC: 0x{right:02X} - {}\r\nBtn: {:X}\r\n",
        short_title(code),
        halves(code.key()),
        the!(Serial in facts),
        if is_right == Some(true) { "Valid" } else { "Invalid" },
        button(facts).0,
    )
}

fn marantec24(code: &Code, facts: &[Fact]) -> String {
    let (title, serial) = (short_title(code), the!(Serial in facts));
    format!("{title}Key: 0x{:06X}\r\nSerial: 0x{serial:05X}\r\nBtn: {:X}", code.key(), button(facts).0)
}

fn mastercode(code: &Code, facts: &[Fact]) -> String {
    let switches = rows(the!(Switches in facts));
    format!("{}Key:{:X}   Btn {:X}\r\n{switches}", title(code), code.key(), button(facts).0)
}

fn mega_code(code: &Code, facts: &[Fact]) -> String {
    let (serial, facility) = (any!(Serial in facts).unwrap_or(0), any!(Facility in facts).unwrap_or(0));
    let (title, key, button) = (title(code), code.key(), button(facts).0);
    format!("{title}Key:0x{key:06X}\r\nSn:0x{serial:04X} - {serial}\r\nFacility:{facility:X} Btn:{button:X}\r\n")
}

fn nero_radio(code: &Code, facts: &[Fact]) -> String {
    let (sum, is_right) = checksum(facts);
    assert_eq!(is_right, None);
    format!(
        "{}Key:{}\r\nYek:{}\r\nSn: 0x{:X} \r\nCRC?: 0x{sum:02X}\r\nBtn: {:X}\r\n",
        title(code),
        halves(code.key()),
        halves(code.reversed()),
        the!(Serial in facts),
        button(facts).0,
    )
}

fn nero_sketch(code: &Code, _: &[Fact]) -> String {
    format!("{}Key:{}\r\nYek:{}\r\n", title(code), halves(code.key()), halves(code.reversed()))
}

fn nice_flo(code: &Code, _: &[Fact]) -> String {
    format!("{}Key:0x{:08X}\r\nYek:0x{:08X}\r\n", title(code), code.key(), code.reversed())
}

fn power_smart(code: &Code, facts: &[Fact]) -> String {
    let action = match button(facts).1 {
        Some(Action::Down) => "Down",
        Some(Action::Up) => "Up",
        Some(Action::Stop) => "Stop",
        _ => "Unknown",
    };
    let has = |channel| facts.contains(&Fact::Channel(Channel::Number(channel)));
    let channels: String = (1..=6).map(|channel| if has(channel) { '*' } else { '-' }).collect();
    let (title, key, serial) = (short_title(code), halves(code.key()), the!(Serial in facts));
    format!("{title}Key:{key}\r\nSn:0x{serial:07X} \r\nBtn:{action}\r\nChannel:{channels}\r\n")
}

fn roger(code: &Code, facts: &[Fact]) -> String {
    let (title, serial, end) = (short_title(code), the!(Serial in facts), the!(Command in facts));
    let button = button(facts).0;
    format!("{title}Key: 0x{:07X}\r\nSerial: 0x{serial:04X}\r\nEnd: 0x{end:02X}\r\nBtn: {button:X}", code.key())
}

fn smc5326(code: &Code, facts: &[Fact]) -> String {
    let switches = the!(Switches in facts);
    format!(
        "{}Key:{:07X}         Te:{}us\r\n  +:   {}\r\n  o:   {}    {}\r\n  -:   {}\r\n",
        title(code),
        code.key(),
        the!(Pulse in facts),
        row_of(switches, Switch::On),
        row_of(switches, Switch::Middle),
        held(the!(Buttons in facts)),
        row_of(switches, Switch::Off),
    )
}

fn x10(code: &Code, facts: &[Fact]) -> String {
    let Channel::Letter(house) = the!(Channel in facts) else { panic!("it is a letter") };
    let (button, action) = button(facts);
    let action = match action {
        Some(Action::On) => "On",
        Some(Action::Off) => "Off",
        Some(Action::Dim) => "Dim",
        _ => "Bright",
    };
    let key = code.key();
    format!(
        "{}Channel:{} \r\nButton:{button} {action}\r\n\r\nKey:{:X}{:08X}\r\nSn:{:07X} Btn:{:X}\r\n",
        title(code),
        char::from(b'A' + house),
        key >> 32,
        key as u32,
        key >> 28,
        key >> 24 & 0x7 | key >> 8 & 0xF8,
    )
}

fn check(protocol: Protocol, text: fn(&Code, &[Fact]) -> String) {
    let tested = Tested { protocol, text, better: &[] };
    tested.check();
    tested.makes_what_is_added_by_hand();
}

#[test]
fn princeton_is_as_upstream_has_it() {
    check(Protocol::Princeton, princeton);
}

#[test]
fn ansonic_is_as_upstream_has_it() {
    check(Protocol::Ansonic, ansonic);
}

#[test]
fn bett_is_as_upstream_has_it() {
    check(Protocol::Bett, bett);
}

#[test]
fn came_is_as_upstream_has_it() {
    check(Protocol::Came, came);
}

#[test]
fn cham_code_is_as_upstream_has_it() {
    check(Protocol::ChamCode, cham_code);
}

#[test]
fn clemsa_is_as_upstream_has_it() {
    check(Protocol::Clemsa, clemsa);
}

#[test]
fn doitrand_is_as_upstream_has_it() {
    check(Protocol::Doitrand, doitrand);
}

#[test]
fn dooya_is_as_upstream_has_it() {
    check(Protocol::Dooya, dooya);
}

#[test]
fn elplast_is_as_upstream_has_it() {
    check(Protocol::Elplast, elplast);
}

#[test]
fn feron_is_as_upstream_has_it() {
    check(Protocol::Feron, feron);
}

#[test]
fn gang_qi_is_as_upstream_has_it() {
    check(Protocol::GangQi, gang_qi);
}

#[test]
fn gate_tx_is_as_upstream_has_it() {
    check(Protocol::GateTx, gate_tx);
}

#[test]
fn hay21_is_as_upstream_has_it() {
    check(Protocol::Hay21, hay21);
}

#[test]
fn hollarm_is_as_upstream_has_it() {
    check(Protocol::Hollarm, hollarm);
}

#[test]
fn holtek_is_as_upstream_has_it() {
    check(Protocol::Holtek, holtek);
}

#[test]
fn holtek_ht12x_is_as_upstream_has_it() {
    check(Protocol::HoltekHt12x, holtek_ht12x);
}

#[test]
fn honeywell_is_as_upstream_has_it() {
    check(Protocol::Honeywell, honeywell);
}

#[test]
fn honeywell_sec_is_as_upstream_has_it() {
    check(Protocol::HoneywellSec, honeywell_sec);
}

#[test]
fn hormann_hsm_is_as_upstream_has_it() {
    check(Protocol::HormannHsm, hormann_hsm);
}

#[test]
fn ido_is_as_upstream_has_it() {
    check(Protocol::Ido, ido);
}

#[test]
fn intertechno_v3_is_as_upstream_has_it() {
    check(Protocol::IntertechnoV3, intertechno_v3);
}

#[test]
fn legrand_is_as_upstream_has_it() {
    check(Protocol::Legrand, legrand);
}

#[test]
fn linear_is_as_upstream_has_it() {
    check(Protocol::Linear, linear);
}

#[test]
fn linear_delta3_is_as_upstream_has_it() {
    check(Protocol::LinearDelta3, linear_delta3);
}

#[test]
fn magellan_is_as_upstream_has_it() {
    check(Protocol::Magellan, magellan);
}

#[test]
fn marantec_is_as_upstream_has_it() {
    check(Protocol::Marantec, marantec);
}

#[test]
fn marantec24_is_as_upstream_has_it() {
    check(Protocol::Marantec24, marantec24);
}

#[test]
fn mastercode_is_as_upstream_has_it() {
    check(Protocol::Mastercode, mastercode);
}

#[test]
fn mega_code_is_as_upstream_has_it() {
    check(Protocol::MegaCode, mega_code);
}

#[test]
fn nero_radio_is_as_upstream_has_it() {
    check(Protocol::NeroRadio, nero_radio);
}

#[test]
fn nero_sketch_is_as_upstream_has_it() {
    check(Protocol::NeroSketch, nero_sketch);
}

#[test]
fn nice_flo_is_as_upstream_has_it() {
    check(Protocol::NiceFlo, nice_flo);
}

#[test]
fn power_smart_is_as_upstream_has_it() {
    check(Protocol::PowerSmart, power_smart);
}

#[test]
fn roger_is_as_upstream_has_it() {
    check(Protocol::Roger, roger);
}

#[test]
fn smc5326_is_as_upstream_has_it() {
    check(Protocol::Smc5326, smc5326);
}

#[test]
fn x10_is_as_upstream_has_it() {
    check(Protocol::X10, x10);
}
