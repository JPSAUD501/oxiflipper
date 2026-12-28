// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::LogLevel;

use crate::wire::crosses_as;

crosses_as!(LogLevel { 0 => Error, 1 => Warning, 2 => Info, 3 => Debug, 4 => Trace });
