// SPDX-License-Identifier: GPL-3.0-only

//! What the firmware tells a developer. The last lines are kept, for whoever connects later, and all of them go to a probe
//! at once. The person can also have them on a serial port of the header, as upstream does: `header/modules.rs` reads them.

use core::{
    fmt::Arguments,
    future::poll_fn,
    sync::atomic::{AtomicU8, Ordering::Relaxed},
    task::Poll,
};

use embassy_sync::{blocking_mutex::CriticalSectionMutex, waitqueue::MultiWakerRegistration};
use embassy_time::Instant;
use oxiflipper_services::{
    Text,
    log::{LONGEST, Level, Line, Log, Read, Reader},
};

/// About thirty lines.
const SIZE: usize = 2048;
/// How many can wait for a line: two serial ports, a console on the cable and one over Bluetooth, a program and a screen.
/// One more would only wake the others too often.
const WAITING: usize = 6;

struct Kept {
    lines: Log<SIZE>,
    waiting: MultiWakerRegistration<WAITING>,
}

static LOG: CriticalSectionMutex<Kept> =
    CriticalSectionMutex::new(Kept { lines: Log::new(), waiting: MultiWakerRegistration::new() });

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
    LOG.lock(|log| {
        log.lines.push(line);
        log.waiting.wake();
    });
    // Not by the levels of defmt, which are chosen when the firmware is built.
    defmt::println!("[{=char}][{=str}] {=str}", level.letter(), tag, text.as_str());
}

/// Where one that starts now reads from, which is the oldest line.
pub fn reader() -> Reader {
    LOG.lock(|log| log.lines.reader())
}

/// Where one reads from that knows the line with this number and all before it.
#[expect(dead_code, reason = "no test is opened yet")]
pub fn reader_after(number: u32) -> Reader {
    LOG.lock(|log| log.lines.reader_after(number))
}

/// The next line for whoever shows or sends them, in `room`.
pub fn read<'l>(reader: &mut Reader, room: &'l mut [u8; LONGEST]) -> Option<Read<'l>> {
    LOG.lock(|log| log.lines.read(reader, room))
}

/// Waits until there is something that this one did not read yet.
pub async fn more(reader: &Reader) {
    poll_fn(|context| {
        LOG.lock(|log| {
            if log.lines.has_more(reader) {
                return Poll::Ready(());
            }
            log.waiting.register(context.waker());
            Poll::Pending
        })
    })
    .await;
}
