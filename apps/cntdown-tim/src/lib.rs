// SPDX-License-Identifier: GPL-3.0-only

//! Counts down from a time that the person sets, and calls them when it is up, also while something covers the app.

#![no_std]
#![forbid(unsafe_code)]

mod icon;
mod last;

use oxiflipper_design::{Action, Key, Line, Signal, Touch, View};
use oxiflipper_kit::{
    About, App, Both, Card, Change, Clock, DateTime, Group, Language, Note, Origin, Pitch, Scene, Step, With,
};
use oxiflipper_timepiece::{Alarm, Elapsed, Face, hours};

struct Words {
    title: &'static str,
    is_up: &'static str,
    parts: [&'static str; 3],
    start: &'static str,
    pause: &'static str,
    go_on: &'static str,
    stop: &'static str,
    reset: &'static str,
    paused: &'static str,
    until: &'static str,
    ended_at: &'static str,
}

const WORDS: Both<Words> = Both {
    english: Words {
        title: "Countdown",
        is_up: "Time is up",
        parts: ["Hours", "Minutes", "Seconds"],
        start: "Start",
        pause: "Pause",
        go_on: "Go on",
        stop: "Stop",
        reset: "Reset",
        paused: "Paused",
        until: "Until",
        ended_at: "Ended at",
    },
    portuguese: Words {
        title: "Contagem regressiva",
        is_up: "Acabou o tempo",
        parts: ["Horas", "Minutos", "Segundos"],
        start: "Iniciar",
        pause: "Pausar",
        go_on: "Continuar",
        stop: "Parar",
        reset: "Zerar",
        paused: "Em pausa",
        until: "Até",
        ended_at: "Acabou às",
    },
};

/// What the digits have room for.
const MOST: u32 = 99 * 3600 + 59 * 60 + 59;
/// How many seconds one step of each part is.
const STEPS: [u32; 3] = [3600, 60, 1];
/// From the start of one round of the alarm to the next, as in Momentum.
const EVERY: u32 = 1000;

pub struct Countdown {
    /// What the person set, in seconds. It is there again after each countdown.
    set: u32,
    /// What the card has of it.
    saved: Option<u32>,
    /// Which of [`STEPS`] the arrows change.
    chosen: usize,
    state: State,
}

enum State {
    Setting,
    Counting {
        /// In seconds. It is more than what was set when the person gave it more on the way.
        whole: u32,
        run: Elapsed,
        until: [Line; 2],
    },
    Over {
        at: [Line; 2],
        alarm: Alarm,
    },
}

/// In milliseconds.
fn left(whole: u32, run: &Elapsed) -> u32 {
    (whole * 1000).saturating_sub(run.gone())
}

/// The first second is over one second after the start.
fn shown(left: u32) -> u32 {
    left.div_ceil(1000)
}

/// When this many seconds are over: 14:57, and then the day too when it is another one.
fn end(clock: &Clock, seconds: u32) -> [Line; 2] {
    let end = DateTime::from_seconds(clock.time.seconds().saturating_add(seconds));
    let day = if end.date() == clock.time.date() { Line::default() } else { clock.date(end) };
    [clock.to_minute(end), day]
}

impl Countdown {
    /// Seconds with one step more or less. A step that would go too far changes nothing, so 30 seconds less a minute
    /// are still 30 seconds.
    fn stepped(&self, seconds: u32, touch: Touch) -> Option<u32> {
        let step = STEPS[self.chosen];
        match touch {
            Touch::Press(Key::Up) | Touch::Repeat(Key::Up) => Some(seconds + step).filter(|more| *more <= MOST),
            Touch::Press(Key::Down) | Touch::Repeat(Key::Down) => seconds.checked_sub(step),
            _ => None,
        }
    }

    /// Whether this chose another part.
    fn choose(&mut self, touch: Touch) -> bool {
        let by = match touch {
            Touch::Press(Key::Left) | Touch::Repeat(Key::Left) => 2,
            Touch::Press(Key::Right) | Touch::Repeat(Key::Right) => 1,
            _ => return false,
        };
        self.chosen = (self.chosen + by) % 3;
        true
    }

    fn start(&mut self, with: &mut With<'_>) -> Change {
        let mut run = Elapsed::default();
        run.start(with.now);
        self.state = State::Counting { whole: self.set, run, until: end(&with.clock, self.set) };
        // It is only a help for the next time, so without a card nothing is said.
        if self.saved != Some(self.set) && last::save(with.files, self.set).is_ok() {
            self.saved = Some(self.set);
        }
        Change::Keys
    }

    /// The time that was set is there again.
    fn reset(&mut self, with: &mut With<'_>) -> Change {
        with.sound.stop();
        self.state = State::Setting;
        Change::Returned
    }
}

impl App for Countdown {
    const ABOUT: About = About {
        id: "cntdown_tim",
        name: Both { english: "Countdown", portuguese: "Contagem regressiva" },
        purpose: Both { english: "Calls you when a time is up", portuguese: "Avisa quando o tempo acaba" },
        group: Group::Tools,
        folder: "cntdown_tim",
        old_folder: None,
        origin: Origin::Behavior { source: "https://github.com/0w0mewo/fpz_cntdown_timer", authors: "0w0mewo" },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene {
            name: "another part is chosen",
            card: Card::In(&[]),
            steps: &[Step::Press(Key::Left), Step::Press(Key::Left), Step::Press(Key::Up)],
        },
        Scene { name: "no time at all", card: Card::Out, steps: &[Step::Press(Key::Left), Step::Press(Key::Down)] },
        Scene { name: "it runs", card: Card::In(&[]), steps: &[Step::Press(Key::Ok), Step::Wait(18_000)] },
        Scene {
            name: "until tomorrow",
            card: Card::In(&[(last::FILE, "Filetype: Oxiflipper Countdown\nVersion: 1\nSeconds: 86399\n")]),
            steps: &[Step::Press(Key::Ok), Step::Wait(1_000)],
        },
        Scene {
            name: "it stands still",
            card: Card::In(&[]),
            steps: &[Step::Press(Key::Ok), Step::Wait(18_000), Step::Press(Key::Ok)],
        },
        Scene { name: "it is over", card: Card::In(&[]), steps: &[Step::Press(Key::Ok), Step::Wait(61_000)] },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        let saved = last::read(with.files).filter(|set| (1..=MOST).contains(set));
        Self { set: saved.unwrap_or(60), saved, chosen: 2, state: State::Setting }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let part = words.parts[self.chosen];
        let face = Face { title: words.title, ..Face::default() };
        match &self.state {
            State::Setting => Face {
                digits: hours(self.set).as_str(),
                chosen: Some(self.chosen),
                under: &[part],
                action: (self.set > 0).then_some(Action::press(words.start)),
                ..face
            }
            .show(show),
            State::Counting { whole, run, until } => {
                let left = left(*whole, run);
                let percent = (u64::from(left) * 100 / (u64::from(*whole) * 1000).max(1)) as u8;
                let digits = hours(shown(left));
                let face = Face { digits: digits.as_str(), ..face };
                if run.is_running() {
                    let [time, day] = until;
                    let time = Line::from_format(format_args!("{} {}", words.until, time.as_str()));
                    Face {
                        pairs: &[[time.as_str(), day.as_str()]],
                        percent: Some(percent),
                        action: Some(Action::press(words.pause)),
                        back: Some(words.stop),
                        ..face
                    }
                    .show(show);
                } else {
                    Face {
                        chosen: Some(self.chosen),
                        under: &[part, words.paused],
                        percent: Some(percent),
                        action: (left > 0).then_some(Action::press(words.go_on)),
                        back: Some(words.reset),
                        ..face
                    }
                    .show(show);
                }
            }
            State::Over { at, .. } => {
                let [time, day] = at;
                let time = Line::from_format(format_args!("{} {}", words.ended_at, time.as_str()));
                let pairs = &[[time.as_str(), day.as_str()]];
                let action = Some(Action::press(words.stop));
                Face { title: words.is_up, digits: hours(0).as_str(), pairs, action, ..face }.show(show);
            }
        }
    }

    fn touch(&mut self, touch: Touch, _is_ok: bool, with: &mut With<'_>) -> Change {
        if let State::Over { .. } = self.state {
            // Any key says that the person is there. One that is still down is from before.
            return if matches!(touch, Touch::Press(_) | Touch::Hold(_)) { self.reset(with) } else { Change::Stay };
        }
        let is_running = matches!(&self.state, State::Counting { run, .. } if run.is_running());
        if !is_running && self.choose(touch) {
            return Change::Moved;
        }
        let seconds = match &self.state {
            State::Counting { whole, run, .. } => shown(left(*whole, run)),
            _ => self.set,
        };
        // There is nothing to start without a second.
        let is_ok = seconds > 0 && matches!(touch, Touch::Press(Key::Ok) | Touch::Hold(Key::Ok));
        let stepped = self.stepped(seconds, touch);
        match &mut self.state {
            State::Setting if is_ok => self.start(with),
            State::Setting => {
                let Some(stepped) = stepped else { return Change::Stay };
                self.set = stepped;
                Change::Moved
            }
            State::Counting { run, .. } if is_running && is_ok => {
                run.stop(with.now);
                Change::Keys
            }
            State::Counting { whole, run, until } if is_ok => {
                *until = end(&with.clock, shown(left(*whole, run)));
                run.start(with.now);
                Change::Keys
            }
            State::Counting { whole, .. } if !is_running => {
                let Some(stepped) = stepped else { return Change::Stay };
                // What is gone by stays gone, so the bar goes on from where it was.
                *whole = *whole + stepped - seconds;
                Change::Moved
            }
            _ => Change::Stay,
        }
    }

    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        match &mut self.state {
            State::Setting => None,
            State::Counting { run, .. } if run.is_running() => {
                run.stop(with.now);
                Some(Change::Keys)
            }
            State::Counting { .. } | State::Over { .. } => Some(self.reset(with)),
        }
    }

    fn wakes(&self) -> Option<u32> {
        match &self.state {
            State::Setting => None,
            State::Counting { run, .. } => run.next_second(),
            State::Over { alarm, .. } => alarm.wakes(),
        }
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        match &mut self.state {
            State::Counting { whole, run, until } if run.is_running() => {
                run.settle(with.now);
                if left(*whole, run) > 0 {
                    return Change::Stay;
                }
                self.state = State::Over { at: until.clone(), alarm: Alarm::new(with.now, EVERY) };
                Change::Opened
            }
            State::Over { alarm, .. } => {
                if !alarm.is_due(with.now) {
                    return Change::Stay;
                }
                // Four beeps as in Momentum, after the tone of the call.
                const BEEP: [Note; 2] = [Note::new(Pitch::key(108), 50), Note::rest(75)];
                let [on, off] = BEEP;
                with.sound.play(&[Note::rest(300), on, off, on, off, on, off, on]);
                Change::Says(Signal::Attention)
            }
            _ => Change::Stay,
        }
    }

    fn clock_set(&mut self, with: &mut With<'_>) -> Change {
        if let State::Counting { whole, run, until } = &mut self.state {
            run.settle(with.now);
            *until = end(&with.clock, shown(left(*whole, run)));
        }
        Change::Stay
    }
}
