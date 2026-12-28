// SPDX-License-Identifier: GPL-3.0-only

//! Messages both ways over a [`Stream`]: each answer finds the one who asked, and events go to whoever follows them.

use std::{
    collections::HashMap,
    io::{Read, Write},
    mem,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use prost::Message as _;

use crate::{
    Error, Problem, Stream,
    oxi::{self, message::Body, reply, request},
    pb::{CommandStatus, Main, StopSession, main::Content},
    pb_gui::SendInputEventRequest,
    shell::is_nothing,
};

/// How long a device may say nothing to a request of ours. It answers those at once.
pub(crate) const ANSWERS_WITHIN: Duration = Duration::from_secs(10);
/// The same for an old one, which is answered when it is done, such as when a full folder is deleted.
const WORKS_WITHIN: Duration = Duration::from_secs(60);
/// The largest message of a device has a kilobyte. Longer than this is something else.
const NONSENSE: usize = 0x1_0000;

const LOST: Error = Error::LinkLost { may_be_done: false };

/// A device at the other end of a [`Stream`]. The stream goes when the connection is over, and does not wait until nobody
/// has the connection any more: a computer gives a port to someone else, or its name to a cable that is back, only after
/// it was closed.
pub struct Connection {
    shared: Arc<Shared>,
    reader: Mutex<Option<JoinHandle<()>>>,
    /// A device keeps one old message at a time, and a second one would hold up all that comes after it, a stop too.
    old: Mutex<()>,
    /// It takes four requests of ours. One at a time is enough, as each is answered at once.
    ours: Mutex<()>,
}

struct Shared {
    /// None once it is over. The other half of the stream belongs to the thread that reads, which ends then.
    write: Mutex<Option<Box<dyn Write + Send>>>,
    waiting: Mutex<Waiting>,
    is_over: AtomicBool,
    /// It ended below the messages: the stream did, and not what one of the two said or left out.
    is_cut: AtomicBool,
}

#[derive(Default)]
struct Waiting {
    /// The number of the last request.
    last: u32,
    answers: HashMap<u32, Sender<Main>>,
    followers: Vec<Sender<oxi::Event>>,
    /// Whoever has the display of the device, and gets its keys.
    keys: Vec<Sender<SendInputEventRequest>>,
}

impl Shared {
    fn waiting(&self) -> MutexGuard<'_, Waiting> {
        lock(&self.waiting)
    }

    /// Whoever waits hears of it, as nobody is left who could answer.
    fn end(&self) {
        self.is_over.store(true, Ordering::Relaxed);
        let mut waiting = self.waiting();
        drop((mem::take(&mut waiting.answers), mem::take(&mut waiting.followers), mem::take(&mut waiting.keys)));
        drop(waiting);
        drop(lock(&self.write).take());
    }

    fn cut(&self) {
        // Whoever ended it before closed the stream too.
        if !self.is_over.load(Ordering::Relaxed) {
            self.is_cut.store(true, Ordering::Relaxed);
        }
        self.end();
    }

    fn read(&self, mut from: Box<dyn Read + Send>) {
        let mut heard = Vec::new();
        let mut piece = [0; 4096];
        while !self.is_over.load(Ordering::Relaxed) {
            match from.read(&mut piece) {
                Ok(length @ 1..) => heard.extend_from_slice(&piece[..length]),
                Err(error) if is_nothing(&error) => continue,
                Ok(_) | Err(_) => return self.cut(),
            }
            loop {
                match next(&heard) {
                    Ok(Some((main, length))) => {
                        heard.drain(..length);
                        self.hear(main);
                    }
                    Ok(None) => break,
                    Err(()) => return self.end(),
                }
            }
        }
        self.end();
    }

    fn hear(&self, main: Main) {
        let mut waiting = self.waiting();
        if let Some(Content::Oxi(oxi::Message { body: Some(Body::Event(event)) })) = main.content {
            waiting.followers.retain(|follower| follower.send(event.clone()).is_ok());
            return;
        }
        if let Some(Content::GuiSendInputEventRequest(key)) = main.content {
            waiting.keys.retain(|keys| keys.send(key).is_ok());
            return;
        }
        let (id, is_last) = (main.command_id, !main.has_next);
        // What nobody asked for, such as a picture of a mirror, has no number of a request.
        if let Some(answer) = waiting.answers.get(&id)
            && (answer.send(main).is_err() || is_last)
        {
            waiting.answers.remove(&id);
        }
    }
}

/// The first message, when all of it is there, and how many bytes it takes.
fn next(heard: &[u8]) -> Result<Option<(Main, usize)>, ()> {
    let mut rest = heard;
    let Ok(length) = prost::decode_length_delimiter(&mut rest) else {
        // A length takes at most ten bytes.
        return if heard.len() < 10 { Ok(None) } else { Err(()) };
    };
    if length > NONSENSE {
        return Err(());
    }
    let start = heard.len() - rest.len();
    let Some(message) = rest.get(..length) else { return Ok(None) };
    Main::decode(message).map(|main| Some((main, start + length))).map_err(|_| ())
}

impl Connection {
    /// From where messages start.
    pub fn over(stream: Stream) -> Self {
        let shared = Arc::new(Shared {
            write: Mutex::new(Some(stream.write)),
            waiting: Mutex::default(),
            is_over: AtomicBool::new(false),
            is_cut: AtomicBool::new(false),
        });
        let reader = {
            let shared = shared.clone();
            thread::spawn(move || shared.read(stream.read))
        };
        Self { shared, reader: Mutex::new(Some(reader)), old: Mutex::default(), ours: Mutex::default() }
    }

    /// The device is gone, or it said something that is no message.
    pub fn is_over(&self) -> bool {
        self.shared.is_over.load(Ordering::Relaxed)
    }

    /// The stream ended, and nobody here ended it. On a cable that means that the port is gone.
    pub(crate) fn is_cut(&self) -> bool {
        self.shared.is_cut.load(Ordering::Relaxed)
    }

    /// Asks in our words, and gives the answer. A problem is an error.
    pub fn ask(&self, operation: request::Operation, within: Duration) -> Result<reply::Result, Error> {
        let _one = lock(&self.ours);
        let (id, answers) = self.expect()?;
        let request = oxi::Request { operation: Some(operation) };
        self.send(id, false, Content::Oxi(oxi::Message { body: Some(Body::Request(request)) }))?;
        let main = self.hear(&answers, within)?;
        match main.content {
            Some(Content::Oxi(oxi::Message { body: Some(Body::Reply(reply)) })) => match reply.result {
                Some(reply::Result::Problem(problem)) => Err(Problem::from(problem).into()),
                Some(result) => Ok(result),
                None => Err(Error::NotUnderstood("it gave an answer that a newer oxi may know")),
            },
            _ => Err(match failed(&main) {
                Some(problem) => problem.into(),
                None => Error::NotUnderstood("it answered with something else"),
            }),
        }
    }

    /// Asks in the words of every Flipper. A file goes out in parts, and an answer can come in parts too.
    pub fn ask_old(
        &self,
        parts: impl IntoIterator<Item = Content>,
        mut each: impl FnMut(Content),
    ) -> Result<(), Error> {
        let _one = lock(&self.old);
        let (id, answers) = self.expect()?;
        let mut parts = parts.into_iter().peekable();
        while let Some(part) = parts.next() {
            self.send(id, parts.peek().is_some(), part)?;
            match answers.try_recv() {
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => return Err(LOST),
                // It is over before all was sent, so it went wrong, and the rest is of no use.
                Ok(main) if parts.peek().is_some() => {
                    let problem = failed(&main).map(Error::from);
                    return Err(problem.unwrap_or(Error::NotUnderstood("it answered before it had the whole file")));
                }
                Ok(main) => return self.hear_parts(main, &answers, &mut each),
            }
        }
        let first = self.hear(&answers, WORKS_WITHIN)?;
        self.hear_parts(first, &answers, &mut each)
    }

    fn hear_parts(
        &self,
        mut main: Main,
        answers: &Receiver<Main>,
        each: &mut impl FnMut(Content),
    ) -> Result<(), Error> {
        loop {
            if let Some(problem) = failed(&main) {
                return Err(problem.into());
            }
            let has_next = main.has_next;
            if let Some(content) = main.content {
                each(content);
            }
            if !has_next {
                return Ok(());
            }
            main = self.hear(answers, WORKS_WITHIN)?;
        }
    }

    /// Every event from now on. The device only sends them after it was asked to.
    pub fn events(&self) -> Receiver<oxi::Event> {
        let (follower, events) = mpsc::channel();
        if !self.is_over() {
            self.shared.waiting().followers.push(follower);
        }
        events
    }

    /// The keys of the device from now on, while a program has its display.
    pub fn keys(&self) -> Receiver<SendInputEventRequest> {
        let (sender, keys) = mpsc::channel();
        if !self.is_over() {
            self.shared.waiting().keys.push(sender);
        }
        keys
    }

    /// Says something of every Flipper that has no answer, or whose answer changes nothing. It waits while an old
    /// message is on its way.
    pub fn tell(&self, content: Content) -> Result<(), Error> {
        let _one = lock(&self.old);
        self.send(0, false, content)
    }

    fn expect(&self) -> Result<(u32, Receiver<Main>), Error> {
        let (answer, answers) = mpsc::channel();
        let mut waiting = self.shared.waiting();
        // It is said under this lock too, so nobody is left behind.
        if self.is_over() {
            return Err(LOST);
        }
        waiting.last += 1;
        let id = waiting.last;
        waiting.answers.insert(id, answer);
        Ok((id, answers))
    }

    fn hear(&self, answers: &Receiver<Main>, within: Duration) -> Result<Main, Error> {
        answers.recv_timeout(within).map_err(|error| {
            if error == RecvTimeoutError::Timeout {
                // It may still answer, and then nobody would know to what.
                self.shared.end();
            }
            LOST
        })
    }

    fn send(&self, command_id: u32, has_next: bool, content: Content) -> Result<(), Error> {
        let main = Main { command_id, has_next, content: Some(content), ..Default::default() };
        let sent = match lock(&self.shared.write).as_mut() {
            Some(write) => write.write_all(&main.encode_length_delimited_to_vec()).and_then(|()| write.flush()),
            None => return Err(LOST),
        };
        sent.map_err(|error| {
            if is_nothing(&error) {
                self.shared.end()
            } else {
                self.shared.cut()
            }
            LOST
        })
    }

    /// Ends it for everyone who has it. The port is free afterwards.
    pub fn close(&self) {
        if !self.is_over() {
            // The cable is a terminal again for the next one. If it does not hear this, it hears that the port closed.
            let _ = self.send(0, false, Content::StopSession(StopSession {}));
        }
        self.shared.end();
        if let Some(reader) = lock(&self.reader).take() {
            let _ = reader.join();
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.close();
    }
}

/// Why an old message was not done. When the device refuses it, it says so in our words too, as the old ones do not tell a
/// person who pressed Back from a device that has no time.
fn failed(main: &Main) -> Option<Problem> {
    let status = CommandStatus::try_from(main.command_status).unwrap_or(CommandStatus::Error);
    if status == CommandStatus::Ok {
        return None;
    }
    Some(match &main.content {
        Some(Content::Oxi(oxi::Message {
            body: Some(Body::Reply(oxi::Reply { result: Some(reply::Result::Problem(problem)) })),
        })) => problem.clone().into(),
        _ => Problem::of_old(status),
    })
}

/// What is behind these locks is whole after each change, also when a thread ended in the middle of something else.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::*;

    /// One half of a port, which is open as long as one of them is there. The cable is out.
    struct Half {
        _port: Arc<()>,
    }

    impl Read for Half {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
    }

    impl Write for Half {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_cable_that_is_out_frees_its_port_while_someone_still_has_the_connection() {
        let port = Arc::new(());
        let half = || Box::new(Half { _port: port.clone() });
        let connection = Connection::over(Stream { read: half(), write: half() });
        // Nobody asks for anything, and nobody closes it.
        let reader = lock(&connection.reader).take().expect("a thread that reads");
        reader.join().expect("it does not panic");
        assert!(connection.is_over() && connection.is_cut());
        assert_eq!(Arc::strong_count(&port), 1);
    }

    /// A device that is there and never says anything.
    struct Silent;

    impl Read for Silent {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::ErrorKind::TimedOut.into())
        }
    }

    #[test]
    fn a_device_that_does_not_answer_in_time_is_lost_and_nobody_waits_for_it_again() {
        let connection = Connection::over(Stream { read: Box::new(Silent), write: Box::new(io::sink()) });
        let ask = |within| connection.ask(request::Operation::JobGet(oxi::JobGet { job: 1 }), within);
        let answer = ask(Duration::ZERO);
        assert!(matches!(answer, Err(Error::LinkLost { may_be_done: false })), "{answer:?}");
        assert!(connection.is_over() && !connection.is_cut());
        assert!(ask(ANSWERS_WITHIN).is_err());
    }
}
