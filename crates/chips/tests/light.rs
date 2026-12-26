// SPDX-License-Identifier: GPL-3.0-only

//! The sensors of light against Momentum's Lightmeter and its UV Meter.

mod bench;

use bench::{Bench, Registers, fact, named, near, number, numbers};
use oxiflipper_chips::as7331::{self, As7331, Exposure, Gain, Time};
use oxiflipper_chips::light::{
    APERTURES, Fact, Index, Light, Meter, Model, Near, Pin, Resolution, SPEEDS, Settings, nearest,
};
use oxiflipper_files::Writer;

/// It gives the same two bytes whenever it is read, and the MAX44009 has them from register 3 on.
struct Lit(Registers);

impl Bench for Lit {
    fn write(&mut self, bytes: &[u8]) {
        self.0.place = if bytes.len() == 1 && bytes[0] == 4 { 4 } else { 3 };
    }

    fn read(&mut self, count: usize) -> Vec<u8> {
        self.0.read(count)
    }
}

fn lux(settings: &Settings, raw: u16) -> Fact {
    let mut bench = Lit(Registers::new());
    bench.0.put(3, &raw.to_be_bytes());
    fact(&mut Meter::new(settings), &mut bench)
}

#[test]
fn a_sensor_of_light_says_as_many_lux_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/lightmeter");
    for (name, case) in named(golden.cases(), "sensor ") {
        let (sensor, raw) = name.rsplit_once(' ').expect("a sensor and its bytes");
        let raw = u16::from_str_radix(raw, 16).expect("two bytes");
        let (model, resolution) = match sensor {
            "BH1750 Low" => (Model::Bh1750, Resolution::Low),
            "BH1750 High" => (Model::Bh1750, Resolution::High),
            "BH1750 Highest" => (Model::Bh1750, Resolution::Highest),
            _ => (Model::Max44009, Resolution::High),
        };
        let Fact::Lux(ours) = lux(&Settings { model, resolution, ..Settings::default() }, raw) else {
            panic!("{name} says nothing");
        };
        near(ours, number(case, "lux"), name);
    }
}

#[test]
fn a_camera_is_set_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/lightmeter");
    let seconds = SPEEDS.map(|speed| speed.seconds());
    for (name, case) in named(golden.cases(), "camera ") {
        let [lux, aperture, speed] = numbers::<f32>(name)[..] else { panic!("{name} has three numbers") };
        let light = Light { lux, iso: 100, filter: 1 };
        near(light.exposure_value().expect("there is light"), number(case, "ev"), name);
        let time = light.time(APERTURES[aperture as usize]).expect("there is light");
        let f = light.aperture(seconds[speed as usize]).expect("there is light");
        near(time, number(case, "time"), name);
        near(f, number(case, "f"), name);
        if case.find("nearest time").is_some() {
            let Near::At(place) = nearest(time, &seconds) else { panic!("{name}: no time is near") };
            near(place.of(&seconds), number(case, "nearest time"), name);
        }
        if case.find("nearest f").is_some() {
            let Near::At(place) = nearest(f, &APERTURES) else { panic!("{name}: no aperture is near") };
            near(place.of(&APERTURES), number(case, "nearest f"), name);
        }
    }
}

#[test]
fn the_choices_of_the_lightmeter_are_kept_in_the_file_of_momentum() {
    let golden = oxiflipper_golden::open("apps/lightmeter");
    for (name, case) in named(golden.cases(), "file ") {
        let [iso, nd, aperture, dome, backlight, resolution, only_lux, pin, model] =
            numbers::<usize>(case.get("places"))[..]
        else {
            panic!("{name} has nine places");
        };
        let settings = Settings {
            iso: Index::new(iso).expect("a place"),
            filter: Index::new(nd).expect("a place"),
            aperture: Index::new(aperture).expect("a place"),
            has_dome: dome == 1,
            stays_lit: backlight == 1,
            resolution: Resolution::ALL[resolution],
            only_lux: only_lux == 1,
            pin: Pin::ALL[pin],
            model: Model::ALL[model],
        };
        let text = case.quoted("text");
        let mut written = [0; 256];
        let length = Writer::new(settings.lines()).fill(&mut written);
        assert_eq!(written[..length], text, "{name}");
        assert_eq!(Settings::read(&text), settings, "{name}");
    }
}

/// The AS7331 has other registers while it measures, of two bytes each.
struct Ultraviolet {
    settings: Registers,
    results: [u16; 5],
}

impl Bench for Ultraviolet {
    fn write(&mut self, bytes: &[u8]) {
        self.settings.write(bytes);
    }

    fn read(&mut self, count: usize) -> Vec<u8> {
        if self.settings.bytes[0] & 7 == 3 {
            let results = &self.results[usize::from(self.settings.place)..];
            return results.iter().flat_map(|result| result.to_le_bytes()).take(count).collect();
        }
        self.settings.read(count)
    }
}

#[test]
fn ultraviolet_is_as_strong_and_as_harmful_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/uv_meter_as7331");
    for (name, case) in named(golden.cases(), "reading ") {
        let [factor, milliseconds] = numbers::<u32>(name)[..] else { panic!("{name} has two numbers") };
        let first = Gain::USUAL.down().expect("there is a lower one");
        let gain = std::iter::successors(Some(first), |gain| gain.up())
            .find(|gain| u32::from(gain.factor()) == factor)
            .expect("a gain");
        let times = std::iter::successors(Some(Time::USUAL), |time| time.down());
        let time = times
            .chain(std::iter::successors(Some(Time::USUAL), |time| time.up()))
            .find(|time| time.milliseconds() == milliseconds)
            .expect("a time");

        let raw = numbers::<u16>(case.get("raw"));
        let mut bench = Ultraviolet { settings: Registers::new(), results: [0, raw[0], raw[1], raw[2], raw[3]] };
        bench.settings.bytes[2] = 0x21;
        let as7331::Fact::Reading(reading) = fact(&mut As7331::new(None, gain, time), &mut bench) else {
            panic!("{name} says nothing");
        };
        assert_eq!(bench.settings.bytes[6], case.hex("registers")[0], "{name}");
        let degrees = number::<f32>(case, "degrees");
        assert!((reading.temperature - degrees).abs() < 1e-4, "{name}: {} and not {degrees}", reading.temperature);

        let bands = |bands: as7331::Bands<f32>| [bands.a, bands.b, bands.c];
        let light = reading.irradiance();
        for (ours, theirs) in bands(light).into_iter().zip(numbers(case.get("light"))) {
            near(ours, theirs, name);
        }
        for (key, eyes_are_protected) in [("eyes free", false), ("eyes protected", true)] {
            let [a, b, c, longest] = numbers::<f32>(case.get(key))[..] else { panic!("{name}: {key} has four") };
            let exposure = Exposure::of(light, eyes_are_protected).expect("there is light");
            near(exposure.longest, longest, name);
            for (ours, theirs) in bands(exposure.share).into_iter().zip([a, b, c]) {
                near(ours, theirs / (a + b + c), name);
            }
        }
    }
}
