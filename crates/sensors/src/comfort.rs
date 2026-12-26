// SPDX-License-Identifier: GPL-3.0-only

use crate::reading::{celsius, fahrenheit};

/// How warm the air feels, in degrees Celsius, as the National Weather Service of the United States works it out.
///
/// Unitemp has only the long formula, which was fitted to air that feels like 80 °F or more, and is wrong by many degrees
/// in a cool room. Below that the service has a plain formula, and it corrects the long one in very dry and in very humid
/// air. So does this.
pub fn heat_index(temperature: f32, humidity: f32) -> f32 {
    let (t, h) = (fahrenheit(temperature), humidity);
    let plain = (t + (t + 61.0 + (t - 68.0) * 1.2 + h * 0.094) / 2.0) / 2.0;
    if plain < 80.0 {
        return celsius(plain);
    }
    let long =
        -42.379 + 2.049_015_2 * t + 10.143_331 * h - 0.224_755_4 * t * h - 0.006_837_83 * t * t - 0.054_817_17 * h * h
            + 0.001_228_74 * t * t * h
            + 0.000_852_82 * t * h * h
            - 0.000_001_99 * t * t * h * h;
    let correction = if h < 13.0 && (80.0..=112.0).contains(&t) {
        (h - 13.0) / 4.0 * libm::sqrtf((17.0 - (t - 95.0).abs()) / 17.0)
    } else if h > 85.0 && (80.0..=87.0).contains(&t) {
        (h - 85.0) / 10.0 * (87.0 - t) / 5.0
    } else {
        0.0
    };
    celsius(long + correction)
}

/// How cold something has to be for water to settle on it, in degrees Celsius: the formula of Magnus, with the numbers of
/// Sensirion's note on the dew point. None for air without any water, which is what a broken sensor says.
pub fn dew_point(temperature: f32, humidity: f32) -> Option<f32> {
    const A: f32 = 17.62;
    const B: f32 = 243.12;
    // At -243 °C the formula divides by nothing. No sensor here gets there.
    (humidity > 0.0 && temperature > -B).then(|| {
        let share = libm::logf(humidity / 100.0) + A * temperature / (B + temperature);
        B * share / (A - share)
    })
}
