// SPDX-License-Identifier: GPL-3.0-only

//! A device on a socket of this computer, for whoever has no Flipper at hand and for the tests of all the rest. A program
//! talks to it as to a real one. Its keys are not on the socket: only who started it has them.

mod apps;
mod device;
mod doors;
mod inside;
mod people;
mod room;
mod update;

use std::{
    collections::HashMap,
    fmt,
    io::{self, Read, Write},
    net::{Ipv4Addr, Shutdown, TcpListener, TcpStream},
    str::FromStr,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use oxiflipper_client::Address;
use oxiflipper_design::Key;
use oxiflipper_link::{REFUSED_FOR, SessionId};

use device::{Flipper, Kept};
use room::{Body, Desks, Room};

pub use device::{Act, Notice};

/// How often a device with a clock of its own looks at it.
const TICK: Duration = Duration::from_millis(40);
/// There is no heap on a real device, so what is large there is on the stack here. In bytes.
const STACK: usize = 16 << 20;

/// How the time goes by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clock {
    Real,
    /// It stands still until [`Simulator::pass`].
    ByHand,
}

/// A device that runs. It is gone when this is dropped.
pub struct Simulator {
    port: u16,
    inputs: Sender<Input>,
    device: Option<JoinHandle<()>>,
}

enum Input {
    Connected(TcpStream),
    Heard(usize, Vec<u8>),
    Left(usize),
    Act(Act),
    Pass(u64),
    Show(Sender<String>),
    End,
}

impl Simulator {
    /// On a port that only this computer reaches. 0 is any that is free. It also gives what the person sees, as it happens.
    pub fn start(port: u16, is_planned: bool, clock: Clock) -> io::Result<(Self, Receiver<Notice>)> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        let port = listener.local_addr()?.port();
        let (inputs, input) = mpsc::channel();
        let (notice, notices) = mpsc::channel();
        let arrived = inputs.clone();
        // It ends with the program, or with the first one who comes after the device is gone.
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                if arrived.send(Input::Connected(stream)).is_err() {
                    break;
                }
            }
        });
        let own = inputs.clone();
        let device = thread::Builder::new().stack_size(STACK).spawn(move || {
            // The same port is the same device for a program that was paired with it.
            let body = Body::new(format!("51D000000000{port:04X}"));
            let mut kept = Some(Kept::new());
            let start = Instant::now();
            let mut board = Board { programs: HashMap::new(), last: 0, own, notice, clock, start, by_hand: 0 };
            // It turns once for each start of the device.
            while let Some(before) = kept.take() {
                let desks = Desks::default();
                let room = Room::new(&body, &desks);
                kept = board.run(Flipper::new(&room, before, is_planned), &input);
            }
        })?;
        Ok((Self { port, inputs, device: Some(device) }, notices))
    }

    pub const fn address(&self) -> Address {
        Address::Simulator(self.port)
    }

    pub fn act(&self, act: Act) {
        let _ = self.inputs.send(Input::Act(act));
    }

    /// Lets time go by, in milliseconds, for a device whose clock does not.
    pub fn pass(&self, time: u64) {
        let _ = self.inputs.send(Input::Pass(time));
    }

    /// The display, drawn with letters.
    pub fn show(&self) -> String {
        let (answer, picture) = mpsc::channel();
        let _ = self.inputs.send(Input::Show(answer));
        picture.recv().unwrap_or_default()
    }
}

impl Drop for Simulator {
    fn drop(&mut self) {
        let _ = self.inputs.send(Input::End);
        if let Some(device) = self.device.take() {
            let _ = device.join();
        }
        // Whoever listens hears that nobody is there any more, and gives the port back.
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
    }
}

/// The sockets of the device, in the place of the cable.
struct Board {
    programs: HashMap<usize, Program>,
    last: usize,
    own: Sender<Input>,
    notice: Sender<Notice>,
    clock: Clock,
    start: Instant,
    /// How far somebody moved the time, in milliseconds.
    by_hand: u64,
}

struct Program {
    session: SessionId,
    stream: TcpStream,
    /// What the device had no room for yet.
    waiting: Vec<u8>,
}

impl Board {
    /// Until the device starts again, and then it gives what is kept. It gives nothing once nobody needs the device any
    /// more.
    fn run(&mut self, mut flipper: Flipper<'_, '_>, inputs: &Receiver<Input>) -> Option<Kept> {
        let flipper = &mut flipper;
        let starts_again = loop {
            let input = match self.clock {
                Clock::ByHand => inputs.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Clock::Real => inputs.recv_timeout(TICK),
            };
            match input {
                Ok(Input::Connected(stream)) => self.connect(flipper, stream),
                Ok(Input::Heard(number, bytes)) => {
                    if let Some(program) = self.programs.get_mut(&number) {
                        program.waiting.extend(bytes);
                    }
                }
                Ok(Input::Left(number)) => self.leave(flipper, number),
                Ok(Input::Act(act)) => {
                    if matches!(act, Act::Unplug | Act::Restart) {
                        self.leave_all(flipper);
                    }
                    flipper.act(act);
                }
                Ok(Input::Pass(time)) => self.by_hand += time,
                Ok(Input::Show(answer)) => {
                    let _ = answer.send(flipper.picture().as_text());
                }
                Ok(Input::End) | Err(RecvTimeoutError::Disconnected) => break false,
                Err(RecvTimeoutError::Timeout) => {}
            }
            let now = match self.clock {
                Clock::ByHand => self.by_hand,
                Clock::Real => self.start.elapsed().as_millis() as u64,
            };
            if self.go_on(flipper, now) {
                break true;
            }
        };
        self.leave_all(flipper);
        starts_again.then(|| flipper.take_kept())
    }

    fn connect(&mut self, flipper: &mut Flipper<'_, '_>, stream: TcpStream) {
        // The device can have no place for one more, and then the stream closes here.
        let (Some(session), Ok(mut read)) = (flipper.connect(), stream.try_clone()) else { return };
        let _ = stream.set_nodelay(true);
        self.last += 1;
        let number = self.last;
        self.programs.insert(number, Program { session, stream, waiting: Vec::new() });
        let own = self.own.clone();
        thread::spawn(move || {
            let mut piece = [0; 4096];
            while let Ok(length @ 1..) = read.read(&mut piece) {
                if own.send(Input::Heard(number, piece[..length].to_vec())).is_err() {
                    return;
                }
            }
            let _ = own.send(Input::Left(number));
        });
    }

    fn leave_all(&mut self, flipper: &mut Flipper<'_, '_>) {
        let numbers: Vec<_> = self.programs.keys().copied().collect();
        numbers.into_iter().for_each(|number| self.leave(flipper, number));
    }

    fn leave(&mut self, flipper: &mut Flipper<'_, '_>, number: usize) {
        if let Some(program) = self.programs.remove(&number) {
            let _ = program.stream.shutdown(Shutdown::Both);
            flipper.disconnect(program.session);
        }
    }

    /// Until nothing goes in or out any more. It says whether the device starts again now.
    fn go_on(&mut self, flipper: &mut Flipper<'_, '_>, now: u64) -> bool {
        loop {
            let over = flipper.go_on(now);
            if flipper.is_off() {
                self.leave_all(flipper);
            }
            let mut went_on = false;
            for program in self.programs.values_mut() {
                let mut room = [0; 4096];
                let length = flipper.take(program.session, &mut room);
                if length > 0 {
                    // When it is gone, its reader says so.
                    let _ = program.stream.write_all(&room[..length]);
                    went_on = true;
                }
                let taken = flipper.feed(program.session, &program.waiting);
                program.waiting.drain(..taken);
                went_on |= taken > 0;
            }
            for session in over {
                let number = self.programs.iter().find(|(_, program)| program.session == session);
                if let Some(number) = number.map(|(number, _)| *number) {
                    self.leave(flipper, number);
                }
            }
            let starts_again = !went_on && flipper.starts_again();
            for notice in flipper.notices() {
                let _ = self.notice.send(notice);
            }
            if !went_on {
                return starts_again;
            }
        }
    }
}

/// What the person can type where the device was started, and what it does.
pub const WORDS: [(&str, &str); 12] = [
    ("yes, no", "answers the question of a program"),
    ("back", "stops the program that acts, or goes back"),
    ("up, down, left, right, ok", "presses a key"),
    ("hold ok, hold back", "holds a key"),
    ("lock", "locks the device; hold back opens it again"),
    ("forget", "takes back every pairing"),
    ("card out, card in", "takes the SD card out, and puts it in again"),
    ("card full", "leaves no room on the SD card"),
    ("unplug", "pulls the cable out, and puts it in again"),
    ("restart", "turns the device off and on again"),
    ("show", "draws what is on the display"),
    ("quit", "ends the device"),
];

impl FromStr for Act {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        let key = |name: &str| match name {
            "up" => Ok(Key::Up),
            "down" => Ok(Key::Down),
            "left" => Ok(Key::Left),
            "right" => Ok(Key::Right),
            "ok" => Ok(Key::Ok),
            "back" => Ok(Key::Back),
            _ => Err(()),
        };
        Ok(match text {
            "yes" => Self::Yes,
            "no" => Self::No,
            "lock" => Self::Lock,
            "forget" => Self::Forget,
            "card out" => Self::TakeCard,
            "card in" => Self::PutCard,
            "card full" => Self::FillCard,
            "unplug" => Self::Unplug,
            "restart" => Self::Restart,
            _ => match text.strip_prefix("hold ") {
                Some(name) => Self::Hold(key(name)?),
                None => Self::Press(key(text)?),
            },
        })
    }
}

impl fmt::Display for Notice {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Asks { program, code: Some(code) } => {
                write!(
                    to,
                    "\"{program}\" asks to use this device, and shows {code:04}. Is that what you see there? yes or no"
                )
            }
            Self::Asks { program, code: None } => {
                write!(to, "A program that calls itself \"{program}\" asks to use this device. yes or no")
            }
            Self::AsksToInstall { program, name } => {
                write!(to, "\"{program}\" asks to install {name}, and restarts the device for it. yes or no")
            }
            Self::AsksNoMore => to.write_str("Nobody asks any more."),
            Self::Acts(program) if program.is_empty() => to.write_str("Nobody acts any more."),
            Self::Acts(program) => write!(to, "\"{program}\" acts. back stops it."),
            Self::Stopped(program) => {
                write!(
                    to,
                    "\"{program}\" was stopped. For {} seconds it can only read, and it hears that you did it.",
                    REFUSED_FOR / 1_000
                )
            }
            Self::Started { job, operation } => write!(to, "Job {job} started: {operation}."),
            Self::Ended { job } => write!(to, "Job {job} ended."),
            Self::Rings { hour, minute } => write!(to, "The alarm for {hour:02}:{minute:02} rings. ok stops it."),
            Self::IsHere => to.write_str("It lights up, sounds and vibrates: here it is."),
            Self::TurnedOff => to.write_str("It is off. Any key turns it on again."),
            Self::Waits => to.write_str("It waits for a computer to write its firmware. Any key starts it again."),
        }
    }
}
