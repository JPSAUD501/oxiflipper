// SPDX-License-Identifier: GPL-3.0-only

//! All that an app does with the infrared light and the radio is the same on both sides of the wall.

use oxiflipper_calls::{Crosses, OnAir, Writer, put_answer};
use oxiflipper_design::{Action, Content, Icon, Key, Message, Name, Picture, Touch, Turn, View};
use oxiflipper_kit::{
    About, App, Both, Card, Change, Ending, Group, Hardware, Language, Lasts, Missing, News, Origin, Part, Pin, Radio,
    Refusal, Right, Rights, Scene, Sent, Tuning, With,
    infrared::{self, Raw, Signal},
    signal::{Carrier, Pulse},
    subghz::{self, Code, Extra, Maker, Preset, Protocol, Quality, Step, Strength},
};
use oxiflipper_stage::{Slot, Stage};

use crate::Crossed;

/// The pieces of a signal that did not end yet.
#[derive(Default)]
pub struct Gathered {
    lengths: Vec<u32>,
    pulses: Vec<Pulse>,
}

fn put_found<T: for<'a> Crosses<'a>>(to: &mut Writer<'_>, found: Result<T, Refusal>) -> Result<(), Refusal> {
    let found = found?;
    put_answer(to, Ok(()));
    to.put(found);
    Ok(())
}

impl Gathered {
    pub fn answer(&mut self, ask: OnAir<'_>, hardware: &mut dyn Hardware, to: &mut Writer<'_>) {
        let before = to.length();
        let done = self.act(ask, hardware, to);
        if done.is_err() || to.length() == before {
            put_answer(to, done);
        }
    }

    fn act(&mut self, ask: OnAir<'_>, hardware: &mut dyn Hardware, to: &mut Writer<'_>) -> Result<(), Refusal> {
        let (is_raw, is_pulses) = (matches!(ask, OnAir::SendRaw { .. }), matches!(ask, OnAir::SendPulses { .. }));
        assert!((is_raw || self.lengths.is_empty()) && (is_pulses || self.pulses.is_empty()), "the end is missing");
        match ask {
            OnAir::SendInfrared { message, lasts } => hardware.infrared().send(Signal::Known(message), lasts),
            OnAir::SendRaw { carrier, lengths, lasts, goes_on } => {
                self.lengths.extend(lengths.values());
                if goes_on {
                    return Ok(());
                }
                let lengths = std::mem::take(&mut self.lengths);
                hardware.infrared().send(Signal::Raw(Raw::new(carrier, &lengths).expect("a signal")), lasts)
            }
            OnAir::MakeInfrared { carrier, lasts } => hardware.infrared().send_made(carrier, lasts),
            OnAir::ListenInfrared => hardware.infrared().listen(),
            OnAir::ListenInfraredRaw { silence } => hardware.infrared().listen_raw(silence),
            OnAir::SendCode { code, on, lasts } => hardware.subghz().send(Sent::Code(&code), &on, lasts),
            OnAir::SendPulses { pulses, on, lasts, goes_on } => {
                self.pulses.extend(pulses.values());
                if goes_on {
                    return Ok(());
                }
                hardware.subghz().send(Sent::Pulses(&std::mem::take(&mut self.pulses)), &on, lasts)
            }
            OnAir::SendPacket { bytes, on, lasts } => hardware.subghz().send(Sent::Packet(bytes), &on, lasts),
            OnAir::MakeRadio { on, lasts } => hardware.subghz().send_made(&on, lasts),
            OnAir::SendFile { file, radio, lasts } => hardware.subghz().send_file(file, radio, lasts),
            OnAir::PressFile { file, key, step, radio, lasts } => {
                hardware.subghz().press_file(file, key, step, radio, lasts)
            }
            OnAir::Buttons { file } => put_found(to, hardware.subghz().buttons(file)),
            OnAir::Listen { on } => hardware.subghz().listen(&on),
            OnAir::ListenRaw { on, silence } => hardware.subghz().listen_raw(&on, silence),
            OnAir::ListenForPackets { on } => hardware.subghz().listen_for_packets(&on),
            OnAir::Strength { on } => put_found(to, hardware.subghz().strength(&on)),
            OnAir::MaySend { frequency } => put_found(to, hardware.subghz().may_send(frequency)),
            OnAir::Region => put_found(to, Ok(hardware.subghz().region())),
            OnAir::Frequency { at } => put_found(to, Ok(hardware.subghz().frequency(at.into()))),
            OnAir::Preset { at } => {
                let found = hardware.subghz().preset(at.into());
                put_found(to, Ok(found.map(|(name, _)| name)))?;
                found.into_iter().for_each(|(_, preset)| to.put(preset));
                Ok(())
            }
            OnAir::Has(radio) => put_found(to, Ok(hardware.subghz().has(radio))),
            OnAir::Mirror(pin) => hardware.subghz().mirror(pin),
        }
    }
}

const HERE: Tuning = Tuning::new(433_920_000, Preset::Am650);
const CARRIER: Carrier = Carrier { frequency: 38_000, duty: 330_000 };

/// Does one thing after the other with OK, as fast as the person presses, and writes down what came of each.
struct Tries {
    turn: usize,
    /// How long the next pulse is.
    length: u32,
}

/// So many things that it does.
const TURNS: usize = 20;

impl Tries {
    fn note(what: impl std::fmt::Debug, with: &mut With<'_>) {
        with.files.add("log.txt", format!("{what:?}\n").as_bytes()).expect("there is room");
    }

    fn next(turn: usize, hardware: &mut dyn Hardware) -> Result<(), Refusal> {
        // More than one piece has.
        let lengths: Vec<u32> = (0..Raw::MOST as u32).map(|at| 300 + at * 7).collect();
        let pulses: Vec<Pulse> = lengths.iter().map(|length| Pulse::new((length % 2 == 0).into(), *length)).collect();
        let code = Code::new(Protocol::Princeton, 24, 0x0012_3456).expect("a code");
        let maker = Extra::Maker(Maker { name: subghz::Name::new("Someone"), seed: Some(7) });
        let rolling = Code::new(Protocol::KeeLoq, 64, u64::MAX - 5).expect("a code").with(maker);
        let packets = Tuning { radio: Radio::Outside, ..Tuning::new(868_350_000, Preset::GFSK_9K99) };
        let file = "/ext/subghz/Gate.sub";
        match turn {
            0 => {
                let message = infrared::Message::new(infrared::Protocol::Rc6, 4, 12).expect("a button");
                hardware.infrared().send(Signal::Known(message), Lasts::WhileHeld)
            }
            1 => {
                let raw = Raw::new(CARRIER, &lengths).expect("they are not too many");
                hardware.infrared().send(Signal::Raw(raw), Lasts::Times(3))
            }
            2 => hardware.infrared().send_made(CARRIER, Lasts::UntilStopped),
            3 => hardware.infrared().listen(),
            4 => hardware.infrared().listen_raw(150_000),
            5 => hardware.subghz().send(Sent::Code(&code), &HERE, Lasts::Once),
            6 => hardware.subghz().send(Sent::Code(&rolling), &HERE, Lasts::Once),
            7 => hardware.subghz().send(Sent::Pulses(&pulses), &HERE, Lasts::Once),
            8 => hardware.subghz().send(Sent::Packet(b"hello"), &packets, Lasts::Once),
            9 => hardware.subghz().send_made(&HERE, Lasts::UntilStopped),
            10 => hardware.subghz().send_file(file, Radio::Inside, Lasts::Once),
            11 => hardware.subghz().press_file(file, subghz::Key::Ok, Step::AroundZero, Radio::Chosen, Lasts::Once),
            12 => hardware.subghz().press_file(file, subghz::Key::Up, Step::By(-3), Radio::Chosen, Lasts::Once),
            13 => {
                hardware.stop(Part::SubGhz);
                hardware.keep_sending(Part::SubGhz)
            }
            14 => hardware.subghz().listen(&HERE),
            15 => hardware.subghz().listen_raw(&HERE, 10_000),
            16 => hardware.subghz().listen_for_packets(&packets),
            17 => hardware.subghz().listen_for_packets(&HERE),
            18 => hardware.subghz().mirror(Some(Pin::C3)),
            _ => hardware.subghz().send(Sent::Pulses(&[pulses[0]; 1025]), &HERE, Lasts::Once),
        }
    }

    fn look(hardware: &mut dyn Hardware) -> impl std::fmt::Debug + use<> {
        let radio = hardware.subghz();
        let strength = [radio.strength(&HERE), radio.strength(&Tuning::new(1, Preset::Am270))];
        let may = [433_920_000, 100, 390_000_000].map(|frequency| radio.may_send(frequency));
        let lists = ((0..40).map(|at| radio.frequency(at)).collect::<Vec<_>>(), [0, 3, 99].map(|at| radio.preset(at)));
        let has = [Radio::Chosen, Radio::Inside, Radio::Outside].map(|which| radio.has(which));
        (strength, may, lists, has, radio.region(), radio.buttons("/ext/subghz/Gate.sub"))
    }
}

impl App for Tries {
    const ABOUT: About = About {
        id: "tries",
        name: Both { english: "Tries", portuguese: "Tenta" },
        purpose: Both { english: "Tries it all", portuguese: "Tenta tudo" },
        group: Group::Tools,
        folder: "tries",
        old_folder: None,
        origin: Origin::Behavior { source: "", authors: "" },
    };
    const RIGHTS: Rights = Rights::NONE.with(Right::Radio).with(Right::Pins);
    const SCENES: &'static [Scene] = &[];

    fn open(_: Option<&str>, _: &mut With<'_>) -> Self {
        Self { turn: 0, length: 300 }
    }

    fn show(&self, _: Language, show: &mut dyn FnMut(&View<'_>)) {
        let picture = Picture::Icon(Icon::Radio);
        let content = Content::Message(Message { picture, heading: "Radio", body: "", progress: None });
        show(&View { action: Some(Action::press("Next").sends()), ..View::new(Name("Gate"), content) });
    }

    fn touch(&mut self, _: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if is_ok {
            let done = Self::next(self.turn, with.hardware);
            Self::note((self.turn, done), with);
            self.turn += 1;
        }
        Change::Progress
    }

    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        let found = Self::look(with.hardware);
        Self::note(found, with);
        Some(Change::Progress)
    }

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) -> Change {
        Self::note(news, with);
        // It asks for something while it hears of it.
        Self::note(with.hardware.subghz().may_send(433_920_000), with);
        Change::Progress
    }

    fn pulses(&mut self, _: Part, into: &mut [Pulse], _: &mut With<'_>) -> usize {
        for place in &mut *into {
            self.length += 1;
            *place = Pulse::new(self.length.is_multiple_of(2).into(), self.length);
        }
        into.len()
    }
}

#[test]
fn what_an_app_does_with_a_radio_crosses_as_it_is() {
    fn play<A: App>(is_there: bool) -> Stage<A> {
        let mut stage = Stage::<A>::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
        stage.change_bench(|bench| {
            bench.has_radio = is_there;
            bench.buttons = subghz_buttons();
        });
        let code = Code::new(Protocol::CameAtomo, 62, 99).expect("a code").with(Extra::None);
        let lengths: Vec<u32> = (0..Raw::MOST as u32).map(|at| at * 149).collect();
        let pulses = [Pulse::high(Pulse::LONGEST); 128];
        let message = infrared::Message::new(infrared::Protocol::Kaseikyo, 1, 2).expect("a button");
        for _ in 0..TURNS {
            stage.press(Key::Ok);
            stage.wait(200);
            for news in [
                News::Infrared(Signal::Known(message)),
                News::Infrared(Signal::Raw(Raw::new(CARRIER, &lengths).expect("they are not too many"))),
                News::Pulses(Part::Infrared, &pulses),
                News::Silence(Part::Infrared),
                News::Pulses(Part::SubGhz, &pulses[..3]),
                News::Silence(Part::SubGhz),
                News::Code(&code, Strength(-512)),
                News::Packet(b"hello", Strength(-900), Quality(12)),
                News::Broken(Part::SubGhz, 0),
                News::Progress(Part::SubGhz, 40),
            ] {
                stage.news(news);
            }
            stage.press(Key::Back);
        }
        stage.news(News::Ended(Part::SubGhz, Ending::Refused(Refusal::Missing(Missing::Radio))));
        stage.news(News::Lost(Part::SubGhz, Refusal::Overloaded));
        stage
    }
    let mut all = String::new();
    for is_there in [true, false] {
        let (here, crossed) = (play::<Tries>(is_there), play::<Crossed<Tries>>(is_there));
        assert_eq!(here.done(), crossed.done());
        assert_eq!(here.made(), crossed.made());
        let said = here.slot().text("log.txt").expect("it wrote something down");
        assert!(!here.made().is_empty());
        assert_eq!(Some(said), crossed.slot().text("log.txt"));
        all.push_str(said);
    }
    // Each of them was heard, and each thing was done once at least but for the two that nobody can do.
    for news in ["Known(", "Raw(", "Pulses(Infrared", "Silence(Infrared", "Pulses(SubGhz", "Code(", "Packet(", "Lost("]
    {
        assert!(all.contains(news), "{news}");
    }
    let is_done = |turn: &usize| all.contains(&format!("({turn}, Ok(()))"));
    assert_eq!((0..TURNS).filter(|turn| !is_done(turn)).collect::<Vec<_>>(), [17, 19], "{all}");
}

const fn subghz_buttons() -> oxiflipper_kit::Buttons {
    oxiflipper_kit::Buttons::NONE.with(subghz::Key::Up).with(subghz::Key::Left)
}
