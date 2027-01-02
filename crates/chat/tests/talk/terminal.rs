// SPDX-License-Identifier: GPL-3.0-only

//! A device with a cable and somebody who types, and only the chat of what its radio does.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use oxiflipper_chat::{Around, Chat, Trouble};
use oxiflipper_console::{Commands as _, Greeting, Running, Shell, Trust, Work};
use oxiflipper_device::subghz::{
    ChatTrouble, Decoded, FileTrouble, Keys, Listening, Loaded, NoChat, NotEncrypted, Plain, Pulse, Radio, SimpleKey,
    SubGhz, SubGhzCommands, Talks,
};
use oxiflipper_ports::{Antenna, Barred, Clock as _, Limits, Permit, Stop};
use oxiflipper_pretend::{Clock, Device, Person, Tasks};

use crate::air::{Air, Side};

pub const HERTZ: u32 = 433_920_000;

/// The task that has the radio, and the command that asks it for a chat.
#[derive(Clone)]
struct Desk {
    air: Air,
    clock: Clock,
    chat: Rc<RefCell<Rc<Chat>>>,
    wanted: Rc<Cell<Option<u32>>>,
}

pub struct Flipper {
    pub number: usize,
    pub person: Person,
    name: &'static str,
    desk: Desk,
    side: RefCell<Option<Side>>,
    typed: Rc<RefCell<Vec<u8>>>,
    seen: Rc<RefCell<Vec<u8>>>,
}

struct Typed;

impl Permit for Typed {}

impl Flipper {
    pub fn new(name: &'static str, air: &Air) -> Self {
        let side = air.side();
        let desk = Desk { air: air.clone(), clock: air.clock(), chat: Rc::default(), wanted: Rc::default() };
        Self {
            number: side.number,
            person: Device::new().person,
            name,
            desk,
            side: RefCell::new(Some(side)),
            typed: Rc::default(),
            seen: Rc::default(),
        }
    }

    pub fn live(&self, tasks: &mut Tasks<'_>) {
        let (desk, person) = (self.desk.clone(), self.person.clone());
        let mut side = self.side.take().expect("it lives once");
        tasks.add(async move {
            loop {
                let Some(hertz) = desk.wanted.take() else {
                    pause(&desk.clock).await;
                    continue;
                };
                let chat = desk.chat.borrow().clone();
                let around = Around {
                    clock: &desk.clock,
                    person: &person,
                    permit: &Typed,
                    limits: Limits::Wider,
                    stop: &Stop::new(),
                };
                let _ = chat.run(&mut side, hertz, Antenna::Inside, around).await;
            }
        });

        let (clock, typed, seen) = (self.desk.clock.clone(), self.typed.clone(), self.seen.clone());
        let commands = SubGhzCommands::<_, Talks>::new(OnlyChat { name: self.name, desk: self.desk.clone() });
        let mut commands = Running::new(commands);
        tasks.add(async move {
            let mut shell =
                Shell::new(&const { SubGhzCommands::<OnlyChat, Talks>::LIST.with_ours() }, Box::leak(Box::new([0; _])));
            shell.open(Greeting { drawing: "", firmware: "Oxiflipper" }, Trust::Yes, clock.time());
            loop {
                let taken = shell.feed(&typed.borrow());
                typed.borrow_mut().drain(..taken);
                let work = shell.work(&mut commands, clock.time()).await;
                let mut packet = [0; 64];
                loop {
                    let count = shell.take(&mut packet);
                    if count == 0 {
                        break;
                    }
                    seen.borrow_mut().extend_from_slice(&packet[..count]);
                }
                if work != Work::Again {
                    pause(&clock).await;
                }
            }
        });
    }

    pub fn types(&self, text: &str) {
        self.typed.borrow_mut().extend(text.as_bytes());
    }

    /// What came to the terminal since the last time.
    pub fn sees(&self) -> String {
        String::from_utf8(self.seen.take()).expect("text")
    }
}

async fn pause(clock: &Clock) {
    let (clock, now): (&dyn oxiflipper_ports::Clock, _) = (clock, clock.now());
    clock.until(now + 5).await;
}

struct OnlyChat {
    name: &'static str,
    desk: Desk,
}

impl OnlyChat {
    fn chat(&self) -> Rc<Chat> {
        self.desk.chat.borrow().clone()
    }
}

impl SubGhz for OnlyChat {
    fn is_debug(&self) -> bool {
        false
    }

    fn name(&self) -> &str {
        self.name
    }

    async fn take(&mut self, _: Radio) -> Radio {
        Radio::Inside
    }

    fn reaches(&self, _: Radio, frequency: u32) -> bool {
        frequency == HERTZ
    }

    async fn stop(&mut self) {
        self.chat().leave().await;
    }

    async fn start_chat(&mut self, _: Radio, frequency: u32) -> Result<(), NoChat> {
        if self.desk.air.barred().is_some() {
            return Err(NoChat::Barred);
        }
        self.desk.chat.replace(Rc::default());
        self.desk.wanted.set(Some(frequency));
        if self.chat().starts().await { Ok(()) } else { Err(NoChat::NoRadio) }
    }

    fn say(&mut self, text: &[u8]) -> bool {
        self.chat().say(text)
    }

    fn hear(&mut self, into: &mut [u8]) -> usize {
        self.chat().hear(into)
    }

    fn chat_trouble(&mut self) -> Option<ChatTrouble> {
        self.chat().trouble().map(|trouble| match trouble {
            Trouble::Barred(Barred::TimeUp { minutes }) => ChatTrouble::TimeUp { minutes },
            Trouble::Barred(_) => ChatTrouble::Restricted,
            Trouble::Lost => ChatTrouble::Lost,
            Trouble::Gone => ChatTrouble::Gone,
        })
    }

    async fn load_keys(&mut self) -> Keys {
        unreachable!()
    }

    async fn listen(&mut self, _: Radio, _: u32, _: Listening) -> u32 {
        unreachable!()
    }

    fn decoded(&mut self, _: &mut [u8]) -> Option<Decoded> {
        unreachable!()
    }

    fn pulse(&mut self) -> Option<Pulse> {
        unreachable!()
    }

    fn strength(&self) -> i32 {
        unreachable!()
    }

    async fn decode_file(&mut self, _: &str) -> Result<(), FileTrouble> {
        unreachable!()
    }

    async fn decode_more(&mut self) -> bool {
        unreachable!()
    }

    async fn send_key(&mut self, _: Radio, _: u32, _: SimpleKey) -> bool {
        unreachable!()
    }

    async fn send_loaded(&mut self) -> bool {
        unreachable!()
    }

    async fn send_carrier(&mut self, _: u32) -> Option<u32> {
        unreachable!()
    }

    fn is_sending(&self) -> bool {
        unreachable!()
    }

    async fn load(&mut self, _: Radio, _: &str, _: u32, _: &mut [u8]) -> Result<Loaded, FileTrouble> {
        unreachable!()
    }

    async fn encrypt(&mut self, _: Plain, _: &str, _: &str, _: &[u8; 16]) -> Result<(), NotEncrypted> {
        unreachable!()
    }
}
