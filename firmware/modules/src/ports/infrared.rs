// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "infrared"))]

pub use oxiflipper_area_infrared::{self as infrared, Infrared, Ports as InfraredPorts};
