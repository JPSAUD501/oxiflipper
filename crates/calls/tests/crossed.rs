// SPDX-License-Identifier: GPL-3.0-only

//! Every screen of every app is the same when all that the app hears and says crosses as bytes.

use oxiflipper_calls::{
    Answer as Known, Called, DESK, Did, Event, Firmware, Inside, REQUEST, Reader, Request, Said, Wish, Writer,
    put_entry, put_reply, show,
};
use oxiflipper_design::{Drawing, Line, Scroll, Touch, Turn, View};
use oxiflipper_kit::{
    About, Answer, App, Ask, Change, Files, Language, Over, Rights, Scene, Trouble, With, file_named,
};
use oxiflipper_stage::Stage;

/// An app behind the wall, for whoever takes an app.
struct Crossed<A> {
    inside: Inside<A>,
    desk: [u8; DESK],
    length: usize,
    scroll: Scroll,
    has_left: bool,
}

/// The firmware does what it is asked with the files that a test has.
struct Outside<'a> {
    desk: &'a mut [u8; DESK],
    files: &'a mut dyn Files,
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
        }
        let length = to.length();
        self.desk[..length].copy_from_slice(&answer[..length]);
        length
    }
}

impl<A: App> Crossed<A> {
    fn call(&mut self, event: Event<'_>, with: &mut With<'_>) -> Option<Change> {
        let called = Called {
            now: with.now,
            language: with.language,
            turn: with.turn,
            reached: Some(self.scroll.reached()),
            event,
        };
        let mut to = Writer::new(&mut self.desk);
        to.put(called);
        let length = to.finish().expect("an event is short");
        let mut outside = Outside { desk: &mut self.desk, files: with.files, saving: None };
        self.length = self.inside.answer(length, &mut outside).expect("a screen that crosses");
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
    match wish {
        Wish::Text { title, longest, text } => {
            Ask::Text { title: stays(title), longest: longest.into(), text: line(text) }
        }
        Wish::Name { title, ends, name, own } => {
            Ask::Name { title: stays(title), ends: stays(ends), name: line(name), own: own.map(line) }
        }
        Wish::File { title, ends, empty } => Ask::File { title: stays(title), ends: stays(ends), empty: stays(empty) },
    }
}

impl<A: App> App for Crossed<A> {
    const ABOUT: About = A::ABOUT;
    const RIGHTS: Rights = A::RIGHTS;
    const ICON: Option<Drawing<'static>> = A::ICON;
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
            Answer::Nothing => Known::Nothing,
        };
        self.call(Event::Answered(answer), with).expect("only Back closes it")
    }

    fn wakes(&self) -> Option<u32> {
        self.said().wakes
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        self.call(Event::Wake, with).expect("only Back closes it")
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
