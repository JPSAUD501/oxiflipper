// SPDX-License-Identifier: GPL-3.0-only

//! Chips that want more than a write and a read, and serial lines that do not talk as nearly everything does.

mod common;
#[path = "common/plain.rs"]
mod plain;

use oxiflipper_design::Key;
use oxiflipper_kit::{
    Ban, By, DataBits, Drive, Flaw, I2C_STEPS, I2cAddress, I2cStep, Missing, News, ON_BUS, Parity, Part, Pin, Pull,
    Refusal, Right, Rights, SerialPort, SerialSettings, Stops, With, signal::Level,
};
use oxiflipper_stage::Act;
use plain::{Does, stage};

/// Asks a machine on an RS-485 line, as an app for old ones does: seven bits, even parity, and a pin that says who talks.
/// OK opens the line and asks, Right only talks, Left closes it, and Down asks again without opening it.
#[derive(Default)]
struct Line {
    news: Vec<String>,
    refused: Vec<Refusal>,
}

const LINE: SerialSettings = SerialSettings {
    data: DataBits::Seven,
    parity: Parity::Even,
    turns: Some((Pin::A4, Level::High)),
    ..SerialSettings::new(1_200)
};
const QUESTION: &[u8; 12] = b"/?!\r\n1234567";

impl Does for Line {
    const RIGHTS: Rights = Rights::NONE.with(Right::Pins);

    fn open(_: &mut With<'_>) -> Self {
        Self::default()
    }

    fn key(&mut self, key: Key, with: &mut With<'_>) {
        let serial = with.hardware.serial();
        let done = match key {
            Key::Ok => serial.open(SerialPort::Main, LINE).and_then(|()| serial.write(SerialPort::Main, QUESTION)),
            Key::Right => serial.talk(SerialPort::Main, LINE).and_then(|()| {
                with.hardware.pins().watch(Pin::Rx, Pull::Up)?;
                with.hardware.pins().drive(Pin::A4, Drive::Both, Level::Low).map(|()| 0)
            }),
            Key::Left => {
                serial.close(SerialPort::Main);
                with.hardware.pins().drive(Pin::A4, Drive::Both, Level::Low).map(|()| 0)
            }
            _ => serial.write(SerialPort::Main, QUESTION),
        };
        self.refused.extend(done.err());
    }

    fn news(&mut self, news: News<'_>, _: &mut With<'_>) {
        self.news.push(format!("{news:?}"));
    }
}

#[test]
fn an_app_hears_when_the_last_bit_is_out() {
    let mut stage = stage::<Line>();
    // Twelve bytes of ten bits take 100 ms, and twice that when two are on their way.
    stage.tap(Key::Ok);
    stage.tap(Key::Down);
    assert!(stage.app().0.news.is_empty());
    stage.wait(100);
    assert_eq!(stage.app().0.news, ["Sent(Serial, 0)"]);
    stage.wait(500);
    assert_eq!(stage.app().0.news.len(), 1);
}

#[test]
fn what_was_not_sent_when_the_port_closed_is_not_told() {
    let mut stage = stage::<Line>();
    stage.tap(Key::Ok);
    stage.press(Key::Left);
    assert!(stage.app().0.news.is_empty());
    assert!(!stage.uses(Part::Serial) && stage.app().0.refused.is_empty(), "the pin of the line is free again");
}

#[test]
fn a_damaged_byte_says_why() {
    let mut stage = stage::<Line>();
    assert!(!stage.news(News::Flawed(0, Flaw::Parity)), "nobody listens");
    stage.press(Key::Ok);
    assert!(stage.news(News::Flawed(0, Flaw::Parity)) && !stage.news(News::Flawed(1, Flaw::Parity)));
}

#[test]
fn who_only_talks_leaves_the_other_pin() {
    let mut stage = stage::<Line>();
    stage.press(Key::Right);
    assert_eq!(stage.app().0.refused, [Refusal::InUse(By::App(Part::Serial))], "the pin that says who talks is taken");
    assert!(stage.news(News::Pin(Pin::Rx, Level::Low, 0)));
    assert!(!stage.news(News::Bytes(Part::Serial, 0, b"?")));
    stage.press(Key::Down);
    assert!(stage.app().0.news.iter().any(|news| news == "Sent(Serial, 0)"));
}

#[test]
fn a_port_talks_only_as_its_hardware_can() {
    use SerialPort::{Main, Second};
    let new = SerialSettings::new(9_600);
    let with = |data, parity| SerialSettings { data, parity, ..new };
    for (settings, [first, second]) in [
        (new, [true, true]),
        (SerialSettings { stops: Stops::Two, ..new }, [true, true]),
        (SerialSettings { stops: Stops::Half, ..new }, [true, false]),
        (SerialSettings { stops: Stops::OneAndHalf, ..new }, [true, false]),
        (with(DataBits::Six, Parity::None), [false, false]),
        (with(DataBits::Six, Parity::Odd), [true, true]),
        (with(DataBits::Nine, Parity::None), [true, true]),
        (with(DataBits::Nine, Parity::Even), [false, false]),
        (SerialSettings::new(99), [false, false]),
        (SerialSettings::new(4_000_001), [false, false]),
    ] {
        assert_eq!([settings.is_possible(Main), settings.is_possible(Second)], [first, second], "{settings:?}");
    }
}

/// Reads a chip whose address has ten bits, with a write, two reads and a write between one start and one stop.
#[derive(Default)]
struct Steps {
    head: [u8; 2],
    body: [u8; 3],
    refused: Vec<Refusal>,
}

impl Does for Steps {
    const RIGHTS: Rights = Rights::NONE.with(Right::Pins);

    fn open(with: &mut With<'_>) -> Self {
        let i2c = with.hardware.i2c();
        assert_eq!(i2c.steps(I2cAddress::Short(1), &mut [I2cStep::Write(&[1])]), Err(Refusal::NotAllowed(Ban::Key)));
        assert_eq!(i2c.open(400_000), Ok(()));
        Self::default()
    }

    fn key(&mut self, key: Key, with: &mut With<'_>) {
        let i2c = with.hardware.i2c();
        let mut many: Vec<_> = (0..=I2C_STEPS).map(|_| I2cStep::Write(&[0])).collect();
        let mut long = [0; ON_BUS / 2 + 1];
        let done = match key {
            Key::Ok => {
                let steps = &mut [
                    I2cStep::Write(&[0x10]),
                    I2cStep::Write(&[0x20]),
                    I2cStep::Read(&mut self.head),
                    I2cStep::Read(&mut self.body),
                    I2cStep::Write(&[7]),
                ];
                i2c.steps(I2cAddress::Long(0x3A5), steps)
            }
            Key::Up => i2c.steps(I2cAddress::Long(1 << 10), &mut many[..1]),
            Key::Down => i2c.steps(I2cAddress::Short(0x23), &mut many),
            Key::Left => i2c.steps(I2cAddress::Short(0x23), &mut []),
            _ => {
                let (one, other) = long.split_at_mut(1);
                let mut more = [0; ON_BUS / 2 + 1];
                let steps = &mut [I2cStep::Read(one), I2cStep::Read(other), I2cStep::Read(&mut more)];
                i2c.steps(I2cAddress::Short(0x23), steps)
            }
        };
        self.refused.extend(done.err());
    }
}

#[test]
fn several_steps_are_one_talk() {
    let mut stage = stage::<Steps>();
    stage.press(Key::Ok);
    assert_eq!(stage.app().0.refused, [Refusal::Missing(Missing::Chip)]);
    stage.change_bench(|bench| {
        bench.answers = Box::new(|_, asked| match asked {
            [0xF6, 0xA5, 0x10, 0x20] => Some(vec![1, 2, 3, 4, 5]),
            [0xF6, 0xA5, 7] => Some(Vec::new()),
            _ => None,
        });
    });
    stage.press(Key::Ok);
    let Steps { head, body, refused } = &stage.app().0;
    assert_eq!((*head, *body, refused.len()), ([1, 2], [3, 4, 5], 1));
    assert_eq!(stage.done().last().map(|done| &done.act), Some(&Act::Says(Part::I2c, vec![0xF6, 0xA5, 7])));
}

#[test]
fn what_no_bus_can_do_never_gets_there() {
    let mut stage = stage::<Steps>();
    let before = stage.done().len();
    for key in [Key::Up, Key::Down, Key::Left, Key::Right] {
        stage.press(key);
    }
    assert_eq!(stage.app().0.refused, [Refusal::NotPossible; 4]);
    assert_eq!(stage.done().len(), before);
}
