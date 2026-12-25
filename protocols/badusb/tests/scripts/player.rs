// SPDX-License-Identifier: GPL-3.0-only

//! A person with a script and a computer, whose time only goes by when nobody has anything to do.

use oxiflipper_badusb::{Doing, End, Layout, Run, Step};
use oxiflipper_hid::{Lamps, Link, Report};

/// Long after the computer saw the keyboard, so the script starts at once.
pub const STARTED: u64 = 10_000;

/// What happens while a script runs, as the golden files name it.
#[derive(Clone, Copy, Debug)]
pub enum Event {
    /// The key OK: it stops the script, or lets it go on if it waits for that.
    Ok,
    /// Pauses, or goes on.
    Pause,
    Disconnect,
    /// The card is pulled out.
    Unreadable,
}

/// All that a computer saw, and what the person saw at the end. What is typed is written as the golden files have
/// it: each report without the zeros at its end, and `+100` where time goes by.
#[derive(Default, Debug)]
pub struct Seen {
    pub typed: String,
    /// None when the script waits for the person for ever.
    pub end: Option<End>,
    pub line: u32,
    pub elapsed: u64,
}

pub struct Setup<'a> {
    pub link: Link,
    pub layout: &'a Layout,
    pub lamps: Option<Lamps>,
    /// How much of the script is read at a time.
    pub part: usize,
    pub events: &'a [(u64, Event)],
}

impl Default for Setup<'_> {
    fn default() -> Self {
        Self { link: Link::Usb, layout: &Layout::US, lamps: None, part: 512, events: &[] }
    }
}

pub fn describe(report: &Report, link: Link) -> String {
    let bytes = report.bytes(link).expect("this link knows all reports");
    let number = (link == Link::Bluetooth).then_some(report.number());
    let bytes: Vec<u8> = number.into_iter().chain(bytes.iter().copied()).collect();
    let length = bytes.iter().rposition(|byte| *byte != 0).expect("the number is not zero") + 1;
    bytes[..length].iter().map(|byte| format!("{byte:02X}")).collect()
}

pub fn play(script: &[u8], setup: &Setup) -> Seen {
    let mut run = Run::new(setup.layout);
    run.connected(0);
    setup.lamps.into_iter().for_each(|lamps| run.set_lamps(lamps));

    let mut words = Vec::new();
    let mut events = setup.events.iter().map(|(at, event)| (STARTED + at, *event)).peekable();
    let (mut now, mut said) = (STARTED, STARTED);
    let end = loop {
        while let Some((_, event)) = events.next_if(|(at, _)| *at <= now) {
            match (event, run.status(now).doing) {
                (Event::Ok, Doing::AwaitsButton) => run.go_on(now),
                (Event::Ok, _) => run.stop(now),
                (Event::Pause, Doing::Paused) => run.resume(now),
                (Event::Pause, _) => run.pause(now),
                (Event::Disconnect, _) => run.disconnected(now),
                (Event::Unreadable, _) => run.cannot_read(now),
            }
        }
        let next = events.peek().map(|(at, _)| *at);
        match run.next(now) {
            Step::Read { offset } => {
                let rest = script.get(usize::try_from(offset).expect("it is small")..).expect("it is in the file");
                run.read(&rest[..rest.len().min(setup.part)]);
            }
            Step::Send(report) => {
                if now != said {
                    words.push(format!("+{}", now - said));
                    said = now;
                }
                words.push(describe(&report, setup.link));
            }
            Step::Wait { until } => now = next.map_or(until, |at| at.min(until)),
            Step::Idle => match next {
                Some(at) => now = at,
                None => break None,
            },
            Step::Over(end) => break Some(end),
        }
    };
    let status = run.status(now);
    Seen { typed: words.join(" "), end, line: status.line, elapsed: status.elapsed_ms }
}
