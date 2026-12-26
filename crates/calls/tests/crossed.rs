// SPDX-License-Identifier: GPL-3.0-only

//! Every screen of every app is the same when all that the app hears and says crosses as bytes.

use oxiflipper_calls::{
    Answer as Known, Called, Crosses, DESK, Did, Ends, Event, Firmware, Inside, REQUEST, Reader, Request, Said, Tune,
    Wish, Writer, put_entry, put_reply, read_samples, read_strokes, show,
};
use oxiflipper_design::{Action, Content, Drawing, Key, Line, Message, Picture, Scroll, Touch, Turn, View};
use oxiflipper_kit::{
    About, Answer, App, Ask, Both, Bytes, Change, Device, Files, Group, Language, LogLevel, Next, Note, OldFile,
    Origin, Over, Rights, SAMPLES, Scene, Shipped, Sound, Stroke, Trouble, With, file_named,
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
            Request::Log { level, text } => put_done(to, || self.device.log(level, text)),
            Request::LogLevel => put_found(to, Ok(self.device.log_level())),
            Request::Micros => put_found(to, Ok(self.device.micros())),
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
        let mut outside = Outside { desk, files: with.files, sound: with.sound, device: with.device, saving: None };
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
    const FILES: &'static [Shipped] = A::FILES;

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
            Answer::Nothing => Known::Nothing,
            _ => panic!("an answer that does not cross"),
        };
        self.call(Event::Answered(answer), with).unwrap_or(Change::Leave)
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
        self.call(Event::ClockSet, with).unwrap_or(Change::Leave)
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
    fn ends<A: App>(key: Key) -> Ended {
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
