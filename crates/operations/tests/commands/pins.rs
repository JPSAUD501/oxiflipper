// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_app::{InUse, Job, Needs};
use oxiflipper_design::Key;
use oxiflipper_device::pins::hear;
use oxiflipper_operations::{PinsDoor, Settings};
use oxiflipper_ports::{Drives, Fault, Pin, Taken};
use oxiflipper_protocol::{
    gpio::{
        GetPinMode, GpioInputPull, GpioOtgMode, GpioPin, GpioPinMode, ReadPin, ReadPinResponse, SetInputPull,
        SetOtgMode, SetPinMode, WritePin,
    },
    oxi::Effect,
    pb::{CommandStatus as Status, HeardMainContent as Asked, SaidMainContent as Said},
};
use oxiflipper_ui::Beside;

use crate::bench::Bench;

/// What the pins of the recording are like before a line.
pub fn is_near(bench: &mut Bench, line: &str) {
    let header = &bench.room.device.header;
    match line {
        // It is an input from the start there, and something holds it high.
        "gpio read PA4\r" => {
            header.pins.hold(Pin::A4, Some(true));
            bench.ask("gpio mode PA4 0");
        }
        "i2c\r" => [0x3c, 0x68].into_iter().for_each(|address| header.wires.plug(address, [0])),
        "sysctl debug 1\r" => bench.room.calls.turns.know(Settings { is_debug: true, ..Settings::default() }),
        _ => {}
    }
}

/// What came of the pins since the last time, as the recording says it.
pub fn what_happened(bench: &Bench, before: &mut Vec<(Pin, Option<Drives>)>) -> Vec<String> {
    let every = Pin::ALL.into_iter().chain(Pin::RESERVED);
    let now: Vec<_> = every.map(|pin| (pin, bench.room.device.header.pins.drives(pin))).collect();
    let changes = now.iter().enumerate().filter_map(|(at, (pin, now))| {
        let was = before.get(at).and_then(|(_, was)| *was);
        let what = match (was, now) {
            _ if was == *now => return None,
            (None, _) => "Output",
            (_, None) => "Input",
            (_, Some(Drives::High)) => "true",
            _ => "false",
        };
        Some(format!("P{pin:?} {what}"))
    });
    let changes = changes.collect();
    *before = now;
    changes
}

fn drives(bench: &Bench, pin: Pin) -> Option<Drives> {
    bench.room.device.header.pins.drives(pin)
}

#[test]
fn a_pin_stays_for_the_next_command_until_back_or_the_end_of_the_cable() {
    type End = fn(&mut Bench);
    let ends: [End; 2] = [|bench| bench.press(Key::Back), Bench::pull_the_cable];
    for end in ends {
        let mut bench = Bench::new();
        bench.ask("gpio mode PA7 1");
        bench.ask("gpio set PA7 1");
        bench.ask("gpio mode PB2 1");
        bench.ask("buzzer freq 440 100");
        bench.wait(10_000);
        assert_eq!((drives(&bench, Pin::A7), drives(&bench, Pin::B2)), (Some(Drives::High), Some(Drives::Low)));
        assert!(bench.is_marked());
        assert_eq!(bench.screen(), "pins.header", "the display says which");
        let job = || Job { number: 1, effect: Effect::Sends, needs: Needs::PIN_A7, work: () };
        assert_eq!(bench.room.runners.start(job()), Err(InUse::ByService));

        end(&mut bench);
        assert_eq!((drives(&bench, Pin::A7), drives(&bench, Pin::B2)), (None, None));
        assert!(bench.room.device.header.is_free());
        bench.wait(10);
        assert_eq!(bench.room.runners.start(job()), Ok(()));
    }
}

#[test]
fn a_pin_that_is_taken_away_or_held_from_outside_is_let_go() {
    let mut bench = Bench::new();
    bench.ask("gpio mode PA7 1");
    bench.ask("gpio set PA7 1");
    bench.room.device.header.pins.hold(Pin::A7, Some(false));
    bench.wait(200);
    assert_eq!(drives(&bench, Pin::A7), None);
    assert_eq!(bench.ask("gpio set PA7 1"), "Err: pin PA7 is not set as an output.\r\n>: ");

    bench.ask("gpio mode PA6 1");
    bench.room.device.header.pins.take_away(Taken::default());
    bench.wait(200);
    assert!(bench.room.device.header.is_free());
    assert_eq!(bench.ask("gpio mode PA6 1"), "Err: pin PA6: something else on the device uses it.\r\n>: ");
}

#[test]
fn each_program_has_pins_of_its_own() {
    let mut bench = Bench::new();
    let open = |bench: &Bench| PinsDoor::open(&bench.room.calls.turns).expect("there is a place");
    let (mut one, mut other) = (open(&bench), open(&bench));
    let asks = |bench: &mut Bench, door: &mut PinsDoor<'_>, asked| {
        bench.wait_for(hear(&mut **door, &asked)).expect("it is about pins")
    };
    let set = |pin, mode| Asked::GpioSetPinMode(SetPinMode { pin, mode });
    let write = |pin, value| Asked::GpioWritePin(WritePin { pin, value });
    let read = |pin| Asked::GpioReadPin(ReadPin { pin });

    let none = asks(&mut bench, &mut one, Asked::GpioGetPinMode(GetPinMode { pin: GpioPin::Pa7 }));
    assert_eq!(none.0, Status::ErrorGpioUnknownPinMode);
    assert_eq!(asks(&mut bench, &mut one, write(GpioPin::Pa7, 1)).0, Status::ErrorGpioModeIncorrect);
    assert_eq!(asks(&mut bench, &mut one, set(GpioPin::Pa7, GpioPinMode::Output)), (Status::Ok, Said::Empty));
    assert_eq!(drives(&bench, Pin::A7), Some(Drives::Low));
    assert_eq!(asks(&mut bench, &mut one, write(GpioPin::Pa7, 7)).0, Status::Ok);
    assert_eq!(drives(&bench, Pin::A7), Some(Drives::High));
    assert_eq!(asks(&mut bench, &mut one, read(GpioPin::Pa7)).0, Status::ErrorGpioModeIncorrect);

    assert_eq!(asks(&mut bench, &mut other, set(GpioPin::Pa7, GpioPinMode::Input)).0, Status::ErrorBusy);
    assert_eq!(asks(&mut bench, &mut other, set(GpioPin::Pc3, GpioPinMode::Input)).0, Status::Ok);
    for (pull_mode, value) in [(GpioInputPull::Up, 1), (GpioInputPull::Down, 0)] {
        let pull = Asked::GpioSetInputPull(SetInputPull { pin: GpioPin::Pc3, pull_mode });
        assert_eq!(asks(&mut bench, &mut other, pull).0, Status::Ok);
        let level = Said::GpioReadPinResponse(ReadPinResponse { value });
        assert_eq!(asks(&mut bench, &mut other, read(GpioPin::Pc3)), (Status::Ok, level));
    }

    drop(other);
    bench.wait(1);
    assert_eq!(drives(&bench, Pin::A7), Some(Drives::High), "that one is still there");
    drop(one);
    bench.wait(1);
    assert!(bench.room.device.header.is_free());
}

#[test]
fn a_program_hears_whether_the_5_v_came() {
    let mut bench = Bench::new();
    let mut door = PinsDoor::open(&bench.room.calls.turns).expect("there is a place");
    let power = bench.room.device.header.power.clone();
    let mut turn = |bench: &mut Bench, mode| {
        let asked = Asked::GpioSetOtgMode(SetOtgMode { mode });
        bench.wait_for(hear(&mut *door, &asked)).expect("it is about pins").0
    };
    power.fail(Some(Fault::BatteryLow));
    assert_eq!(turn(&mut bench, GpioOtgMode::On), Status::Error);
    power.fail(None);
    assert_eq!(turn(&mut bench, GpioOtgMode::On), Status::Ok);
    assert!(power.is_on() && bench.room.shell.borrow().goes_on(Beside::FiveVolts));
    assert_eq!(turn(&mut bench, GpioOtgMode::Off), Status::Ok);
    bench.wait(20);
    assert!(!power.is_on());
}
