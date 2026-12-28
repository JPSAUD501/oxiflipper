// SPDX-License-Identifier: GPL-3.0-only

//! What the firmware tells a developer. The last lines are kept, for whoever connects later and for whoever wants to know
//! what came before a crash, because a restart leaves them. All of them go to a probe at once. The person can also have them on a serial port of the header, as upstream does: `header/modules.rs` reads them.

use core::{
    fmt::Arguments,
    future::poll_fn,
    mem::MaybeUninit,
    sync::atomic::{AtomicU8, AtomicU32, Ordering::Relaxed},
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
/// How many seconds the lines that somebody follows get in after they last said so.
const FOLLOWED: u32 = 5;

/// Nothing sets it to zero at the start.
#[unsafe(link_section = ".uninit.log")]
static mut LINES: MaybeUninit<Log<SIZE>> = MaybeUninit::uninit();

struct Kept {
    /// With where this run began, once somebody looked at them.
    lines: Option<(&'static mut Log<SIZE>, Reader)>,
    waiting: MultiWakerRegistration<WAITING>,
}

impl Kept {
    fn lines(&mut self) -> &mut (&'static mut Log<SIZE>, Reader) {
        self.lines.get_or_insert_with(|| {
            // SAFETY: this is done once, so there is one reference to it. It is all numbers, right whatever their bits are.
            let lines = unsafe { &mut *(&raw mut LINES).cast::<Log<SIZE>>() };
            let began = lines.take_up();
            (lines, began)
        })
    }
}

static LOG: CriticalSectionMutex<Kept> =
    CriticalSectionMutex::new(Kept { lines: None, waiting: MultiWakerRegistration::new() });

/// The most that gets in, as a [`Level`].
static MOST: AtomicU8 = AtomicU8::new(Level::Info as u8);
/// The same for whoever follows them, and until which second of this run.
static FOLLOWS: AtomicU32 = AtomicU32::new(0);
static UNTIL: AtomicU32 = AtomicU32::new(0);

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

/// Somebody follows the lines down to this level, and says so again and again. Of two of them, the one who wants more counts.
#[allow(dead_code, reason = "a trial can have nobody who asks")]
pub fn follow(level: Level) {
    FOLLOWS.store((level as u32).max(followed()), Relaxed);
    UNTIL.store(seconds() + FOLLOWED, Relaxed);
}

fn followed() -> u32 {
    if seconds() < UNTIL.load(Relaxed) { FOLLOWS.load(Relaxed) } else { 0 }
}

fn seconds() -> u32 {
    Instant::now().as_secs() as u32
}

/// Whether a line that matters this much gets in.
#[allow(dead_code, reason = "only the apps ask")]
pub fn takes(level: Level) -> bool {
    level as u8 <= MOST.load(Relaxed) || level as u32 <= followed()
}

pub fn push(level: Level, tag: &str, text: Arguments<'_>) {
    if !takes(level) {
        return;
    }
    let text = Text::<LONGEST>::from_format(text);
    let line = Line { level, time: Instant::now().as_millis() as u32, tag, text: text.as_str() };
    LOG.lock(|log| {
        log.lines().0.push(line);
        log.waiting.wake();
    });
    // Not by the levels of defmt, which are chosen when the firmware is built.
    defmt::println!("[{=char}][{=str}] {=str}", level.letter(), tag, text.as_str());
}

/// Where one that starts now reads from, which is the oldest line, also from before a restart.
#[allow(dead_code, reason = "a trial can have nobody who asks")]
pub fn reader() -> Reader {
    LOG.lock(|log| log.lines().0.reader())
}

/// The same for one that goes on by itself after a restart, and said what came before it already.
#[allow(dead_code, reason = "a trial can have nobody who asks")]
pub fn reader_of_this_run() -> Reader {
    LOG.lock(|log| {
        let (lines, began) = log.lines();
        lines.reader_from(*began)
    })
}

/// Where one reads from that knows the line with this number and all before it.
#[expect(dead_code, reason = "no test is opened yet")]
pub fn reader_after(number: u32) -> Reader {
    LOG.lock(|log| log.lines().0.reader_after(number))
}

/// The next line for whoever shows or sends them, in `room`.
pub fn read<'l>(reader: &mut Reader, room: &'l mut [u8; LONGEST]) -> Option<Read<'l>> {
    LOG.lock(|log| log.lines().0.read(reader, room))
}

/// Whether there is something that this one did not read yet.
pub fn has_more(reader: &Reader) -> bool {
    LOG.lock(|log| log.lines().0.has_more(reader))
}

/// Waits until there is something that this one did not read yet.
pub async fn more(reader: &Reader) {
    poll_fn(|context| {
        LOG.lock(|log| {
            if log.lines().0.has_more(reader) {
                return Poll::Ready(());
            }
            log.waiting.register(context.waker());
            Poll::Pending
        })
    })
    .await;
}
