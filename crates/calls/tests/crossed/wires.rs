// SPDX-License-Identifier: GPL-3.0-only

//! What an app does with the pins on top is the same behind the wall, and what is long arrives whole.

use oxiflipper_calls::{
    Called, DESK, Event, Firmware, I2cAsk, Inside, Reader, Request, Ways, Wired, Writer, put_answer,
};
use oxiflipper_design::{Action, Content, Icon, Key, Message, Name, Picture, Touch, Turn, View};
use oxiflipper_kit::{
    About, App, Battery, BitShape, Both, Card, Change, Drive, Flaw, Group, Hardware, I2cAddress, I2cStep, Language,
    Lasts, News, OnBus, Origin, PULSES, Part, Pin, Pull, Refusal, Right, Rights, Scene, SerialPort, SerialSettings,
    Shift, SpiMode, SpiSettings, Units, With,
    signal::{Level, Pulse},
};
use oxiflipper_stage::{Act, Bench, CLOCK, Done, Slot, Stage};

use super::Crossed;

/// The pieces of something long that is not whole yet.
#[derive(Default)]
pub struct Begun {
    pulses: Vec<Pulse>,
    bytes: Vec<u8>,
}

/// Does it with the hardware of the stage, and writes the answer as the firmware does.
pub fn answer(request: Request<'_>, begun: &mut Begun, hardware: &mut dyn Hardware, to: &mut Writer<'_>) {
    let mut more = Vec::new();
    let done = match request {
        Request::Stop(part) => {
            hardware.stop(part);
            Ok(())
        }
        Request::Wired(wired) => act(wired.open().expect("the app follows the rules"), begun, hardware, &mut more),
        _ => panic!("it is not for the hardware"),
    };
    put_answer(to, done);
    if done.is_ok() {
        to.raw(&more);
    }
}

fn act(wired: Wired<'_>, begun: &mut Begun, hardware: &mut dyn Hardware, more: &mut Vec<u8>) -> Result<(), Refusal> {
    match wired {
        Wired::Watch { pin, pull } => hardware.pins().watch(pin, pull),
        Wired::Listen { pin, pull, silence } => hardware.pins().listen(pin, pull, silence),
        Wired::Ask { pin, low, silence } => hardware.pins().ask(pin, low, silence),
        Wired::Level(pin) => hardware.pins().level(pin).map(|level| more.push((level == Level::High).into())),
        Wired::Millivolts(pin) => hardware.pins().millivolts(pin).map(|found| more.extend(found.to_le_bytes())),
        Wired::Sample { pins, rate } => hardware.pins().sample(&pins.values().collect::<Vec<_>>(), rate),
        Wired::Drive { pin, how, level } => hardware.pins().drive(pin, how, level),
        Wired::Set(pin, level) => hardware.pins().set(pin, level),
        Wired::Oppose(pin, other) => hardware.pins().oppose(pin, other),
        Wired::Pulses { pin, pulses, lasts, goes_on } => {
            begun.pulses.extend(pulses.values());
            if goes_on { Ok(()) } else { hardware.pins().pulses(pin, &std::mem::take(&mut begun.pulses), lasts) }
        }
        Wired::Bits { pin, shape, bytes, goes_on } => {
            begun.bytes.extend(bytes);
            if goes_on { Ok(()) } else { hardware.pins().bits(pin, shape, &std::mem::take(&mut begun.bytes)) }
        }
        Wired::Wave { pin, frequency, duty } => {
            hardware.pins().wave(pin, frequency, duty).map(|found| more.extend(found.to_le_bytes()))
        }
        Wired::Sound(pin) => hardware.pins().sound(pin),
        Wired::Shift { clock, speed, steps } => {
            let steps: Vec<_> = steps.values().collect();
            let mut words = vec![0; steps.iter().filter(|step| step.read.is_some()).count()];
            let done = hardware.pins().shift(clock, speed, &steps, &mut words);
            more.extend(words.iter().flat_map(|word| word.to_le_bytes()));
            done
        }
        Wired::Release(pin) => {
            hardware.pins().release(pin);
            Ok(())
        }
        Wired::OpenI2c { speed } => hardware.i2c().open(speed),
        Wired::I2c { address, steps } => {
            let mut room: Vec<Vec<u8>> = steps.as_slice().iter().map(|step| vec![0; read_by(step)]).collect();
            let both = steps.as_slice().iter().zip(&mut room);
            let mut asked: Vec<_> = both
                .map(|(step, room)| match step {
                    I2cAsk::Write(bytes) => I2cStep::Write(bytes),
                    I2cAsk::Read(_) => I2cStep::Read(room),
                })
                .collect();
            let done = hardware.i2c().steps(address, &mut asked);
            more.extend(room.concat());
            done
        }
        Wired::Overhear => hardware.i2c().overhear(),
        Wired::OpenSpi(settings) => hardware.spi().open(settings),
        Wired::Spi { write, read, goes_on } => {
            begun.bytes.extend(write);
            more.resize(read.into(), 0);
            // The bench hears a chip out in one go, so its answer to something longer comes with the last piece.
            if goes_on { Ok(()) } else { hardware.spi().exchange(&std::mem::take(&mut begun.bytes), more) }
        }
        Wired::Transfer { bytes, .. } => {
            more.extend(bytes);
            hardware.spi().transfer(more)
        }
        Wired::Follow(settings) => hardware.spi().follow(settings),
        Wired::Reply(bytes) => hardware.spi().reply(bytes).map(|count| more.extend((count as u16).to_le_bytes())),
        Wired::OpenSerial(port, ways, settings) => match ways {
            Ways::Hears => hardware.serial().listen(port, settings),
            Ways::Talks => hardware.serial().talk(port, settings),
            Ways::Both => hardware.serial().open(port, settings),
        },
        Wired::Write(port, bytes) => {
            hardware.serial().write(port, bytes).map(|count| more.extend((count as u16).to_le_bytes()))
        }
        Wired::Close(port) => {
            hardware.serial().close(port);
            Ok(())
        }
        Wired::OpenOneWire(pin) => hardware.one_wire().open(pin),
        Wired::OneWire { write, read } => {
            more.resize(read.into(), 0);
            hardware.one_wire().exchange(write, more)
        }
        Wired::Next(after) => hardware.one_wire().next(after).map(|next| {
            more.push(next.is_some().into());
            more.extend(next.into_iter().flatten());
        }),
        Wired::PowerOn => hardware.power().turn_on(),
        Wired::RestartPower { off } => hardware.power().restart(off),
        Wired::IsPowerOn => {
            more.push(hardware.power().is_on().into());
            Ok(())
        }
    }
}

fn read_by(step: &I2cAsk<'_>) -> usize {
    match step {
        I2cAsk::Write(_) => 0,
        I2cAsk::Read(count) => usize::from(*count),
    }
}

/// Does something of everything on the pins, and writes down what it hears. Left listens, OK and Right begin what takes a
/// key, and Up tries that without saying so.
#[derive(Default)]
struct Busy {
    log: Vec<String>,
}

impl Busy {
    fn note(&mut self, what: impl std::fmt::Debug) {
        self.log.push(format!("{what:?}"));
    }

    fn listen(&mut self, hardware: &mut dyn Hardware) {
        let pins = hardware.pins();
        self.note((pins.watch(Pin::B2, Pull::Up), pins.level(Pin::B2)));
        self.note((pins.ask(Pin::C3, 1_000, 200), pins.listen(Pin::W1, Pull::None, 60_000)));
        self.note((pins.millivolts(Pin::A4), pins.millivolts(Pin::B2), pins.sample(&[Pin::A4], 100)));
        pins.release(Pin::W1);
        let i2c = hardware.i2c();
        let mut answers = ([0; 2], [0; 300], [0; 3]);
        self.note((i2c.open(400_000), i2c.exchange(0x23, &[0x10], &mut answers.0)));
        let steps = &mut [
            I2cStep::Write(&[0x20]),
            I2cStep::Read(&mut answers.1),
            I2cStep::Read(&mut answers.2),
            I2cStep::Write(&[7, 8]),
        ];
        self.note((i2c.steps(I2cAddress::Long(0x3A5), steps), i2c.exchange(0x24, &[], &mut [])));
        self.note((answers.0, &answers.1[..], answers.2));
        let one_wire = hardware.one_wire();
        let mut warmth = [0; 9];
        self.note((one_wire.open(Pin::W1), one_wire.exchange(&[0xCC, 0xBE], &mut warmth), warmth));
        let first = one_wire.next(None);
        self.note((first, one_wire.next(first.ok().flatten())));
        self.note((hardware.i2c().overhear(), hardware.power().is_on()));
    }

    fn begin(&mut self, hardware: &mut dyn Hardware) {
        self.note((hardware.power().turn_on(), hardware.power().restart(500), hardware.power().is_on()));
        let pins = hardware.pins();
        for pin in [Pin::A7, Pin::A6, Pin::B3] {
            self.note(pins.drive(pin, Drive::Both, Level::Low));
        }
        self.note((pins.set(Pin::A7, Level::High), pins.level(Pin::A7), pins.oppose(Pin::A7, Pin::A6)));
        let mut pulses: Vec<_> = (0..PULSES as u32).map(|at| Pulse::new(Level::High, at)).collect();
        self.note(pins.pulses(Pin::A7, &pulses, Lasts::Times(2)));
        pulses.push(Pulse::low(1));
        self.note(pins.pulses(Pin::A7, &pulses, Lasts::Once));
        let lamps: Vec<u8> = (0..1_500).map(|at| at as u8).collect();
        self.note((pins.bits(Pin::B3, BitShape::LAMPS, &lamps), pins.wave(Pin::A7, 38_000, 330_000)));
        self.note((pins.sound(Pin::A7), pins.wave(Pin::B3, 1, 1)));
        pins.release(Pin::A6);
        let steps = vec![Shift { beats: 8, read: Some(Pin::A6), ..Shift::default() }; 100];
        let mut words = [0; 100];
        self.note((pins.shift(Pin::A7, 1_000_000, &steps, &mut words), words[0], words[99]));
        self.note(pins.shift(Pin::A7, 1_000_000, &steps, &mut words[1..]));
        hardware.stop(Part::Pins);
        self.note(hardware.pins().set(Pin::A7, Level::High));
    }

    fn talk(&mut self, hardware: &mut dyn Hardware) {
        let spi = hardware.spi();
        self.note(spi.open(SpiSettings::new(8_000_000, SpiMode::Mode0)));
        let mut kind = [0; 3];
        self.note((spi.exchange(&[0x9F], &mut kind), kind));
        let mut page: Vec<u8> = (0..1_200).map(|at| at as u8).collect();
        self.note((spi.transfer(&mut page), page));
        self.note((spi.follow(SpiSettings::new(1_000_000, SpiMode::Mode1)), spi.reply(&[5; 700])));
        let serial = hardware.serial();
        let old = SerialSettings { turns: Some((Pin::C3, Level::Low)), ..SerialSettings::new(115_200) };
        self.note((serial.listen(SerialPort::Main, old), serial.talk(SerialPort::Main, old)));
        self.note((serial.open(SerialPort::Main, old), serial.write(SerialPort::Main, &[9; 1_300])));
        self.note(serial.open(SerialPort::Second, old));
        serial.close(SerialPort::Main);
        self.note(serial.write(SerialPort::Main, b"closed"));
        self.note(serial.open(SerialPort::Main, old));
    }
}

impl App for Busy {
    const ABOUT: About = About {
        id: "test",
        name: Both { english: "Test", portuguese: "Teste" },
        purpose: Both { english: "Tests the pins", portuguese: "Testa os pinos" },
        group: Group::Tools,
        folder: "test",
        old_folder: None,
        origin: Origin::Behavior { source: "", authors: "" },
    };
    const RIGHTS: Rights = Rights::NONE.with(Right::Pins);
    const SCENES: &'static [Scene] = &[];

    fn open(_: Option<&str>, _: &mut With<'_>) -> Self {
        Self::default()
    }

    /// The last of what it wrote down, so that all of it can be compared from outside.
    fn show(&self, _: Language, show: &mut dyn FnMut(&View<'_>)) {
        let sum = self
            .log
            .iter()
            .flat_map(|line| line.bytes())
            .fold(0_u32, |sum, byte| sum.wrapping_mul(31).wrapping_add(byte.into()));
        let heading = format!("{sum:08x}");
        let message = Message { picture: Picture::Icon(Icon::Pins), heading: &heading, body: "", progress: None };
        show(&View {
            title: Name("Pins").into(),
            action: Some(Action::press("Begin").sends()),
            right: Some(Action::press("Talk").sends()),
            ..View::new("Pins", Content::Message(message))
        });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        match touch {
            _ if is_ok => self.begin(with.hardware),
            Touch::Press(Key::Right) => self.talk(with.hardware),
            Touch::Press(Key::Left) => self.listen(with.hardware),
            Touch::Press(Key::Up) => {
                let driven = with.hardware.pins().drive(Pin::A7, Drive::Both, Level::High);
                self.note(driven);
            }
            _ => {}
        }
        Change::Progress
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) -> Change {
        self.note(news);
        // The desk has what it hears, and this writes over it.
        let level = with.hardware.pins().level(Pin::B2);
        self.note(level);
        Change::Moved
    }
}

fn plug(bench: &mut Bench) {
    bench.answers = Box::new(|part, asked| match (part, asked) {
        (Part::I2c, [0x23, 0x10]) => Some(vec![1, 4]),
        (Part::I2c, [0xF6, 0xA5, 0x20]) => Some((0..303).map(|at| at as u8).collect()),
        (Part::I2c, [0xF6, 0xA5, 7, 8]) => Some(Vec::new()),
        (Part::Spi, [0x9F]) => Some(vec![0xEF, 0x40, 0x18]),
        (Part::Spi, bytes) => Some(bytes.iter().map(|byte| !byte).collect()),
        (Part::OneWire, [0xCC, 0xBE]) => Some(vec![0x50, 5]),
        _ => None,
    });
    bench.wires = Box::new(|steps| vec![0x2BA0_1477; steps.len()]);
    bench.chips = vec![[1; 8], [2; 8]];
    bench.millivolts.insert(Pin::A4, 1_234);
}

/// What the app did, and the sum of all that it was told.
fn play<A: App>() -> (Vec<Act>, Vec<Vec<u8>>) {
    let mut stage = Stage::<A>::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
    stage.change_bench(plug);
    let mut pictures = Vec::new();
    let mut look = |stage: &Stage<A>| pictures.push(stage.draw().strips().flatten().copied().collect());
    stage.press(Key::Left);
    look(&stage);
    let heard = [OnBus::Start, OnBus::Byte { byte: 0x46, is_taken: true }, OnBus::Stop];
    for news in [
        News::Pin(Pin::B2, Level::Low, 70_000),
        News::PinPulses(Pin::C3, &[Pulse::low(80), Pulse::high(26)]),
        News::PinSilence(Pin::C3),
        News::Samples(&[1, 2_500]),
        News::OnBus(&heard),
    ] {
        assert!(stage.news(news), "{news:?}");
        look(&stage);
    }
    for key in [Key::Up, Key::Ok, Key::Right] {
        stage.press(key);
        look(&stage);
    }
    for news in [
        News::Bytes(Part::Serial, 0, &[7; 512]),
        News::Pause(0),
        News::Flawed(0, Flaw::Frame),
        News::Broken(Part::Serial, 0),
        News::Ended(Part::Power, oxiflipper_kit::Ending::Refused(Refusal::Overloaded)),
    ] {
        assert!(stage.news(news), "{news:?}");
        look(&stage);
    }
    (stage.done().iter().map(|Done { act, .. }| act.clone()).collect(), pictures)
}

/// Shift goes out in pieces, each of which is a call of its own on the bench.
fn joined(acts: Vec<Act>) -> Vec<Act> {
    let mut all: Vec<Act> = Vec::new();
    for act in acts {
        match (all.last_mut(), act) {
            (Some(Act::Shifts(pin, speed, before)), Act::Shifts(next, rate, steps))
                if (*pin, *speed) == (next, rate) =>
            {
                before.extend(steps);
            }
            (Some(Act::Sends(part, channel, before)), Act::Sends(to, at, bytes)) if (*part, *channel) == (to, at) => {
                before.extend(bytes);
            }
            (Some(Act::Says(Part::Spi, before)), Act::Says(Part::Spi, bytes)) if before.len() >= 512 => {
                before.extend(bytes);
            }
            (_, act) => all.push(act),
        }
    }
    all
}

#[test]
fn what_an_app_does_with_the_pins_crosses_as_it_is() {
    let (here, pictures) = play::<Busy>();
    let (crossed, others) = play::<Crossed<Busy>>();
    assert!(here.iter().any(|act| matches!(act, Act::PinPulses(_, pulses, _) if pulses.len() == PULSES)));
    assert_eq!(joined(crossed), joined(here));
    assert_eq!(others, pictures);
}

/// A memory on SPI, which gives one byte after the other for as long as it is chosen.
struct Memory {
    desk: [u8; DESK],
    written: Vec<u8>,
    given: u8,
    /// What was written each time that it was chosen, and how much it gave.
    chosen: Vec<(usize, u8)>,
}

impl Firmware for Memory {
    fn desk(&mut self) -> &mut [u8; DESK] {
        &mut self.desk
    }

    fn ask(&mut self, length: usize) -> usize {
        let request = self.desk[..length].to_vec();
        let Ok(Request::Wired(wired)) = Reader::new(&request).take() else { panic!("it only talks on SPI") };
        let Ok(Wired::Spi { write, read, goes_on }) = wired.open() else { panic!("it only talks on SPI") };
        self.written.extend(write);
        let mut to = Writer::new(&mut self.desk);
        put_answer(&mut to, Ok(()));
        for _ in 0..read {
            to.put(self.given);
            self.given = self.given.wrapping_add(1);
        }
        if !goes_on {
            self.chosen.push((std::mem::take(&mut self.written).len(), std::mem::take(&mut self.given)));
        }
        to.finish().expect("each piece fits")
    }
}

/// Reads a whole memory in one go as it opens.
struct Reads;

impl App for Reads {
    const ABOUT: About = Busy::ABOUT;
    const RIGHTS: Rights = Busy::RIGHTS;
    const SCENES: &'static [Scene] = &[];

    fn open(_: Option<&str>, with: &mut With<'_>) -> Self {
        for (write, read) in [(4, 3), (700, 0), (700, 1_100), (0, 512), (512, 513)] {
            let mut into = vec![0; read];
            assert_eq!(with.hardware.spi().exchange(&vec![3; write], &mut into), Ok(()));
            assert!(into.iter().enumerate().all(|(at, byte)| *byte == at as u8), "{write}, {read}");
        }
        Self
    }

    fn show(&self, _: Language, show: &mut dyn FnMut(&View<'_>)) {
        show(&View::new("Memory", Content::Loading("")));
    }

    fn touch(&mut self, _: Touch, _: bool, _: &mut With<'_>) -> Change {
        Change::Stay
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }
}

#[test]
fn a_chip_stays_chosen_until_all_of_it_crossed() {
    let mut memory = Memory { desk: [0; DESK], written: Vec::new(), given: 0, chosen: Vec::new() };
    let mut to = Writer::new(&mut memory.desk);
    to.put(Called {
        now: 0,
        language: Language::English,
        units: Units::Metric,
        name: "Flipper",
        turn: Turn::Landscape,
        clock: CLOCK,
        battery: Battery::default(),
        reached: None,
        event: Event::Open { file: None, random: 1 },
    });
    let length = to.finish().expect("an event is short");
    assert!(Inside::<Reads>::new().answer(length, &mut memory).is_ok());
    assert_eq!(memory.chosen, [(4, 3), (700, 0), (700, 1_100_u32 as u8), (0, 0), (512, 1)]);
}
