// SPDX-License-Identifier: GPL-3.0-only

//! Cards of 125 kHz, contact keys and the chips on one wire for an app behind the wall.

use oxiflipper_calls::{KeyUse, RfidUse, WireUse, Writer};
use oxiflipper_design::{Action, Content, Key, Name, Page, Scroll, Touch, Turn, View};
use oxiflipper_kit::{
    About, App, Both, Card, Change, ContactKey, ContactKeys, Ending, Group, Hardware, KeyRole, Language, Lasts,
    License, News, OneWire, Origin, Part, Pin, Refusal, Rfid, Right, Rights, Scene, Trouble, Try, Which, WireChip,
    WireTalk, With,
    ibutton::{Command, Speed},
    rfid::{
        self, Demodulation, Protocol,
        t5577::{Block, Page as Half},
    },
    signal::Pulse,
};
use oxiflipper_stage::{Act, Slot, Stage};

use super::Crossed;

/// Does it with the hardware of the stage. What goes on waits in `begun` for the rest.
pub fn rfid(work: RfidUse<'_>, begun: &mut Vec<Pulse>, rfid: &mut dyn Rfid) -> Result<(), Refusal> {
    if let RfidUse::SendPulses { pulses, .. } | RfidUse::Ask { pulses, .. } | RfidUse::BePulses { pulses, .. } = work {
        begun.extend(pulses.values());
    }
    match work {
        RfidUse::SendPulses { goes_on: true, .. }
        | RfidUse::Ask { goes_on: true, .. }
        | RfidUse::BePulses { goes_on: true, .. } => Ok(()),
        RfidUse::SendPulses { lasts, .. } => rfid.send_pulses(&std::mem::take(begun), lasts),
        RfidUse::Ask { field, .. } => rfid.ask(field, &std::mem::take(begun)),
        RfidUse::BePulses { lasts, .. } => rfid.be_pulses(&std::mem::take(begun), lasts),
        RfidUse::Read => rfid.read(),
        RfidUse::Be(card) => rfid.be(&card),
        RfidUse::Write(card) => rfid.write(&card),
        RfidUse::WriteT5577 { image, old, new } => rfid.write_t5577(&image, old, new),
        RfidUse::WatchField => rfid.watch_field(),
        RfidUse::HoldField(frequency) => rfid.hold_field(frequency),
        RfidUse::ReadOnly(how) => rfid.read_only(how),
        RfidUse::Record { file, field } => rfid.record(file, field),
        RfidUse::Play { file, lasts } => rfid.play(file, lasts),
        RfidUse::Listen(field) => rfid.listen(field),
        RfidUse::WriteEm4305(image) => rfid.write_em4305(&image),
        RfidUse::WriteBlocks { blocks, password } => rfid.write_blocks(&blocks.values().collect::<Vec<_>>(), password),
        RfidUse::LockBlock { block, password } => rfid.lock_block(block, password),
    }
}

pub fn contact_key(work: KeyUse<'_>, keys: &mut dyn ContactKeys) -> Result<(), Refusal> {
    match work {
        KeyUse::Read => keys.read(),
        KeyUse::Save(file) => keys.save(file),
        KeyUse::Be(key) => keys.be(key),
        KeyUse::Write(key) => keys.write(key),
    }
}

pub fn one_wire(work: WireUse<'_>, wire: &mut dyn OneWire, to: &mut Writer<'_>) -> Result<(), Refusal> {
    match work {
        WireUse::Open(pin) => wire.open(pin),
        WireUse::Talk { how, write, read } => {
            let mut bytes = vec![0; read.into()];
            wire.talk(how, write, &mut bytes).map(|()| to.raw(&bytes))
        }
        WireUse::Bit { bit, speed } => wire.bit(bit, speed).map(|bit| to.put(bit)),
        WireUse::Next { which, after } => wire.next_of(which, after).map(|next| to.put(next)),
        WireUse::Be { pin, number, knows_overdrive, commands } => {
            wire.be(pin, WireChip { number, knows_overdrive, commands: commands.as_slice() })
        }
        WireUse::Answer { code, says } => wire.answer(code, says),
    }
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
    fn play<A: App + 'static>() -> (Stage<A>, Vec<Vec<u8>>) {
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
    assert_eq!(talks, [says(512), talk(false, 10_000), says(512), talk(false, 0), says(0)]);
    let mut title = String::new();
    stage.app().show(Language::English, &mut |view| title = format!("{view:?}"));
    assert!(title.contains("Right"), "{title}");
}
