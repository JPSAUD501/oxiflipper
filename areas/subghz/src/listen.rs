// SPDX-License-Identifier: GPL-3.0-only

//! What is heard, as a list of remotes, and what can be done with one of them.

use oxiflipper_design::{
    Action, Battery, Content, Detail, Found as Choices, Gauge, Icon, Key, Line, List, Mark, Message, Name, Picture,
    Progress, Question, Row, Signal, Status, Text, Touch, Turn, View,
};
use oxiflipper_storage::Stamp;
use oxiflipper_ui::{Around, Both, Change, Shown, Sight, Step, Wish, settings::Settings, words::common};

use crate::{
    About, Chosen, Gist, Goes, Gps, Heard, HearsFrom, Hertz, Listening, Log, Modulation, Of, Options, Place, Radio,
    Samples, Screen, Subghz, What, heard,
    make::NEW,
    part::{Cut, Group, has},
    record::seconds,
    say, words,
};

const UNSAVED: Both = Both("Unsaved", "Não salvos");
/// A recording without a name.
const DRAFT: Both = Both("Draft", "Rascunho");
const FULL: Both = Both("List is full", "Lista cheia");
const HOPPING: Both = Both("Scanning", "Ouvindo várias");
const PRESS: Both = Both("Press the remote", "Aperte o controle");
const CLOSE: Both = Both("Close to here", "Aqui perto");
const UNKNOWN_TOO: Both = Both("Close to here. Unknown ones too", "Aqui perto. Desconhecidos também");
const QUIET: Both = Both("Try another frequency", "Tente outra frequência");
const LISTEN_MORE: Both = Both("Listen more", "Ouvir mais");
const NEW_LIST: Both = Both("New list", "Nova lista");
/// Without a card, before anything comes, and once the list is all that there is of it.
const NOT_KEPT: Both = Both("Stays only until you leave", "Fica só até você sair");
const LOST_ON_LEAVING: Both = Both("Lost on leaving", "Some ao sair");
/// What the next signal takes away.
const OLDEST_GOES: Both = Both("Full, oldest goes", "Cheia, sai o antigo");
const ONE_UNKNOWN: Both = Both("Keeps 1 unknown", "Só 1 sem tipo");
const REMOTE_HEARD: Both = Both("Remote heard", "Controle ouvido");
const SENSOR_HEARD: Both = Both("Sensor heard", "Sensor ouvido");
const PAGE_HEARD: Both = Both("Page heard", "Página ouvida");
/// When nobody knows of what.
const SIGNAL_HEARD: Both = Both("Signal heard", "Sinal ouvido");
const LOOKING: Both = Both("Looking inside", "Procurando");
const NOTHING_FOUND: Both = Both("Nothing found", "Nada encontrado");
const STILL_SENDS: Both = Both("You can still send it", "Ainda dá para enviar");

/// The rows of the first screen: what is mine, what I can get, the tools, and what waits to be saved.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Signals {
    Saved,
    Listen,
    Record,
    New,
    Find,
    Repeater,
    Radio,
    /// What was heard and not saved, now or the last time.
    Heard,
    /// The recording that has no name.
    Recording,
}

impl Signals {
    const ALL: [Self; 9] = [
        Self::Saved,
        Self::Listen,
        Self::Record,
        Self::New,
        Self::Find,
        Self::Repeater,
        Self::Radio,
        Self::Heard,
        Self::Recording,
    ];

    const fn words(self) -> (Both, Icon) {
        match self {
            Self::Saved => (words::SAVED_ONES, Icon::Folder),
            Self::Listen => (words::LISTEN, Icon::Radio),
            Self::Record => (words::RECORD, Icon::Sound),
            Self::New => (NEW, Icon::Plus),
            Self::Find => (words::FREQUENCY, Icon::Globe),
            Self::Repeater => (words::REPEATER, Icon::Turn),
            Self::Radio => (words::SETTINGS, Icon::Settings),
            Self::Heard => (UNSAVED, Icon::Radio),
            Self::Recording => (DRAFT, Icon::Sound),
        }
    }
}

/// The row that comes after what was heard while it listens. It goes on listening behind the lock.
const MEANWHILE: &[(Both, Icon)] = &[(words::LOCK, Icon::Lock)];
/// The rows in its place once nothing listens any more.
const AFTER: &[(Both, Icon)] = &[
    (LISTEN_MORE, Icon::Play),
    (words::RECORD, Icon::Sound),
    (words::OPTIONS, Icon::Settings),
    (NEW_LIST, Icon::Plus),
];

const fn after(is_on: bool) -> &'static [(Both, Icon)] {
    if is_on { MEANWHILE } else { AFTER }
}

/// Upright the name of a signal needs all of the row, and says enough by itself.
fn has_icons(sight: &Sight<'_, Options>) -> bool {
    sight.settings.turn == Turn::Landscape
}

/// What can be done with one that was heard.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Choice {
    Save,
    Send,
    Details,
}

/// In MHz, with the digits that tell it from its neighbors: 433.92, and 433.075.
pub(crate) fn short(hertz: u32) -> Text<12> {
    let (whole, thousandths) = (hertz / 1_000_000, hertz / 1_000 % 1_000);
    if thousandths.is_multiple_of(10) {
        Text::from_format(format_args!("{whole}.{:02}", thousandths / 10))
    } else {
        Text::from_format(format_args!("{whole}.{thousandths:03}"))
    }
}

/// In MHz, always to the kHz, for where one stands beside the other.
pub(crate) fn long(hertz: u32) -> Text<12> {
    Text::from_format(format_args!("{}.{:03}", hertz / 1_000_000, hertz / 1_000 % 1_000))
}

impl Subghz {
    /// How many signals nobody saved, of this time or else of the last one.
    fn unsaved(&self) -> usize {
        if self.log == Log::Unread || self.rows.count(Of::Air) == 0 {
            return self.waiting.heard.into();
        }
        self.not_saved()
    }

    fn not_saved(&self) -> usize {
        self.rows.iter(Of::Air).filter(|row| !row.is_saved()).count()
    }

    /// The person wrote into the file of the lists where listening begins. What it said before is no news, so that a choice
    /// that was made here since then stays.
    pub(crate) fn begins_with(&mut self, first: u32, options: &mut Options) -> Step {
        let Some(first) = Hertz::new(first / 1_000 * 1_000).filter(|first| *first != options.begin_with) else {
            return Change::Stay.into();
        };
        (options.begin_with_last, options.begin_with) = (false, first);
        // Whoever comes from a frequency that was found or chosen listens there.
        let is_beginning = self.way.back().all(|place| matches!(place.screen, Screen::Listen { .. } | Screen::Signals));
        if self.log == Log::Unread && self.screen() == (Screen::Listen { is_on: true }) && is_beginning {
            options.frequency = first;
            self.set_radio(Radio::of(options));
        }
        Change::Moved.into()
    }

    /// Begins another list, and listens. One that no card has is only left, because a card that is there by now may have
    /// a list that the person did not see here.
    fn begin_list(&mut self) -> Step {
        self.log = if self.log == Log::NotKept { Log::Unread } else { Log::Over };
        *self.way.top_mut() = Place::new(Screen::Listen { is_on: true });
        Change::Opened.into()
    }

    pub(crate) fn signals(&self) -> impl Iterator<Item = Signals> + use<> {
        let (has_heard, has_recording) = (self.unsaved() > 0, self.waiting.has_recording);
        Signals::ALL.into_iter().filter(move |row| match row {
            Signals::Heard => has_heard,
            Signals::Recording => has_recording,
            _ => true,
        })
    }

    pub(crate) fn hear(&mut self, heard: &Heard, of: Of) -> Step {
        let before = self.rows.count(of);
        let is_new = self.rows.hear(heard, of);
        self.is_quiet = false;
        if !is_new {
            return Change::Progress.into();
        }
        for place in self.way.back_mut() {
            let is_list = match place.screen {
                Screen::Listen { .. } => of == Of::Air,
                Screen::Decode { .. } => of == Of::Recording,
                _ => false,
            };
            // Whoever is on the last one sees the newest. On any other the selection stays where it is, also on what comes
            // after them.
            let row = usize::from(place.row);
            if is_list && (row + 1 == before || before == 0) {
                place.row = before as u8;
            } else if is_list && row >= before {
                place.row += 1;
            }
        }
        Change::Heard(Signal::Done).into()
    }

    /// Something else is in its place now.
    pub(crate) fn forget(&mut self, at: u8) {
        let row = self.rows.place(Of::Air, at);
        self.rows.forget(at);
        for place in self.way.back_mut() {
            if let (Screen::Listen { .. }, Some(row)) = (place.screen, row)
                && usize::from(place.row) > row
            {
                place.row -= 1;
            }
        }
        if self.opened_of == Some((About::Heard, at)) {
            self.opened_of = None;
        }
    }

    fn of_list(&self) -> Of {
        match self.screen() {
            Screen::Decode { .. } => Of::Recording,
            Screen::Repeated => Of::Repeated,
            _ => Of::Air,
        }
    }

    /// What a look inside is about.
    pub(crate) fn decoded(&self) -> What {
        let is_draft = self.way.back().any(|place| matches!(place.screen, Screen::Recorded | Screen::More));
        if is_draft { What::Draft } else { What::File(self.path.clone()) }
    }

    pub(crate) fn choices(&self) -> impl Iterator<Item = Choice> + Clone + use<> {
        let row = self.rows.with(self.heard);
        let (can_save, can_send) = row.map_or((false, false), |row| (row.can_be_saved(), row.can_be_sent()));
        let all = [(Choice::Save, can_save), (Choice::Send, can_send), (Choice::Details, true)];
        all.into_iter().filter_map(|(choice, is_there)| is_there.then_some(choice))
    }

    /// How many rows the screen has to go through.
    pub(crate) fn heard_rows(&self) -> usize {
        match self.screen() {
            Screen::Signals => self.signals().count(),
            Screen::Repeated => self.rows.count(Of::Repeated),
            Screen::Decode { .. } => self.rows.count(Of::Recording),
            Screen::Found => self.choices().count(),
            Screen::Listen { .. } if self.log.is_to_come() => 0,
            Screen::NewList => 2,
            Screen::Listen { is_on } => {
                let count = self.rows.count(Of::Air);
                if count == 0 { 0 } else { count + after(is_on).len() }
            }
            _ => 0,
        }
    }

    pub(crate) fn press_heard<C: Cut>(&mut self, touch: Touch, around: &mut Around<'_, '_, Options>) -> Step {
        let row = self.row();
        match self.screen() {
            Screen::Signals if const { !has::<C>(Group::Start) } => Change::Stay.into(),
            Screen::Found | Screen::Removed if const { !has::<C>(Group::Found) } => Change::Stay.into(),
            Screen::Signals => match self.signals().nth(row) {
                None => Change::Stay.into(),
                Some(Signals::Listen) => {
                    if let Some(first) = around.options.first() {
                        around.options.frequency = first;
                    }
                    self.go_listen(true)
                }
                Some(Signals::Record) => self.go_record(),
                Some(Signals::Find) => self.go(Screen::Analyzer { is_on: true }),
                Some(Signals::New) => self.go_to(Self::makers(around.options)),
                Some(Signals::Saved) => {
                    self.list_again();
                    self.go(Screen::Folder)
                }
                Some(Signals::Radio) => self.go(Screen::Radio),
                Some(Signals::Repeater) => self.go(Screen::Repeater { is_on: false }),
                Some(Signals::Heard) => self.go_listen(false),
                Some(Signals::Recording) => {
                    (self.samples, self.opened_of) = (Samples::default(), None);
                    self.go(Screen::Recorded)
                }
            },
            Screen::Removed => {
                self.rows.remove(self.heard, false);
                self.leave()
            }
            Screen::NewList if const { !has::<C>(Group::NewList) } => Change::Stay.into(),
            Screen::NewList if row == 0 => self.leave(),
            Screen::NewList => {
                self.way.pop();
                self.begin_list()
            }
            Screen::Listen { .. } if self.log.is_to_come() => Change::Stay.into(),
            Screen::Found => match self.choices().nth(row) {
                Some(Choice::Save) => self.go_names(About::Heard),
                Some(Choice::Send) => {
                    self.way.top_mut().sent = crate::Sent::Now(oxiflipper_ports::codes::Key::Ok);
                    Change::Moved.into()
                }
                Some(Choice::Details) => self.go(Screen::Details(About::Heard)),
                None => Change::Stay.into(),
            },
            screen => {
                let of = self.of_list();
                let count = self.rows.count(of);
                if let Some(heard) = self.rows.get(of, row).copied() {
                    self.heard = heard.at;
                    if touch == Touch::Hold(Key::Ok) && heard.can_be_sent() {
                        self.way.top_mut().sent = crate::Sent::Now(oxiflipper_ports::codes::Key::Ok);
                        return Change::Moved.into();
                    }
                    return self.go(Screen::Found);
                }
                match row.checked_sub(count) {
                    _ if screen == Screen::Repeated => self.repeat_again(),
                    Some(0) if screen == (Screen::Listen { is_on: true }) => {
                        // What comes meanwhile is on the screen when the person is back.
                        self.way.top_mut().row = count.saturating_sub(1) as u8;
                        around.asks(Wish::Lock);
                        Change::Moved.into()
                    }
                    // A look into a recording that found nothing.
                    _ if screen == (Screen::Decode { is_on: false }) => self.leave(),
                    Some(0) => {
                        self.rows.fill(false);
                        *self.way.top_mut() =
                            Place::new(Screen::Listen { is_on: true }).on_row(count.saturating_sub(1));
                        Change::Opened.into()
                    }
                    Some(1) => self.go_record(),
                    Some(2) => self.go(Screen::Options),
                    Some(3) if self.not_saved() > 0 => self.go(Screen::NewList),
                    Some(3) => self.begin_list(),
                    _ => Change::Stay.into(),
                }
            }
        }
    }

    pub(crate) fn show_heard<C: Cut>(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        match self.screen() {
            Screen::Signals if const { has::<C>(Group::Start) } => {
                let open = Action::press(sight.say(common::OPEN));
                let unsaved = Text::<8>::from_format(format_args!("{}", self.unsaved()));
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let Some(signals) = self.signals().nth(at) else { return };
                    let (name, icon) = signals.words();
                    let row = Row::new(sight.say(name), open).icon(icon);
                    let is_heard = signals == Signals::Heard;
                    show(if is_heard { row.detail(Detail::Text(unsaved.as_str().into())) } else { row });
                };
                let list = List { count: self.heard_rows(), selected: self.row(), row: &row, empty: None };
                to.view("", &View::new(sight.say(words::SIGNALS), Content::List(list)));
            }
            Screen::Listen { is_on } if const { has::<C>(Group::List) } => self.show_listen(is_on, to, sight),
            Screen::NewList if const { has::<C>(Group::NewList) } => self.show_new_list(to, sight),
            Screen::Decode { is_on } if const { has::<C>(Group::Inside) } => self.show_decode(is_on, to, sight),
            Screen::Found if const { has::<C>(Group::Found) } => self.show_found(to, sight),
            Screen::Removed if const { has::<C>(Group::Found) } => self.show_removed(to, sight),
            // Another part has it.
            _ => {}
        }
    }

    fn show_row(&self, row: &heard::Row, sight: &Sight<'_, Options>, show: &mut dyn FnMut(Row<'_>)) {
        let name = self.rows.name(row, sight.settings);
        let open = Row::new(Name(name.as_str()), Action::press(sight.say(common::OPEN)));
        let open = if has_icons(sight) { open.icon(row.icon()) } else { open };
        let detail = if row.is_saved() { Detail::Chosen(true) } else { Detail::Strength(row.strength()) };
        let row =
            if row.can_be_sent() { open.held(Action::hold(sight.say(common::SEND)).harmless().sends()) } else { open };
        show(row.detail(detail));
    }

    fn show_listen(&self, is_on: bool, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        if self.log.is_to_come() {
            let loading = Content::Loading(sight.say(common::OPENING));
            return to.view("listen", &View::new(sight.say(words::HEARD), loading));
        }
        let Listening { setting, hop, .. } = &self.radio.listening;
        let frequency = short(setting.frequency);
        let hops = hop.is_some();
        let heard = self.rows.count(Of::Air);
        let modulation = setting.modulation.as_str();
        // While the list is empty there is room for it below.
        let names_modulation = heard > 0 && setting.modulation != Chosen::Ours(Modulation::Am650);
        let title = match (is_on, self.goes_next) {
            (true, Some(goes)) => Line::of(sight.say(match goes {
                Goes::Oldest => OLDEST_GOES,
                Goes::Unknown => ONE_UNKNOWN,
            })),
            (false, _) if self.log == Log::NotKept && self.not_saved() > 0 => Line::of(sight.say(LOST_ON_LEAVING)),
            (false, _) if self.rows.is_full() => Line::of(sight.say(FULL)),
            (true, _) if hops && names_modulation => {
                Line::from_format(format_args!("{modulation}, {}", sight.say(Both("several", "várias"))))
            }
            (true, _) if hops => Line::of(sight.say(HOPPING)),
            // What was heard another time may have come from anywhere.
            (false, _) if hops || self.has_older => Line::of(sight.say(words::HEARD)),
            (true, _) if names_modulation => Line::from_format(format_args!("{modulation} {}", frequency.as_str())),
            (true, _) => {
                Line::from_format(format_args!("{} {}", sight.say(Both("Listening", "Ouvindo")), frequency.as_str()))
            }
            (false, _) => {
                Line::from_format(format_args!("{} {}", sight.say(Both("Heard at", "Ouvido em")), frequency.as_str()))
            }
        };
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.rows.get(Of::Air, at) {
            Some(row) => self.show_row(row, sight, show),
            None => {
                if let Some((words, icon)) = at.checked_sub(heard).and_then(|at| after(is_on).get(at)) {
                    let row = Row::of(Action::press(sight.say(*words)));
                    show(if has_icons(sight) { row.icon(*icon) } else { row });
                }
            }
        };
        let body = self.show_what_is_not_usual(sight);
        let empty = Message {
            picture: Picture::Receiving(Icon::Radio),
            heading: sight.say(PRESS),
            body: body.as_str(),
            progress: None,
        };
        let back = is_on.then(|| sight.say(common::STOP));
        // Where each one was heard is kept with it.
        let has_place = self.radio.gps != Gps::Off && self.here().is_some();
        let count = match heard {
            0 => Text::<8>::default(),
            1 => Text::of("1"),
            _ => Text::from_format(format_args!("{}/{heard}", (self.row() + 1).min(heard))),
        };
        // Upright the line takes the room of the picture when there is this much to say, and nothing is heard then.
        let has_room = has_place || heard > 0 || !self.is_quiet || sight.settings.turn == Turn::Landscape;
        let status = (is_on && has_room).then_some(Status {
            time: count.as_str(),
            battery: Battery { gauge: Gauge::Hidden, ..Battery::default() },
            marks: if has_place { &[Mark::Gps] } else { &[] },
            strength: Some(self.bars),
            ..Status::default()
        });
        if heard == 0 && is_on {
            let more = Some(sight.say(if self.is_quiet { words::FIND } else { words::OPTIONS }));
            let right = Some(Action::press(sight.say(words::RECORD)));
            let view = View::new(title.as_str(), Content::Message(empty));
            return to.view("listen", &View { back, more, right, status, ..view });
        }
        let list = List { count: self.heard_rows(), selected: self.row(), row: &row, empty: Some(empty) };
        to.view("listen", &View { back, status, ..View::new(title.as_str(), Content::List(list)) });
    }

    fn show_new_list(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let answers = [
            Action::press(sight.say(Both("Keep", "Manter"))),
            Action::press(sight.say(Both("Start over", "Recomeçar"))).commits(),
        ];
        let count = self.not_saved();
        let not_saved = if count == 1 { Both("not saved", "não salvo") } else { Both("not saved", "não salvos") };
        let thing = Line::from_format(format_args!("{count} {}", sight.say(not_saved)));
        let question = Question {
            icon: Icon::Radio,
            thing: Name(thing.as_str()),
            words: "",
            by: "",
            answers: &answers,
            selected: self.row(),
        };
        let title = sight.say(Both("New list?", "Nova lista?"));
        to.view("new-list", &View::new(title, Content::Question(question)));
    }

    fn show_what_is_not_usual(&self, sight: &Sight<'_, Options>) -> Line {
        let modulation = &sight.options.modulation;
        let name = modulation.as_str();
        let outside = sight.say(Both("outside", "externo"));
        if self.hears_from == HearsFrom::InsideAgain {
            return Line::of(sight.say(words::NO_MODULE));
        }
        if self.is_quiet {
            return Line::of(sight.say(QUIET));
        }
        if self.log == Log::NotKept {
            return Line::of(sight.say(NOT_KEPT));
        }
        match (*modulation == Chosen::Ours(Modulation::Am650), self.hears_from == HearsFrom::Outside) {
            (true, true) => Line::of(sight.say(words::OUTSIDE_RADIO)),
            (false, true) => Line::from_format(format_args!("{name}, {outside}")),
            (false, false) => Line::of(name),
            (true, false) if sight.options.unknown => Line::of(sight.say(UNKNOWN_TOO)),
            (true, false) => Line::of(sight.say(CLOSE)),
        }
    }

    fn show_decode(&self, is_on: bool, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let name = self.title_of(if self.decoded() == What::Draft { About::Draft } else { About::File }, sight);
        let (count, percent) = (self.rows.count(Of::Recording), self.samples.percent);
        let back = is_on.then(|| sight.say(common::STOP));
        if count == 0 {
            let message = Message {
                picture: Picture::Icon(if is_on { Icon::Sound } else { Icon::Info }),
                heading: sight.say(if is_on { LOOKING } else { NOTHING_FOUND }),
                body: if is_on { "" } else { sight.say(STILL_SENDS) },
                progress: is_on.then_some(Progress::Known(percent)),
            };
            let action = (!is_on).then(|| Action::press(sight.say(words::GOT_IT)));
            let view = View::new(Name(name.as_str()), Content::Message(message));
            return to.view("decode", &View { back, action, ..view });
        }
        let signals = sight.say(if count == 1 { Both("signal", "sinal") } else { Both("signals", "sinais") });
        let title = if is_on {
            Line::from_format(format_args!("{count} {signals}, {percent}%"))
        } else {
            Line::from_format(format_args!("{count} {signals}"))
        };
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            if let Some(row) = self.rows.get(Of::Recording, at) {
                self.show_row(row, sight, show);
            }
        };
        let list = List { count, selected: self.row(), row: &row, empty: None };
        to.view("decode", &View { back, ..View::new(title.as_str(), Content::List(list)) });
    }

    fn gist(&self) -> Option<&Gist> {
        self.rows.with(self.heard).map(|row| &row.gist)
    }

    /// Down, and what else, on what was heard. None where they go through what can be done with it.
    pub(crate) fn turn_found(&mut self, key: Key, settings: &Settings) -> Option<Step> {
        say::measured(self.gist()?, settings)?;
        Some(match key {
            Key::Down if self.choices().count() > 1 => self.go(Screen::Details(About::Heard)),
            _ => Change::Stay.into(),
        })
    }

    /// "Heard at 14:32", or on which day when that was not today.
    fn when_heard(&self, sight: &Sight<'_, Options>) -> Option<Line> {
        let Stamp { year, month, day, hour, minute, .. } = self.facts()?.when;
        let today = sight.condition().and_then(|condition| condition.date.as_ref());
        let is_today = today.is_none_or(|today| (today.month, today.day) == (month, day));
        Some(if is_today {
            Line::from_format(format_args!("{} {hour:02}:{minute:02}", sight.say(Both("Heard at", "Ouvido às"))))
        } else {
            Line::from_format(format_args!("{} {year}-{month:02}-{day:02}", sight.say(Both("Heard on", "Ouvido em"))))
        })
    }

    /// "Princeton 3F01", "433.92 MHz" and "3 times", as far as it is known by now.
    fn show_found(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let kind = sight.say(match self.gist() {
            Some(Gist::Remote { .. }) => REMOTE_HEARD,
            Some(Gist::Weather { .. } | Gist::Tire { .. }) => SENSOR_HEARD,
            Some(Gist::Page { .. }) => PAGE_HEARD,
            Some(Gist::Unknown { .. }) | None => SIGNAL_HEARD,
        });
        let when = self.when_heard(sight);
        let title = when.as_ref().map_or(kind, Line::as_str);
        if let Some(measured) = self.gist().and_then(|gist| say::measured(gist, sight.settings)) {
            let message = Message {
                picture: Picture::Number(measured.number.as_str()),
                heading: measured.heading.as_str(),
                body: measured.body.as_str(),
                progress: None,
            };
            let can_save = self.choices().next() == Some(Choice::Save);
            let action = Some(Action::press(sight.say(if can_save { words::SAVE } else { common::DETAILS })));
            let more = can_save.then(|| sight.say(common::DETAILS));
            return to.view("found", &View { action, more, ..View::new(title, Content::Message(message)) });
        }
        let send = Action::at_once(sight.say(common::SEND)).sends();
        let mut actions = [send; 3];
        let count = actions.iter_mut().zip(self.choices()).map(|(place, choice)| {
            *place = match choice {
                Choice::Save => Action::press(sight.say(words::SAVE)),
                Choice::Send => send,
                Choice::Details => Action::press(sight.say(common::DETAILS)),
            };
        });
        let count = count.count();
        let thing = self.title_of(About::Heard, sight);
        let mut note = Line::default();
        // A page is there to be read, and where it came from is in its details.
        if !matches!(self.gist(), Some(Gist::Page { .. })) {
            if let Some(opened) = self.facts() {
                note = Line::from_format(format_args!("{}\u{a0}MHz\n", short(opened.frequency).as_str()));
            }
            if let Some(times) = self.rows.with(self.heard).map(|row| row.times).filter(|times| *times > 1) {
                let times = words::times(times, sight.language());
                note = Line::from_format(format_args!("{}{}", note.as_str(), times.as_str()));
            }
        }
        let note = Some(note.as_str().trim_end().into());
        let selected = self.row().min(count.saturating_sub(1));
        let found = Choices { icon: Icon::Radio, thing: Name(thing.as_str()), actions: &actions[..count], selected };
        to.view("found", &View { note, ..View::new(title, Content::Found(found)) });
    }

    fn show_removed(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let title = self.title_of(About::Heard, sight);
        let message = Message {
            picture: Picture::Icon(Icon::Check),
            heading: sight.say(words::REMOVED),
            body: "",
            progress: None,
        };
        let action = Some(Action::press(sight.say(words::UNDO)));
        to.view("removed", &View { action, ..View::new(Name(title.as_str()), Content::Message(message)) });
    }

    /// What the person calls the one that was heard here.
    pub(crate) fn name_of(&self, at: u8, sight: &Sight<'_, Options>) -> Line {
        let row = self.rows.with(at);
        row.map_or_else(|| Line::of(sight.say(words::UNKNOWN)), |row| self.rows.name(row, sight.settings))
    }

    /// What the person calls it.
    pub(crate) fn title_of(&self, about: About, sight: &Sight<'_, Options>) -> Line {
        match about {
            About::File => self.title(),
            About::Heard => self.name_of(self.heard, sight),
            About::New => self.title_of_new(),
            About::Draft => {
                let length = seconds(self.tenths(), sight.language());
                Line::from_format(format_args!("{}, {}", sight.say(words::RECORDING), length.as_str()))
            }
        }
    }
}
