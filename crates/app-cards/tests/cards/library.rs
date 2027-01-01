// SPDX-License-Identifier: GPL-3.0-only

//! Whole cards and keys for an app, from `oxiflipper-kit-cards` down to the antenna and the contact.

use oxiflipper_calls::{KeyUse, ROW, Reader, RfidUse};
use oxiflipper_ibutton::{Cyfral, Key, Model, Rom};
use oxiflipper_kit::{
    Bluetooth, Card as SdCard, ContactKeys, Hardware, I2c, Infrared, Lasts, Leader, News, Nfc, NoHardware, OnCoil,
    OneWire, Part, Pins, Power, Refusal, Rfid, Serial, Session, Spi, SubGhz, Terminal, Usb, WireTalk,
    ibutton::Speed,
    rfid::{Card, Demodulation, RawReader, Wave, Waves},
    signal::{Carrier, Pulse},
};
use oxiflipper_kit_cards::{Keys, Recording, Seen, Tags, Try, play};
use oxiflipper_sandbox::Drivers as _;
use oxiflipper_stage::Slot;

use crate::{
    contact,
    room::{Does, Room, Thing, key, number, number_of, pair, pieces, tag},
};

/// The hardware of an app, in this room.
struct App<'r>(&'r mut Room, NoHardware);

macro_rules! nothing {
    ($($name:ident: $port:ident),+) => {
        $(fn $name(&mut self) -> &mut dyn $port {
            &mut self.1
        })+
    };
}

impl Hardware for App<'_> {
    fn stop(&mut self, part: Part) {
        self.0.call(async move |hand| hand.stop(part).await);
    }

    fn keep_sending(&mut self, part: Part) -> Result<(), Refusal> {
        self.0.call(async move |hand| hand.keep_sending(part).await)
    }

    fn rfid(&mut self) -> &mut dyn Rfid {
        self
    }

    fn contact_keys(&mut self) -> &mut dyn ContactKeys {
        self
    }

    nothing!(
        infrared: Infrared, subghz: SubGhz, nfc: Nfc, usb: Usb, bluetooth: Bluetooth, pins: Pins, i2c: I2c, spi: Spi,
        serial: Serial, one_wire: OneWire, power: Power, terminal: Terminal, session: Session, leader: Leader
    );
}

impl Rfid for App<'_> {
    fn watch_field(&mut self) -> Result<(), Refusal> {
        self.0.call(async |hand| hand.rfid(RfidUse::WatchField).await)
    }

    fn listen(&mut self, field: Carrier) -> Result<(), Refusal> {
        self.0.call(async move |hand| hand.rfid(RfidUse::Listen(field)).await)
    }

    fn send(&mut self, how: OnCoil, waves: &mut dyn Iterator<Item = Waves>) -> Result<(), Refusal> {
        let bytes: &'static [u8] = waves.flat_map(Waves::to_bytes).collect::<Vec<_>>().leak();
        for piece in pieces(bytes) {
            self.0.call(async move |hand| hand.rfid(RfidUse::Send { how, piece }).await)?;
        }
        Ok(())
    }
}

impl ContactKeys for App<'_> {
    fn listen(&mut self) -> Result<(), Refusal> {
        contact::does(self.0, KeyUse::Listen).map(|_| ())
    }

    fn talk(&mut self, how: WireTalk, write: &[u8], read: &mut [u8]) -> Result<(), Refusal> {
        let write = write.to_vec().leak();
        let answer = contact::does(self.0, KeyUse::Talk { how, write, read: read.len() as u16 })?;
        read.copy_from_slice(&answer);
        Ok(())
    }

    fn bit(&mut self, bit: bool, speed: Speed) -> Result<bool, Refusal> {
        contact::does(self.0, KeyUse::Bit { bit, speed }).map(|answer| answer == [1])
    }

    fn say(&mut self, waves: &mut dyn Iterator<Item = Waves>) -> Result<(), Refusal> {
        let bytes: &'static [u8] = waves.flat_map(Waves::to_bytes).collect::<Vec<_>>().leak();
        pieces(bytes).try_for_each(|piece| contact::does(self.0, KeyUse::Say(piece)).map(|_| ()))
    }

    fn be(&mut self, number: [u8; 8], memory: &[u8]) -> Result<(), Refusal> {
        contact::be(self.0, number, memory.to_vec().leak())
    }

    fn memory(&mut self, at: u16, into: &mut [u8]) -> Result<usize, Refusal> {
        let answer = contact::does(self.0, KeyUse::Memory { at, read: into.len().min(ROW) as u16 })?;
        let bytes: &[u8] = Reader::new(&answer).take().expect("bytes");
        into[..bytes.len()].copy_from_slice(bytes);
        Ok(bytes.len())
    }
}

impl App<'_> {
    fn now(&self) -> u32 {
        self.0.things.device.clock.time() as u32
    }

    /// Goes on for so long, and gives the app what it hears.
    fn run(&mut self, milliseconds: u32, mut tell: impl FnMut(&mut Self, Option<&News<'_>>)) {
        let end = self.now() + milliseconds;
        while self.now() < end {
            self.0.wait(5);
            let part = if self.0.things.air.does() == Does::Rests { Part::ContactKey } else { Part::Rfid };
            for pulses in self.0.pulses().split_inclusive(Option::is_none) {
                let heard: Vec<Pulse> = pulses.iter().flatten().copied().collect();
                tell(self, Some(&News::Pulses(part, &heard)));
                if heard.len() < pulses.len() {
                    tell(self, Some(&News::Broken(part, 0)));
                }
            }
            tell(self, None);
        }
    }

    fn tags(&mut self, tags: &mut Tags, milliseconds: u32) -> Vec<Seen<Card>> {
        let mut seen = Vec::new();
        self.run(milliseconds, |app, news| {
            let now = app.now();
            seen.extend(match news {
                Some(news) => tags.news(app, news, now),
                None if tags.wakes().is_some_and(|at| at <= now) => tags.wake(app, now).expect("it is its own"),
                None => None,
            });
        });
        seen
    }

    fn keys(&mut self, keys: &mut Keys, milliseconds: u32) -> Vec<Seen<Key>> {
        let mut seen = Vec::new();
        self.run(milliseconds, |app, news| {
            let now = app.now();
            match news {
                Some(news) => keys.news(news),
                None if keys.wakes().is_some_and(|at| at <= now) => {
                    seen.extend(keys.wake(app, now).expect("it is its own"));
                }
                None => {}
            }
        });
        seen
    }
}

#[test]
fn a_card_is_told_once_while_it_stays() {
    let (mut room, mut tags) = (Room::new(), Tags::new());
    let app = &mut App(&mut room, NoHardware);
    let now = app.now();
    tags.read(app, None, now).expect("it is free");
    app.0.things.air.hold(Some(tag(1)));
    assert_eq!(app.tags(&mut tags, 20_000), [Seen::There(tag(1))]);
    app.0.things.air.hold(None);
    assert_eq!(app.tags(&mut tags, 1000), []);
    assert_eq!(app.tags(&mut tags, 9000), [Seen::Gone]);
    app.0.things.air.hold(Some(tag(1)));
    assert_eq!(app.tags(&mut tags, 10_000), [Seen::There(tag(1))]);

    // It is a card now, and says what the encoder of that says.
    app.stop(Part::Rfid);
    app.0.things.air.set_reader(Some(125_000));
    app.rfid().send(OnCoil::Load(Lasts::UntilStopped), &mut tag(2).waves()).expect("it is free");
    app.0.wait(1000);
    let out = app.0.things.air.out();
    assert!(out.len() > 1000 && out[1..].iter().eq(tag(2).encoder().take(out.len()).collect::<Vec<_>>()[1..].iter()));
}

#[test]
fn a_blank_is_tried_until_it_is_the_card() {
    let (mut room, mut tags) = (Room::new(), Tags::new());
    let app = &mut App(&mut room, NoHardware);
    let (old, new) = (tag(1), tag(2));
    let now = app.now();
    tags.write(app, &new, now).expect("it is free");
    let tries = app.tags(&mut tags, 8000);
    assert!(tries.len() > 2 && tries.iter().all(|seen| *seen == Seen::Tried(Try::Nothing)), "{tries:?}");

    let gaps = new.em4305().expect("it has room for it").write(None);
    app.0.things.air.hold(Some(old));
    assert!(app.tags(&mut tags, 1500).contains(&Seen::Tried(Try::Other)));
    app.0.things.air.hold_blank(gaps, new);
    assert_eq!(app.tags(&mut tags, 5000).last(), Some(&Seen::Written));
    app.0.wait(0);
    assert!(app.0.is_at_rest());
}

#[test]
fn what_is_heard_goes_to_a_file_and_is_played() {
    const FILE: &str = "a.ask.raw";

    let (mut room, mut files) = (Room::new(), Slot::new(SdCard::In(&[])));
    let app = &mut App(&mut room, NoHardware);
    let waves: Vec<_> = (0..900).map(|at| pair(100 + at % 400, 200 + at % 300)).collect();
    let now = app.now();
    let mut recording = Recording::begin(app, &mut files, FILE, Demodulation::Ask.field(), now).expect("it is free");
    app.0.wait(1000);
    for part in waves.chunks(100) {
        app.0.things.air.give(part.concat().into_iter().map(Some));
        app.run(50, |app, news| {
            if let Some(news) = news {
                recording.news(&mut files, FILE, news, app.now()).expect("there is room");
            }
        });
    }
    app.stop(Part::Rfid);
    recording.keep(&mut files, FILE).expect("there is room");
    let mut reader = RawReader::new();
    let bytes = files.bytes(FILE).expect("it is there");
    let read: Vec<Wave> = bytes.iter().filter_map(|byte| reader.feed(*byte).expect("it is a recording")).collect();
    let wave = |[high, low]: &[Pulse; 2]| Wave { high: high.length(), period: high.length() + low.length() };
    assert!(read.iter().copied().eq(waves.iter().map(wave)) && reader.finish().is_ok());

    app.0.things.air.set_reader(Some(125_000));
    assert_eq!(play(app, &mut files, FILE, Lasts::Times(2)), Ok(true));
    app.0.wait(5000);
    assert!(app.0.things.air.out().into_iter().eq(waves.concat().repeat(2)));
}

/// A finger holds it, so it is away now and then.
#[test]
fn a_key_is_told_once_while_it_is_held() {
    let (mut room, mut keys) = (Room::new(), Box::new(Keys::NEW));
    let app = &mut App(&mut room, NoHardware);
    let now = app.now();
    let is_there = |at| Seen::There(Key::Dallas(oxiflipper_ibutton::Dallas::of(Rom(number(at)))));
    keys.read(app, now).expect("it is free");
    let mut seen = Vec::new();
    for _ in 0..5 {
        app.0.things.touch.hold(Thing::Key(key(number(1), &[])));
        seen.extend(app.keys(&mut keys, 1000));
        app.0.things.touch.hold(Thing::Nothing);
        seen.extend(app.keys(&mut keys, 700));
    }
    assert_eq!(seen, [is_there(1)]);
    assert_eq!(app.keys(&mut keys, 2000), [Seen::Gone]);
    app.0.things.touch.hold(Thing::Key(key(number(2), &[])));
    assert_eq!(app.keys(&mut keys, 1000), [is_there(2)]);

    // One that talks by itself has to say the same twice.
    app.0.things.touch.hold(Thing::Nothing);
    app.keys(&mut keys, 3000);
    let cyfral = Cyfral([0x12, 0x34]);
    let said: Vec<Pulse> = (0..5).flat_map(|_| cyfral.encoder()).collect();
    app.0.things.touch.held().ear.borrow().give(said);
    assert_eq!(app.keys(&mut keys, 500), [Seen::There(Key::Cyfral(cyfral))]);
}

/// With its memory, from the pins to a file and to the pins again.
#[test]
fn a_key_that_was_read_is_kept_whole() {
    const FILE: &str = "a.ibtn";

    let (mut room, mut keys) = (Room::new(), Box::new(Keys::NEW));
    let mut files = Slot::new(SdCard::In(&[]));
    let app = &mut App(&mut room, NoHardware);
    let number = number_of(Model::Ds1992, 7);
    let memory: Vec<u8> = (0..128).collect();
    app.0.things.touch.hold(Thing::Key(key(number, &memory)));
    let now = app.now();
    keys.read(app, now).expect("it is free");
    assert_eq!(app.keys(&mut keys, 5000).len(), 1);
    keys.save(&mut files, FILE).expect("it was read");
    let text = files.text(FILE).expect("it is there");
    assert!(text.contains("DS1992") && text.contains("70 71 72 73"), "{text}");

    // Another one that has the number is made the same.
    let mut keys = Box::new(Keys::NEW);
    keys.load(&mut files, FILE).expect("it is a key");
    app.0.things.touch.hold(Thing::Key(key(number, &[])));
    let now = app.now();
    keys.write(app, now).expect("it is its own");
    assert_eq!(app.keys(&mut keys, 20_000).last(), Some(&Seen::Written));
    match &*app.0.things.touch.held().thing.borrow() {
        Thing::Key(key) => assert_eq!(key.memory(), memory),
        Thing::Nothing => panic!("it is held"),
    }

    // And the device is the same key.
    keys.act(app).expect("it is free");
    app.0.wait(100);
    app.stop(Part::ContactKey);
    keys.take_back(app).expect("it was one");
    assert_eq!(keys.image().expect("it has one").memory(), memory);
}

#[test]
fn a_key_with_a_memory_of_its_own_is_left_as_it_is() {
    let (mut room, mut keys) = (Room::new(), Box::new(Keys::NEW));
    let app = &mut App(&mut room, NoHardware);
    keys.put(Key::Dallas(oxiflipper_ibutton::Dallas::of(Rom(number(1)))));
    let now = app.now();
    keys.write(app, now).expect("it is free");
    assert_eq!(app.keys(&mut keys, 3000), [Seen::Tried(Try::Nothing)]);
    app.0.things.touch.hold(Thing::Key(key(number_of(Model::Ds1992, 7), &[])));
    assert_eq!(app.keys(&mut keys, 3000), [Seen::Tried(Try::Other)]);
    app.0.things.touch.hold(Thing::Key(key(number(1), &[])));
    assert_eq!(app.keys(&mut keys, 3000), [Seen::Written]);
    app.0.wait(0);
    assert!(app.0.is_at_rest());
}
