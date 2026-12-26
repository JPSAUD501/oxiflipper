// SPDX-License-Identifier: GPL-3.0-only

//! The motion sensors and their pointers against Momentum's Air Mouse and its VGM Air Mouse.

mod bench;

use bench::{Bench, Registers, fact, named, near, numbers};
use oxiflipper_chips::motion::{
    AirMouse, Calibration, Icm42688p, IcmFact, Imu, ImuFact, ModuleMouse, Motion, Moved, Reports, Vector,
    read_calibration, write_calibration,
};
use oxiflipper_files::{SAVED_HEADER, saved_header};

/// The pull of the Earth, as we have it and as the driver of the BMI160 has it upstream.
const EARTH: f32 = 9.806_65;
const EARTH_UPSTREAM: f32 = 9.81;

/// One of the three sensors on I2C, which starts again when it is told to.
struct Sensor {
    address: u8,
    registers: Registers,
    commands: Vec<u8>,
}

impl Sensor {
    fn new(name: &str) -> Self {
        let address = match name {
            "BMI160" => 0x69,
            "LSM6DS3TR-C" => 0x6A,
            _ => 0x6B,
        };
        let mut sensor = Self { address, registers: Registers::new(), commands: Vec::new() };
        sensor.start();
        sensor
    }

    fn start(&mut self) {
        self.registers = Registers::new();
        match self.address {
            0x69 => {
                self.registers.put(0x00, &[0xD1]);
                self.registers.put(0x40, &[0x28, 0x03, 0x28]);
            }
            address => {
                self.registers.put(0x0F, &[if address == 0x6A { 0x6A } else { 0x6C }]);
                self.registers.put(0x12, &[4]);
                self.registers.put(0x1E, &[3]);
            }
        }
    }

    const fn first(&self) -> u8 {
        if self.address == 0x69 { 0x0C } else { 0x22 }
    }
}

impl Bench for Sensor {
    fn write(&mut self, bytes: &[u8]) {
        match *bytes {
            [0x7E, command] if self.address == 0x69 => {
                self.commands.push(command);
                if command == 0xB6 {
                    self.start();
                }
            }
            [0x12, value] if self.address != 0x69 && value & 1 == 1 => self.start(),
            _ => self.registers.write(bytes),
        }
    }

    fn read(&mut self, count: usize) -> Vec<u8> {
        self.registers.read(count)
    }

    fn is_there(&self, address: Option<u8>) -> bool {
        address == Some(self.address)
    }
}

/// Registers as `40=2a`.
fn registers(text: &str) -> Vec<(u8, u8)> {
    let byte = |digits: &str| u8::from_str_radix(digits, 16).expect("a byte");
    text.split(' ').filter_map(|word| word.split_once('=')).map(|(at, value)| (byte(at), byte(value))).collect()
}

#[test]
fn a_sensor_is_started_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/air_mouse_sensors");
    for (name, case) in named(golden.cases(), "setup ") {
        let (mut imu, mut sensor) = (Imu::new(), Sensor::new(name));
        assert!(matches!(fact(&mut imu, &mut sensor), ImuFact::Motion(_)), "{name}");
        assert_eq!(imu.model().map(|model| model.name()), Some(name));
        let theirs = registers(case.get("registers"));
        let settings = if sensor.address == 0x69 { 0x40..=0x43 } else { 0x06..=0x19 };
        let ours = settings.filter(|at| *at != 0x0F).map(|at| (at, sensor.registers.bytes[usize::from(at)]));
        assert_eq!(ours.filter(|(_, value)| *value != 0).collect::<Vec<_>>(), theirs, "{name}");
        if case.find("commands").is_some() {
            assert_eq!(sensor.commands, case.hex("commands"), "{name}");
        }
    }
}

/// Upstream has the acceleration of the two from ST in g, and half of it.
#[test]
fn a_sensor_feels_the_same_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/air_mouse_sensors");
    for (name, case) in named(golden.cases(), "sample ") {
        let (model, _) = name.split_once(' ').expect("a sensor and a number");
        let (mut imu, mut sensor) = (Imu::new(), Sensor::new(model));
        fact(&mut imu, &mut sensor);
        sensor.registers.put(sensor.first(), &case.hex("bytes"));
        let ImuFact::Motion(motion) = fact(&mut imu, &mut sensor) else { panic!("{name} feels nothing") };
        let by = if model == "BMI160" { EARTH / EARTH_UPSTREAM } else { 2.0 * EARTH };
        let vector = |key: &str| numbers::<f32>(case.get(key));
        for (ours, theirs) in parts(motion.acceleration).into_iter().zip(vector("acceleration")) {
            near(ours, theirs * by, name);
        }
        for (ours, theirs) in parts(motion.rotation).into_iter().zip(vector("rotation")) {
            near(ours, theirs, name);
        }
    }
}

const fn parts(vector: Vector) -> [f32; 3] {
    [vector.x, vector.y, vector.z]
}

fn thousandths(numbers: &[i32]) -> Vector {
    let [x, y, z] = std::array::from_fn(|axis| numbers[axis] as f32 / 1000.0);
    Vector { x, y, z }
}

#[test]
fn a_calibration_is_learned_and_kept_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/air_mouse");
    let (_, case) = named(golden.cases(), "calibration")[0];
    let mut calibration = Calibration::new();
    let rotations = numbers::<i32>(case.get("rotations"));
    let mut learned = rotations.chunks(3).map(|rotation| calibration.add(thousandths(rotation)));
    let still = learned.find_map(|still| still).expect("it learned");
    assert!(learned.next().is_none());

    let saved = case.hex("saved");
    let file = write_calibration(still);
    assert_eq!(file[SAVED_HEADER..], saved);
    assert_eq!(file[..SAVED_HEADER], saved_header(0x23, 1, &[&saved]));
    assert_eq!(read_calibration(&file), Some(still));
}

/// The filter is the same with other numbers inside, so on the way the pointer may be a little ahead or behind.
#[test]
fn the_pointer_goes_where_it_goes_in_momentum() {
    let golden = oxiflipper_golden::open("apps/air_mouse");
    for (name, case) in named(golden.cases(), "run ") {
        let mut mouse = AirMouse::new(Vector::ZERO);
        let (mut ours, mut theirs) = ([0; 2], [0; 2]);
        let mut now = 0;
        for (at, step) in case.all("step").enumerate() {
            let step = numbers::<i32>(step);
            now += 10_000;
            let motion = Motion { acceleration: thousandths(&step[..3]), rotation: thousandths(&step[3..6]) };
            let (x, y) = mouse.add(motion, now);
            ours = [ours[0] + i32::from(x), ours[1] + i32::from(y)];
            theirs = [theirs[0] + step[6], theirs[1] + step[7]];
            let away = ours[0].abs_diff(theirs[0]).max(ours[1].abs_diff(theirs[1]));
            assert!(away <= 3, "{name}.{at}: {ours:?} and not {theirs:?}");
        }
    }
}

/// Upstream takes such a turn for an error of the sensor, and the pointer stops.
#[test]
fn a_slow_turn_is_not_taken_for_an_error() {
    const SPEED: f32 = 0.15;
    let mut mouse = AirMouse::new(Vector::ZERO);
    let mut down = 0;
    for step in 0..600_u32 {
        let angle = step as f32 * 0.01 * SPEED;
        let acceleration = Vector { x: 0.0, y: angle.sin() * EARTH, z: angle.cos() * EARTH };
        let rotation = Vector { x: SPEED, y: 0.0, z: 0.0 };
        // The clock starts again on the way.
        let now = (u32::MAX - 3_000_000).wrapping_add(step * 10_000);
        down += i32::from(mouse.add(Motion { acceleration, rotation }, now).1);
    }
    // 45 degrees are 1024 steps.
    let up = 6.0 * SPEED * 1024.0 / std::f32::consts::FRAC_PI_4;
    assert!((down as f32 + up).abs() < up / 10.0, "{down} and not {}", -up);
}

/// The sensor of the module: registers in banks, and a queue of samples that are all the same.
struct Module {
    banks: Vec<Registers>,
    place: u8,
    sample: [i16; 6],
    waiting: u8,
}

impl Module {
    fn new(still: &[i16]) -> Self {
        let mut module = Self { banks: Vec::new(), place: 0, sample: [0; 6], waiting: 0 };
        module.start(still);
        module
    }

    fn start(&mut self, still: &[i16]) {
        self.banks = (0..5).map(|_| Registers::new()).collect();
        self.banks[0].put(0x75, &[0x47]);
        self.banks[0].put(0x25, &still.iter().flat_map(|value| value.to_le_bytes()).collect::<Vec<_>>());
    }

    fn bank(&mut self) -> &mut Registers {
        let bank = usize::from(self.banks[0].bytes[0x76]);
        &mut self.banks[bank]
    }
}

impl Bench for Module {
    fn write(&mut self, bytes: &[u8]) {
        match *bytes {
            [0x76, bank] => self.banks[0].bytes[0x76] = bank,
            // The still values are those of the chip, and stay.
            [0x11, 1] => {
                let still = self.banks[0].bytes[0x25..0x2B].to_vec();
                self.start(&[]);
                self.banks[0].put(0x25, &still);
            }
            _ => {
                self.place = bytes[0] & 0x7F;
                let place = self.place;
                self.bank().put(place, &bytes[1..]);
            }
        }
    }

    fn read(&mut self, count: usize) -> Vec<u8> {
        match self.place {
            0x2E => vec![self.waiting, 0],
            0x30 => {
                self.waiting -= (count / 16) as u8;
                let numbers = self.sample.iter().flat_map(|value| value.to_le_bytes());
                let packet = [0x68].into_iter().chain(numbers).chain([0; 3]).collect::<Vec<_>>();
                packet.repeat(count / 16)
            }
            place => {
                let bank = self.bank();
                bank.place = place;
                bank.read(count)
            }
        }
    }
}

/// Reads what the module says from its queue.
fn samples(icm: &mut Icm42688p, module: &mut Module) -> Vec<Motion> {
    match fact(icm, module) {
        IcmFact::Samples(samples) => samples.iter().copied().collect(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_module_is_started_and_corrected_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/vgm_air_mouse");
    let (_, setup) = named(golden.cases(), "setup")[0];
    // What is left of theirs is for the pin that tells about a new sample, which nobody waits for here.
    let is_for_the_pin = |at: u8| matches!(at, 0x14 | 0x63..=0x65);
    let theirs = registers(setup.get("registers")).into_iter().filter(|(at, _)| !is_for_the_pin(*at));
    let theirs = theirs.collect::<Vec<_>>();
    for (name, case) in named(golden.cases(), "offset ") {
        let mut module = Module::new(&numbers(case.get("still")));
        module.waiting = 1;
        samples(&mut Icm42688p::new(), &mut module);
        assert_eq!(module.banks[4].bytes[0x77..0x7C], case.hex("registers"), "{name}");
        for (at, value) in &theirs {
            assert_eq!(module.banks[0].bytes[usize::from(*at)], *value, "{at:02x}");
        }
    }
}

/// Upstream takes roots by a guess that is up to 0.2% away, and so its angles are too.
#[test]
fn the_pointer_and_the_wheel_of_the_module_go_where_they_go_in_momentum() {
    let golden = oxiflipper_golden::open("apps/vgm_air_mouse");
    for (name, case) in named(golden.cases(), "run ") {
        let reports = if case.get("rate") == "200" { Reports::Usb } else { Reports::Bluetooth };
        let (mut icm, mut module) = (Icm42688p::new(), Module::new(&[]));
        let mut mouse = ModuleMouse::new(reports);
        let (mut ours, mut theirs, mut far) = ([0_i32; 3], [0_i32; 3], 0);
        let mut has_wheel = false;
        for (key, value) in case.fields() {
            match key {
                "wheel" => {
                    has_wheel = value == "1";
                    mouse.hold_wheel(has_wheel);
                }
                "hold" => {
                    let (feels, moved) = value.split_once("moved").expect("a hold says how far it moved");
                    let feels = numbers::<i16>(feels);
                    module.sample = std::array::from_fn(|at| feels[at + 1]);
                    module.waiting = feels[0] as u8;
                    while module.waiting > 0 {
                        for motion in samples(&mut icm, &mut module) {
                            match mouse.add(&motion) {
                                Some(Moved::Pointer(x, y)) => {
                                    ours[0] += i32::from(x);
                                    ours[1] += i32::from(y);
                                }
                                Some(Moved::Wheel(steps)) => ours[2] += i32::from(steps),
                                None => {}
                            }
                        }
                    }
                    for (at, steps) in numbers::<i32>(moved).into_iter().enumerate() {
                        theirs[if has_wheel { 2 } else { at % 2 }] += steps;
                        far += steps.abs();
                    }
                    let most = 3 + far / 200;
                    let is_near = ours.iter().zip(theirs).all(|(ours, theirs)| (ours - theirs).abs() <= most);
                    assert!(is_near, "{name}: {ours:?} and not {theirs:?}");
                }
                _ => {}
            }
        }
    }
}
