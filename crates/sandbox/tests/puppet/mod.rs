// SPDX-License-Identifier: GPL-3.0-only

//! An app that is made up, in a cage that is none, and what it has around it.

#![allow(dead_code, reason = "no test needs all of it")]

use std::{
    cell::{Cell, RefCell, RefMut},
    task::{Context, Poll},
};

use oxiflipper_calls::{Call, Called, Crosses, DESK, Did, Event, LONGEST_NAME, Reader, Request, Writer};
use oxiflipper_design::{Action, Turn};
use oxiflipper_kit::{
    self as kit, Battery, Clock, DateTime, Deed, Glow, Hours, LogLevel, Naming, NoRandom, Note, Order, Rgb, Sound,
    Units, bluetooth::Name,
};
use oxiflipper_pretend::{Clock as Hand, Served};
use oxiflipper_sandbox::{Cage, Drawer, End, Folder, Gets, Guest, Home, Left, Now, Screen, Slots, Window, World};

/// What the app does with an event.
#[derive(Clone)]
pub enum Does {
    Says(Did<'static>),
    /// The same, and on the picture OK sends something.
    Offers(Did<'static>),
    /// The same, and from now on each key is for a game, or not.
    Plays(Did<'static>, bool),
    /// It wants to be woken at this time.
    Wakes(u32),
    /// It asks for this, and then goes on.
    Asks(Request<'static>, Box<Does>),
    /// It comes to no end, and the cage stops it after two seconds.
    Hangs,
    /// It takes this long to say it.
    Works(u64, Did<'static>),
}

/// What the app hears and does, for a test to look at.
pub struct Puppet {
    desk: Vec<u8>,
    act: Box<dyn FnMut(&Event<'_>) -> Does>,
    then: Option<Does>,
    is_playing: bool,
    clock: Hand,
}

impl Puppet {
    pub fn new(clock: Hand, act: impl FnMut(&Event<'_>) -> Does + 'static) -> Self {
        Self { desk: vec![0; DESK], act: Box::new(act), then: None, is_playing: false, clock }
    }

    async fn do_it(&mut self, does: Does) -> Left {
        let action = matches!(does, Does::Offers(_)).then(|| Action::press("Send").sends());
        let (did, wakes) = match does {
            Does::Says(did) | Does::Offers(did) => (did, None),
            Does::Plays(did, is_playing) => {
                self.is_playing = is_playing;
                (did, None)
            }
            Does::Wakes(time) => (Did::Stay, Some(time)),
            Does::Asks(request, then) => {
                self.then = Some(*then);
                let mut to = Writer::new(&mut self.desk);
                to.put(request);
                return left(Call::Ask, to.length());
            }
            Does::Works(milliseconds, did) => {
                let clock: &dyn oxiflipper_ports::Clock = &self.clock;
                clock.sleep(milliseconds).await;
                (did, None)
            }
            Does::Hangs => {
                let clock: &dyn oxiflipper_ports::Clock = &self.clock;
                clock.sleep(2_000).await;
                return Left::Hung;
            }
        };
        let is_playing = self.is_playing;
        let mut to = Writer::new(&mut self.desk);
        to.put(did);
        to.put(is_playing);
        to.put(false);
        to.put(wakes);
        to.put(None::<u8>);
        // A page with a word, and nothing else that a screen can have. What is sent has a name.
        to.put(action.is_some());
        to.put("Title");
        // No note and no tabs.
        to.put(None::<u8>);
        to.put(false);
        to.put(action);
        [None::<u8>; 5].into_iter().for_each(|part| to.put(part));
        to.put(5_u8);
        to.put("Word");
        left(Call::Next, to.length())
    }
}

/// An app that asks for these, one after the other, and then does not go on.
struct Asks<'a> {
    desk: Vec<u8>,
    requests: std::slice::Iter<'a, Request<'a>>,
    answers: &'a mut Vec<Vec<u8>>,
}

impl Asks<'_> {
    fn next(&mut self) -> Left {
        let Some(request) = self.requests.next() else { return Left::Hung };
        let mut to = Writer::new(&mut self.desk);
        to.put(*request);
        left(Call::Ask, to.length())
    }
}

impl Cage for Asks<'_> {
    fn desk(&mut self) -> &mut [u8] {
        &mut self.desk
    }

    async fn run(&mut self, with: Gets, length: usize) -> Left {
        if let Gets::Answer = with {
            self.answers.push(self.desk[..length].to_vec());
        }
        self.next()
    }
}

/// What an app with these files hears when it asks for this.
pub async fn answers(home: Home<'_>, served: &Served<'_>, requests: &[Request<'_>]) -> Vec<Vec<u8>> {
    let (mut answers, screen, window) = (Vec::new(), Screen::new(), Window::shut());
    let asks = Asks { desk: vec![0; DESK], requests: requests.iter(), answers: &mut answers };
    let mut guest = Guest::new(asks, home, served, Mute, Mute, &screen, &window);
    let clock =
        Clock { time: DateTime::from_seconds(0), millisecond: 0, hours: Hours::Day, order: Order::DayMonthYear };
    let (language, units, turn) = (kit::Language::English, Units::default(), Turn::Landscape);
    let (battery, naming) = (Battery::default(), Naming::default());
    let now = Now { time: 0, language, units, name: Name::new("Flipper"), turn, clock, battery, naming };
    let length = guest.begin(&Event::Wake, false, &now).expect("it is new");
    assert_eq!(guest.cross(length).await, Err(End::Hung));
    drop(guest);
    answers
}

fn left(call: Call, length: usize) -> Left {
    Left::Called { number: call.number(), length: length as u32 }
}

impl Cage for Puppet {
    fn desk(&mut self) -> &mut [u8] {
        &mut self.desk
    }

    async fn run(&mut self, with: Gets, length: usize) -> Left {
        let does = match with {
            Gets::Event => {
                let called = Called::read(&mut Reader::new(&self.desk[..length])).expect("the firmware says it right");
                (self.act)(&called.event)
            }
            Gets::Answer => self.then.take().expect("it asked for something"),
        };
        self.do_it(does).await
    }
}

pub struct Mute;

impl Sound for Mute {
    fn play(&mut self, _: &[Note]) -> usize {
        0
    }
    fn add(&mut self, _: &[Note]) -> usize {
        0
    }
    fn stream(&mut self, _: u32) -> bool {
        false
    }
    fn stop(&mut self) {}
}

impl kit::Device for Mute {
    fn light(&mut self, _: Option<Glow>) {}
    fn blink(&mut self, _: Rgb, _: u16) {}
    fn vibrate(&mut self, _: &[u16]) -> usize {
        0
    }
    fn backlight(&mut self, _: Option<u8>) {}
    fn random_bytes(&mut self, _: &mut [u8]) -> Result<(), NoRandom> {
        Err(NoRandom)
    }
    fn did(&mut self, _: Deed) {}
    fn log_level(&mut self) -> Option<LogLevel> {
        None
    }
    fn log(&mut self, _: LogLevel, _: &str) {}
    fn micros(&mut self) -> u32 {
        0
    }
}

impl Slots for Mute {}

/// Where a question has its folder.
#[derive(Default)]
pub struct Memory {
    folder: RefCell<Option<Box<Folder>>>,
    pub is_full: Cell<bool>,
}

impl Drawer for Memory {
    fn open(&self) -> Option<RefMut<'_, Folder>> {
        if !self.is_full.get() {
            self.folder.borrow_mut().get_or_insert_with(|| Box::new(Folder::empty()));
        }
        self.inside()
    }
    fn inside(&self) -> Option<RefMut<'_, Folder>> {
        RefMut::filter_map(self.folder.borrow_mut(), |folder| folder.as_deref_mut()).ok()
    }
    fn close(&self) {
        self.folder.take();
    }
}

pub struct Outside<'a> {
    pub clock: &'a Hand,
    /// Whether the light and the sound are the app's.
    pub is_lent: &'a Cell<bool>,
}

impl World for Outside<'_> {
    fn time(&self) -> u32 {
        self.clock.time() as u32
    }
    fn clock(&self) -> Clock {
        Clock { time: DateTime::from_seconds(0), millisecond: 0, hours: Hours::Day, order: Order::DayMonthYear }
    }
    fn battery(&self) -> Battery {
        Battery::default()
    }
    fn units(&self) -> Units {
        Units::default()
    }
    fn name(&self) -> Name<LONGEST_NAME> {
        Name::new("Flipper")
    }
    fn naming(&self) -> Naming {
        Naming::default()
    }
    fn poll_until(&self, cx: &mut Context<'_>, time: u32) -> Poll<()> {
        oxiflipper_ports::Clock::poll_until(self.clock, cx, time.into())
    }
    fn poll_hungry(&self, _: &mut Context<'_>) -> Poll<u32> {
        Poll::Pending
    }
    fn feed(&self, _: u32, _: &[i16]) {}
    fn lend(&self, is_on: bool) {
        self.is_lent.set(is_on);
    }
    fn felt(&self) {}
}
