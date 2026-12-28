// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

use oxiflipper_can::{Amount, Message as CanMessage, Side, Signal};
use oxiflipper_design::{
    Action, Content, Detail, Details, Fact, Icon, Line, List, Message, Name, Page, Picture, Question, Row, Scroll, View,
};
use oxiflipper_kit::{Language, name_of};

use crate::kept::{By, Entry, Kept};
use crate::reading::{Reading, Sample, State};
use crate::words::{WORDS, Words};
use crate::{CanTools, Doubt, HOME, Home, Problem, Screen, Waits};

/// More places than anyone reads, and enough for a factor of 1/256.
const PLACES: u8 = 8;

type Rows<'a> = &'a mut dyn FnMut(Row<'_>);

const fn message<'a>(icon: Icon, heading: &'a str, body: &'a str) -> Message<'a> {
    Message { picture: Picture::Icon(icon), heading, body, progress: None }
}

const fn none_yet(words: &Words) -> Message<'_> {
    Message { picture: Picture::Dolphin, heading: words.none_yet, body: words.none_yet_body, progress: None }
}

/// How many rows the list of signals has, with the one over it and the one that says what is missing.
pub fn count_signals(kept: &Kept) -> usize {
    kept.count() + 1 + usize::from(kept.left_out > 0)
}

/// `300 °C`.
struct WithUnit<'a>(&'a Signal, Amount, Language);

impl fmt::Display for WithUnit<'_> {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self(signal, amount, language) = self;
        to.write_str(language.number(amount.rounded(PLACES)).as_str())?;
        to.write_str(if signal.unit.is_empty() { "" } else { " " })?;
        to.write_str(signal.unit.as_str())
    }
}

/// `300 °C, over 205`.
fn told(signal: &Signal, amount: Amount, words: &Words) -> Line {
    let value = WithUnit(signal, amount, words.language);
    let (side, limit) = match signal.side(amount) {
        Side::Within => return Line::from_format(format_args!("{value}")),
        Side::Under => (words.under, signal.least),
        Side::Over => (words.over, signal.most),
    };
    Line::from_format(format_args!("{value}, {side} {}", words.language.number(limit).as_str()))
}

impl CanTools {
    pub fn show_screen(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match self.waits() {
            Some(Waits::ForSignals) => return show(&View::new(words.title, Content::Loading(words.loading))),
            Some(Waits::ForCard(trouble)) => {
                return show(&View::new(words.title, Content::Message(trouble.message(language))));
            }
            None => {}
        }
        let mut offer = |title: &str, message: Message<'_>, action: &str| {
            let action = Some(Action::press(action));
            show(&View { action, ..View::new(title, Content::Message(message)) });
        };
        match &self.screen {
            Screen::Home => show_home(self.home, words, show),
            Screen::Signals { .. } if self.kept.count() == 0 => offer(words.signals, none_yet(words), words.new),
            Screen::Signals { selected } => show_signals(&self.kept, *selected, words, show),
            Screen::Damaged { at } => {
                let Some(Entry { file, signal: Err(fault) }) = self.kept.get(*at) else { return };
                let action = Some(Action::press(words.delete));
                let content = Content::Message(fault.message(language));
                show(&View { action, ..View::new(Name(file.as_str()), content) });
            }
            Screen::Editor { selected } => self.draft.show(*selected, words, show),
            Screen::Dbc(scroll) => {
                let text = self.draft.as_dbc().unwrap_or_default();
                show(&View::new(words.as_dbc, Content::Page(Page::new(text.as_str(), scroll))));
            }
            Screen::Sure { doubt, selected } => self.show_question(*doubt, *selected, words, show),
            Screen::Deleted { .. } => {
                show(&View::new(words.title, Content::Message(message(Icon::Check, words.deleted, ""))));
            }
            Screen::Problem(problem) => {
                let message = match problem {
                    Problem::Card(trouble) | Problem::IsStillThere { trouble, .. } => trouble.message(language),
                    Problem::DoesNotFit => message(Icon::Warning, words.does_not_fit, words.does_not_fit_body),
                    Problem::NameInUse => message(Icon::Warning, words.name_in_use, ""),
                };
                show(&View::new(words.title, Content::Message(message)));
            }
            Screen::NoSignals => offer(words.title, none_yet(words), words.new),
            Screen::Messages { .. } if self.kept.signals().next().is_none() => {
                offer(words.message, none_yet(words), words.new);
            }
            Screen::Messages { selected } => show_messages(&self.kept, *selected, words, show),
            Screen::Values { message, selected } => show_values(&self.kept, message, *selected, words, show),
            Screen::Log { selected } => {
                if let Some(log) = self.log.open() {
                    show_log(&self.kept, log, *selected, words, show);
                }
            }
            Screen::LogCounts(scroll) => {
                if let Some(log) = self.log.open() {
                    show_counts(log, scroll, words, show);
                }
            }
            Screen::LogSignal { at, scroll } => {
                if let (Some(log), Some(signal)) = (self.log.open(), self.kept.signals().nth(*at)) {
                    show_log_signal(log, *at, signal, scroll, words, show);
                }
            }
            Screen::NoMessages => {
                offer(words.title, message(Icon::Warning, words.no_messages, words.no_messages_body), words.log);
            }
            Screen::NoLog(trouble) => offer(words.title, trouble.message(language), words.log),
        }
    }

    fn show_question(&self, doubt: Doubt, selected: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let (title, icon, yes) = match doubt {
            Doubt::Delete { .. } => (words.delete_it, Icon::Trash, words.delete),
            Doubt::Undo => (words.leave_it, Icon::Pencil, words.undo),
            Doubt::Leave => (words.leave_it, Icon::Pencil, words.leave),
        };
        let name = match doubt {
            Doubt::Delete { at } => match self.kept.get(at) {
                Some(Entry { signal: Ok(signal), .. }) => signal.name.as_str(),
                Some(Entry { file, .. }) => file.as_str(),
                None => "",
            },
            Doubt::Undo | Doubt::Leave if self.draft.name().is_empty() => words.new,
            Doubt::Undo | Doubt::Leave => self.draft.name(),
        };
        let no = if matches!(doubt, Doubt::Delete { .. }) { words.keep } else { words.go_on };
        let answers = [Action::press(no), Action::press(yes)];
        let question = Question { icon, thing: Name(name), words: "", by: "", answers: &answers, selected };
        show(&View::new(title, Content::Question(question)));
    }
}

fn show_home(selected: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
    let row = |at: usize, show: Rows<'_>| {
        show(match HOME[at] {
            Home::Message => Row::new(words.message, Action::press(words.open)).icon(Icon::Eye),
            Home::Log => Row::new(words.log, Action::press(words.open)).icon(Icon::File),
            Home::Signals => Row::new(words.signals, Action::press(words.open)).icon(Icon::All),
            Home::New => Row::new(words.new, Action::press(words.begin)).icon(Icon::Plus),
        });
    };
    let list = List { count: HOME.len(), selected, row: &row, empty: None };
    show(&View::new(words.title, Content::List(list)));
}

fn show_signals(kept: &Kept, selected: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
    let row = |at: usize, show: Rows<'_>| {
        let open = Action::press(words.open);
        let Some(at) = at.checked_sub(1) else {
            let by = if kept.by() == By::Name { words.by_name } else { words.by_id };
            return show(Row::new(words.order, Action::press(words.change)).detail(Detail::Choice(by.into())));
        };
        match kept.get(at) {
            Some(Entry { signal: Ok(signal), .. }) => {
                let id = Line::from_format(format_args!("{}", signal.id));
                show(Row::new(Name(signal.name.as_str()), open).detail(Detail::Text(Name(id.as_str()).into())));
            }
            Some(Entry { file, .. }) => {
                let row = Row::new(Name(file.as_str()), open).icon(Icon::Warning);
                show(row.detail(Detail::Text(words.damaged.into())));
            }
            None => {
                let count = Line::from_format(format_args!("{}", kept.left_out));
                show(Row::fact(words.not_shown, count.as_str()));
            }
        }
    };
    let list = List { count: count_signals(kept), selected, row: &row, empty: None };
    show(&View::new(words.signals, Content::List(list)));
}

/// Each message with the first of its signals: "0x2C1, OilTemp +1".
fn show_messages(kept: &Kept, selected: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
    let row = |at: usize, show: Rows<'_>| {
        let Some(id) = kept.ids().nth(at) else { return };
        let mut signals = kept.signals().filter(|signal| signal.id == id);
        let name = signals.next().map_or("", |signal| signal.name.as_str());
        let signals = match signals.count() {
            0 => Line::of(name),
            more => Line::from_format(format_args!("{name} +{more}")),
        };
        let id = Line::from_format(format_args!("{id}"));
        let row = Row::new(Name(id.as_str()), Action::press(words.open));
        show(row.detail(Detail::Text(Name(signals.as_str()).into())));
    };
    let list = List { count: kept.ids().count(), selected, row: &row, empty: None };
    show(&View::new(words.message, Content::List(list)));
}

fn show_values(kept: &Kept, message: &CanMessage, selected: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
    let signals = || kept.signals().filter(|signal| signal.id == message.id);
    let row = |at: usize, show: Rows<'_>| {
        let Some(at) = at.checked_sub(1) else {
            let change = Action::press(words.change);
            let bytes = Line::from_format(format_args!("{}", Hex(message.bytes())));
            return show(Row::new(words.bytes, change).detail(Detail::Text(Name(bytes.as_str()).into())));
        };
        let Some(signal) = signals().nth(at) else { return };
        let name = Name(signal.name.as_str());
        let Some(amount) = signal.read(message) else {
            return show(Row::fact(name, words.too_short).icon(Icon::Warning));
        };
        let value = told(signal, amount, words);
        let row = Row::fact(name, Name(value.as_str()));
        show(if signal.side(amount) == Side::Within { row } else { row.icon(Icon::Warning) });
    };
    let id = Line::from_format(format_args!("{}", message.id));
    let list = List { count: signals().count() + 1, selected, row: &row, empty: None };
    show(&View::new(Name(id.as_str()), Content::List(list)));
}

/// `A0 3F 38 FF`.
struct Hex<'a>(&'a [u8]);

impl fmt::Display for Hex<'_> {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (at, byte) in self.0.iter().enumerate() {
            write!(to, "{}{byte:02X}", if at == 0 { "" } else { " " })?;
        }
        Ok(())
    }
}

fn show_log(kept: &Kept, log: &Reading, selected: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
    let is_running = log.state == State::Running;
    let row = |at: usize, show: Rows<'_>| {
        let Some(at) = at.checked_sub(1) else {
            let percent = Line::from_format(format_args!("{}%", log.percent()));
            let count = Line::from_format(format_args!("{}", log.counts.messages));
            return show(match log.state {
                State::Running => Row::fact(words.reading, "").detail(Detail::News(percent.as_str().into())),
                State::Stopped => Row::of(Action::press(words.go_on)).detail(Detail::Text(percent.as_str().into())),
                State::Over | State::Closed => {
                    let row = Row::new(words.messages, Action::press(words.open));
                    row.detail(Detail::Text(count.as_str().into()))
                }
            });
        };
        let Some(signal) = kept.signals().nth(at) else { return };
        let row = Row::new(Name(signal.name.as_str()), Action::press(words.open));
        let Some(seen) = log.seen(at) else { return show(row.detail(Detail::Text(words.not_there.into()))) };
        let value = told(signal, signal.amount(seen.last.raw), words);
        let value = Name(value.as_str()).into();
        let row = row.detail(if is_running { Detail::News(value) } else { Detail::Text(value) });
        show(if seen.outside > 0 { row.icon(Icon::Warning) } else { row });
    };
    let list = List { count: kept.signals().count() + 1, selected, row: &row, empty: None };
    let back = is_running.then_some(words.stop);
    show(&View { back, ..View::new(Name(name_of(log.file.as_str(), "")), Content::List(list)) });
}

fn show_counts(log: &Reading, scroll: &Scroll, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
    let counts = &log.counts;
    let [messages, requests, fd, others] = [counts.messages, counts.requests, counts.fd, counts.others]
        .map(|count| Line::from_format(format_args!("{count}")));
    let facts = [
        Fact::new(words.messages, messages.as_str()),
        Fact::new(words.requests, requests.as_str()),
        Fact::new(words.fd, fd.as_str()),
        Fact::new(words.others, others.as_str()),
        Fact::new(words.file, log.file.as_str()),
    ];
    show(&View::new(Name(name_of(log.file.as_str(), "")), Content::Details(Details { facts: &facts, scroll })));
}

fn show_log_signal(
    log: &Reading,
    at: usize,
    signal: &Signal,
    scroll: &Scroll,
    words: &Words,
    show: &mut dyn FnMut(&View<'_>),
) {
    let mut tell = |facts: &[Fact<'_>]| {
        show(&View::new(Name(signal.name.as_str()), Content::Details(Details { facts, scroll })));
    };
    let Some(seen) = log.seen(at) else { return tell(&[Fact::new(words.messages, "0")]) };
    let value = |Sample { raw, time }| {
        let tenths = (time + 50_000) / 100_000;
        let value = WithUnit(signal, signal.amount(raw), words.language);
        let point = words.language.point();
        Line::from_format(format_args!("{value} {} {}{point}{} s", words.at, tenths / 10, tenths % 10))
    };
    let (last, least, most) = (value(seen.last), value(seen.least), value(seen.most));
    let count = |count: u32| Line::from_format(format_args!("{count}"));
    let (messages, outside) = (count(seen.count), count(seen.outside));
    let facts = [
        Fact::new(words.last, last.as_str()),
        Fact::new(words.lowest, least.as_str()),
        Fact::new(words.highest, most.as_str()),
        Fact::new(words.messages, messages.as_str()),
        Fact::new(words.outside, outside.as_str()),
    ];
    tell(if signal.has_range() { &facts } else { &facts[..4] });
}
