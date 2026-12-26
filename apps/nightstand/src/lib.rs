// SPDX-License-Identifier: GPL-3.0-only

//! A clock for the bedside, large enough to be read from the pillow, with a stopwatch. The display stays lit, as bright
//! as Up and Down make it.

#![no_std]
#![forbid(unsafe_code)]

mod brightness;
mod draw;
mod icon;
mod words;

use oxiflipper_design::{Action, Content, Key, Line, Touch, View};
use oxiflipper_kit::{
    About, App, Battery, Both, Card, Change, Clock, Glow, Group, Language, Origin, Rgb, Scene, Step, With,
};
use oxiflipper_timepiece::{Elapsed, Keys};

use brightness::Brightness;
use words::WORDS;

/// How long the bar of the brightness is there after a change, in milliseconds.
const BAR: u32 = 5_000;
/// Enough to find the device by in the dark.
const EMBER: Rgb = Rgb::new(15, 0, 0);

pub struct Nightstand {
    clock: Clock,
    battery: Battery,
    brightness: Brightness,
    /// As the card has it.
    kept: Brightness,
    /// Until when the bar shows it.
    bar: Option<u32>,
    /// The small red light, with the display dark.
    has_ember: bool,
    /// When the clock has its next second.
    tick: u32,
    /// None is that it was put away.
    stopwatch: Option<Elapsed>,
}

impl Nightstand {
    fn read(&mut self, with: &With<'_>) {
        (self.clock, self.battery) = (with.clock, with.battery);
        self.tick = with.now.wrapping_add(with.clock.until_next(1));
        self.bar = self.bar.filter(|until| until.wrapping_sub(with.now) as i32 > 0);
        if let Some(stopwatch) = &mut self.stopwatch {
            stopwatch.settle(with.now);
        }
    }

    /// The light of the device is dark, also when it would say that the battery charges, but for the ember.
    fn shine(&self, with: &mut With<'_>) {
        with.device.backlight(Some(self.brightness.percent()));
        with.device.light(Some(Glow::new(if self.has_ember { EMBER } else { Rgb::BLACK })));
    }

    /// Once the display is dark, each further press of Down turns the ember on or off. Momentum lights it unasked.
    fn change_brightness(&mut self, touch: Touch, is_more: bool, with: &mut With<'_>) -> Change {
        if !self.brightness.is_dark() || is_more {
            self.has_ember = false;
        } else if let Touch::Press(_) = touch {
            self.has_ember = !self.has_ember;
        }
        self.brightness = self.brightness.step(is_more);
        self.bar = Some(with.now.wrapping_add(BAR));
        self.shine(with);
        Change::Moved
    }

    fn put_away(&mut self) -> Change {
        self.stopwatch = None;
        Change::Returned
    }
}

impl App for Nightstand {
    const ABOUT: About = About {
        id: "nightstand",
        name: Both { english: "Nightstand Clock", portuguese: "Relógio de cabeceira" },
        purpose: Both {
            english: "Shows the time through the night, and has a stopwatch",
            portuguese: "Mostra as horas durante a noite e tem um cronômetro",
        },
        group: Group::Tools,
        folder: "nightstand",
        old_folder: None,
        origin: Origin::Behavior { source: "https://github.com/nymda/FlipperNightStand", authors: "nymda" },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::Out, steps: &[] },
        Scene { name: "the stopwatch", card: Card::Out, steps: &[Step::Press(Key::Ok), Step::Wait(83_000)] },
        Scene {
            name: "the stopwatch, standing still",
            card: Card::Out,
            steps: &[Step::Press(Key::Ok), Step::Wait(83_000), Step::Press(Key::Ok)],
        },
        Scene {
            name: "a stopwatch after more than 99 minutes",
            card: Card::Out,
            steps: &[Step::Press(Key::Ok), Step::Wait(6_061_000)],
        },
        Scene { name: "a little darker", card: Card::Out, steps: &[Step::Hold(Key::Down)] },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        let brightness = Brightness::read(with.files);
        let mut new = Self {
            clock: with.clock,
            battery: with.battery,
            brightness,
            kept: brightness,
            bar: None,
            has_ember: false,
            tick: with.now,
            stopwatch: None,
        };
        new.read(with);
        new.shine(with);
        new
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let time = self.clock.to_minute(self.clock.time);
        let title = Line::from_format(format_args!("{} {}", words.title, time.as_str()));
        let (action, back) = match &self.stopwatch {
            None => (words.stopwatch, None),
            Some(stopwatch) if stopwatch.is_running() => (words.pause, Some(words.stop)),
            Some(_) => (words.go_on, Some(words.put_away)),
        };
        let keys = Keys { action: Some(Action::press(action)), back, ..Keys::default() };
        let picture = |canvas: &mut oxiflipper_design::Canvas<'_>| {
            let place = keys.draw("", None, canvas);
            let canvas = &mut canvas.part(place);
            match &self.stopwatch {
                None => draw::clock(canvas, &self.clock, self.battery, words),
                Some(stopwatch) => {
                    draw::stopwatch(canvas, &self.clock, self.battery, stopwatch.gone() / 1000, words);
                }
            }
            if self.bar.is_some() {
                draw::bar(canvas, self.brightness.percent());
            }
        };
        show(&View::new(title.as_str(), Content::Drawing(&picture)));
    }

    fn touch(&mut self, touch: Touch, _is_ok: bool, with: &mut With<'_>) -> Change {
        self.read(with);
        if let Touch::Press(key @ (Key::Up | Key::Down)) | Touch::Repeat(key @ (Key::Up | Key::Down)) = touch {
            return self.change_brightness(touch, key == Key::Up, with);
        }
        let is_ok = matches!(touch, Touch::Press(Key::Ok) | Touch::Hold(Key::Ok));
        match &mut self.stopwatch {
            None if is_ok => {
                let mut stopwatch = Elapsed::default();
                stopwatch.start(with.now);
                self.stopwatch = Some(stopwatch);
                Change::Opened
            }
            Some(stopwatch) if is_ok => {
                if stopwatch.is_running() {
                    stopwatch.stop(with.now);
                } else {
                    stopwatch.start(with.now);
                }
                Change::Keys
            }
            // As in Momentum, whether it runs or not.
            Some(_) if touch == Touch::Press(Key::Left) => self.put_away(),
            _ => Change::Stay,
        }
    }

    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        self.read(with);
        match &mut self.stopwatch {
            None => None,
            Some(stopwatch) if stopwatch.is_running() => {
                stopwatch.stop(with.now);
                Some(Change::Keys)
            }
            Some(_) => Some(self.put_away()),
        }
    }

    fn wakes(&self) -> Option<u32> {
        let second = self.stopwatch.as_ref().and_then(Elapsed::next_second);
        Some(second.filter(|second| second.wrapping_sub(self.tick) as i32 <= 0).unwrap_or(self.tick))
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        self.read(with);
        Change::Stay
    }

    fn clock_set(&mut self, with: &mut With<'_>) -> Change {
        self.read(with);
        Change::Stay
    }

    /// Without a card it is as at first the next time, and that is no reason to keep the person here.
    fn leave(&mut self, with: &mut With<'_>) {
        if self.brightness != self.kept && self.brightness.save(with.files).is_ok() {
            self.kept = self.brightness;
        }
    }

    fn keeps_light(&self) -> bool {
        true
    }
}
