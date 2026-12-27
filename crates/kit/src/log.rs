// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::Arguments;

use oxiflipper_design::Text;

use crate::With;

/// How much a line of the log matters, the most first. The person chooses up to which one gets in.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum LogLevel {
    Error,
    Warning,
    Info,
    Debug,
    Trace,
}

/// How many bytes a line of the log can have. What is longer is cut off.
pub const LONGEST_LOG: usize = 128;

impl With<'_> {
    /// Says something to whoever writes the app, and never to the person: a line in the log of the device, which adds the
    /// time and who said it. One that nobody wants is not even put together, so it may stay in the app.
    ///
    /// ```ignore
    /// with.log(LogLevel::Debug, format_args!("{count} entries, and the first is {:02x?}", &bytes[..8]));
    /// ```
    pub fn log(&mut self, level: LogLevel, text: Arguments<'_>) {
        if self.device.log_level().is_some_and(|most| level <= most) {
            self.device.log(level, Text::<LONGEST_LOG>::from_format(text).as_str());
        }
    }
}
