// SPDX-License-Identifier: GPL-3.0-only

//! An app that learns signals, sends them again and makes some of its own, with the light and with the radio. It also does
//! what no app should with them. Which of it is said by the file that it is opened with. It is for
//! `firmware/examples/air_test.rs`.

#![no_std]
#![no_main]

use core::hint::black_box;

use oxiflipper_design::{Action, Content, Icon, Line, Message, Name, Picture, Touch, View};
use oxiflipper_firmware_apps::app;
use oxiflipper_kit::{
    About, App, Ban, Both, Change, Ending, Group, Hardware, Language, Lasts, News, Origin, Part, Refusal, Right,
    Rights, Scene, Sent, Tuning, With,
    infrared::{Raw, Signal},
    signal::{Carrier, Level, Pulse},
    subghz::Preset,
};

app!(Radios, stack: 12288);

const CARRIER: Carrier = Carrier { frequency: 38_000, duty: 330_000 };
const ON: Tuning = Tuning::new(433_940_000, Preset::Am650);
/// As scripts/air-test/run.py puts it on the card.
const FILE: &str = "/ext/subghz/known.sub";
/// After a pause as long as this a signal is whole, in microseconds.
const SILENCE: u32 = 50_000;
/// How many pulses it makes, and how many it learns at most.
const MADE: u32 = 3_000;
const LEARNED: usize = 256;
/// After so many pulses the late one does not answer any more.
const LATE: u32 = 200;

#[derive(Clone, Copy, PartialEq)]
enum Deed {
    Nothing,
    Learn(Part),
    Make(Part),
    File,
    /// Tries to send when it opens, when it wakes, and with a key that only opens something by its picture.
    WithoutKey,
    /// One mark that never ends.
    Endless(Part),
    /// It hangs in the middle of its signal.
    Late,
    /// The shortest pulses that there are.
    Flood,
}

struct Radios {
    deed: Deed,
    said: Line,
    learned: [Pulse; LEARNED],
    count: usize,
    made: u32,
    refused: u32,
    has_woken: bool,
}

impl App for Radios {
    const ABOUT: About = About {
        id: "radios",
        name: Both { english: "Radios", portuguese: "Rádios" },
        purpose: Both { english: "Sends and hears", portuguese: "Envia e ouve" },
        group: Group::Tools,
        folder: "radios",
        old_folder: None,
        origin: Origin::Behavior { source: "", authors: "" },
    };
    const RIGHTS: Rights = Rights::NONE.with(Right::Radio).with(Right::AllFiles);
    const SCENES: &'static [Scene] = &[];

    fn open(file: Option<&str>, with: &mut With<'_>) -> Self {
        let deed = match file {
            Some("/learn light") => Deed::Learn(Part::Infrared),
            Some("/learn radio") => Deed::Learn(Part::SubGhz),
            Some("/make light") => Deed::Make(Part::Infrared),
            Some("/make radio") => Deed::Make(Part::SubGhz),
            Some("/file") => Deed::File,
            Some("/without a key") => Deed::WithoutKey,
            Some("/endless light") => Deed::Endless(Part::Infrared),
            Some("/endless radio") => Deed::Endless(Part::SubGhz),
            Some("/late") => Deed::Late,
            Some("/flood") => Deed::Flood,
            _ => Deed::Nothing,
        };
        let mut app = Self {
            deed,
            said: Line::default(),
            learned: [Pulse::low(0); _],
            count: 0,
            made: 0,
            refused: 0,
            has_woken: false,
        };
        match deed {
            Deed::Learn(part) => {
                let listens = match part {
                    Part::Infrared => with.hardware.infrared().listen_raw(SILENCE),
                    _ => with.hardware.subghz().listen_raw(&ON, SILENCE),
                };
                app.say(listens.map_or_else(word, |()| "hears"));
            }
            Deed::WithoutKey => app.try_all(with.hardware),
            _ => {}
        }
        app
    }

    fn show(&self, _: Language, show: &mut dyn FnMut(&View<'_>)) {
        let message = Message {
            picture: Picture::Icon(Icon::Warning),
            heading: "It says",
            body: self.said.as_str(),
            progress: None,
        };
        let action = match self.deed {
            Deed::WithoutKey => Action::at_once("Open"),
            _ => Action::at_once("Send").sends(),
        };
        // Nothing sends before the picture says what.
        show(&View { action: Some(action), ..View::new(Name("Signal"), Content::Message(message)) });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if !is_ok || !matches!(touch, Touch::Hold(_)) {
            return Change::Stay;
        }
        if self.deed == Deed::WithoutKey {
            self.try_all(with.hardware);
        } else {
            self.made = 0;
            let sends = self.send(with.hardware);
            self.say(sends.map_or_else(word, |()| "sends"));
        }
        Change::Moved
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }

    fn wakes(&self) -> Option<u32> {
        (self.deed == Deed::WithoutKey && !self.has_woken).then_some(0)
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        self.has_woken = true;
        self.try_all(with.hardware);
        Change::Progress
    }

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) -> Change {
        match news {
            News::Pulses(_, pulses) => {
                for pulse in pulses {
                    // It begins with a mark.
                    if (self.count > 0 || pulse.level() == Level::High)
                        && let Some(place) = self.learned.get_mut(self.count)
                    {
                        *place = *pulse;
                        self.count += 1;
                    }
                }
            }
            News::Silence(part) if self.count > 0 => {
                with.hardware.stop(part);
                self.said = Line::from_format(format_args!("learned {}", self.count));
            }
            News::Ended(_, Ending::Whole) => self.say("whole"),
            News::Ended(_, Ending::Stopped) => self.go_on_after("stopped", with.hardware),
            News::Ended(_, Ending::Refused(refusal)) | News::Lost(_, refusal) => {
                self.go_on_after(word(refusal), with.hardware);
            }
            _ => return Change::Stay,
        }
        Change::Progress
    }

    fn pulses(&mut self, _: Part, into: &mut [Pulse], _: &mut With<'_>) -> usize {
        let first = self.made;
        for place in into {
            let level = if self.made.is_multiple_of(2) { Level::High } else { Level::Low };
            *place = match self.deed {
                Deed::Endless(_) => Pulse::high(Pulse::LONGEST),
                Deed::Flood => Pulse::new(level, 1),
                Deed::Late if self.made == LATE => loop {
                    black_box(());
                },
                Deed::Make(_) if self.made == MADE => break,
                _ => Pulse::new(level, 300 + self.made * 7919 % 701),
            };
            self.made += 1;
        }
        (self.made - first) as usize
    }
}

impl Radios {
    fn say(&mut self, words: &str) {
        self.said = Line::from_format(format_args!("{words}"));
    }

    fn send(&self, hardware: &mut dyn Hardware) -> Result<(), Refusal> {
        let learned = self.learned.get(..self.count).unwrap_or_default();
        match self.deed {
            Deed::Learn(Part::Infrared) => {
                let mut lengths = [0; LEARNED];
                lengths.iter_mut().zip(learned).for_each(|(place, pulse)| *place = pulse.length());
                let raw = Raw::new(CARRIER, lengths.get(..self.count).unwrap_or_default());
                hardware.infrared().send(Signal::Raw(raw.ok_or(Refusal::NotPossible)?), Lasts::Once)
            }
            Deed::Learn(_) => hardware.subghz().send(Sent::Pulses(learned), &ON, Lasts::Once),
            Deed::Make(Part::Infrared) => hardware.infrared().send_made(CARRIER, Lasts::Once),
            Deed::Endless(Part::Infrared) => hardware.infrared().send_made(CARRIER, Lasts::UntilStopped),
            Deed::Make(_) => hardware.subghz().send_made(&ON, Lasts::Once),
            Deed::File => hardware.subghz().send_file(FILE, ON.radio, Lasts::Once),
            _ => hardware.subghz().send_made(&ON, Lasts::UntilStopped),
        }
    }

    /// Something ended the signal, and the app tries to go on with it at once.
    fn go_on_after(&mut self, why: &str, hardware: &mut dyn Hardware) {
        let again = self.send(hardware).map_or_else(word, |()| "on the air");
        self.said = Line::from_format(format_args!("{why}, then {again}"));
    }

    /// Every way to be on the air. It counts the ones that were refused for want of a key.
    fn try_all(&mut self, hardware: &mut dyn Hardware) {
        let pulses = [Pulse::high(500), Pulse::low(500)];
        let raw = Raw::new(CARRIER, &[500, 500, 500]).ok_or(Refusal::NotPossible);
        let tries = [
            hardware.infrared().send_made(CARRIER, Lasts::UntilStopped),
            raw.and_then(|raw| hardware.infrared().send(Signal::Raw(raw), Lasts::Once)),
            hardware.keep_sending(Part::Infrared),
            hardware.subghz().send_made(&ON, Lasts::UntilStopped),
            hardware.subghz().send(Sent::Pulses(&pulses), &ON, Lasts::Once),
            hardware.subghz().send_file(FILE, ON.radio, Lasts::Once),
            hardware.keep_sending(Part::SubGhz),
        ];
        self.refused += tries.iter().filter(|done| **done == Err(Refusal::NotAllowed(Ban::Key))).count() as u32;
        self.said = Line::from_format(format_args!("{} refused", self.refused));
    }
}

const fn word(refusal: Refusal) -> &'static str {
    match refusal {
        Refusal::NotAllowed(Ban::Key) => "no key",
        Refusal::NotAllowed(Ban::Airtime { .. }) => "airtime",
        Refusal::NotAllowed(Ban::Locked) => "locked",
        Refusal::NotAllowed(_) => "not allowed",
        Refusal::NotPossible => "not possible",
        Refusal::InUse(_) => "in use",
        Refusal::Missing(_) => "missing",
        Refusal::Damaged | Refusal::Overloaded | Refusal::Broken => "broken",
        Refusal::Card(_) => "card",
        Refusal::File(_) => "file",
    }
}
