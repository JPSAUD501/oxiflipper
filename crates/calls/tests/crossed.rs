// SPDX-License-Identifier: GPL-3.0-only

//! Every screen of every app is the same when all that the app hears and says crosses as bytes.

use oxiflipper_calls::{
    Answer as Known, Called, Crosses, DESK, Did, Ends, Event, Firmware, Inside, REQUEST, Reader, Request, Said, Tune,
    Wish, Writer, put_entry, put_reply, read_samples, read_strokes, show,
};
use oxiflipper_design::{Action, Content, Drawing, Icon, Key, Line, Message, Picture, Scroll, Touch, Turn, View};
use oxiflipper_kit::{
    About, Answer, App, Ask, Block, Both, Bytes, Card, Change, Crypt, Device, Fact, Files, Group, Language, NoKey,
    Note, OldFile, Origin, Over, Pin, Right, Rights, SAMPLES, Scene, SerialPort, Sound, Stroke, Trouble, With,
    file_named,
};
use oxiflipper_stage::{Slot, Stage};

/// An app behind the wall, for whoever takes an app.
struct Crossed<A> {
    inside: Inside<A>,
    desk: [u8; DESK],
    length: usize,
    scroll: Scroll,
    has_left: bool,
}

/// The firmware does what it is asked with the files and the speaker that a test has.
struct Outside<'a> {
    desk: &'a mut [u8; DESK],
    files: &'a mut dyn Files,
    sound: &'a mut dyn Sound,
    device: &'a mut dyn Device,
    saving: Option<(String, Over, Vec<u8>)>,
}

impl Outside<'_> {
    fn save(&mut self, to: &mut Writer<'_>, saves: impl FnOnce(&mut Self) -> Result<(), Trouble>) {
        put_reply(to, saves(self));
    }
}

impl Firmware for Outside<'_> {
    fn desk(&mut self) -> &mut [u8; DESK] {
        self.desk
    }

    fn ask(&mut self, length: usize) -> usize {
        let request = self.desk[..length].to_vec();
        let mut answer = [0; REQUEST];
        let to = &mut Writer::new(&mut answer);
        match Reader::new(&request).take().expect("a request") {
            Request::List { folder, from } => {
                let mut entries = Vec::new();
                let reply = self.files.list(folder, &mut |entry| {
                    entries.push((entry.name.to_owned(), entry.is_folder, entry.size));
                    true
                });
                put_reply(to, reply);
                // Two at a time, so that a list takes several answers.
                let rest = entries.get(usize::from(from)..).unwrap_or_default();
                to.put(rest.len() <= 2);
                for (name, is_folder, size) in rest.iter().take(2) {
                    let entry = oxiflipper_kit::Entry { name, is_folder: *is_folder, size: *size };
                    assert!(put_entry(to, entry), "two names are short");
                }
            }
            Request::Read { name, from, most } => {
                // An odd number, because an app has to go on until it has all.
                let mut bytes = vec![0; usize::from(most).min(61)];
                let read = self.files.read(name, from, &mut bytes);
                put_reply(to, read.map(drop));
                to.raw(&bytes[..read.unwrap_or(0)]);
            }
            Request::Save { name, over } => self.save(to, |this| {
                this.saving = Some((name.to_owned(), over, Vec::new()));
                Ok(())
            }),
            Request::Piece(bytes) => self.save(to, |this| {
                this.saving.as_mut().expect("it began to save").2.extend_from_slice(bytes);
                Ok(())
            }),
            Request::Keep => self.save(to, |this| {
                let (name, over, bytes) = this.saving.take().expect("it began to save");
                let mut left = &bytes[..];
                this.files.save(&name, over, &mut |into| {
                    let count = left.len().min(into.len());
                    let (piece, rest) = left.split_at(count);
                    into[..count].copy_from_slice(piece);
                    left = rest;
                    count
                })
            }),
            Request::Rename { name, to: new } => put_reply(to, self.files.rename(name, new)),
            Request::Delete { name } => put_reply(to, self.files.delete(name)),
            Request::Size { name } => put_found(to, self.files.size(name)),
            Request::Write { name, at, bytes } => {
                put_found(to, self.files.write(name, at, bytes).map(|count| count as u16));
            }
            Request::Add { name, bytes } => put_reply(to, self.files.add(name, bytes)),
            Request::Make { name, size } => put_reply(to, self.files.make(name, size)),
            Request::Replace { name, to: new } => put_reply(to, self.files.replace(name, new)),
            Request::Play(tune) => put_found(to, Ok(self.sound.play(&notes(tune)) as u8)),
            Request::PlayNext(tune) => put_found(to, Ok(self.sound.add(&notes(tune)) as u8)),
            Request::Stream { rate } => put_found(to, Ok(self.sound.stream(rate))),
            Request::Silence => {
                self.sound.stop();
                put_found(to, Ok(false));
            }
            Request::Light(glow) => put_done(to, || self.device.light(glow)),
            Request::Blink { color, milliseconds } => put_done(to, || self.device.blink(color, milliseconds)),
            Request::Vibrate(beats) => put_found(to, Ok(self.device.vibrate(beats.as_slice()) as u8)),
            Request::Backlight(percent) => put_done(to, || self.device.backlight(percent)),
            Request::RandomBytes { most } => {
                let mut bytes = vec![0; most.into()];
                let given = self.device.random_bytes(&mut bytes);
                put_reply(to, Ok(()));
                to.put(given.ok().map(|()| &bytes[..]));
            }
            Request::Tell(deed) => put_done(to, || self.device.did(deed)),
            Request::OwnKey => put_secret(to, self.device.own_key().map(Vec::from)),
            Request::UseSlot { slot, crypt, start, blocks } => {
                let mut blocks = blocks.as_chunks().0.to_vec();
                let done = self.device.use_slot(slot, crypt, &start, &mut blocks);
                put_secret(to, done.map(|()| blocks.as_flattened().to_vec()));
            }
            Request::Fact(fact) => {
                put_reply(to, Ok(()));
                to.put(self.device.fact(fact).as_ref().map(Line::as_str));
            }
            Request::BatteryDetails => put_found(to, Ok(self.device.battery_details())),
            Request::Modules => put_found(to, Ok(self.device.modules())),
        }
        let length = to.length();
        self.desk[..length].copy_from_slice(&answer[..length]);
        length
    }
}

fn notes(tune: Tune<'_>) -> Vec<Note> {
    tune.notes().collect()
}

fn put_secret(to: &mut Writer<'_>, secret: Result<Vec<u8>, NoKey>) {
    put_reply(to, Ok(()));
    match secret {
        Ok(secret) => {
            to.put(None::<NoKey>);
            to.raw(&secret);
        }
        Err(none) => to.put(Some(none)),
    }
}

fn put_done(to: &mut Writer<'_>, act: impl FnOnce()) {
    act();
    put_reply(to, Ok(()));
}

fn put_found<T: for<'a> Crosses<'a>>(to: &mut Writer<'_>, found: Result<T, Trouble>) {
    match found {
        Ok(found) => {
            put_reply(to, Ok(()));
            to.put(found);
        }
        Err(trouble) => put_reply(to, Err(trouble)),
    }
}

impl<A: App> Crossed<A> {
    /// Gives what the app hears on this desk, and says how long its answer is there.
    fn send(&mut self, event: Event<'_>, with: &mut With<'_>, desk: &mut [u8; DESK]) -> usize {
        let called = Called {
            now: with.now,
            language: with.language,
            units: with.units,
            name: with.name,
            turn: with.turn,
            clock: with.clock,
            battery: with.battery,
            reached: Some(self.scroll.reached()),
            event,
        };
        let mut to = Writer::new(desk);
        to.put(called);
        let length = to.finish().expect("an event is short");
        let mut outside = Outside { desk, files: with.files, sound: with.sound, device: with.device, saving: None };
        self.inside.answer(length, with.room, &mut outside).expect("it crosses")
    }

    fn call(&mut self, event: Event<'_>, with: &mut With<'_>) -> Option<Change> {
        let mut desk = [0; DESK];
        self.length = self.send(event, with, &mut desk);
        self.desk = desk;
        let said = Said::read(&self.desk[..self.length]).expect("it was just written");
        self.scroll = Scroll::default();
        if let Some(reached) = said.reached {
            self.scroll.reach(reached);
        }
        Some(match said.did {
            Did::Stay => Change::Stay,
            Did::Progress => Change::Progress,
            Did::Moved => Change::Moved,
            Did::Felt => Change::Felt,
            Did::Keys => Change::Keys,
            Did::Says(signal) => Change::Says(signal),
            Did::Opened => Change::Opened,
            Did::Returned => Change::Returned,
            Did::Ask(wish) => Change::Ask(asked(wish)),
            Did::Closed => {
                self.has_left = true;
                return None;
            }
        })
    }

    fn said(&self) -> Said<'_> {
        Said::read(&self.desk[..self.length]).expect("it was read before")
    }
}

fn asked(wish: Wish<'_>) -> Ask {
    // Only an app built into the firmware has words that stay.
    let stays = |text: &str| -> &'static str { text.to_owned().leak() };
    let line = |text: &str| file_named(text, "", None).unwrap_or_default();
    let all = |ends: Ends<'_>| &*ends.as_slice().iter().map(|end| stays(end)).collect::<Vec<_>>().leak();
    match wish {
        Wish::Text { title, longest, text } => {
            Ask::Text { title: stays(title), longest: longest.into(), text: line(text) }
        }
        Wish::Exact { title, longest, text } => {
            Ask::Exact { title: stays(title), longest: longest.into(), text: line(text) }
        }
        Wish::Secret { title, longest } => Ask::Secret { title: stays(title), longest: longest.into() },
        Wish::Type { title, through, count } => Ask::Type { title: stays(title), through, count },
        Wish::Several { title, ends, empty, top, most } => Ask::Several {
            title: stays(title),
            ends: all(ends),
            empty: stays(empty),
            top: stays(top),
            most: most.into(),
        },
        Wish::Name { title, ends, name, own } => {
            Ask::Name { title: stays(title), ends: stays(ends), name: line(name), own: own.map(line) }
        }
        Wish::File { title, ends, empty } => Ask::File { title: stays(title), ends: stays(ends), empty: stays(empty) },
        Wish::Browse { title, ends, empty, top, at } => {
            Ask::Browse { title: stays(title), ends: all(ends), empty: stays(empty), top: stays(top), at: at.map(line) }
        }
        Wish::Hex { title, least, most, bytes } => Ask::Hex {
            title: stays(title),
            least: least.into(),
            most: most.into(),
            bytes: Bytes::new(bytes).expect("they were counted"),
        },
        Wish::Number { title, least, most, number, unit } => {
            Ask::Number { title: stays(title), least, most, number, unit: stays(unit) }
        }
    }
}

impl<A: App> App for Crossed<A> {
    const ABOUT: About = A::ABOUT;
    const RIGHTS: Rights = A::RIGHTS;
    const ICON: Option<Drawing<'static>> = A::ICON;
    const OLD_FILE: Option<OldFile> = A::OLD_FILE;
    const ROOM: usize = A::ROOM;
    const SCENES: &'static [Scene] = A::SCENES;

    fn open(file: Option<&str>, with: &mut With<'_>) -> Self {
        let mut app =
            Self { inside: Inside::new(), desk: [0; DESK], length: 0, scroll: Scroll::default(), has_left: false };
        // Where the stage starts its numbers too.
        app.call(Event::Open { file, random: 2026 }, with);
        app
    }

    fn show(&self, _: Language, each: &mut dyn FnMut(&View<'_>)) {
        show(self.said().view, &self.scroll, each).expect("a screen");
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        self.call(Event::Touch { touch, is_ok }, with).expect("only Back closes it")
    }

    fn is_playing(&self) -> bool {
        self.said().is_playing
    }

    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        self.call(Event::Back, with)
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        let answer = match answer {
            Answer::Text(text) => Known::Text(text),
            Answer::Name(name) => Known::Name(name),
            Answer::File(file) => Known::File(Line::as_str(file)),
            Answer::Hex(bytes) => Known::Hex(bytes),
            Answer::Number(number) => Known::Number(number),
            Answer::OneOf { file, left } => Known::OneOf { file: Line::as_str(file), left: left as u16 },
            Answer::Secret(secret) => Known::Secret(secret),
            Answer::Typed(typed) => Known::Typed(typed),
            Answer::Nothing => Known::Nothing,
            _ => panic!("an answer that does not cross"),
        };
        self.call(Event::Answered(answer), with).expect("only Back closes it")
    }

    fn wakes(&self) -> Option<u32> {
        self.said().wakes
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        self.call(Event::Wake, with).expect("only Back closes it")
    }

    fn samples(&mut self, into: &mut [i16], with: &mut With<'_>) -> usize {
        // What the app said last stays.
        let mut desk = [0; DESK];
        let length = self.send(Event::Samples, with, &mut desk);
        let mut samples = [0; SAMPLES];
        let count = read_samples(&desk[..length], &mut samples).expect("samples");
        into[..count].copy_from_slice(&samples[..count]);
        count
    }

    fn strokes(&mut self, from: u32, into: &mut [Stroke], with: &mut With<'_>) -> usize {
        let mut desk = [0; DESK];
        let length = self.send(Event::Strokes { from, most: into.len() as u8 }, with, &mut desk);
        read_strokes(&desk[..length], into).expect("strokes").len()
    }

    fn clock_set(&mut self, with: &mut With<'_>) -> Change {
        self.call(Event::ClockSet, with).expect("only Back closes it")
    }

    fn card_changed(&mut self, with: &mut With<'_>) -> Change {
        self.call(Event::CardChanged, with).expect("only Back closes it")
    }

    fn pause(&mut self, with: &mut With<'_>) {
        self.call(Event::Pause, with);
    }

    fn leave(&mut self, with: &mut With<'_>) {
        if !self.has_left {
            self.call(Event::Leave, with);
        }
    }

    fn keeps_light(&self) -> bool {
        self.said().keeps_light
    }
}

#[test]
fn every_screen_of_every_app_crosses_as_it_is() {
    struct Compare(usize);
    impl oxiflipper_apps::Visit for Compare {
        fn visit<A: App>(&mut self) {
            for scene in A::SCENES {
                for language in [Language::English, Language::Portuguese] {
                    for turn in [Turn::Landscape, Turn::LeftHanded, Turn::Portrait] {
                        let here = Stage::<A>::play(scene, language, turn);
                        let crossed = Stage::<Crossed<A>>::play(scene, language, turn);
                        let is_same = here.draw().strips().eq(crossed.draw().strips());
                        assert!(is_same, "{}, {}, {language:?}, {turn:?}", A::ABOUT.id, scene.name);
                        assert_eq!(here.app().wakes(), crossed.app().wakes());
                        assert_eq!(here.app().keeps_light(), crossed.app().keeps_light());
                        assert!(here.slot().names().eq(crossed.slot().names()));
                        self.0 += 1;
                    }
                }
            }
        }
    }
    let mut compare = Compare(0);
    oxiflipper_apps::each(&mut compare);
    assert!(compare.0 > 0);
}

/// OK puts numbers in its room, locks them with a key of the chip and opens them again, and saves all of it. More of them
/// than cross at once.
struct Vault;

impl App for Vault {
    const ABOUT: About = About {
        id: "vault",
        name: Both { english: "Vault", portuguese: "Cofre" },
        purpose: Both { english: "Locks", portuguese: "Tranca" },
        group: Group::Tools,
        folder: "vault",
        old_folder: None,
        origin: Origin::Behavior { source: "", authors: "" },
    };
    const ROOM: usize = 40 * size_of::<Block>();
    const SCENES: &'static [Scene] = &[];

    fn open(_: Option<&str>, _: &mut With<'_>) -> Self {
        Self
    }

    fn show(&self, _: Language, each: &mut dyn FnMut(&View<'_>)) {
        each(&View { action: Some(Action::press("Go")), ..View::new("Vault", Content::Loading("")) });
    }

    fn touch(&mut self, _: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if is_ok {
            with.files.add("key", &with.device.own_key().expect("there is one")).expect("a card");
            with.room.iter_mut().zip(0..).for_each(|(byte, at)| *byte = at as u8);
            for (slot, crypt) in [(12, Crypt::Encrypt), (12, Crypt::Decrypt), (13, Crypt::Encrypt)] {
                let done = with.device.use_slot(slot, crypt, &[3; 16], with.room.as_chunks_mut().0);
                assert_eq!(done, if slot == 12 { Ok(()) } else { Err(NoKey::Empty) });
                with.files.add("room", with.room).expect("a card");
            }
        }
        Change::Moved
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }
}

#[test]
fn keys_and_the_room_of_an_app_cross_as_they_are() {
    fn files<A: App>() -> [Vec<u8>; 2] {
        let mut stage = Stage::<A>::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
        stage.change_body(|body| body.slots.extend([(12, [9; 32])]));
        stage.press(Key::Ok);
        ["key", "room"].map(|name| stage.slot().bytes(name).expect("it was saved").to_vec())
    }
    let here = files::<Vault>();
    assert!(here == files::<Crossed<Vault>>());
    let (locked, rest) = here[1].split_at(Vault::ROOM);
    let (open, none) = rest.split_at(Vault::ROOM);
    assert!(open.iter().zip(0..).all(|(byte, at)| *byte == at as u8) && locked != open);
    assert!(none.iter().all(|byte| *byte == 0));
}

/// Shows what the device says of itself, and whether there is a card.
struct Curious(String);

impl Curious {
    fn look(&mut self, with: &mut With<'_>) -> Change {
        let device = &mut *with.device;
        let facts = [Fact::Firmware, Fact::Version, Fact::Chip].map(|fact| device.fact(fact));
        self.0 = format!("{facts:?} {:?} {:?}", device.battery_details(), device.modules());
        Change::Progress
    }
}

impl App for Curious {
    const ABOUT: About = About {
        id: "curious",
        name: Both { english: "Curious", portuguese: "Curioso" },
        purpose: Both { english: "", portuguese: "" },
        group: Group::Tools,
        folder: "curious",
        old_folder: None,
        origin: Origin::Behavior { source: "", authors: "" },
    };
    const RIGHTS: Rights = Rights::NONE.with(Right::Identity);
    const SCENES: &'static [Scene] = &[];

    fn open(_: Option<&str>, with: &mut With<'_>) -> Self {
        let mut new = Self(String::new());
        new.look(with);
        new
    }

    fn show(&self, _: Language, show: &mut dyn FnMut(&View<'_>)) {
        let message = Message { picture: Picture::Icon(Icon::Info), heading: "", body: &self.0, progress: None };
        show(&View::new("Curious", Content::Message(message)));
    }

    fn touch(&mut self, _: Touch, _: bool, with: &mut With<'_>) -> Change {
        self.look(with)
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }

    fn card_changed(&mut self, with: &mut With<'_>) -> Change {
        self.0 = format!("{:?}", with.files.size("a.txt"));
        Change::Opened
    }
}

/// What the app shows, whichever side of the wall it is on.
fn words<A: App>(stage: &Stage<A>) -> String {
    let mut words = String::new();
    stage.app().show(Language::English, &mut |view| {
        let Content::Message(message) = &view.content else { panic!("it is a message") };
        words = message.body.to_owned();
    });
    words
}

#[test]
fn what_the_device_says_of_itself_crosses_as_it_is() {
    fn play<A: App>() -> [String; 3] {
        let mut stage = Stage::<A>::new(Slot::new(Card::Out), Language::English, Turn::Landscape);
        let all = words(&stage);
        stage.allow(Rights::NONE);
        stage.change_body(|body| {
            body.details = None;
            (body.modules.wifi, body.modules.nrf24) = (SerialPort::Second, Pin::C3);
        });
        stage.press(Key::Up);
        let less = words(&stage);
        stage.put_card(Slot::new(Card::In(&[("a.txt", "one")])));
        [all, less, words(&stage)]
    }
    let here = play::<Curious>();
    assert_eq!(here, play::<Crossed<Curious>>());
    assert!(here[0] != here[1] && here[2] == "Ok(3)", "{here:?}");
}
