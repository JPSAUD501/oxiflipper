// SPDX-License-Identifier: GPL-3.0-only

//! What the firmware tells a developer. The last lines are kept, for whoever connects later, and all of them go to a probe
//! at once. The person can also have them on a serial port of the header, as upstream does: `header/modules.rs` reads them.

use core::{
    fmt::Arguments,
    sync::atomic::{AtomicU8, Ordering::Relaxed},
};

use embassy_sync::{
    blocking_mutex::{CriticalSectionMutex, raw::CriticalSectionRawMutex},
    signal::Signal,
};
use embassy_time::Instant;
use oxiflipper_services::{
    Text,
    log::{LONGEST, Level, Line, Log, Read, Reader},
};

/// About sixty lines.
const SIZE: usize = 4096;

static LOG: CriticalSectionMutex<Log<SIZE>> = CriticalSectionMutex::new(Log::new());

static NEW: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// The most that gets in, as a [`Level`].
static MOST: AtomicU8 = AtomicU8::new(Level::Info as u8);

/// Says something, with how much it matters and who says it.
macro_rules! say {
    ($level:expr, $tag:literal, $($text:tt)+) => {
        $crate::log::push($level, $tag, format_args!($($text)+))
    };
}
pub(crate) use say;

/// 0 is what the firmware thinks right, and 1 is upstream's for nothing at all.
pub fn take_up_to(level: u8) {
    MOST.store(if level == 0 { Level::Info as u8 } else { level }, Relaxed);
}

pub fn push(level: Level, tag: &str, text: Arguments<'_>) {
    if level as u8 > MOST.load(Relaxed) {
        return;
    }
    let text = Text::<LONGEST>::from_format(text);
    let line = Line { level, time: Instant::now().as_millis() as u32, tag, text: text.as_str() };
    LOG.lock(|log| log.push(line));
    NEW.signal(());
    // Not by the levels of defmt, which are chosen when the firmware is built.
    defmt::println!("[{=char}][{=str}] {=str}", level.letter(), tag, text.as_str());
}

/// Where one that starts now reads from, which is the oldest line.
pub fn reader() -> Reader {
    LOG.lock(|log| log.reader())
}

/// The next line for whoever shows or sends them, in `room`.
pub fn read<'l>(reader: &mut Reader, room: &'l mut [u8; LONGEST]) -> Option<Read<'l>> {
    LOG.lock(|log| log.read(reader, room))
}

/// Waits until there is a line since the last time that this ended. One at a time can.
pub async fn more() {
    NEW.wait().await;
}
