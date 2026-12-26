// SPDX-License-Identifier: GPL-3.0-only

use core::convert::Infallible;

use oxiflipper_files::{Data, Field, Line, header, parts};

use super::{APERTURES, Index, Model, Pin, Resolution};

/// How sensitive a film can be.
pub const ISOS: [u32; 15] = [6, 12, 25, 50, 100, 200, 400, 800, 1600, 3200, 6400, 12_800, 25_600, 51_200, 102_400];

/// By how much a filter divides the light. 1 is no filter.
pub const FILTERS: [u16; 13] = [1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048, 4096];

/// What the person chose. It is the file `config.txt` of the app, where each choice is a place in its list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    pub iso: Index<{ ISOS.len() }>,
    pub filter: Index<{ FILTERS.len() }>,
    pub aperture: Index<{ APERTURES.len() }>,
    pub has_dome: bool,
    /// Whether the display stays lit while it measures.
    pub stays_lit: bool,
    pub resolution: Resolution,
    pub only_lux: bool,
    pub pin: Pin,
    pub model: Model,
}

impl Default for Settings {
    /// ISO 100 and f/2.8.
    fn default() -> Self {
        Self {
            iso: Index::fixed::<4>(),
            filter: Index::fixed::<0>(),
            aperture: Index::fixed::<3>(),
            has_dome: false,
            stays_lit: false,
            resolution: Resolution::High,
            only_lux: false,
            pin: Pin::Low,
            model: Model::Bh1750,
        }
    }
}

impl Settings {
    /// What is missing or makes no sense stays as it is without a file, as in the other firmware.
    pub fn read(file: &[u8]) -> Self {
        let mut settings = Self::default();
        let Ok(()) = parts(file, |part| {
            if let Some(field) = part.field {
                settings.set(field);
            }
            Ok::<(), Infallible>(())
        });
        settings
    }

    fn set(&mut self, Field { key, value }: Field<'_>) {
        fn put<T>(place: &mut T, value: Option<T>) {
            if let Some(value) = value {
                *place = value;
            }
        }
        let Ok(place) = value.numbers::<usize>().one() else { return };
        let switch = [false, true].get(place).copied();
        match key {
            "iso" => put(&mut self.iso, Index::new(place)),
            "nd" => put(&mut self.filter, Index::new(place)),
            "aperture" => put(&mut self.aperture, Index::new(place)),
            "dome" => put(&mut self.has_dome, switch),
            "backlight" => put(&mut self.stays_lit, switch),
            "measurement_resolution" => put(&mut self.resolution, Resolution::ALL.get(place).copied()),
            "lux_only" => put(&mut self.only_lux, switch),
            "device_addr" => put(&mut self.pin, Pin::ALL.get(place).copied()),
            "sensor_type" => put(&mut self.model, Model::ALL.get(place).copied()),
            _ => {}
        }
    }

    pub fn lines(&self) -> impl Iterator<Item = Line<'static>> {
        let places = [
            ("iso", self.iso.place()),
            ("nd", self.filter.place()),
            ("aperture", self.aperture.place()),
            ("dome", usize::from(self.has_dome)),
            ("backlight", usize::from(self.stays_lit)),
            ("measurement_resolution", self.resolution as usize),
            ("lux_only", usize::from(self.only_lux)),
            ("device_addr", self.pin as usize),
            ("sensor_type", self.model as usize),
        ];
        let fields = places.map(|(key, place)| Line::Field(key, Data::Signed(place as i32)));
        header("lightmeter", 1).into_iter().chain(fields)
    }
}
