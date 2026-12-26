// SPDX-License-Identifier: GPL-3.0-only

//! The record of what programs did, on the card. It outlives the device being off, where the link only has the last few.
//!
//! It is a text, one line for each thing, and every line has the same length. So the last one is found without reading the
//! others, and a line can be written again when its thing was done once more, stopped or failed.

use oxiflipper_design::Text;
use oxiflipper_ports::{Deed, DeedState, Files, Folder, PEER_NAME};
use oxiflipper_storage::{Error, File, Stamp};

const OURS: Folder = Folder::new("oxiflipper");
const NEW: &str = "record.txt";
const OLD: &str = "record.old.txt";

/// "2026-12-25 14:32:00", who, the operation, what it was done to, how often and how it ended, with a space between.
const WIDTHS: [usize; 6] = [19, PEER_NAME, 32, 48, 10, 13];
const LINE: usize = 160;
const _: () = {
    let mut length = WIDTHS.len();
    let mut at = 0;
    while at < WIDTHS.len() {
        length += WIDTHS[at];
        at += 1;
    }
    assert!(length == LINE, "each has a space or the end of the line after it");
};

/// A file begins again after 256 KB, and the one before it stays.
const MOST_LINES: u32 = (256 * 1024 / LINE) as u32;
/// Nobody goes through more than that on the display, and to find those of one program takes longer with each.
const SHOWN: u32 = 300;
/// As many as the link still changes.
const OPEN: usize = 12;

/// Knows where the last things are in the file. There is one for as long as the same card is in.
pub struct Book {
    /// In the new file, and in the old one.
    lines: u32,
    old: u32,
    /// The number of a thing, and its line in the new file.
    open: [Option<(u32, u32)>; OPEN],
    /// Which of them is the next to go.
    next: usize,
    found: Option<Found>,
}

/// Where the last look ended, as the next one goes on from there.
struct Found {
    of: Text<PEER_NAME>,
    count: usize,
    at: usize,
    /// Counted from the last line on.
    back: u32,
}

impl Book {
    pub async fn open(files: &mut Files<'_>) -> Result<Self, Error> {
        let mut book = Self { lines: 0, old: 0, open: [None; OPEN], next: 0, found: None };
        for (name, lines) in [(NEW, &mut book.lines), (OLD, &mut book.old)] {
            *lines = match files.stat(OURS.path(name)?).await {
                // What is not a whole line was cut off with the power, and the next one goes over it.
                Ok(info) => u32::try_from(info.size / LINE as u64).unwrap_or(u32::MAX),
                Err(Error::NotFound) => 0,
                Err(error) => return Err(error),
            };
        }
        Ok(book)
    }

    /// Writes a thing down. `number` is the one that the link gave it: a thing that comes again with the same one has
    /// changed, and takes the place of the one before.
    pub async fn write(&mut self, files: &mut Files<'_>, number: u32, deed: &Deed) -> Result<(), Error> {
        self.found = None;
        let known = self.open.iter().flatten().find(|(of, _)| *of == number).map(|(_, line)| *line);
        if known.is_none() && self.lines >= MOST_LINES {
            files.replace(OURS.path(NEW)?, OURS.path(OLD)?).await?;
            (self.old, self.lines, self.open) = (self.lines, 0, [None; OPEN]);
        }
        let line = known.unwrap_or(self.lines);
        let path = OURS.path(NEW)?;
        let mut file = if self.lines == 0 { files.create(path).await? } else { files.open(path).await? };
        files.write(&mut file, start(line), &as_line(deed)).await?;
        if known.is_none() {
            self.lines += 1;
            if let Some(place) = self.open.get_mut(self.next) {
                *place = Some((number, line));
            }
            self.next = (self.next + 1) % OPEN;
        }
        Ok(())
    }

    /// One of the things that programs did, the last one first, of all of them or of the program with this name. It also
    /// says how many there are, which is how far `at` goes. It is what
    /// [`Links::poll_deed`](oxiflipper_ports::Links::poll_deed) wants.
    pub async fn read(
        &mut self,
        files: &mut Files<'_>,
        of: Option<&str>,
        at: usize,
    ) -> Result<(Option<Deed>, usize), Error> {
        let of = Text::of(of.unwrap_or_default());
        // They are asked for one after the other, so most are close behind the one before.
        let known = self.found.take().filter(|found| found.of == of && found.at <= at);
        let is_counted = known.is_some();
        let mut found = known.unwrap_or(Found { of, count: 0, at: 0, back: 0 });
        let (mut seen, mut back, mut deed) = (found.at, found.back, None);
        let mut pages = Pages::default();
        let end = self.lines.saturating_add(self.old).min(SHOWN);
        while back < end && !(is_counted && deed.is_some()) {
            if let Some(here) = self.line(files, &mut pages, back).await?
                && (found.of.as_str().is_empty() || here.who == found.of)
            {
                if seen == at {
                    (found.at, found.back, deed) = (seen, back, Some(here));
                }
                seen += 1;
            }
            back += 1;
        }
        if !is_counted {
            found.count = seen;
        }
        let count = found.count;
        self.found = Some(found);
        Ok((deed, count))
    }

    /// The line that is so far from the last one. None when somebody wrote something else there.
    async fn line(&self, files: &mut Files<'_>, pages: &mut Pages, back: u32) -> Result<Option<Deed>, Error> {
        let (path, file, line) = match self.lines.checked_sub(back + 1) {
            Some(line) => (NEW, &mut pages.new, line),
            None => (OLD, &mut pages.old, (self.lines + self.old).saturating_sub(back + 1)),
        };
        let file = match file {
            Some(file) => file,
            None => file.insert(files.open(OURS.path(path)?).await?),
        };
        let mut bytes = [0; LINE];
        let count = files.read(file, start(line), &mut bytes).await?;
        let mut deed = if count == LINE { from_line(&bytes) } else { None };
        // One that went on when the device was turned off did not get to its end.
        let is_open = path == NEW && self.open.iter().flatten().any(|(_, open)| *open == line);
        if let Some(deed) = deed.as_mut().filter(|deed| deed.state == DeedState::GoesOn && !is_open) {
            deed.state = DeedState::Stopped;
        }
        Ok(deed)
    }
}

/// The files, once they were needed.
#[derive(Default)]
struct Pages {
    new: Option<File>,
    old: Option<File>,
}

const fn start(line: u32) -> u64 {
    line as u64 * LINE as u64
}

const STATES: [(DeedState, &str); 4] = [
    (DeedState::Done, "done"),
    (DeedState::GoesOn, "going on"),
    (DeedState::Stopped, "stopped"),
    (DeedState::Failed, "failed"),
];

fn as_line(deed: &Deed) -> [u8; LINE] {
    let Stamp { year, month, day, hour, minute, second } = deed.at;
    let date = Text::<19>::from_format(format_args!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}"));
    let times = Text::<10>::from_format(format_args!("{}", deed.times));
    let state = STATES.iter().find(|(state, _)| *state == deed.state).map_or("", |(_, word)| word);
    let parts =
        [date.as_str(), deed.who.as_str(), deed.operation.as_str(), deed.target.as_str(), times.as_str(), state];
    let mut line = [b' '; LINE];
    let mut at = 0;
    for (part, width) in parts.into_iter().zip(WIDTHS) {
        let room = line.get_mut(at..at + width).unwrap_or_default();
        // A name comes from outside, and must not begin a line of its own.
        room.iter_mut().zip(part.bytes()).for_each(|(to, byte)| *to = if byte < b' ' { b' ' } else { byte });
        at += width + 1;
    }
    line[LINE - 1] = b'\n';
    line
}

fn from_line(line: &[u8; LINE]) -> Option<Deed> {
    let line = str::from_utf8(line).ok()?.strip_suffix('\n')?;
    let mut at = 0;
    let mut parts = [""; WIDTHS.len()];
    for (part, width) in parts.iter_mut().zip(WIDTHS) {
        *part = line.get(at..at + width)?.trim_end();
        at += width + 1;
    }
    let [date, who, operation, target, times, state] = parts;
    let number = |from: usize, to: usize| date.get(from..to)?.parse().ok();
    let year = number(0, 4)?;
    let number = |at: usize| number(at, at + 2).and_then(|number: u16| u8::try_from(number).ok());
    let at =
        Stamp { year, month: number(5)?, day: number(8)?, hour: number(11)?, minute: number(14)?, second: number(17)? };
    Some(Deed {
        who: Text::whole(who)?,
        operation: Text::whole(operation)?,
        target: Text::whole(target)?,
        times: times.parse().ok()?,
        at,
        state: STATES.iter().find(|(_, word)| *word == state)?.0,
    })
}
