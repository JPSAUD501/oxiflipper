// SPDX-License-Identifier: GPL-3.0-only

//! Every screen of every app is the same when all that the app hears and says crosses as bytes.

use oxiflipper_calls::{
    Answer as Known, Called, Crosses, DESK, Did, Ends, Event, Firmware, Inside, KeyUse, LONGEST_NEWS, Learned, Packed,
    REQUEST, Reader, Request, RfidUse, Said, Tune, Use, WireAnswer, WireUse, Wish, Writer, put_entry, put_refusal,
    put_reply, read_samples, read_strokes, show,
};
use oxiflipper_design::{Action, Content, Drawing, Key, Line, Name, Page, Scroll, Touch, Turn, View};
use oxiflipper_kit::{
    About, Answer, App, Ask, Both, Bytes, Card, Change, ContactKey, Device, Ending, Files, Group, Hardware, KeyRole,
    Language, Lasts, License, News, Note, OldFile, Origin, Over, Part, Pin, Refusal, Right, Rights, SAMPLES, Scene,
    Sound, Stroke, Trouble, Try, Which, WireChip, WireTalk, With, file_named,
    ibutton::{Command, Speed},
    rfid::{
        self, Demodulation, Protocol,
        t5577::{Block, Page as Half},
    },
    signal::Pulse,
};
use oxiflipper_stage::{Act, Slot, Stage};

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
    /// What waits for its pulses.
    train: Option<(Vec<u8>, Vec<Pulse>)>,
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
            Request::Use(work) => match work.open().expect("a use") {
                Use::Rfid(work) if work.pulses() > 0 => {
                    self.train = Some((request.clone(), Vec::new()));
                    put_refusal(to, None);
                }
                work => use_hardware(self.hardware, work, &[], to),
            },
            Request::Pulses(more) => {
                let (work, mut pulses) = self.train.take().expect("it began to send");
                pulses.extend(more.iter());
                let Ok(Request::Use(waits)) = Reader::new(&work).take() else { panic!("it was one before") };
                let Ok(Use::Rfid(waits)) = waits.open() else { panic!("it has pulses") };
                if pulses.len() < waits.pulses() {
                    put_refusal(to, None);
                    self.train = Some((work, pulses));
                } else {
                    use_hardware(self.hardware, Use::Rfid(waits), &pulses, to);
                }
            }
        }
        let length = to.length();
        self.desk[..length].copy_from_slice(&answer[..length]);
        length
    }
}

fn use_hardware(hardware: &mut dyn Hardware, work: Use<'_>, pulses: &[Pulse], to: &mut Writer<'_>) {
    let mut bytes = Vec::new();
    let done = match work {
        Use::Stop(part) => {
            hardware.stop(part);
            Ok(None)
        }
        Use::KeepSending(part) => hardware.keep_sending(part).map(|()| None),
        Use::Rfid(work) => use_rfid(hardware, work, pulses).map(|()| None),
        Use::ContactKey(work) => {
            let keys = hardware.contact_keys();
            let done = match work {
                KeyUse::Read => keys.read(),
                KeyUse::Save(file) => keys.save(file),
                KeyUse::Be(key) => keys.be(key),
                KeyUse::Write(key) => keys.write(key),
            };
            done.map(|()| None)
        }
        Use::OneWire(work) => use_wire(hardware, work, &mut bytes).map(Some),
    };
    put_refusal(to, done.err());
    if let Ok(Some(given)) = done {
        to.put(given);
        to.raw(&bytes);
    }
}

fn use_rfid(hardware: &mut dyn Hardware, work: RfidUse<'_>, pulses: &[Pulse]) -> Result<(), Refusal> {
    let rfid = hardware.rfid();
    match work {
        RfidUse::Read => rfid.read(),
        RfidUse::Be(card) => rfid.be(&card),
        RfidUse::Write(card) => rfid.write(&card),
        RfidUse::WriteT5577 { image, old, new } => rfid.write_t5577(&image, old, new),
        RfidUse::WatchField => rfid.watch_field(),
        RfidUse::HoldField(frequency) => rfid.hold_field(frequency),
        RfidUse::SendPulses { lasts, .. } => rfid.send_pulses(pulses, lasts),
        RfidUse::ReadOnly(how) => rfid.read_only(how),
        RfidUse::Record { file, field } => rfid.record(file, field),
        RfidUse::Play { file, lasts } => rfid.play(file, lasts),
        RfidUse::Listen(field) => rfid.listen(field),
        RfidUse::Ask { field, .. } => rfid.ask(field, pulses),
        RfidUse::BePulses { lasts, .. } => rfid.be_pulses(pulses, lasts),
        RfidUse::WriteEm4305(image) => rfid.write_em4305(&image),
        RfidUse::WriteBlocks { blocks, password } => rfid.write_blocks(&blocks.iter().collect::<Vec<_>>(), password),
        RfidUse::LockBlock { block, password } => rfid.lock_block(block, password),
    }
}

fn use_wire(hardware: &mut dyn Hardware, work: WireUse<'_>, bytes: &mut Vec<u8>) -> Result<WireAnswer, Refusal> {
    let wire = hardware.one_wire();
    let done = match work {
        WireUse::Open(pin) => wire.open(pin),
        WireUse::Talk { how, write, read } => {
            bytes.resize(read.into(), 0);
            wire.talk(how, write, bytes)
        }
        WireUse::Bit { bit, speed } => return wire.bit(bit, speed).map(WireAnswer::Bit),
        WireUse::Next { which, after } => return wire.next_of(which, after).map(WireAnswer::Chip),
        WireUse::Be { pin, number, knows_overdrive, commands } => {
            let commands: Vec<_> = commands.iter().collect();
            wire.be(pin, WireChip { number, knows_overdrive, commands: &commands })
        }
        WireUse::Answer { code, says } => wire.answer(code, says),
    };
    done.map(|()| WireAnswer::Done)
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
        let mut outside = Outside {
            desk,
            files: with.files,
            sound: with.sound,
            device: with.device,
            hardware: with.hardware,
            saving: None,
            train: None,
        };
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

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) -> Change {
        let learned = Learned::of(&news).expect("the tests have no others");
        let mut room = [0; LONGEST_NEWS];
        let learned = Packed::new(learned, &mut room).expect("it is short");
        self.call(Event::News(learned), with).expect("only Back closes it")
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

/// Its keys do one thing after the other, and its page says what came of each.
struct Cards {
    step: usize,
    page: String,
    scroll: Scroll,
}

const STEPS: usize = 11;
const BLOCK: Block = Block { page: Half::First, at: 3, data: 0x1234_5678 };

impl Cards {
    fn say(&mut self, what: &str) {
        self.page = format!("{what} {}", self.page);
        self.scroll = Scroll::default();
    }
}

fn card(protocol: Protocol) -> rfid::Card {
    rfid::Card::new(protocol, &vec![1; protocol.size()]).expect("it has all of its bytes")
}

/// More than go into one message.
fn long() -> Vec<Pulse> {
    (1..=300).map(|at| if at % 2 == 0 { Pulse::low(at) } else { Pulse::high(at) }).collect()
}

fn step(step: usize, hardware: &mut dyn Hardware) -> Result<String, Refusal> {
    let (field, tag) = (Demodulation::Ask.field(), card(Protocol::Em4100));
    match step {
        0 => {
            hardware.rfid().read_only(Demodulation::Ask)?;
            hardware.contact_keys().read()?;
        }
        1 => hardware.rfid().record("card.ask.raw", field)?,
        2 => hardware.rfid().be_pulses(&long(), Lasts::Times(2))?,
        3 => hardware.rfid().ask(field, &long()[..129])?,
        4 => {
            hardware.keep_sending(Part::Rfid)?;
            hardware.rfid().write_t5577(&tag.t5577().expect("it has one"), None, Some(7))?;
            hardware.rfid().write_em4305(&tag.em4305().expect("it has one"))?;
            hardware.rfid().write_blocks(&[BLOCK, BLOCK], None)?;
            hardware.stop(Part::Rfid);
        }
        5 => hardware.rfid().lock_block(BLOCK, Some(1))?,
        6 => hardware.rfid().write_blocks(&[BLOCK; 10], None)?,
        7 => hardware.contact_keys().be(KeyRole::Key(ContactKey::Cyfral(0x1234)))?,
        8 => {
            let wire = hardware.one_wire();
            wire.open(Pin::C1)?;
            let mut warmth = [0; 2];
            wire.talk(WireTalk::default(), &[0xCC, 0xBE], &mut warmth)?;
            let found = [wire.next_of(Which::Family(0x28), None)?, wire.next(Some([0x28; 8]))?];
            return Ok(format!("{warmth:?} {found:?} {}", wire.bit(true, Speed::Regular)?));
        }
        9 => {
            let says = Command { code: 0xBE, takes: 0, says: &[0x50, 5], is_addressed: false };
            let chip = WireChip { number: [0x28; 8], knows_overdrive: true, commands: &[says] };
            hardware.one_wire().be(Pin::W1, chip)?;
            hardware.one_wire().answer(0xBE, &[0x91, 1])?;
        }
        _ => hardware.one_wire().answer(0xBE, &[0; 3])?,
    }
    Ok("done".to_owned())
}

impl App for Cards {
    const ABOUT: About = About {
        id: "cards",
        name: Both { english: "Cards", portuguese: "Cartões" },
        purpose: Both { english: "", portuguese: "" },
        group: Group::Tools,
        folder: "cards",
        old_folder: None,
        origin: Origin::Follows { source: "", authors: "", license: License::Mit, notice: "" },
    };
    const RIGHTS: Rights = Rights::NONE.with(Right::Card).with(Right::Pins);
    const SCENES: &'static [Scene] = &[];

    fn open(_: Option<&str>, _: &mut With<'_>) -> Self {
        Self { step: 0, page: "Nothing yet".to_owned(), scroll: Scroll::default() }
    }

    fn show(&self, _: Language, each: &mut dyn FnMut(&View<'_>)) {
        let view = View::new(Name("Cards"), Content::Page(Page::new(&self.page, &self.scroll)));
        each(&View { action: Some(Action::press("Go on").sends().commits()), ..view });
    }

    fn touch(&mut self, _: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if is_ok {
            let said = step(self.step, with.hardware);
            self.say(&format!("{said:?}"));
            self.step += 1;
        }
        Change::Moved
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        Some(Change::Returned)
    }

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) -> Change {
        // It may ask for something while it hears of it.
        if let News::Told(..) = news {
            with.hardware.stop(Part::ContactKey);
        }
        self.say(&format!("{news:?}"));
        Change::Moved
    }
}

/// The bench of the stage does the same for an app behind the wall, and tells it the same.
#[test]
fn what_an_app_does_with_cards_and_keys_crosses_as_it_is() {
    fn play<A: App>() -> (Stage<A>, Vec<Vec<u8>>) {
        let mut stage = Stage::<A>::new(Slot::new(Card::In(&[])), Language::English, Turn::Portrait);
        stage.change_bench(|bench| {
            bench.chips = vec![[0x28; 8], [0x26; 8]];
            bench.answers = Box::new(|_, asked| Some(if asked == [1] { vec![0] } else { vec![0x50, 5] }));
        });
        let (tag, pulses) = (card(Protocol::Em4100), &long()[..100]);
        let mut pictures = Vec::new();
        for _ in 0..STEPS {
            // The person sees what the last one did before they press again.
            stage.wait(1000);
            stage.press(Key::Ok);
            pictures.push(stage.draw().strips().flat_map(|strip| strip.to_vec()).collect());
            for news in [
                News::Tag(&tag),
                News::Pulses(Part::Rfid, pulses),
                News::Tried(Part::Rfid, Try::Refused),
                News::ContactKey(ContactKey::Metakom(7)),
                News::Served(Part::ContactKey),
                News::Told(0x4E, &[1, 2, 3]),
                News::Ended(Part::Rfid, Ending::Refused(Refusal::File(Trouble::Full))),
            ] {
                pictures.push(vec![stage.news(news).into()]);
                pictures.push(stage.draw().strips().flat_map(|strip| strip.to_vec()).collect());
            }
        }
        (stage, pictures)
    }
    let (here, seen) = play::<Cards>();
    let (crossed, seen_there) = play::<Crossed<Cards>>();
    let acts: Vec<&Act> = here.done().iter().map(|done| &done.act).collect();
    let acts_there: Vec<&Act> = crossed.done().iter().map(|done| &done.act).collect();
    assert_eq!(acts, acts_there);
    assert_eq!(seen, seen_there);
    assert!(acts.contains(&&Act::LoadsField(long(), Lasts::Times(2))) && acts.contains(&&Act::Locks(BLOCK)));
}

/// What is long goes over the wire in pieces, and to the chip it is one talk.
#[test]
fn a_long_talk_on_one_wire_is_still_one() {
    struct Memory(Result<Vec<u8>, Refusal>);
    impl App for Memory {
        const ABOUT: About = Cards::ABOUT;
        const RIGHTS: Rights = Cards::RIGHTS;
        const SCENES: &'static [Scene] = &[];

        fn open(_: Option<&str>, with: &mut With<'_>) -> Self {
            let mut read = vec![0; 600];
            let wire = with.hardware.one_wire();
            let how = WireTalk { pause: 10_000, ..WireTalk::default() };
            let done = wire.open(Pin::C1).and_then(|()| wire.talk(how, &[0x0F; 1024], &mut read));
            Self(done.map(|()| read))
        }

        fn show(&self, _: Language, each: &mut dyn FnMut(&View<'_>)) {
            let is_right = self.0.as_ref().is_ok_and(|read| read[..512] == [1; 512] && read[512..] == [2; 88]);
            each(&View::new(if is_right { "Right" } else { "Wrong" }, Content::Loading("")));
        }

        fn touch(&mut self, _: Touch, _: bool, _: &mut With<'_>) -> Change {
            Change::Stay
        }

        fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
            // The bench only answers once it is there, so the app begins again.
            *self = Self::open(None, with);
            Some(Change::Returned)
        }
    }
    let mut stage = Stage::<Crossed<Memory>>::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
    stage.change_bench(|bench| {
        bench.answers = Box::new(|_, asked| Some(vec![if asked.is_empty() { 2 } else { 1 }; 512]));
    });
    let before = stage.done().len();
    stage.press(Key::Back);
    let acts: Vec<&Act> = stage.done()[before..].iter().map(|done| &done.act).collect();
    let talk = |has_reset, pause| Act::TalksOnWire(WireTalk { speed: Speed::Regular, has_reset, pause });
    let says = |count| Act::Says(Part::OneWire, vec![0x0F; count]);
    let talks: Vec<Act> =
        acts.into_iter().filter(|act| !matches!(act, Act::Listens(_) | Act::Ends(_))).cloned().collect();
    assert_eq!(talks, [talk(true, 0), says(512), talk(false, 10_000), says(512), talk(false, 0), says(0)]);
    let mut title = String::new();
    stage.app().show(Language::English, &mut |view| title = format!("{view:?}"));
    assert!(title.contains("Right"), "{title}");
}
