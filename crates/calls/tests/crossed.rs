// SPDX-License-Identifier: GPL-3.0-only

//! Every screen of every app is the same when all that the app hears and says crosses as bytes.

#[path = "crossed/air.rs"]
mod air;
#[path = "crossed/bluetooth.rs"]
mod bluetooth;
#[path = "crossed/cards.rs"]
mod cards;
#[path = "crossed/computer.rs"]
mod computer;
#[path = "crossed/device.rs"]
mod device;
#[path = "crossed/files.rs"]
mod files;
#[path = "crossed/nfc.rs"]
mod nfc;
#[path = "crossed/wires.rs"]
mod wires;

use oxiflipper_calls::{
    Answer as Known, Called, Crosses, DESK, Did, Ends, Event, Firmware, Inside, NO_MORE, REQUEST, Reader, Request,
    Rest, Said, Tune, Wish, Writer, answer_bluetooth, answer_computer, put_answer, put_entry, put_news, put_reply,
    read_facts, read_pulses, read_samples, read_strokes, show,
};
use oxiflipper_design::{Action, Content, Drawing, Fact, Key, Line, Message, Picture, Scroll, Touch, Turn, View};
use oxiflipper_kit::{
    About, Answer, App, Ask, Block, Both, Bytes, Card, Change, Command, Crypt, Device, Family, Files, Group, Hardware,
    Language, LogLevel, News, Next, NoKey, Note, OldFile, Origin, Over, Part, Rights, SAMPLES, Scene, Shipped, Sound,
    Step, Stroke, Trouble, With, file_named, signal::Pulse,
};
use oxiflipper_stage::{Slot, Stage};

/// An app behind the wall, for whoever takes an app.
struct Crossed<A> {
    inside: Inside<A>,
    desk: [u8; DESK],
    length: usize,
    scroll: Scroll,
    has_left: bool,
    begun: wires::Begun,
}

/// The firmware does what it is asked with the files and the speaker that a test has.
struct Outside<'a> {
    desk: &'a mut [u8; DESK],
    files: &'a mut dyn Files,
    sound: &'a mut dyn Sound,
    device: &'a mut dyn Device,
    hardware: &'a mut dyn Hardware,
    begun: &'a mut wires::Begun,
    saving: Option<(String, Over, Vec<u8>)>,
}

impl Outside<'_> {
    fn save(&mut self, to: &mut Writer<'_>, saves: impl FnOnce(&mut Self) -> Result<(), Trouble>) {
        put_reply(to, saves(self));
    }

    /// None is that it is not for the hardware.
    fn act(&mut self, request: Request<'_>, to: &mut Writer<'_>) -> Option<()> {
        let mut room = [0; REQUEST];
        let mut more = Writer::new(&mut room);
        let done = match request {
            Request::Stop(part) => {
                self.hardware.stop(part);
                Ok(())
            }
            Request::KeepSending(part) => self.hardware.keep_sending(part),
            Request::OnAir(ask) => air::act(ask.open().ok()?, &mut self.begun.air, self.hardware, &mut more),
            Request::Nfc(ask) => nfc::act(ask.open().ok()?, self.hardware.nfc(), &mut more),
            Request::Rfid(ask) => cards::rfid(ask.open().ok()?, &mut self.begun.waves, self.hardware.rfid()),
            Request::ContactKey(ask) => {
                cards::contact_key(ask.open().ok()?, &mut self.begun.waves, self.hardware.contact_keys(), &mut more)
            }
            Request::OneWire(ask) => cards::one_wire(ask.open().ok()?, self.hardware.one_wire(), &mut more),
            Request::Wired(ask) => wires::act(ask.open().ok()?, self.begun, self.hardware, &mut more),
            Request::Computer(ask) => answer_computer(self.hardware, ask.open().ok()?, &mut more),
            Request::Bluetooth(ask) => answer_bluetooth(self.hardware.bluetooth(), ask.open().ok()?, &mut more),
            _ => return None,
        };
        put_answer(to, done);
        let length = more.length();
        if done.is_ok() {
            to.raw(&room[..length]);
        }
        Some(())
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
                let (mut bytes, mut next, mut count) = ([0; REQUEST], NO_MORE, 0);
                let mut entries = Writer::new(&mut bytes);
                let reply = self.files.list_from(folder, from, &mut |entry| {
                    // Two at a time, so that a list takes several answers.
                    if count == 2 {
                        next = entry.place;
                        return false;
                    }
                    count += 1;
                    assert!(put_entry(&mut entries, entry), "two names are short");
                    true
                });
                put_reply(to, reply);
                to.put(next);
                let length = entries.length();
                to.raw(&bytes[..length]);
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
            Request::Lengthen { name, size } => put_found(to, self.files.lengthen(name, size)),
            Request::MakeFolder { name } => put_reply(to, self.files.make_folder(name)),
            Request::Shorten { name, size } => put_reply(to, self.files.shorten(name, size)),
            Request::AddFrom { name, from, at, most } => {
                put_found(to, self.files.add_from(name, from, at, most.into()).map(|count| count as u16));
            }
            Request::Space => put_found(to, self.files.space()),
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
            Request::Fact(fact) => {
                put_reply(to, Ok(()));
                to.put(self.device.fact(fact).as_ref().map(Line::as_str));
            }
            Request::BatteryDetails => put_found(to, Ok(self.device.battery_details())),
            Request::Modules => put_found(to, Ok(self.device.modules())),
            request @ (Request::Stop(_)
            | Request::KeepSending(_)
            | Request::OnAir(_)
            | Request::Nfc(_)
            | Request::Rfid(_)
            | Request::ContactKey(_)
            | Request::OneWire(_)
            | Request::Wired(_)
            | Request::Computer(_)
            | Request::Bluetooth(_)) => {
                self.act(request, to).expect("the app follows the rules");
            }
            Request::Log { level, text } => put_done(to, || self.device.log(level, text)),
            Request::LogLevel => put_found(to, Ok(self.device.log_level())),
            Request::Micros => put_found(to, Ok(self.device.micros())),
            Request::OwnKey => put_secret(to, self.device.own_key().map(Vec::from)),
            Request::UseSlot { slot, crypt, start, blocks } => {
                let mut blocks = blocks.as_chunks().0.to_vec();
                let done = self.device.use_slot(slot, crypt, &start, &mut blocks);
                put_secret(to, done.map(|()| blocks.as_flattened().to_vec()));
            }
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

impl<A: App + 'static> Crossed<A> {
    fn new() -> Self {
        Self {
            inside: Inside::new(),
            desk: [0; DESK],
            length: 0,
            scroll: Scroll::default(),
            has_left: false,
            begun: wires::Begun::default(),
        }
    }

    /// Gives what the app hears on this desk, and says how long its answer is there.
    fn send(&mut self, event: Event<'_>, news: Option<&News<'_>>, with: &mut With<'_>, desk: &mut [u8; DESK]) -> usize {
        let called = Called {
            now: with.now,
            language: with.language,
            units: with.units,
            name: with.name,
            turn: with.turn,
            clock: with.clock,
            battery: with.battery,
            naming: with.naming,
            reached: Some(self.scroll.reached()),
            event,
        };
        let mut to = Writer::new(desk);
        to.put(called);
        assert!(news.is_none_or(|news| put_news(news, &mut to)), "news that cross");
        let length = to.finish().expect("an event is short");
        let With { files, sound, device, hardware, room, .. } = with;
        let begun = &mut self.begun;
        let mut outside =
            Outside { desk, files: *files, sound: *sound, device: *device, hardware: *hardware, begun, saving: None };
        self.inside.answer(length, room, &mut outside).expect("it crosses")
    }

    fn call(&mut self, event: Event<'_>, with: &mut With<'_>) -> Option<Change> {
        self.tell(event, None, with)
    }

    fn tell(&mut self, event: Event<'_>, news: Option<&News<'_>>, with: &mut With<'_>) -> Option<Change> {
        let mut desk = [0; DESK];
        self.length = self.send(event, news, with, &mut desk);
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
            Did::Refused(why) => Change::Refused(why.to_owned().leak()),
            Did::Ask(wish) => Change::Ask(asked(wish)),
            Did::Closed => {
                self.has_left = true;
                return None;
            }
            Did::Open { file, comes_back } => {
                self.has_left = true;
                Change::Open(Next { file: line(file), comes_back })
            }
        })
    }

    fn said(&self) -> Said<'_> {
        Said::read(&self.desk[..self.length]).expect("it was read before")
    }
}

fn line(text: &str) -> Line {
    file_named(text, "", None).unwrap_or_default()
}

fn asked(wish: Wish<'_>) -> Ask {
    // Only an app built into the firmware has words that stay.
    let stays = |text: &str| -> &'static str { text.to_owned().leak() };
    let all = |ends: Ends<'_>| &*ends.as_slice().iter().map(|end| stays(end)).collect::<Vec<_>>().leak();
    match wish {
        Wish::Text { title, longest, text } => {
            Ask::Text { title: stays(title), longest: longest.into(), text: line(text) }
        }
        Wish::Exact { title, longest, text } => {
            Ask::Exact { title: stays(title), longest: longest.into(), text: line(text) }
        }
        Wish::Secret { title, longest } => Ask::Secret { title: stays(title), longest: longest.into() },
        Wish::Optional { title, longest, text } => {
            Ask::Optional { title: stays(title), longest: longest.into(), text: line(text) }
        }
        Wish::Date { title, date } => Ask::Date { title: stays(title), date },
        Wish::Time { title, time } => Ask::Time { title: stays(title), time },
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

impl<A: App + 'static> App for Crossed<A> {
    const ABOUT: About = A::ABOUT;
    const RIGHTS: Rights = A::RIGHTS;
    const ICON: Option<Drawing<'static>> = A::ICON;
    const OLD_FILE: Option<OldFile> = A::OLD_FILE;
    const ROOM: usize = A::ROOM;
    const SCENES: &'static [Scene] = A::SCENES;
    const EXPLAINS: &'static [Family] = A::EXPLAINS;
    const FILES: &'static [Shipped] = A::FILES;
    const COMMAND: Option<Command> = A::COMMAND;
    const IS_LED: bool = A::IS_LED;
    const OPENS: &'static [&'static str] = A::OPENS;

    fn open(file: Option<&str>, with: &mut With<'_>) -> Self {
        let mut app = Self::new();
        // Where the stage starts its numbers too.
        app.call(Event::Open { file, random: 2026 }, with);
        app
    }

    fn show(&self, _: Language, each: &mut dyn FnMut(&View<'_>)) {
        show(self.said().view, &self.scroll, each).expect("a screen");
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        self.call(Event::Touch { touch, is_ok }, with).unwrap_or(Change::Leave)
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
            Answer::Date(date) => Known::Date(date),
            Answer::Time(time) => Known::Time(time),
            Answer::Nothing => Known::Nothing,
            _ => panic!("an answer that does not cross"),
        };
        self.call(Event::Answered(answer), with).unwrap_or(Change::Leave)
    }

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) -> Change {
        self.tell(Event::News(Rest::FOLLOWS), Some(&news), with).expect("only Back closes it")
    }

    fn wakes(&self) -> Option<u32> {
        self.said().wakes
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        self.call(Event::Wake, with).unwrap_or(Change::Leave)
    }

    fn samples(&mut self, into: &mut [i16], with: &mut With<'_>) -> usize {
        // What the app said last stays.
        let mut desk = [0; DESK];
        let length = self.send(Event::Samples, None, with, &mut desk);
        let mut samples = [0; SAMPLES];
        let count = read_samples(&desk[..length], &mut samples).expect("samples");
        into[..count].copy_from_slice(&samples[..count]);
        count
    }

    fn strokes(&mut self, from: u32, into: &mut [Stroke], with: &mut With<'_>) -> usize {
        let mut desk = [0; DESK];
        let length = self.send(Event::Strokes { from, most: into.len() as u8 }, None, with, &mut desk);
        read_strokes(&desk[..length], into).expect("strokes").len()
    }

    fn pulses(&mut self, part: Part, into: &mut [Pulse], with: &mut With<'_>) -> usize {
        let mut desk = [0; DESK];
        let length = self.send(Event::Pulses { part, most: into.len() as u8 }, None, with, &mut desk);
        read_pulses(&desk[..length], into).expect("pulses").len()
    }

    fn clock_set(&mut self, with: &mut With<'_>) -> Change {
        self.call(Event::ClockSet, with).unwrap_or(Change::Leave)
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

    fn explain(file: &str, with: &mut With<'_>, tell: &mut dyn FnMut(Fact<'_>)) {
        let mut desk = [0; DESK];
        let length = Self::new().send(Event::Explain { file }, None, with, &mut desk);
        read_facts(&desk[..length], tell).expect("facts");
    }
}

/// Asks for one thing after the other, and does not take the first name.
struct Form {
    heard: String,
}

impl App for Form {
    const ABOUT: About = About {
        id: "form",
        name: Both { english: "Form", portuguese: "Ficha" },
        purpose: Both { english: "Asks for things", portuguese: "Pergunta coisas" },
        group: Group::Tools,
        folder: "form",
        old_folder: None,
        origin: Origin::Behavior { source: "", authors: "" },
    };
    const SCENES: &'static [Scene] = &[Scene {
        name: "filled",
        card: Card::In(&[]),
        steps: &[
            Step::Press(Key::Ok),
            Step::Type("Ana"),
            Step::Type("Bia"),
            Step::Type("31/12/1945"),
            Step::Type("23:59"),
        ],
    }];

    fn open(_: Option<&str>, _: &mut With<'_>) -> Self {
        Self { heard: String::new() }
    }

    fn show(&self, _: Language, show: &mut dyn FnMut(&View<'_>)) {
        let message = Message { picture: Picture::Dolphin, heading: "Form", body: &self.heard, progress: None };
        show(&View { action: Some(Action::press("Fill in")), ..View::new("Form", Content::Message(message)) });
    }

    fn touch(&mut self, _: Touch, is_ok: bool, _: &mut With<'_>) -> Change {
        let ask = Ask::Optional { title: "Name", longest: 20, text: Line::default() };
        if is_ok { Change::Ask(ask) } else { Change::Stay }
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }

    fn answered(&mut self, answer: Answer<'_>, _: &mut With<'_>) -> Change {
        self.heard.push_str(&format!("{answer:?} "));
        match answer {
            Answer::Text("Ana") => Change::Refused("Not she"),
            Answer::Text(_) => Change::Ask(Ask::Date { title: "Born", date: [2000, 1, 1] }),
            Answer::Date(_) => Change::Ask(Ask::Time { title: "At", time: [12, 0] }),
            _ => Change::Returned,
        }
    }
}

#[test]
fn what_an_app_asks_and_refuses_crosses() {
    for turn in [Turn::Landscape, Turn::Portrait] {
        let here = Stage::<Form>::play(&Form::SCENES[0], Language::English, turn);
        let crossed = Stage::<Crossed<Form>>::play(&Form::SCENES[0], Language::English, turn);
        assert_eq!(here.app().heard, "Text(\"Ana\") Text(\"Bia\") Date([1945, 12, 31]) Time([23, 59]) ");
        assert!(here.draw().strips().eq(crossed.draw().strips()), "{turn:?}");
    }
}

/// It says how long it took to read what comes with it. OK opens a file, and Left ends it.
struct Sample(u32);

impl App for Sample {
    const ABOUT: About = About {
        id: "sample",
        name: Both { english: "Sample", portuguese: "Exemplo" },
        purpose: Both { english: "Ends by itself", portuguese: "Termina sozinho" },
        group: Group::Tools,
        folder: "sample",
        old_folder: None,
        origin: Origin::Behavior { source: "", authors: "" },
    };
    const SCENES: &'static [Scene] = &[];
    const FILES: &'static [Shipped] = &[Shipped::new("a.txt", b"first")];

    fn open(_: Option<&str>, with: &mut With<'_>) -> Self {
        let size = with.files.size("/assets/a.txt").expect("it comes with the app");
        let time = with.device.micros();
        with.log(LogLevel::Info, format_args!("{size} bytes at {time}"));
        Self(size)
    }

    fn show(&self, _: Language, show: &mut dyn FnMut(&View<'_>)) {
        let title = self.0.to_string();
        let message = Message { picture: Picture::Dolphin, heading: &title, body: "", progress: None };
        show(&View { action: Some(Action::press("Go")), ..View::new("Sample", Content::Message(message)) });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let now = with.now;
        with.log(LogLevel::Trace, format_args!("{touch:?} at {now}"));
        match touch {
            _ if is_ok => Change::Open(Next::new(line("a.txt")).and_back()),
            Touch::Press(Key::Left) => Change::Leave,
            _ => Change::Stay,
        }
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }

    fn leave(&mut self, with: &mut With<'_>) {
        with.files.add("a.txt", b"x").expect("there is room");
    }
}

#[test]
fn an_app_that_ends_by_itself_crosses_as_it_is() {
    #[derive(PartialEq, Debug)]
    struct Ended {
        has_left: bool,
        next: Option<Next>,
        log: Vec<(LogLevel, String)>,
        saved: Option<String>,
    }
    fn ends<A: App + 'static>(key: Key) -> Ended {
        let slot = Slot::new(oxiflipper_kit::Card::In(&[("a.txt", "")]));
        let mut stage = Stage::<A>::new(slot, Language::English, Turn::Landscape);
        stage.press(key);
        Ended {
            has_left: stage.has_left(),
            next: stage.next().cloned(),
            log: stage.log().to_vec(),
            saved: stage.slot().text("a.txt").map(str::to_owned),
        }
    }
    for key in [Key::Ok, Key::Left, Key::Down, Key::Back] {
        let here = ends::<Sample>(key);
        assert_eq!(here, ends::<Crossed<Sample>>(key), "{key:?}");
        assert_eq!((here.has_left, here.next.is_some()), (key != Key::Down, key == Key::Ok));
        let saved = if here.has_left { "x" } else { "" };
        assert_eq!(here.saved.as_deref(), Some(saved), "it saves once, and only at its end");
    }
}

/// Three tests, one for each way to hold the device, because they are long and run at the same time.
fn every_screen_of_every_app_crosses_as_it_is(turn: Turn) {
    struct Compare {
        turn: Turn,
        count: usize,
    }
    impl oxiflipper_apps::Visit for Compare {
        fn visit<A: App + 'static>(&mut self) {
            let turn = self.turn;
            for scene in A::SCENES {
                for language in [Language::English, Language::Portuguese] {
                    let here = Stage::<A>::play(scene, language, turn);
                    let crossed = Stage::<Crossed<A>>::play(scene, language, turn);
                    let is_same = here.draw().strips().eq(crossed.draw().strips());
                    assert!(is_same, "{}, {}, {language:?}, {turn:?}", A::ABOUT.id, scene.name);
                    assert_eq!(here.app().wakes(), crossed.app().wakes());
                    assert_eq!(here.app().keeps_light(), crossed.app().keeps_light());
                    assert!(here.slot().names().eq(crossed.slot().names()));
                    self.count += 1;
                }
            }
        }
    }
    let mut compare = Compare { turn, count: 0 };
    oxiflipper_apps::each(&mut compare);
    assert!(compare.count > 0);
}

#[test]
fn every_screen_crosses_in_landscape() {
    every_screen_of_every_app_crosses_as_it_is(Turn::Landscape);
}

#[test]
fn every_screen_crosses_left_handed() {
    every_screen_of_every_app_crosses_as_it_is(Turn::LeftHanded);
}

#[test]
fn every_screen_crosses_in_portrait() {
    every_screen_of_every_app_crosses_as_it_is(Turn::Portrait);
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
    fn files<A: App + 'static>() -> [Vec<u8>; 2] {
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
