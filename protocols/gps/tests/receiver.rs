// SPDX-License-Identifier: GPL-3.0-only

//! What depends on time and on what came before, and the ways against the formulas that everyone uses, in floats.

use oxiflipper_files::Decimal;
use oxiflipper_gps::{Direction, Position, Receiver};
use proptest::prelude::*;

const LINE: &[u8] = b"$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47\r\n";

#[test]
fn what_is_known_gets_old() {
    let mut receiver = Receiver::new();
    assert_eq!(receiver.heard_at(), None);
    receiver.feed(LINE, 1_000);
    let known = receiver.here(16_000);
    assert!(known.position.is_some() && known.time.is_some() && known.satellites == Some(8));
    let old = receiver.here(16_001);
    assert!(old.position.is_none() && old.time.is_none() && old.satellites.is_none());
    // Another kind of line does not make it new.
    receiver.feed(b"$GPVTG,,T,,M,0.004,N,0.008,K,A*2F\r\n", 16_001);
    assert_eq!((receiver.here(16_001), receiver.heard_at()), (old, Some(1_000)));
}

fn position() -> impl Strategy<Value = Position> {
    let near = 0..=1_000i64;
    let latitude = prop_oneof![-90_000_000..=90_000_000i64, near.clone(), 89_999_000..=90_000_000i64];
    let longitude = prop_oneof![-180_000_000..=180_000_000i64, near, 179_999_000..=180_000_000i64];
    (latitude, longitude)
        .prop_map(|(latitude, longitude)| Position { latitude: Decimal(latitude), longitude: Decimal(longitude) })
}

/// The distance in centimeters, and the angle in degrees from the north to the right.
fn great_circle(here: &Position, there: &Position) -> (f64, f64) {
    let radians = |angle: Decimal| (angle.0 as f64 / 1e6).to_radians();
    let (from, to) = (radians(here.latitude), radians(there.latitude));
    let between = radians(Decimal(there.longitude.0 - here.longitude.0));
    let half = ((to - from) / 2.0).sin().powi(2) + from.cos() * to.cos() * (between / 2.0).sin().powi(2);
    let arc = 2.0 * half.sqrt().atan2((1.0 - half).max(0.0).sqrt());
    let north = from.cos() * to.sin() - from.sin() * to.cos() * between.cos();
    let east = between.sin() * to.cos();
    (arc * 637_100_000.0, east.atan2(north).to_degrees().rem_euclid(360.0))
}

proptest! {
    #[test]
    fn a_way_is_the_one_of_a_round_earth(here in position(), there in position()) {
        let way = here.way_to(&there);
        let (distance, bearing) = great_circle(&here, &there);
        let ours = f64::from(way.centimeters);
        prop_assert!((ours - distance).abs() <= 5.0 + distance * 2e-6, "{} and not {}", ours, distance);
        // Close to the other side of the Earth, and within a few meters, every direction is right.
        if (1_000.0..2_001_000_000.0).contains(&distance) {
            let direction = way.direction.expect("it is another place");
            let middle = direction as u8 as f64 * 45.0;
            let off = (bearing - middle + 540.0).rem_euclid(360.0) - 180.0;
            prop_assert!(off.abs() <= 22.6, "{:?} and not {} degrees", direction, bearing);
        }
    }

    #[test]
    fn a_place_nearby_is_in_the_right_direction(
        latitude in -80_000_000..80_000_000i64, longitude in -180_000_000..180_000_000i64,
    ) {
        let here = Position { latitude: Decimal(latitude), longitude: Decimal(longitude) };
        let north = Position { latitude: Decimal(latitude + 100), longitude: Decimal(longitude) };
        prop_assert_eq!(here.way_to(&north).direction, Some(Direction::North));
        prop_assert_eq!(north.way_to(&here).direction, Some(Direction::South));
        prop_assert_eq!(here.way_to(&north).centimeters / 100, 11);
    }

    #[test]
    fn no_bytes_do_harm(pieces in prop::collection::vec(prop::collection::vec(any::<u8>(), 0..200), 0..10)) {
        let mut receiver = Receiver::new();
        for piece in pieces {
            receiver.feed(&piece, 0);
        }
        // What was heard of the last line is over.
        receiver.feed(b"\r\n", 0);
        receiver.feed(LINE, 0);
        prop_assert_eq!(receiver.here(0).satellites, Some(8));
    }
}
