// SPDX-License-Identifier: GPL-3.0-only

//! Cards of 125 kHz, contact keys and the chips on one wire for an app behind the wall.

use core::iter::{empty, repeat_n};

use oxiflipper_calls::{KeyUse, Piece, RfidUse, WireUse, Writer};
use oxiflipper_design::{Action, Content, Key, Name, Page, Scroll, Touch, Turn, View};
use oxiflipper_kit::{
    About, App, Both, Card, Change, ContactKeys, Ending, Group, Hardware, Language, Lasts, License, News, OnCoil,
    OneWire, Origin, Part, Pin, Refusal, Rfid, Right, Rights, Scene, Trouble, WAVES, Which, WireChip, WireTalk, With,
    ibutton::{Command, Speed},
    rfid::{
        self, Demodulation, Waves,
        t5577::{self, Page as Half},
    },
    signal::Pulse,
};
use oxiflipper_stage::{Act, Slot, Stage};

use super::Crossed;

/// What goes on waits in `begun` for the rest. None is that there is more to come. One that never ended is nothing.
fn whole(piece: Piece<'_>, begun: &mut Vec<u8>) -> Option<Vec<u8>> {
    if piece.is_first {
        begun.clear();
    } else {
        assert!(!begun.is_empty(), "the first piece is missing");
    }
    begun.extend(piece.bytes);
    piece.is_last.then(|| std::mem::take(begun))
}

fn waves(bytes: &[u8]) -> impl Iterator<Item = Waves> {
    bytes.as_chunks().0.iter().map(|bytes| Waves::from_bytes(*bytes))
}

/// Does it with the hardware of the stage.
pub fn rfid(work: RfidUse<'_>, begun: &mut Vec<u8>, rfid: &mut dyn Rfid) -> Result<(), Refusal> {
    match work {
        RfidUse::WatchField => rfid.watch_field(),
        RfidUse::Listen(field) => rfid.listen(field),
        RfidUse::Send { how, piece } => whole(piece, begun).map_or(Ok(()), |bytes| rfid.send(how, &mut waves(&bytes))),
    }
}

pub fn contact_key(
    work: KeyUse<'_>,
    begun: &mut Vec<u8>,
    keys: &mut dyn ContactKeys,
    to: &mut Writer<'_>,
) -> Result<(), Refusal> {
    match work {
        KeyUse::Listen => keys.listen(),
        KeyUse::Talk { how, write, read } => {
            let mut bytes = vec![0; read.into()];
            keys.talk(how, write, &mut bytes).map(|()| to.raw(&bytes))
        }
        KeyUse::Bit { bit, speed } => keys.bit(bit, speed).map(|bit| to.put(bit)),
        KeyUse::Say(piece) => whole(piece, begun).map_or(Ok(()), |bytes| keys.say(&mut waves(&bytes))),
        KeyUse::Be { number, piece } => whole(piece, begun).map_or(Ok(()), |bytes| keys.be(number, &bytes)),
        KeyUse::Memory { at, read } => {
            let mut bytes = vec![0; read.into()];
            keys.memory(at, &mut bytes).map(|count| to.put(&bytes[..count]))
        }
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

impl Cards {
    fn say(&mut self, what: &str) {
        self.page = format!("{what} {}", self.page);
        self.scroll = Scroll::default();
    }
}

/// More than go into one message.
fn long() -> Vec<Waves> {
    (1..=300).map(|at| Waves { on: 8 * at, off: 2000 - at, times: at % 3 + 1 }).collect()
}

fn lock() -> Vec<Waves> {
    rfid::waves(t5577::write_block(Half::First, 3, 7, true, None).expect("there is one")).collect()
}

fn step(step: usize, hardware: &mut dyn Hardware) -> Result<String, Refusal> {
    let field = Demodulation::Ask.field();
    let load = OnCoil::Load(Lasts::Times(2));
    match step {
        0 => hardware.rfid().listen(field)?,
        1 => hardware.rfid().watch_field()?,
        2 => hardware.rfid().send(load, &mut long().into_iter())?,
        3 => hardware.rfid().send(OnCoil::Ask(field), &mut empty())?,
        4 => {
            hardware.keep_sending(Part::ContactKey)?;
            let keys = hardware.contact_keys();
            keys.listen()?;
            let mut read = [0; 300];
            let how = WireTalk { has_reset: true, ..WireTalk::default() };
            keys.talk(how, &[0xCC; 300], &mut read)?;
            return Ok(format!("{:?} {}", &read[290..], keys.bit(true, Speed::Regular)?));
        }
        5 => hardware.rfid().send(OnCoil::Ask(field), &mut lock().into_iter())?,
        6 => hardware.rfid().send(load, &mut repeat_n(Waves::once(8, 8), WAVES + 1))?,
        7 => {
            hardware.keep_sending(Part::ContactKey)?;
            let keys = hardware.contact_keys();
            keys.say(&mut long().into_iter())?;
            keys.be([1; 8], &[7; 1000])?;
            let mut read = [0; 500];
            let counts = [keys.memory(0, &mut read)?, keys.memory(900, &mut read)?];
            return Ok(format!("{counts:?} {:?}", &read[98..102]));
        }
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
        let pulses = &[Pulse::high(300); 12];
        let mut pictures = Vec::new();
        for _ in 0..STEPS {
            // The person sees what the last one did before they press again.
            stage.wait(1000);
            stage.press(Key::Ok);
            pictures.push(stage.draw().strips().flat_map(|strip| strip.to_vec()).collect());
            for news in [
                News::Pulses(Part::Rfid, pulses),
                News::Pulses(Part::ContactKey, pulses),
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
    assert!(acts.contains(&&Act::OnCoil(OnCoil::Load(Lasts::Times(2)), long())));
    assert!(acts.contains(&&Act::OnCoil(OnCoil::Ask(Demodulation::Ask.field()), lock())));
    assert!(acts.contains(&&Act::IsKey([1; 8], vec![7; 1000])));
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
