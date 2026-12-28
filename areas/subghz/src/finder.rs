// SPDX-License-Identifier: GPL-3.0-only

//! Which frequency a remote uses, for who holds it close by.

use oxiflipper_design::{Action, Content, Detail, Graph, Icon, Key, Line, List, Message, Picture, Row, Text, View};
use oxiflipper_ports::codes::{Settings, Strength};
use oxiflipper_ui::{Both, Change, Choice as _, Shown, Sight, Stays, Step, words::common};

use crate::{
    For, Hertz, Loud, Options, Screen, Strongest, Subghz,
    listen::long,
    pages::next,
    record::{Samples, level},
    words,
};

pub(crate) const PRESS_CLOSE: Both = Both("Press it close by", "Aperte aqui perto");
const STRONGEST: Both = Both("Strongest signal", "Sinal mais forte");
const NEAR: Both = Both("Near", "Perto de");
const OTHERS: Both = Both("Others", "Outras");
const GO_ON: Both = Both("Go on", "Continuar");
pub(crate) const NOTHING_YET: Both = Both("Nothing yet", "Nada ainda");
const HOLD_CLOSER: Both = Both("Hold the remote closer", "Chegue o controle perto");

/// How many rows the options of the search have.
const OPTIONS: usize = 2;

/// What the search for a frequency found.
#[derive(Default, Stays)]
pub(crate) struct Finder {
    /// The strongest by now, or the one that rests.
    pub now: Option<Strongest>,
    /// The newest first.
    finds: [Option<Find>; Finder::MOST],
}

#[derive(Clone, Copy, Stays)]
pub(crate) struct Find {
    pub hertz: u32,
    /// When it was found the last time.
    pub strength: Strength,
    pub times: u8,
}

impl Finder {
    pub const MOST: usize = 4;
    /// Closer than this it is the same remote, once more.
    const SAME: u32 = 30_000;

    pub fn finds(&self) -> impl Iterator<Item = Find> + use<> {
        self.finds.into_iter().flatten()
    }

    /// What is there now is what was looked for.
    pub fn rest(&mut self) {
        let Some(Strongest { hertz, strength }) = self.now else { return };
        let same = |find: &Option<Find>| find.is_some_and(|find| find.hertz.abs_diff(hertz) < Self::SAME);
        let at = self.finds.iter().position(same);
        let times = at.and_then(|at| self.finds[at]).map_or(0, |find| find.times);
        self.finds[..=at.unwrap_or(Self::MOST - 1)].rotate_right(1);
        self.finds[0] = Some(Find { hertz, strength, times: times.saturating_add(1) });
    }
}

/// The known frequency that is close to this one, when it reads as another one.
fn near(hertz: u32) -> Option<u32> {
    let settings = Settings::<0, 0>::new();
    let known = settings.frequencies().min_by_key(|known| known.abs_diff(hertz))?;
    (known.abs_diff(hertz) < Finder::SAME && long(known) != long(hertz)).then_some(known)
}

impl Subghz {
    pub(crate) fn found_near(&mut self, strength: Strength, now: Option<Strongest>) -> Step {
        self.samples.add(strength, 0);
        self.finder.now = now;
        Change::Progress.into()
    }

    pub(crate) fn found_frequency(&mut self, found: Strongest, options: &Options) -> Step {
        self.finder.now = Some(found);
        self.finder.rest();
        match &mut self.way.top_mut().screen {
            Screen::Analyzer { is_on } => *is_on = false,
            _ => return Change::Stay.into(),
        }
        Change::Heard(options.tell_by.signal()).into()
    }

    /// The person had enough. What was the strongest until now is what they have.
    pub(crate) fn end_search(&mut self) -> Step {
        self.finder.rest();
        self.way.top_mut().screen = Screen::Analyzer { is_on: false };
        Change::Opened.into()
    }

    fn search_on(&mut self) -> Step {
        self.way.top_mut().screen = Screen::Analyzer { is_on: true };
        Change::Opened.into()
    }

    /// An arrow in the search.
    pub(crate) fn turn_finder(&mut self, is_on: bool, key: Key) -> Step {
        match key {
            Key::Down if is_on || self.finder.finds().next().is_none() => self.go(Screen::FinderOptions),
            Key::Down => self.go(Screen::Others),
            Key::Right if !is_on && self.finder.now.is_some() => self.search_on(),
            _ => Change::Stay.into(),
        }
    }

    pub(crate) fn finder_rows(&self) -> usize {
        match self.screen() {
            Screen::Others => self.finder.finds().count(),
            Screen::FinderOptions => OPTIONS,
            _ => 0,
        }
    }

    pub(crate) fn press_finder(&mut self, options: &mut Options) -> Step {
        match self.screen() {
            Screen::Analyzer { is_on: true } => Change::Stay.into(),
            Screen::Analyzer { .. } => match self.finder.now {
                Some(now) => self.take_it(now.hertz, options),
                None => self.search_on(),
            },
            Screen::Others => match self.finder.finds().nth(self.row()) {
                Some(find) => self.take_it(find.hertz, options),
                None => Change::Stay.into(),
            },
            _ => self.change_finder(Key::Right, true, options),
        }
    }

    /// The page that asked for a frequency, when one did.
    fn wanted_for(&self) -> Option<For> {
        self.way.back().find_map(|place| if let Screen::Frequency(of) = place.screen { Some(of) } else { None })
    }

    fn take_it(&mut self, hertz: u32, options: &mut Options) -> Step {
        if let Some(brand) = self.unsure_of() {
            return self.is_at(brand, hertz);
        }
        let Some(hertz) = Hertz::new(hertz) else { return Change::Stay.into() };
        if let Some(of) = self.wanted_for() {
            if of == For::Listening {
                options.hop = Loud::OFF;
            }
            return self.choose(of, hertz, options);
        }
        self.listen_there(hertz, options)
    }

    pub(crate) fn listen_there(&mut self, hertz: Hertz, options: &mut Options) -> Step {
        (options.frequency, options.hop) = (hertz, Loud::OFF);
        self.used_now(hertz);
        if self.way.pop_to(|screen| matches!(screen, Screen::Listen { .. })) {
            self.way.top_mut().screen = Screen::Listen { is_on: true };
            return Change::Returned.into();
        }
        self.go_listen(true)
    }

    pub(crate) fn change_finder(&mut self, key: Key, is_press: bool, options: &mut Options) -> Step {
        let is_more = key == Key::Right;
        match self.row() {
            0 => options.find_above = options.find_above.step(if is_more { 1 } else { -1 }),
            _ if is_press => options.tell_by = next(options.tell_by, is_more),
            _ => return Change::Stay.into(),
        }
        Change::Moved.into()
    }

    pub(crate) fn show_finder(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let change = Action::press(sight.say(common::CHANGE));
        let is_asked = self.wanted_for().is_some() || self.unsure_of().is_some();
        let use_it = if is_asked { common::USE } else { words::LISTEN };
        let use_it = self.wanted_for().unwrap_or(For::Listening).taken_by(Action::press(sight.say(use_it)));
        match self.screen() {
            Screen::Analyzer { is_on } => self.show_search(is_on, use_it, to, sight),
            Screen::Others => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let Some(find) = self.finder.finds().nth(at) else { return };
                    let times = Text::<8>::from_format(format_args!("{}x", find.times));
                    show(Row::new(long(find.hertz).as_str(), use_it).detail(Detail::Text(times.as_str().into())));
                };
                let list = List { count: self.finder_rows(), selected: self.row(), row: &row, empty: None };
                to.view("analyzer.others", &View::new(sight.say(OTHERS), Content::List(list)));
            }
            _ => {
                let above = Text::<12>::from_format(format_args!("{} dBm", sight.options.find_above.get()));
                let tell_by = sight.say(sight.options.tell_by.words());
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let (name, value) =
                        if at == 0 { (words::ABOVE, above.as_str()) } else { (words::TELL_BY, tell_by) };
                    show(Row::new(sight.say(name), change).detail(Detail::Choice(value.into())));
                };
                let list = List { count: OPTIONS, selected: self.row(), row: &row, empty: None };
                to.view("analyzer.options", &View::new(sight.say(words::OPTIONS), Content::Menu(list)));
            }
        }
    }

    fn show_search(&self, is_on: bool, use_it: Action<'_>, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let has_others = self.finder.finds().next().is_some();
        let more = Some(sight.say(if is_on || !has_others { words::OPTIONS } else { OTHERS }));
        let now = self.finder.now;
        if !is_on && now.is_none() {
            let message = Message {
                picture: Picture::Icon(Icon::Info),
                heading: sight.say(NOTHING_YET),
                body: sight.say(HOLD_CLOSER),
                progress: None,
            };
            let action = Some(Action::press(sight.say(common::TRY_AGAIN)));
            let view = View::new(sight.say(words::FREQUENCY), Content::Message(message));
            return to.view("analyzer", &View { action, more, ..view });
        }
        let title = match now {
            None => Line::of(sight.say(PRESS_CLOSE)),
            Some(now) => match near(now.hertz).filter(|_| !is_on) {
                Some(known) => Line::from_format(format_args!("{} {}", sight.say(NEAR), long(known).as_str())),
                None => Line::of(sight.say(STRONGEST)),
            },
        };
        let number = now.map_or_else(|| Text::of("---.---"), |now| long(now.hertz));
        let graph = Graph {
            number: number.as_str(),
            unit: "MHz",
            samples: self.samples.levels(),
            threshold: level(self.radio.finding.above),
            marks: None,
        };
        let view = View { more, ..View::new(title.as_str(), Content::Graph(graph)) };
        if is_on {
            return to.view("analyzer", &View { back: Some(sight.say(common::STOP)), ..view });
        }
        let right = Some(Action::press(sight.say(GO_ON)));
        to.view("analyzer", &View { action: Some(use_it), right, ..view });
    }

    /// A search begins, and what was there is only in the list of the others.
    pub(crate) fn begin_search(&mut self) {
        self.samples = Samples::default();
        self.finder.now = None;
    }
}
