// SPDX-License-Identifier: GPL-3.0-only

//! The pins on top: one by one, with a bus, and the 5 V.

mod common;
#[path = "common/plain.rs"]
mod plain;

use oxiflipper_design::Key;
use oxiflipper_kit::{
    Ban, BitShape, By, Drive, Ending, Lasts, Missing, News, Part, Pin, Pull, Refusal, Right, Rights, SerialPort,
    SerialSettings, SpiMode, SpiSettings, With,
    signal::{Level, Pulse},
};
use oxiflipper_stage::Act;
use plain::{Does, stage};

/// A distance sensor. It answers the pulse on A7 with a pulse on C3 that is as long as the way of the sound. OK gives it
/// power and begins to measure. There is a button on B2 and a lamp on A4, and Up tries to drive a pin without saying so.
#[derive(Default)]
struct Distance {
    measures: Option<u32>,
    centimeters: Option<u32>,
    button: Vec<(Level, u32)>,
    news: Vec<(Part, Ending)>,
    refused: Vec<Refusal>,
}

const TRIGGER: [Pulse; 2] = [Pulse::high(10), Pulse::low(1)];

impl Does for Distance {
    const RIGHTS: Rights = Rights::NONE.with(Right::Pins);

    fn open(with: &mut With<'_>) -> Self {
        let pins = with.hardware.pins();
        assert_eq!(pins.watch(Pin::B2, Pull::Up), Ok(()));
        assert_eq!(pins.level(Pin::B2), Ok(Level::High));
        assert_eq!(pins.listen(Pin::C3, Pull::None), Ok(()));
        Self { refused: vec![pins.watch(Pin::Swc, Pull::Up).expect_err("it is for debugging")], ..Self::default() }
    }

    fn key(&mut self, key: Key, with: &mut With<'_>) {
        let begun = match key {
            Key::Ok => with.hardware.power().turn_on().and_then(|()| {
                let pins = with.hardware.pins();
                pins.drive(Pin::A7, Drive::Both, Level::Low)?;
                pins.drive(Pin::A4, Drive::Both, Level::Low)
            }),
            _ => with.hardware.pins().drive(Pin::A7, Drive::Both, Level::High),
        };
        match begun {
            Ok(()) => self.measures = Some(with.now),
            Err(refusal) => self.refused.push(refusal),
        }
    }

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) {
        match news {
            News::Pin(Pin::B2, level, at) => self.button.push((level, at)),
            News::PinPulses(Pin::C3, pulses) => {
                let way = pulses.iter().find(|pulse| pulse.level() == Level::High);
                self.centimeters = way.map(|way| way.length() / 58);
                assert_eq!(with.hardware.pins().bits(Pin::A4, BitShape::LAMPS, &[0, 255, 0]), Ok(()));
            }
            News::Ended(part, ending) => {
                self.measures = None;
                self.news.push((part, ending));
            }
            _ => {}
        }
    }

    fn wakes(&self) -> Option<u32> {
        self.measures
    }

    fn wake(&mut self, with: &mut With<'_>) {
        assert_eq!(with.hardware.pins().pulses(Pin::A7, &TRIGGER, Lasts::Once), Ok(()));
        self.measures = Some(with.now.wrapping_add(100));
    }
}

#[test]
fn a_pin_that_a_key_began_to_drive_goes_on_by_itself() {
    let mut stage = stage::<Distance>();
    stage.press(Key::Up);
    assert_eq!(stage.app().0.refused, [Refusal::NotAllowed(Ban::Debugging), Refusal::NotAllowed(Ban::Key)]);
    stage.press(Key::Ok);
    let triggers = stage.done().iter().filter(|done| matches!(&done.act, Act::PinPulses(Pin::A7, ..))).count();
    assert!(triggers > 5, "it measured {triggers} times");
    assert!(stage.news(News::PinPulses(Pin::C3, &[Pulse::low(200), Pulse::high(1160)])));
    assert_eq!(stage.app().0.centimeters, Some(20));
    assert!(matches!(stage.done().last().map(|done| &done.act), Some(Act::Bits(Pin::A4, ..))));
}

#[test]
fn a_change_comes_with_its_time() {
    let mut stage = stage::<Distance>();
    for level in [Level::Low, Level::High] {
        stage.change_bench(|bench| bench.set_level(Pin::B2, level));
        stage.wait(50);
    }
    let [(first, then), (second, after)] = stage.app().0.button[..] else { panic!("it changed twice") };
    assert_eq!((first, second, after - then), (Level::Low, Level::High, 50_000));
}

#[test]
fn the_lock_lets_go_of_the_pins_and_leaves_the_5_v() {
    let mut stage = stage::<Distance>();
    stage.press(Key::Ok);
    stage.lock();
    stage.wait(300);
    assert_eq!(stage.app().0.news, [(Part::Pins, Ending::Stopped)]);
    assert!(stage.uses(Part::Power));
    assert!(stage.uses(Part::Pins), "it still looks at the button when the person is back");
    assert!(!stage.news(News::Pin(Pin::B2, Level::Low, 0)), "behind the lock nothing comes");
}

#[test]
fn too_much_on_the_5_v_is_said() {
    let mut stage = stage::<Distance>();
    stage.press(Key::Ok);
    assert!(stage.news(News::Ended(Part::Power, Ending::Refused(Refusal::Overloaded))));
    assert!(!stage.uses(Part::Power));
}

/// Reads a sensor on I2C as it opens, a memory on SPI and a chip on one wire after OK, and a receiver on a serial port.
#[derive(Default)]
struct Chips {
    light: Option<u16>,
    memory: [u8; 3],
    warmth: [u8; 2],
    heard: Vec<u8>,
    refused: Vec<Refusal>,
    is_open: bool,
}

const LAMP: u8 = 0x23;

impl Chips {
    fn read_light(&mut self, with: &mut With<'_>) {
        let mut light = [0; 2];
        match with.hardware.i2c().exchange(LAMP, &[0x10], &mut light) {
            Ok(()) => self.light = Some(u16::from_be_bytes(light)),
            Err(refusal) => self.refused.push(refusal),
        }
    }
}

impl Does for Chips {
    const RIGHTS: Rights = Rights::NONE.with(Right::Pins);

    fn open(with: &mut With<'_>) -> Self {
        assert_eq!(with.hardware.i2c().open(400_000), Ok(()));
        assert_eq!(with.hardware.serial().listen(SerialPort::Main, SerialSettings::new(9600)), Ok(()));
        let mut chips = Self::default();
        chips.read_light(with);
        chips
    }

    fn key(&mut self, key: Key, with: &mut With<'_>) {
        match key {
            Key::Ok => {
                let settings =
                    SpiSettings { speed: 8_000_000, mode: SpiMode::Mode0, is_lowest_first: false, select: Pin::A4 };
                assert_eq!(with.hardware.spi().open(settings), Ok(()));
                assert_eq!(with.hardware.spi().exchange(&[0x9F], &mut self.memory), Ok(()));
                assert_eq!(with.hardware.one_wire().open(Pin::W1), Ok(()));
                assert_eq!(with.hardware.one_wire().exchange(&[0xCC, 0xBE], &mut self.warmth), Ok(()));
                self.is_open = true;
            }
            Key::Right => {
                // C1 and C0 are those of I2C.
                let open = with.hardware.serial().open(SerialPort::Second, SerialSettings::new(9600));
                self.refused.extend(open.err());
                assert_eq!(with.hardware.serial().open(SerialPort::Main, SerialSettings::new(115_200)), Ok(()));
                assert_eq!(with.hardware.serial().write(SerialPort::Main, b"?"), Ok(1));
            }
            _ => self.read_light(with),
        }
    }

    fn news(&mut self, news: News<'_>, _with: &mut With<'_>) {
        if let News::Bytes(Part::Serial, 0, bytes) = news {
            self.heard.extend(bytes);
        }
    }

    fn back(&mut self) -> bool {
        std::mem::take(&mut self.is_open)
    }
}

#[test]
fn chips_answer_on_each_bus() {
    let mut stage = stage::<Chips>();
    assert_eq!(stage.app().0.refused, [Refusal::Missing(Missing::Chip)]);
    stage.change_bench(|bench| {
        bench.answers = Box::new(|part, asked| match (part, asked) {
            (Part::I2c, [LAMP, 0x10]) => Some(vec![1, 4]),
            (Part::Spi, [0x9F]) => Some(vec![0xEF, 0x40, 0x18]),
            (Part::OneWire, [0xCC, 0xBE]) => Some(vec![0x50, 5]),
            _ => None,
        });
    });
    stage.press(Key::Up);
    stage.press(Key::Ok);
    let Chips { light, memory, warmth, .. } = stage.app().0;
    assert_eq!((light, memory, warmth), (Some(260), [0xEF, 0x40, 0x18], [0x50, 5]));
    stage.press(Key::Back);
    assert!(stage.uses(Part::Spi), "Back is only for the screen");
    stage.press(Key::Back);
    assert!(stage.has_left());
    assert!(![Part::Spi, Part::I2c, Part::Serial, Part::OneWire].iter().any(|part| stage.uses(*part)));
}

#[test]
fn two_buses_do_not_get_the_same_pin() {
    let mut stage = stage::<Chips>();
    assert!(stage.news(News::Bytes(Part::Serial, 0, b"$GPGGA")));
    stage.press(Key::Right);
    assert_eq!(stage.app().0.refused.last(), Some(&Refusal::InUse(By::App(Part::I2c))));
    assert_eq!(stage.done().last().map(|done| &done.act), Some(&Act::Sends(Part::Serial, 0, b"?".to_vec())));
    assert_eq!(stage.app().0.heard, b"$GPGGA");
}
