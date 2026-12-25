// SPDX-License-Identifier: GPL-3.0-only

/// The f-numbers of a lens, a stop apart.
pub const APERTURES: [f32; 15] = [1.0, 1.4, 2.0, 2.8, 4.0, 5.6, 8.0, 11.0, 16.0, 22.0, 32.0, 45.0, 64.0, 90.0, 128.0];

/// The times of a shutter, the shortest first. The 1/48 is there for film.
pub const SPEEDS: [Speed; 20] = [
    Speed::Part(8000),
    Speed::Part(4000),
    Speed::Part(2000),
    Speed::Part(1000),
    Speed::Part(500),
    Speed::Part(250),
    Speed::Part(125),
    Speed::Part(60),
    Speed::Part(48),
    Speed::Part(30),
    Speed::Part(15),
    Speed::Part(8),
    Speed::Part(4),
    Speed::Part(2),
    Speed::Whole(1),
    Speed::Whole(2),
    Speed::Whole(4),
    Speed::Whole(8),
    Speed::Whole(15),
    Speed::Whole(30),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Speed {
    /// One second divided by this.
    Part(u16),
    Whole(u8),
}

/// A place in a list of this many.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Index<const COUNT: usize>(usize);

/// Where a value falls in a list that goes up.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Near<const COUNT: usize> {
    /// Less than half a step below the first.
    Below,
    At(Index<COUNT>),
    /// More than half a step above the last.
    Above,
}

/// The light that a camera gets.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Light {
    pub lux: f32,
    pub iso: u32,
    /// By how much the filter on the lens divides the light. 1 is no filter.
    pub filter: u16,
}

impl Speed {
    pub fn seconds(self) -> f32 {
        match self {
            Self::Part(part) => 1.0 / f32::from(part),
            Self::Whole(seconds) => f32::from(seconds),
        }
    }
}

impl<const COUNT: usize> Index<COUNT> {
    pub const fn new(place: usize) -> Option<Self> {
        if place < COUNT { Some(Self(place)) } else { None }
    }

    pub(super) const fn fixed<const PLACE: usize>() -> Self {
        const { assert!(PLACE < COUNT, "the list is shorter") };
        Self(PLACE)
    }

    pub const fn place(self) -> usize {
        self.0
    }

    pub fn of<T: Copy>(self, list: &[T; COUNT]) -> T {
        list[self.0]
    }

    /// None at the end of the list.
    pub const fn next(self) -> Option<Self> {
        Self::new(self.0 + 1)
    }

    pub const fn previous(self) -> Option<Self> {
        match self.0.checked_sub(1) {
            Some(place) => Some(Self(place)),
            None => None,
        }
    }
}

impl Light {
    /// The exposure value for this ISO, without the filter. None in the dark.
    pub fn exposure_value(&self) -> Option<f32> {
        // 2.5 lx is EV 0 at ISO 100, for a meter with a flat sensor.
        (self.lux > 0.0).then(|| libm::log2f(self.lux / 2.5 * self.iso as f32 / 100.0))
    }

    /// How many seconds the shutter has to be open with this aperture. None in the dark.
    pub fn time(&self, aperture: f32) -> Option<f32> {
        let light = self.after_filter();
        (light > 0.0).then(|| aperture * aperture / light)
    }

    /// The aperture for this many seconds. None in the dark.
    pub fn aperture(&self, seconds: f32) -> Option<f32> {
        let light = self.after_filter() * seconds;
        (light > 0.0).then(|| libm::sqrtf(light))
    }

    /// Two to the exposure value, which is the square of the aperture divided by the time.
    fn after_filter(&self) -> f32 {
        self.lux / 2.5 * self.iso as f32 / 100.0 / f32::from(self.filter.max(1))
    }
}

/// The nearest one of a list that goes up, such as [`APERTURES`] or the seconds of [`SPEEDS`]. Halfway goes to the
/// lower one.
pub fn nearest<const COUNT: usize>(value: f32, list: &[f32; COUNT]) -> Near<COUNT> {
    const { assert!(COUNT > 1, "nothing is near in a list of one") };
    let half_step = |place: usize| (list[place + 1] - list[place]) / 2.0;
    if value < list[0] - half_step(0) {
        return Near::Below;
    }
    if value > list[COUNT - 1] + half_step(COUNT - 2) {
        return Near::Above;
    }
    let place = (0..COUNT - 1).find(|place| value <= list[*place] + half_step(*place));
    Near::At(Index(place.unwrap_or(COUNT - 1)))
}
