// SPDX-License-Identifier: GPL-3.0-only

//! The line for commands that a Flipper has on its cable, in this terminal. What is typed goes there as it is, and what
//! comes back is shown as it is, so the device draws the line and knows its history. A file, or another program, can type
//! in place of a person.

use std::{
    io::{self, IsTerminal, Read, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use crossterm::terminal;
use oxiflipper_client::{Address, Error, Stream};

/// Ctrl+], as in telnet. The device has a use for every other one.
const LEAVE: u8 = 0x1d;
/// What the line for commands starts with, in this firmware and in upstream's.
const PROMPT: &[u8] = b">: ";
const ANSWERS_WITHIN: Duration = Duration::from_secs(3);

const LOST: Error = Error::LinkLost { may_be_done: false };

/// Until the person leaves, or the lines end.
pub fn open(address: &Address) -> Result<(), Error> {
    let stream = address.terminal()?;
    if io::stdin().is_terminal() { by_hand(stream) } else { by_lines(stream, io::stdin().lines(), io::stdout()) }
}

/// While it lives, each key comes at once and the terminal does nothing with it.
struct Raw;

impl Raw {
    fn start() -> Result<Self, Error> {
        terminal::enable_raw_mode().map_err(here)?;
        Ok(Self)
    }
}

impl Drop for Raw {
    fn drop(&mut self) {
        let _ = terminal::disable_raw_mode();
        println!();
    }
}

fn by_hand(Stream { mut read, mut write }: Stream) -> Result<(), Error> {
    eprintln!("Ctrl+] leaves.");
    let _raw = Raw::start()?;
    let is_over = Arc::new(AtomicBool::new(false));
    let over = is_over.clone();
    // Nothing ends a wait for a key, so this one stays behind until the program ends.
    thread::spawn(move || {
        let mut typed = [0; 64];
        while let Ok(count @ 1..) = io::stdin().read(&mut typed) {
            let typed = &typed[..count];
            let end = typed.iter().position(|key| *key == LEAVE);
            if send(&mut write, &typed[..end.unwrap_or(count)]).is_err() {
                // Whoever reads notices it too, and says so.
                return;
            }
            if end.is_some() {
                break;
            }
        }
        over.store(true, Ordering::Relaxed);
    });
    let mut said = [0; 512];
    while !is_over.load(Ordering::Relaxed) {
        let count = hear(&mut read, &mut said)?.unwrap_or(0);
        send(&mut io::stdout(), &said[..count]).map_err(here)?;
    }
    Ok(())
}

/// Each line waits until the device is done with the one before, or a command could take it for something to read.
fn by_lines(
    Stream { mut read, mut write }: Stream,
    lines: impl Iterator<Item = io::Result<String>>,
    mut to: impl Write,
) -> Result<(), Error> {
    show_until_ready(&mut read, &mut to, Some(ANSWERS_WITHIN))?;
    for line in lines {
        send(&mut write, format!("{}\r", line.map_err(here)?).as_bytes()).map_err(|_| LOST)?;
        show_until_ready(&mut read, &mut to, None)?;
    }
    send(&mut to, b"\n").map_err(here)
}

/// The device is ready when nothing follows its prompt.
fn show_until_ready(read: &mut dyn Read, to: &mut dyn Write, within: Option<Duration>) -> Result<(), Error> {
    let start = Instant::now();
    let mut last = Vec::new();
    let mut said = [0; 512];
    loop {
        match hear(read, &mut said)? {
            Some(count) => {
                send(to, &said[..count]).map_err(here)?;
                last.extend_from_slice(&said[..count]);
                last.drain(..last.len().saturating_sub(PROMPT.len()));
            }
            None if last == PROMPT => return Ok(()),
            None if within.is_some_and(|within| start.elapsed() > within) => {
                return Err(Error::NotUnderstood("it does not answer as the command line of a Flipper does"));
            }
            None => {}
        }
    }
}

/// How much came, or nothing after a moment of silence.
fn hear(read: &mut dyn Read, said: &mut [u8]) -> Result<Option<usize>, Error> {
    use io::ErrorKind::{Interrupted, TimedOut, WouldBlock};
    match read.read(said) {
        Ok(0) => Err(LOST),
        Ok(count) => Ok(Some(count)),
        Err(error) if matches!(error.kind(), TimedOut | WouldBlock | Interrupted) => Ok(None),
        Err(_) => Err(LOST),
    }
}

fn send(to: &mut dyn Write, bytes: &[u8]) -> io::Result<()> {
    to.write_all(bytes)?;
    to.flush()
}

fn here(why: io::Error) -> Error {
    Error::Here { path: "console".into(), why }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::VecDeque,
        sync::{Mutex, MutexGuard},
    };

    use super::*;

    /// Says these pieces, with a silence after each. An answer begins when a line came.
    #[derive(Clone)]
    struct Device(Arc<Mutex<State>>);

    struct State {
        says: VecDeque<&'static str>,
        answers: VecDeque<Vec<&'static str>>,
        heard: String,
        is_silent: bool,
    }

    impl Device {
        fn state(&self) -> MutexGuard<'_, State> {
            self.0.lock().expect("a lock")
        }
    }

    impl Read for Device {
        fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
            let mut state = self.state();
            state.is_silent = !state.is_silent;
            if state.is_silent {
                return Err(io::ErrorKind::TimedOut.into());
            }
            let said = state.says.pop_front().map_or(&[][..], str::as_bytes);
            bytes[..said.len()].copy_from_slice(said);
            Ok(said.len())
        }
    }

    impl Write for Device {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let mut state = self.state();
            assert!(state.says.is_empty(), "it was still at the line before");
            state.heard += str::from_utf8(bytes).expect("it is text");
            let answer = state.answers.pop_front().expect("another line");
            state.says.extend(answer);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_line_waits_for_the_end_of_the_one_before() {
        let state = State {
            says: ["Welcome\r\n", "\r\n>", ": "].into(),
            answers: [vec!["info\r\n", "a >: b\r\n", "\r\n>: "], vec!["\r\n>: "]].into(),
            heard: String::new(),
            is_silent: true,
        };
        let device = Device(Arc::new(Mutex::new(state)));
        let stream = Stream { read: Box::new(device.clone()), write: Box::new(device.clone()) };
        let mut shown = Vec::new();
        by_lines(stream, ["info", ""].map(|line| Ok(line.to_owned())).into_iter(), &mut shown).expect("a terminal");
        assert_eq!(device.state().heard, "info\r\r");
        assert_eq!(shown, b"Welcome\r\n\r\n>: info\r\na >: b\r\n\r\n>: \r\n>: \n");
    }
}
