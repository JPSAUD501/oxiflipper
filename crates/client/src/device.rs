// SPDX-License-Identifier: GPL-3.0-only

//! A device as a program uses it: it is opened when it is needed, it hears who asks, and a connection that is lost comes
//! back by itself.

use std::{
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

use serde_json::Value;

use crate::{
    Address, Connection, Error, Key, Keys, Refused, computed, computer,
    connection::{ANSWERS_WITHIN, lock},
    job, json,
    long::{Given, take_given},
    oxi::{
        self, ConnectionLeave, EventsFollow, Hello, HelloResult, HistoryRead, Job, JobGet, Pair, ScreenImageResult,
        event::What, job::State, problem::Code, reply::Result as Said, request::Operation as Ask,
    },
    pb::main::Content,
    pb_system::DeviceInfoRequest,
    request, result,
};

/// A person has a minute to answer, and the answer has to come back.
const DECIDES_WITHIN: Duration = Duration::from_secs(70);
/// How long a connection that was lost has to come back, and a port to be free. Whoever pulled a cable out needs a moment to
/// plug it in again, and the `oxi` of another agent keeps the port for a moment after each thing that it does.
const PATIENCE: Duration = Duration::from_secs(10);
const BETWEEN_TRIES: Duration = Duration::from_millis(100);
/// How often whoever waits looks whether that is still wanted.
const GLANCE: Duration = Duration::from_millis(100);
/// How long whoever waits for a job hears nothing of it before they ask again.
const ASKS_AGAIN: Duration = Duration::from_secs(5);

/// The first thing that Oxiflipper says about itself. No other firmware says it.
const OURS: &str = "oxiflipper_protocol";

/// What a program that nobody paired says that it is.
const NAME: &str = "oxi";

/// A device at an [`Address`]. Several threads can use it at once.
pub struct Device {
    address: Address,
    keys: Keys,
    patience: Duration,
    session: Mutex<Option<Arc<Session>>>,
    given: Mutex<Given>,
}

/// One connection, and what the device said when it began.
pub(crate) struct Session {
    pub connection: Connection,
    /// What it says about itself.
    pub info: Vec<(String, String)>,
    /// The secret that it was opened with.
    key: Option<Key>,
    /// None on another firmware.
    pub hello: Option<HelloResult>,
    /// One old message at a time, together with the look that comes before it.
    old: Mutex<()>,
}

/// How long to wait for a job, and who hears how it goes.
pub struct Wait<'a> {
    until: Option<Instant>,
    /// False when nobody wants to wait any more. The job goes on.
    told: Box<dyn FnMut(&Job) -> bool + 'a>,
}

impl<'a> Wait<'a> {
    pub fn for_the_end() -> Self {
        Self { until: None, told: Box::new(|_| true) }
    }

    pub fn at_most(time: Duration) -> Self {
        Self { until: Some(Instant::now() + time), ..Self::for_the_end() }
    }

    /// Called often, also when nothing changed.
    pub fn telling(self, told: impl FnMut(&Job) -> bool + 'a) -> Self {
        Self { told: Box::new(told), ..self }
    }

    fn is_over(&self) -> bool {
        self.until.is_some_and(|until| Instant::now() >= until)
    }
}

/// What came of an operation.
#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant, reason = "a computer has room for a job, whatever it found")]
pub enum Done {
    /// As the `outputSchema` of the operation has it.
    Said(Value),
    /// The operation is about a job: it started one, waited for it, looked at it or stopped it. It can still be running.
    Job(Box<Job>),
    /// The picture of the display.
    Image(ScreenImageResult),
}

impl Done {
    /// A job is as the `outputSchema` of "job.get" has it.
    pub fn into_json(self) -> Value {
        match self {
            Self::Said(value) => value,
            Self::Job(found) => job(&found),
            Self::Image(image) => result(&oxi::Reply { result: Some(Said::ScreenImage(image)) }),
        }
    }
}

impl Device {
    pub fn new(address: Address, keys: Keys) -> Self {
        Self { address, keys, patience: PATIENCE, session: Mutex::default(), given: Mutex::default() }
    }

    /// How long a connection that was lost has to come back, and a port that another program has to be free.
    pub fn with_patience(self, patience: Duration) -> Self {
        Self { patience, ..self }
    }

    pub const fn address(&self) -> &Address {
        &self.address
    }

    /// Does an operation by its name, such as "tag.read", with arguments that follow its `inputSchema`.
    pub fn run(&self, operation: &str, mut arguments: Value, wait: &mut Wait<'_>) -> Result<Done, Error> {
        let paths = self.put_long(operation, &mut arguments)?;
        let done = self.run_short(operation, arguments, wait);
        match &done {
            Ok(Done::Job(job)) => {
                let mut given = lock(&self.given);
                if !paths.is_empty() {
                    given.push((job.job, paths));
                }
                let over = if has_ended(job) { take_given(&mut given, job) } else { Vec::new() };
                drop(given);
                self.forget(over);
            }
            // The job may go on and need them.
            Err(error) if error.is_lost() => {}
            _ => self.forget(paths),
        }
        done
    }

    fn run_short(&self, operation: &str, arguments: Value, wait: &mut Wait<'_>) -> Result<Done, Error> {
        match request::<oxi::Request>(operation, arguments.clone()) {
            Ok(oxi::Request { operation: Some(asked) }) => {
                let (said, boot) = self.ask(asked, json::only_reads(operation))?;
                match said {
                    Said::Job(started) => self.wait(started.job, Some(boot), wait).map(|job| Done::Job(Box::new(job))),
                    Said::JobGet(job) | Said::JobStop(job) => Ok(Done::Job(Box::new(job))),
                    Said::ScreenImage(image) => Ok(Done::Image(image)),
                    Said::ScreenLook(screen) => Ok(said_of(Said::ScreenLook(self.read_on(screen)))),
                    Said::ScreenChoose(screen) => Ok(said_of(Said::ScreenChoose(self.read_on(screen)))),
                    Said::ScreenPress(screen) => Ok(said_of(Said::ScreenPress(self.read_on(screen)))),
                    said => Ok(said_of(said)),
                }
            }
            Err(Refused::Arguments(why)) => Err(Refused::Arguments(why).into()),
            _ => match request::<computer::Request>(operation, arguments)?.operation {
                Some(computer::request::Operation::JobWait(asked)) => {
                    self.wait(asked.job, None, wait).map(|job| Done::Job(Box::new(job)))
                }
                Some(asked) => {
                    let done = self.compute(asked)?;
                    Ok(Done::Said(computed(&computer::Reply { result: Some(done) })))
                }
                None => Err(Refused::Unknown.into()),
            },
        }
    }

    /// Asks, and asks again after a lost connection when that can do no harm. It also gives the `boot` that the numbers in
    /// the answer belong to.
    pub(crate) fn ask(&self, asked: Ask, only_reads: bool) -> Result<(Said, u32), Error> {
        let mut session = self.session()?;
        let mut is_second = false;
        loop {
            let boot = session.hello()?.boot;
            match session.connection.ask(asked.clone(), ANSWERS_WITHIN) {
                Ok(said) => {
                    if matches!(said, Said::ConnectionLeave(_)) {
                        self.has_left(&session)?;
                    }
                    return Ok((said, boot));
                }
                Err(error) if error.is_lost() && !only_reads => return Err(Error::LinkLost { may_be_done: true }),
                Err(error) if error.is_lost() && !is_second => session = self.patient()?,
                Err(error) => return Err(error),
            }
            is_second = true;
        }
    }

    /// Someone paired it since, with another program that keeps its secrets in the same place.
    fn has_new_key(&self, session: &Session) -> Result<bool, Error> {
        if session.hello.is_none() {
            return Ok(false);
        }
        let key = self.keys.get(session.chip())?;
        Ok(key.is_some() && key != session.key)
    }

    /// Reads something in several steps, and starts again once when the connection is lost.
    pub(crate) fn read<T>(&self, reads: impl Fn(&Session) -> Result<T, Error>) -> Result<T, Error> {
        let read = reads(&*self.session()?);
        if read.as_ref().is_err_and(Error::is_lost) { reads(&*self.patient()?) } else { read }
    }

    /// Changes something, once.
    pub(crate) fn change<T>(&self, changes: impl FnOnce(&Session) -> Result<T, Error>) -> Result<T, Error> {
        changes(&*self.session()?)
            .map_err(|error| if error.is_lost() { Error::LinkLost { may_be_done: true } } else { error })
    }

    /// What the device says of itself, and whether this program may use it.
    pub fn greeting(&self) -> Result<Greeting, Error> {
        let session = self.session()?;
        let said = |key: &str| session.said(key).unwrap_or_default().to_owned();
        Ok(Greeting {
            name: said("hardware_name"),
            firmware: session.firmware().to_owned(),
            hello: session.hello,
            program: session.key.as_ref().map(|key| key.program.clone()),
        })
    }

    /// Asks the person, on the device, and keeps the secret when they say yes. They read `program`, in plain letters and at
    /// most 32 of them, and have to see `code`, from 0 to 9999, in both places.
    pub fn pair(&self, program: &str, code: u32) -> Result<(), Error> {
        let session = self.session()?;
        session.hello()?;
        let asked = Ask::Pair(Pair { program: program.into(), code });
        match session.connection.ask(asked, DECIDES_WITHIN)? {
            Said::Pair(said) => {
                let key = Key { program: program.into(), token: said.token };
                self.keys.put(session.chip(), &key)?;
                // The next one says who it is.
                self.close();
                Ok(())
            }
            _ => Err(Error::NotUnderstood("it answered a pairing with something else")),
        }
    }

    /// Gives the pairing back, and forgets it on this computer.
    pub fn unpair(&self) -> Result<(), Error> {
        let session = self.session()?;
        // The secret is good for nothing when the person took the pairing back before, and one of an older firmware stays
        // there until they do.
        if session.hello.is_some_and(|hello| hello.is_paired) {
            let asked = Ask::ConnectionLeave(ConnectionLeave {});
            match session.connection.ask(asked, ANSWERS_WITHIN) {
                Err(error) if !error.is(Code::NotPaired) && !error.is(Code::Unsupported) => return Err(error),
                _ => {}
            }
        }
        self.has_left(&session)
    }

    fn has_left(&self, session: &Session) -> Result<(), Error> {
        self.keys.remove(session.chip())?;
        // The next one says that it is a stranger.
        self.close();
        Ok(())
    }

    /// Waits for a job until it ends or `wait` is over, also when the connection is lost in between. With another `boot`
    /// its number means another job, or none.
    fn wait(&self, number: u32, boot: Option<u32>, wait: &mut Wait<'_>) -> Result<Job, Error> {
        let mut session = self.session()?;
        let boot = boot.unwrap_or(session.hello()?.boot);
        loop {
            if session.hello()?.boot != boot {
                return Err(Error::Restarted);
            }
            match session.watch(number, wait) {
                Err(error) if error.is_lost() => session = self.patient()?,
                done => return done,
            }
        }
    }

    /// All that changes on the device, after the event with this number.
    pub fn events(&self, after: u32) -> Result<Events<'_>, Error> {
        let session = self.session()?;
        let boot = session.hello()?.boot;
        let events = session.follow(after)?;
        Ok(Events { device: self, events, after, boot, has_failed: false })
    }

    /// Leaves the device to another program. It is opened again when it is needed, also by a thread that waits for a job.
    pub fn close(&self) {
        if let Some(session) = lock(&self.session).take() {
            session.connection.close();
        }
    }

    pub(crate) fn session(&self) -> Result<Arc<Session>, Error> {
        self.session_until(Instant::now() + self.patience)
    }

    /// The one that is open, or a new one. While another program has the port, it waits.
    fn session_until(&self, until: Instant) -> Result<Arc<Session>, Error> {
        let mut open = lock(&self.session);
        if let Some(session) = open.as_ref().filter(|session| !session.connection.is_over())
            && !self.has_new_key(session)?
        {
            return Ok(session.clone());
        }
        if let Some(session) = open.take() {
            session.connection.close();
        }
        loop {
            match Session::open(&self.address, &self.keys) {
                Err(Error::PortTaken(_)) if Instant::now() < until => thread::sleep(BETWEEN_TRIES),
                opened => {
                    let session = Arc::new(opened?);
                    *open = Some(session.clone());
                    return Ok(session);
                }
            }
        }
    }

    /// After the connection was lost.
    fn patient(&self) -> Result<Arc<Session>, Error> {
        self.patient_until(Instant::now() + self.patience)
    }

    fn patient_until(&self, until: Instant) -> Result<Arc<Session>, Error> {
        loop {
            match self.session_until(until) {
                // One that says nothing for a while is a Flipper as before, and not something else.
                Err(
                    Error::LinkLost { .. }
                    | Error::NotThere { .. }
                    | Error::CableOut(_)
                    | Error::ShutOut(_)
                    | Error::NotUnderstood(_),
                ) if Instant::now() < until => thread::sleep(BETWEEN_TRIES),
                Err(Error::NotThere { .. } | Error::CableOut(_) | Error::NotUnderstood(_)) => {
                    return Err(Error::LinkLost { may_be_done: false });
                }
                done => return done,
            }
        }
    }
}

fn said_of(said: Said) -> Done {
    Done::Said(result(&oxi::Reply { result: Some(said) }))
}

const fn has_ended(job: &Job) -> bool {
    job.state > State::Stopping as i32
}

/// What a device says when a program comes.
#[derive(Clone, Debug)]
pub struct Greeting {
    /// The name that its owner or its maker gave it.
    pub name: String,
    pub firmware: String,
    /// None on another firmware.
    pub hello: Option<HelloResult>,
    /// The name that this program was paired with.
    pub program: Option<String>,
}

impl Session {
    fn open(address: &Address, keys: &Keys) -> Result<Self, Error> {
        let connection = Connection::over(address.open()?);
        let mut info = Vec::new();
        let said = connection.ask_old([Content::SystemDeviceInfoRequest(DeviceInfoRequest {})], |said| {
            if let Content::SystemDeviceInfoResponse(said) = said {
                info.push((said.key, said.value));
            }
        });
        // Only a cable goes away by itself: a device on a socket closes that when it wants nobody.
        let is_out = |connection: &Connection| connection.is_cut() && matches!(address, Address::Usb(_));
        said.map_err(|error| match error.is_lost() {
            true if is_out(&connection) => Error::CableOut(address.clone()),
            // It ends a connection that it does not want without a word that every firmware shares.
            true => Error::ShutOut(address.clone()),
            false => error,
        })?;
        let mut session = Self { connection, info, key: None, hello: None, old: Mutex::default() };
        // On another firmware a message of ours ends the session.
        if session.said(OURS).is_some() {
            session.key = keys.get(session.chip())?;
            let (program, token) = match &session.key {
                Some(key) => (key.program.clone(), key.token.clone()),
                None => (NAME.to_owned(), Vec::new()),
            };
            match session.connection.ask(Ask::Hello(Hello { program, token }), ANSWERS_WITHIN) {
                Ok(Said::Hello(hello)) => session.hello = Some(hello),
                Err(error) if error.is_lost() && is_out(&session.connection) => {
                    return Err(Error::CableOut(address.clone()));
                }
                Err(error) => return Err(error),
                Ok(_) => return Err(Error::NotUnderstood("it answered a greeting with something else")),
            }
        }
        Ok(session)
    }

    fn said(&self, key: &str) -> Option<&str> {
        self.info.iter().find(|(name, _)| name == key).map(|(_, value)| value.as_str())
    }

    /// The number that its chip has and no other one.
    fn chip(&self) -> &str {
        self.said("hardware_uid").unwrap_or_default()
    }

    fn firmware(&self) -> &str {
        self.said("firmware_origin_fork").or(self.said("firmware_version")).unwrap_or("another firmware")
    }

    fn hello(&self) -> Result<HelloResult, Error> {
        self.hello.ok_or_else(|| Error::OtherFirmware(self.firmware().to_owned()))
    }

    /// Waits for a job, for as long as the connection holds.
    fn watch(&self, number: u32, wait: &mut Wait<'_>) -> Result<Job, Error> {
        let events = self.follow(0)?;
        loop {
            // An event does not carry what the job found.
            let asked = Ask::JobGet(JobGet { job: number });
            let Said::JobGet(mut job) = self.connection.ask(asked, ANSWERS_WITHIN)? else {
                return Err(Error::NotUnderstood("it answered for a job with something else"));
            };
            let asked_at = Instant::now();
            loop {
                if !(wait.told)(&job) || has_ended(&job) || wait.is_over() {
                    return Ok(job);
                }
                match events.recv_timeout(GLANCE) {
                    Ok(event) => match event.what {
                        Some(What::Job(now)) if now.job == number && has_ended(&now) => break,
                        Some(What::Job(now)) if now.job == number => job = now,
                        // A locked device says nothing more of its jobs, and it says so when it is asked.
                        Some(What::Lock(_)) => break,
                        _ => {}
                    },
                    // Nobody tells it when the person takes its pairing back, but it hears so when it asks.
                    Err(RecvTimeoutError::Timeout) if asked_at.elapsed() >= ASKS_AGAIN => break,
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return Err(Error::LinkLost { may_be_done: false }),
                }
            }
        }
    }

    pub fn follow(&self, after: u32) -> Result<Receiver<oxi::Event>, Error> {
        let events = self.connection.events();
        self.connection.ask(Ask::EventsFollow(EventsFollow { after }), ANSWERS_WITHIN)?;
        Ok(events)
    }

    /// Asks in the words of every Flipper for something that is the person's, such as a file.
    ///
    /// Before each one it looks whether it may. An old message can come from a program that knows no other words, so the
    /// device asks the person whether to let that one in, and they may have taken this pairing back a moment ago.
    pub fn ask_old(&self, parts: impl IntoIterator<Item = Content>, each: impl FnMut(Content)) -> Result<(), Error> {
        let _one = lock(&self.old);
        self.may_read()?;
        self.connection.ask_old(parts, each)
    }

    /// The device says why not. On another firmware everyone may.
    pub fn may_read(&self) -> Result<(), Error> {
        if self.hello.is_none() {
            return Ok(());
        }
        // Nothing was done before the first thing, so an empty page comes, or the reason why none does.
        self.connection.ask(Ask::HistoryRead(HistoryRead { before: 1 }), ANSWERS_WITHIN).map(drop)
    }
}

/// What changes on a device, as it happens. After a connection that was lost it goes on where it was.
pub struct Events<'d> {
    device: &'d Device,
    events: Receiver<oxi::Event>,
    /// The last one that was given, and the start of the device that its number belongs to.
    after: u32,
    boot: u32,
    has_failed: bool,
}

impl Events<'_> {
    /// One that lets the program in and is lost again each time has no more time than one that does not come back.
    fn go_on(&mut self) -> Result<(), Error> {
        let until = Instant::now() + self.device.patience;
        loop {
            let session = self.device.patient_until(until)?;
            let boot = session.hello()?.boot;
            if boot != self.boot {
                (self.boot, self.after) = (boot, 0);
            }
            match session.follow(self.after) {
                Err(error) if error.is_lost() && Instant::now() < until => thread::sleep(BETWEEN_TRIES),
                events => {
                    self.events = events?;
                    return Ok(());
                }
            }
        }
    }
}

impl Iterator for Events<'_> {
    type Item = Result<oxi::Event, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        while !self.has_failed {
            match self.events.recv() {
                // They all come again when another thread starts to follow them.
                Ok(event) if event.number <= self.after => {}
                Ok(event) => {
                    self.after = event.number;
                    return Some(Ok(event));
                }
                Err(_) => {
                    if let Err(error) = self.go_on() {
                        self.has_failed = true;
                        return Some(Err(error));
                    }
                }
            }
        }
        None
    }
}
