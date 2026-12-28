// SPDX-License-Identifier: GPL-3.0-only

//! The cable of every Flipper starts as a terminal, with a line for commands. One of them makes it carry messages.

use std::{
    io,
    time::{Duration, Instant},
};

use crate::{Error, Stream};

const PROMPT: &[u8] = b">: ";
const START: &[u8] = b"start_rpc_session";
const WITHIN: Duration = Duration::from_secs(3);

/// From the line for commands to where messages start.
pub(crate) fn start(stream: &mut Stream) -> Result<(), Error> {
    let until = Instant::now() + WITHIN;
    // Ctrl+C ends a command that goes on, and forgets what someone typed and did not send.
    write(stream, b"\x03")?;
    read_to(stream, PROMPT, until)?;
    write(stream, &[START, b"\r"].concat())?;
    // It writes the line back, and what comes after its end is the first message.
    read_to(stream, START, until)?;
    read_to(stream, b"\n", until)
}

fn write(stream: &mut Stream, bytes: &[u8]) -> Result<(), Error> {
    let sent = stream.write.write_all(bytes).and_then(|()| stream.write.flush());
    sent.map_err(|error| match is_nothing(&error) {
        true => Error::NotUnderstood("it takes nothing that is sent to it"),
        false => Error::LinkLost { may_be_done: false },
    })
}

fn read_to(stream: &mut Stream, end: &[u8], until: Instant) -> Result<(), Error> {
    let mut heard = Vec::new();
    // One by one, as what comes after the end is not ours to take.
    let mut byte = [0];
    while !heard.ends_with(end) {
        match stream.read.read(&mut byte) {
            Ok(0) => return Err(Error::LinkLost { may_be_done: false }),
            Ok(_) => heard.push(byte[0]),
            Err(error) if is_nothing(&error) => {}
            Err(_) => return Err(Error::LinkLost { may_be_done: false }),
        }
        if Instant::now() > until {
            return Err(Error::NotUnderstood("it does not answer as the command line of a Flipper does"));
        }
    }
    Ok(())
}

/// Nothing came yet.
pub(crate) fn is_nothing(error: &io::Error) -> bool {
    matches!(error.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted)
}

#[cfg(test)]
mod tests {
    use std::{
        io::{Cursor, Read, Write},
        sync::{Arc, Mutex},
    };

    use super::*;

    #[derive(Clone, Default)]
    struct Sent(Arc<Mutex<Vec<u8>>>);

    impl Write for Sent {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().expect("a lock").write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// What Momentum says, by its source at `mntm-012`: a greeting and a line when the port opens, `^C` and a new line for
    /// that key, each letter as it comes, and the end of the line before the command starts.
    #[test]
    fn a_session_starts_right_after_the_line_that_was_written_back() {
        let said = b"\x1b[0m Welcome to Flipper Zero\r\n\r\n>: ^C\r\n>: start_rpc_session\r\n\x05\x08\x01";
        let sent = Sent::default();
        let mut stream = Stream { read: Box::new(Cursor::new(said.to_vec())), write: Box::new(sent.clone()) };
        start(&mut stream).expect("a session");
        assert_eq!(*sent.0.lock().expect("a lock"), b"\x03start_rpc_session\r");
        let mut rest = Vec::new();
        stream.read.read_to_end(&mut rest).expect("the first message");
        assert_eq!(rest, b"\x05\x08\x01");
    }
}
