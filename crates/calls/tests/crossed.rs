// SPDX-License-Identifier: GPL-3.0-only

//! Every screen of every app is the same when all that the app hears and says crosses as bytes.

use oxiflipper_calls::{
    Answer as Known, Called, Crosses, DESK, Did, Ends, Event, Firmware, Inside, REQUEST, Reader, Request, Said, Tune,
    Wish, Writer, answer_hardware, put_entry, put_reply, read_samples, read_strokes, show,
};
use oxiflipper_design::{Action, Content, Drawing, Icon, Key, Line, Message, Picture, Scroll, Touch, Turn, View};
use oxiflipper_kit::{
    About, Answer, App, AppIdentity, Ask, BluetoothProfile, BluetoothRole, BluetoothService, Both, Bytes, Card, Change,
    Device, Ending, Files, Group, Hardware, Language, News, Note, OldFile, Origin, Over, Part, Refusal, Right, Rights,
    SAMPLES, Scene, Sound, Stroke, Trouble, With,
    bluetooth::{
        Address, AddressKind, Beacon, Characteristic, Name, Pace, Pairing, Power, Properties, ReportReference,
        Security, Size, Uuid,
    },
    file_named,
    hid::{self, AppAddress, Keyboard, Lamps, Media, Modifiers, Mouse, Report, Slots},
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
    hardware: &'a mut dyn Hardware,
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
            request @ (Request::Stop(_) | Request::Bluetooth(_)) => {
                assert!(answer_hardware(self.hardware, request, to));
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
        let With { files, sound, device, hardware, .. } = with;
        let mut outside =
            Outside { desk, files: *files, sound: *sound, device: *device, hardware: *hardware, saving: None };
        self.inside.answer(length, &mut outside).expect("it crosses")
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

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) -> Change {
        self.call(Event::News(news), with).expect("only Back closes it")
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

/// Is each thing that an app can be by Bluetooth, one after the other, and writes down what came of it.
struct Talker {
    turn: usize,
}

impl Talker {
    fn note(what: impl std::fmt::Debug, with: &mut With<'_>) {
        with.files.add("log.txt", format!("{what:?}\n").as_bytes()).expect("there is room");
    }

    fn next(&mut self, with: &mut With<'_>) {
        let who = AppIdentity {
            name: Name::new("Relógio"),
            address: AppAddress::Numbered(0x0102),
            pairing: Pairing::ShowCode,
            remembers: false,
        };
        let part = |uuid, properties| Characteristic {
            uuid,
            properties,
            security: Security::Authenticated,
            size: Size::UpTo(512),
            report: Some(ReportReference::Output(3)),
        };
        let first = [part(Uuid::Long(u128::MAX - 1), Properties::READ.and(Properties::INDICATE)); 15];
        let second = [Characteristic {
            security: Security::Encrypted,
            size: Size::Always(2),
            report: None,
            ..part(Uuid::Short(0xFF02), Properties::WRITE)
        }];
        let services = [
            BluetoothService { uuid: Uuid::Long(7), parts: &first },
            BluetoothService { uuid: Uuid::Short(0xFF00), parts: &second },
            BluetoothService { uuid: Uuid::Short(0xFF01), parts: &[] },
        ];
        let profile =
            BluetoothProfile { who, service: Uuid::Long(7), appearance: 0x0540, services: &services[..self.turn % 4] };
        let role = match self.turn {
            0 => return Self::note(with.hardware.bluetooth().forget(), with),
            1..=3 => BluetoothRole::Profile(&profile),
            4 => BluetoothRole::Serial(AppIdentity { address: AppAddress::Chosen(Address([1; 6])), ..who }),
            5 => BluetoothRole::Serial(AppIdentity { pairing: Pairing::Open, ..who }),
            _ => BluetoothRole::Controls(AppIdentity::default()),
        };
        let bluetooth = with.hardware.bluetooth();
        let done = bluetooth.be(role);
        let pace = if self.turn == 2 { Pace { least: 1, most: 1 } } else { Pace::between(20, 30) };
        let beacon = Beacon::new(Address([0xC1; 6]), AddressKind::RandomStatic, pace, Power::up_to_dbm(4), &[1; 31]);
        let sent = bluetooth.beacon(&beacon.expect("it fits"));
        let value = bluetooth.send(0, b"value");
        Self::note((done, sent, value), with);
        if self.turn == 3 {
            with.hardware.stop(Part::Beacon);
        }
    }
}

impl App for Talker {
    const ABOUT: About = About {
        id: "talker",
        name: Both { english: "Talker", portuguese: "Falador" },
        purpose: Both { english: "Talks", portuguese: "Fala" },
        group: Group::Tools,
        folder: "talker",
        old_folder: None,
        origin: Origin::Behavior { source: "", authors: "" },
    };
    const RIGHTS: Rights = Rights::NONE.with(Right::Keyboard).with(Right::Accessory);
    const SCENES: &'static [Scene] = &[];

    fn open(_: Option<&str>, _: &mut With<'_>) -> Self {
        Self { turn: 0 }
    }

    fn show(&self, _: Language, show: &mut dyn FnMut(&View<'_>)) {
        let picture = Picture::Icon(Icon::Info);
        let content = Content::Message(Message { picture, heading: "Bluetooth", body: "", progress: None });
        show(&View {
            action: Some(Action::press("Next").sends()),
            ..View::new(oxiflipper_design::Name("Talker"), content)
        });
    }

    fn touch(&mut self, _: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if is_ok {
            self.next(with);
            self.turn += 1;
        }
        Change::Progress
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) -> Change {
        Self::note(news, with);
        let bluetooth = with.hardware.bluetooth();
        let mut keys = Slots::default();
        assert!(keys.press(hid::Key::A) && keys.press(hid::Key::ENTER) && keys.release(hid::Key::A));
        let mut media = Slots::default();
        assert!(media.press(Media::MUTE));
        let reports = [
            Report::Keyboard(Keyboard { modifiers: Modifiers::LEFT_GUI, keys }),
            Report::Mouse(Mouse { buttons: hid::Buttons::RIGHT, x: -128, y: 5, wheel: -1 }),
            Report::Media(media),
        ];
        let pressed = reports.map(|report| bluetooth.press(report));
        let sent = match news {
            News::Bytes(_, channel, bytes) => bluetooth.send(channel, bytes),
            _ => Ok(0),
        };
        Self::note((pressed, sent), with);
        Change::Progress
    }
}

#[test]
fn bluetooth_crosses_as_it_is() {
    fn play<A: App>() -> Stage<A> {
        let mut stage = Stage::<A>::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
        for _ in 0..7 {
            stage.press(Key::Ok);
            let part = Part::Bluetooth;
            for news in [
                News::Connected(part, true),
                News::Lamps(Lamps { caps_lock: true, ..Lamps::default() }),
                News::Bytes(part, 1, &[0xA5; 512]),
                News::Broken(part, 1),
                News::Ended(Part::Beacon, Ending::Refused(Refusal::NotPossible)),
                News::Connected(part, false),
            ] {
                stage.news(news);
            }
        }
        stage.news(News::Lost(Part::Bluetooth, Refusal::NotPossible));
        stage
    }
    let (here, crossed) = (play::<Talker>(), play::<Crossed<Talker>>());
    assert_eq!(here.done(), crossed.done());
    let said = here.slot().text("log.txt").expect("it wrote something down");
    assert_eq!(Some(said), crossed.slot().text("log.txt"));
    // Each thing was tried, and one of each could not be.
    assert!(said.contains("Lamps") && said.contains("Bytes") && said.matches("NotPossible").count() > 2, "{said}");
}
