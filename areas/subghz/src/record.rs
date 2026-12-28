// SPDX-License-Identifier: GPL-3.0-only

//! Recording what comes, exactly as it comes.

use oxiflipper_design::{
    Action, Content, Detail, Found as Choices, Graph, Icon, Label, Line, List, Marks, Name, Row, Text, View,
};
use oxiflipper_ports::Copies;
use oxiflipper_ports::codes::Strength;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{
    Around, Both, CardTrouble, Change, Choice, Errand, Kinds, Language, Route, Shown, Sight, Stays, Step, Thing,
    words::common,
};

use crate::{
    About, DRAFT, For, HearsFrom, Key, Kind, Options, Problem, Radio, Recording, Screen, Sent, Setting, Subghz,
    listen::{long, short},
    pages::next,
    words,
};

const RECORDING_ON: Both = Both("Recording", "Gravando");
const SECONDS: Both = Both("seconds", "segundos");
const PRESS: Both = Both("Press the remote", "Aperte o controle");
const WAITING: Both = Both("Waiting for a signal", "Esperando sinal");
const FROM_OUTSIDE: Both = Both("From outside", "Pelo rádio externo");
const LOST: Both = Both("Some of it was lost", "Perdeu um pedaço");
const RECORDED: Both = Both("Recorded", "Gravado");
const SAVE_REMOTE: Both = Both("Save remote", "Só o controle");
const RECORD_AGAIN: Both = Both("Record again", "Gravar outra");
const PUT_ONE_IN: Both = Both("Put one in to record", "Coloque um para gravar");

/// How many rows the options of a recording have.
const OPTIONS: usize = 4;

/// The rows of what else can be done with what was just recorded.
#[derive(Clone, Copy)]
enum More {
    /// Or to save only the remote, when it was recognized.
    WhatIsIt,
    Again,
    Delete,
}

impl More {
    const ALL: [Self; 3] = [Self::WhatIsIt, Self::Again, Self::Delete];
}

/// How loud it was, the newest last, and how much of it is recorded.
#[derive(Stays)]
pub(crate) struct Samples {
    levels: [u8; Samples::MOST],
    count: usize,
    /// How many came in all.
    came: u32,
    pub tenths: u32,
    /// The last of them went into the recording.
    is_going_in: bool,
    pub percent: u8,
    pub is_cut: bool,
    /// Since when the screen says that something was lost.
    cut_for: u8,
    /// The remote that was recognized in it.
    pub known: Option<u8>,
    /// How much there was when an option changed that it goes on with.
    pub after: Option<u32>,
}

impl Default for Samples {
    fn default() -> Self {
        Self {
            levels: [0; Self::MOST],
            count: 0,
            came: 0,
            tenths: 0,
            is_going_in: false,
            percent: 0,
            is_cut: false,
            cut_for: 0,
            known: None,
            after: None,
        }
    }
}

impl Samples {
    /// As many as a display that lies down is wide.
    const MOST: usize = 128;
    /// In samples, of which there are ten each second.
    const SHORT: u8 = 20;

    pub fn levels(&self) -> &[u8] {
        &self.levels[..self.count]
    }

    /// Whether no remote close by was heard in what the screen shows.
    fn is_quiet(&self) -> bool {
        const CLOSE: u8 = level(Strength(-700));
        self.levels().iter().all(|level| *level < CLOSE)
    }

    pub fn told(&mut self, done: u32, total: u32) {
        let percent = u64::from(done) * 100 / u64::from(total.max(1));
        self.percent = percent.min(100) as u8;
    }

    pub fn add(&mut self, strength: Strength, tenths: u32) {
        if self.count == Self::MOST {
            self.levels.rotate_left(1);
            self.count -= 1;
        }
        self.levels[self.count] = level(strength);
        self.count += 1;
        self.came = self.came.wrapping_add(1);
        self.is_going_in = tenths > self.tenths;
        self.tenths = tenths;
        if self.is_cut {
            self.cut_for += 1;
            if self.cut_for == Self::SHORT {
                (self.is_cut, self.cut_for) = (false, 0);
            }
        }
    }
}

/// From the noise at -100 dBm to a remote beside the antenna at -40 dBm (Assumed), as 0 to 100.
pub(crate) const fn level(strength: Strength) -> u8 {
    let level = (strength.0 as i32 + 1_000) / 6;
    if level < 0 {
        0
    } else if level > 100 {
        100
    } else {
        level as u8
    }
}

/// "3.2", from tenths of a second.
fn number(tenths: u32, language: Language) -> Text<12> {
    let point = if language == Language::Portuguese { ',' } else { '.' };
    Text::from_format(format_args!("{}{point}{}", tenths / 10, tenths % 10))
}

/// "3.2 s".
pub(crate) fn seconds(tenths: u32, language: Language) -> Text<16> {
    Text::from_format(format_args!("{} s", number(tenths, language).as_str()))
}

impl Subghz {
    /// Another one. What was there and had no name is kept by whoever records.
    pub(crate) fn go_record(&mut self) -> Step {
        self.samples = Samples::default();
        if self.way.pop_to(|screen| screen == Screen::Recorded) {
            self.way.replace(Screen::Record);
            return Change::Opened.into();
        }
        self.go(Screen::Record)
    }

    /// What was set changed. A file has one frequency and one modulation, so with others the recording begins again.
    pub(crate) fn set_radio(&mut self, radio: Radio) {
        let of_file = |radio: &Radio| Setting { copies: Copies::default(), ..radio.listening.setting };
        let (old, new) = (self.recording(), radio.recording(None));
        let is_same = of_file(&self.radio) == of_file(&radio);
        self.radio = radio;
        if self.has_record() && (old.setting, old.above) != (new.setting, new.above) {
            self.samples.after = is_same.then_some(self.samples.tenths);
        }
    }

    pub(crate) fn recording(&self) -> Recording {
        self.radio.recording(self.samples.after)
    }

    /// How long the recording without a name is, in tenths of a second.
    pub(crate) fn tenths(&self) -> u32 {
        match self.opened.as_ref().map(|opened| &opened.kind) {
            Some(Kind::Recording { milliseconds, .. }) if self.samples.tenths == 0 => milliseconds / 100,
            _ => self.samples.tenths,
        }
    }

    pub(crate) fn end_record(&mut self) -> Step {
        self.way.pop_to(|screen| screen == Screen::Record);
        if self.samples.tenths == 0 {
            return self.leave();
        }
        self.opened_of = None;
        self.way.replace(Screen::Recorded);
        Change::Opened.into()
    }

    /// The recording is over by itself.
    pub(crate) fn recorded(&mut self, failure: Option<ProblemCode>) -> Step {
        if !self.has_record() {
            return Change::Stay.into();
        }
        let Some(code) = failure else { return self.end_record() };
        self.way.pop_to(|screen| screen == Screen::Record);
        let problem = Problem::radio(self.why.as_ref(), code);
        if self.samples.tenths == 0 {
            return match CardTrouble::of(code) {
                Some(trouble) => Step::Card(trouble.saying(PUT_ONE_IN)),
                None => self.fail_instead(problem),
            };
        }
        self.opened_of = None;
        self.way.replace(Screen::Recorded);
        self.card_trouble(code).unwrap_or_else(|| self.fail(problem))
    }

    pub(crate) fn record_rows(&self) -> usize {
        match self.screen() {
            Screen::Recorded => 3,
            Screen::More => More::ALL.len(),
            Screen::RecordOptions => OPTIONS,
            _ => 0,
        }
    }

    pub(crate) fn press_record(&mut self, around: &mut Around<'_, '_, Options>) -> Step {
        let row = self.row();
        let options = &mut *around.options;
        match self.screen() {
            Screen::Record => self.end_record(),
            Screen::Recorded if self.is_sending_recording() => self.press_gate(),
            Screen::Recorded => match row {
                0 => self.go_names(About::Draft),
                1 => {
                    self.way.top_mut().sent = Sent::ToItsEnd;
                    Change::Moved.into()
                }
                _ => self.go(Screen::More),
            },
            Screen::More => match (More::ALL[row.min(More::ALL.len() - 1)], self.samples.known) {
                (More::WhatIsIt, Some(known)) => {
                    self.heard = known;
                    self.go_names(About::Heard)
                }
                (More::WhatIsIt, None) => self.go(Screen::Decode { is_on: true }),
                (More::Again, _) => self.go_record(),
                (More::Delete, _) => {
                    let name = Line::of(words::RECORDING.of(around.settings().language));
                    let thing = Thing { path: Line::of(DRAFT), name, parts: Kinds::none() };
                    Step::Go(Route::Errand(Errand::Delete(thing)))
                }
            },
            _ if row == 0 => self.go(Screen::Frequency(For::Listening)),
            _ => {
                match row {
                    1 => options.modulation = self.next_modulation(options.modulation, true),
                    2 => options.above = next(options.above, true),
                    _ => options.sound = !options.sound,
                }
                Change::Moved.into()
            }
        }
    }

    pub(crate) fn change_record_option(&mut self, key: Key, options: &mut Options) -> Option<Step> {
        let is_next = key == Key::Right;
        match self.row() {
            1 => options.modulation = self.next_modulation(options.modulation, is_next),
            2 => options.above = next(options.above, is_next),
            _ => return None,
        }
        Some(Change::Moved.into())
    }

    pub(crate) fn show_record(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        match self.screen() {
            Screen::Record => self.show_graph(to, sight),
            Screen::Recorded if self.is_sending_recording() => {
                self.show_invite(Name(sight.say(words::RECORDING)), self.way.top().sent, to, sight);
            }
            Screen::Recorded => {
                // One of the last time is on the card, and only the card says how long it is.
                if self.samples.tenths == 0 && self.facts().is_none() {
                    let loading = Content::Loading(sight.say(common::OPENING));
                    return to.view("opening", &View::new(sight.say(words::RECORDING), loading));
                }
                let length = seconds(self.tenths(), sight.language());
                let what = match self.samples.known {
                    Some(known) => self.name_of(known, sight),
                    None => Line::of(sight.say(words::RECORDING)),
                };
                let frequency = self.facts().map_or(self.radio.listening.setting.frequency, |opened| opened.frequency);
                let frequency = short(frequency);
                let note = Line::from_format(format_args!("{}\n{}\u{a0}MHz", length.as_str(), frequency.as_str()));
                let actions = [
                    Action::press(sight.say(words::SAVE)),
                    Action::press(sight.say(common::SEND)).sends(),
                    Action::press(sight.say(words::MORE)),
                ];
                let (thing, selected) = (Name(what.as_str()), self.row());
                let found = Choices { icon: Icon::Sound, thing, actions: &actions, selected };
                let note = Some(note.as_str().into());
                to.view("recorded", &View { note, ..View::new(sight.say(RECORDED), Content::Found(found)) });
            }
            Screen::More => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let (name, words) = match More::ALL[at] {
                        More::WhatIsIt if self.samples.known.is_some() => (SAVE_REMOTE, words::SAVE),
                        More::WhatIsIt => return show(Row::of(Action::press(sight.say(words::WHAT_IS_IT)))),
                        More::Again => (RECORD_AGAIN, words::RECORD),
                        More::Delete => return show(Row::of(Action::press(sight.say(words::DELETE)))),
                    };
                    show(Row::new(sight.say(name), Action::press(sight.say(words))));
                };
                let list = List { count: More::ALL.len(), selected: self.row(), row: &row, empty: None };
                to.view("recorded.more", &View::new(sight.say(words::MORE), Content::Menu(list)));
            }
            _ => {
                let options = sight.options;
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let change = Action::press(sight.say(common::CHANGE));
                    let frequency = long(options.frequency.get());
                    show(match at {
                        0 => Row::new(sight.say(words::FREQUENCY), change)
                            .detail(Detail::Text(frequency.as_str().into())),
                        1 => Row::new(sight.say(words::MODULATION), change)
                            .detail(Detail::Choice(options.modulation.as_str().into())),
                        2 => Row::new(sight.say(words::ABOVE), change)
                            .detail(Detail::Choice(sight.say(options.above.words()).into())),
                        _ => Row::new(sight.say(words::SOUND), change).detail(Detail::Switch(options.sound)),
                    });
                };
                let list = List { count: OPTIONS, selected: self.row(), row: &row, empty: None };
                to.view("record.options", &View::new(sight.say(words::OPTIONS), Content::Menu(list)));
            }
        }
    }

    fn show_graph(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let samples = &self.samples;
        let threshold = sight.options.above.strength();
        let known = samples.known.map(|_| self.title_of(About::Heard, sight));
        let is_new = samples.came < u32::from(Samples::SHORT);
        let note: Label<'_> = match &known {
            _ if samples.is_cut => sight.say(LOST).into(),
            _ if is_new && self.hears_from == HearsFrom::Outside => sight.say(FROM_OUTSIDE).into(),
            Some(known) => Name(known.as_str()).into(),
            None if threshold.is_some() && !samples.is_going_in => sight.say(WAITING).into(),
            None if samples.is_quiet() => sight.say(PRESS).into(),
            None => "".into(),
        };
        let frequency = short(sight.options.frequency.get());
        let title = Line::from_format(format_args!("{} {}", sight.say(RECORDING_ON), frequency.as_str()));
        let time = number(samples.tenths, sight.language());
        let graph = Graph {
            number: time.as_str(),
            unit: sight.say(SECONDS),
            samples: samples.levels(),
            threshold: threshold.map_or(0, level),
            marks: Some(Marks { every: 10, since: samples.came as usize % 10 }),
        };
        let action = Some(Action::press(sight.say(common::STOP)));
        let more = Some(sight.say(words::OPTIONS));
        let view = View::new(title.as_str(), Content::Graph(graph));
        to.view("record", &View { note: Some(note), action, more, ..view });
    }
}
