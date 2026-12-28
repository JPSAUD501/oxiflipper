// SPDX-License-Identifier: GPL-3.0-only

//! All that is known about a signal, and what can be changed in it. Nothing here goes on the air.

use core::array::from_fn;

use oxiflipper_design::{
    Action, Alphabet, Content, Detail, Details, Fact as Shows, Icon, Keyboard, List, Message, Name, Picture, Row, View,
};
use oxiflipper_ports::codes::{Fact, Protocol};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::Stamp;
use oxiflipper_ui::{Around, Both, Change, Errand, Kinds, Route, Shown, Sight, Step, Target, Thing, words::common};

use crate::{
    About, Counter, FOLDER, Kind, Opened, Options, Problem, Report, Screen, Sheet, Subghz,
    facts::{self, Value},
    listen::long,
    position::coordinates,
    record::seconds,
    say, words,
};

const RENAME: Both = Both("Rename", "Renomear");
const FAVORITE: Both = Both("Favorite", "Favorito");
const MOVE_TO: Both = Both("Move to", "Levar para");
const WHERE: Both = Both("Where", "Onde");
const NOW: Both = Both("Now", "Agora");
const AS_USUAL: Both = Both("As usual", "Normal");
const HOW_IT_MOVES: Both = Both("How it moves", "Como anda");
const FAR: Both = Both("A big leap", "Salto grande");
const OLD_MAY_STOP: Both = Both("The old remote may stop", "O antigo pode parar");

/// A row of what can be done with one.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Edit {
    WhatIsIt,
    Teach,
    Counter,
    Where,
    Rename,
    Favorite,
    MoveTo,
    Delete,
    Remove,
}

/// One of the ways in which the counter of a kind can move. Its place in the list is its number in the file.
#[derive(Clone, Copy)]
pub(crate) struct Moves {
    name: Both,
    heading: Both,
    body: Both,
}

impl Moves {
    const USUAL: Self = Self {
        name: AS_USUAL,
        heading: Both("One more each time", "Mais um por vez"),
        body: Both("Or the step in Settings", "Ou o passo em Ajustes"),
    };
    /// For who opened this by chance.
    const ONLY_IF: Both = Both("Only if the gate needs it", "Só se o portão pedir");
    const STAYS: Self = Self {
        name: Both("Stays", "Parado"),
        heading: Self::ONLY_IF,
        body: Both("Always the same number", "Sempre o mesmo número"),
    };
    const ZERO: Self = Self::in_turn(
        Both("Cycle 0000", "Ciclo 0000"),
        Both("0000, 0001, FFFE, FFFF, in turn", "0000, 0001, FFFE, FFFF, em ciclo"),
    );
    const MIDDLE: Self = Self::in_turn(
        Both("Cycle 807B", "Ciclo 807B"),
        Both("807B, 807C, 007B, 007C, in turn", "807B, 807C, 007B, 007C, em ciclo"),
    );

    const fn in_turn(name: Both, body: Both) -> Self {
        Self { name, heading: Self::ONLY_IF, body }
    }

    /// The numbers are those of upstream (Read, `lib/subghz/protocols`).
    const fn of(protocol: Protocol) -> &'static [Self] {
        match protocol {
            Protocol::NiceFlorS => {
                const {
                    &[
                        Self::USUAL,
                        Self::in_turn(
                            Both("Cycle FFFE", "Ciclo FFFE"),
                            Both("0001 and FFFE, in turn", "0001 e FFFE, em ciclo"),
                        ),
                        Self::in_turn(
                            Both("Cycle 0000", "Ciclo 0000"),
                            Both("0000 and 0001, in turn", "0000 e 0001, em ciclo"),
                        ),
                    ]
                }
            }
            Protocol::CameAtomo => const { &[Self::USUAL, Self::ZERO, Self::MIDDLE, Self::STAYS] },
            Protocol::AlutechAt4n => {
                const {
                    &[
                        Self::USUAL,
                        Self {
                            name: Both("MCSW-3.3M", "MCSW-3.3M"),
                            heading: Both("For the MCSW-3.3M board", "Para a placa MCSW-3.3M"),
                            ..Self::ZERO
                        },
                        Self {
                            name: Both("0 to 5", "0 a 5"),
                            heading: Both("For other boards", "Para outras placas"),
                            body: Both("0000 to 0005, in turn", "0000 a 0005, em ciclo"),
                        },
                    ]
                }
            }
            Protocol::KeeLoq => {
                const {
                    &[
                        Self::USUAL,
                        Self::ZERO,
                        Self {
                            name: Both("In leaps", "Aos saltos"),
                            heading: Self::ONLY_IF,
                            body: Both("Adds 3333 each time", "Soma 3333 por vez"),
                        },
                        Self::in_turn(
                            Both("Cycle 8006", "Ciclo 8006"),
                            Both("8006, 8007, 0006, 0007, in turn", "8006, 8007, 0006, 0007, em ciclo"),
                        ),
                        Self::MIDDLE,
                        Self::in_turn(
                            Both("Cycle FFFF", "Ciclo FFFF"),
                            Both("0000 and FFFF, in turn", "0000 e FFFF, em ciclo"),
                        ),
                        Self::STAYS,
                    ]
                }
            }
            _ => const { &[Self::USUAL] },
        }
    }
}

/// Whether the counter of this kind can move in the way that has this number.
pub(crate) fn has_mode(protocol: Protocol, mode: u32) -> bool {
    (mode as usize) < Moves::of(protocol).len()
}

/// Whether a file that says this may be sent. A kind that has only the usual way never reads what its file says of it.
pub(crate) fn can_count(protocol: Protocol, mode: u32) -> bool {
    Moves::of(protocol).len() == 1 || has_mode(protocol, mode)
}

/// Whether the counter of this kind can be this number.
pub(crate) const fn fits_counter(protocol: Protocol, counter: u32) -> bool {
    // It has no more digits than a number here.
    counter as u64 >> (4 * digits(protocol)[0]) == 0
}

/// How many digits the counter of this kind has.
const fn digits(protocol: Protocol) -> &'static [usize] {
    match protocol {
        Protocol::Hay21 => &[1],
        Protocol::FaacSlh => &[5],
        Protocol::SecurityPlus2 => &[7],
        Protocol::SecurityPlus1 => &[8],
        _ => &[4],
    }
}

impl Subghz {
    /// The kind of remote, for what has one.
    fn kind(&self) -> Option<Protocol> {
        match &self.facts()?.kind {
            Kind::Code { code, .. } => Some(code.protocol()),
            _ => None,
        }
    }

    /// Where a counter that moves is now.
    pub(crate) fn counter(&self) -> Option<u32> {
        match &self.facts()?.kind {
            Kind::Code { code, means, .. } if code.protocol().is_rolling() => means.remote?.counter,
            _ => None,
        }
    }

    pub(crate) fn ways(&self) -> &'static [Moves] {
        self.kind().map_or(&[], Moves::of)
    }

    pub(crate) fn edits(&self, about: About) -> impl Iterator<Item = Edit> + Clone + use<> {
        let is_file = about == About::File;
        let is_recording = self.facts().is_some_and(|opened| matches!(opened.kind, Kind::Recording { .. }));
        let has_counter = self.counter().is_some() && self.kind().is_some_and(Protocol::can_be_sent);
        let has_place = self.facts().is_some_and(|opened| opened.place.is_some()) || self.radio.watching.gps.is_some();
        let all = [
            (Edit::WhatIsIt, is_file && is_recording),
            // A receiver learns what counts, and knows the rest by its code.
            (Edit::Teach, is_file && has_counter),
            (Edit::Counter, is_file && has_counter),
            (Edit::Where, has_place),
            (Edit::Rename, is_file),
            (Edit::Favorite, is_file),
            (Edit::MoveTo, is_file),
            (Edit::Delete, is_file),
            (Edit::Remove, about == About::Heard),
        ];
        all.into_iter().filter_map(|(edit, is_there)| is_there.then_some(edit))
    }

    /// Another area does it, for everything that is on the card.
    fn goes(&self, errand: fn(Thing) -> Errand) -> Step {
        Step::Go(Route::Errand(errand(Thing { path: self.path.clone(), name: self.title(), parts: Kinds::none() })))
    }

    pub(crate) fn edit_rows(&self) -> usize {
        match self.screen() {
            Screen::Edit(about) => self.edits(about).count(),
            Screen::Counter => 2,
            Screen::Moves => self.ways().len(),
            _ => 0,
        }
    }

    pub(crate) fn press_edit(&mut self, around: &mut Around<'_, '_, Options>) -> Step {
        let row = self.row();
        match self.screen() {
            Screen::Details(about) => match self.only_edit(about) {
                Some(Edit::Remove) => self.remove_heard(),
                _ => self.go(Screen::Edit(about)),
            },
            Screen::Edit(about) => match self.edits(about).nth(row) {
                Some(Edit::WhatIsIt) => self.go(Screen::Decode { is_on: true }),
                Some(Edit::Teach) => match self.course() {
                    Some(course) => self.go_teach(course),
                    None => Change::Stay.into(),
                },
                Some(Edit::Counter) => self.go(Screen::Counter),
                Some(Edit::Where) => self.go(Screen::Position(about)),
                Some(Edit::Rename) => self.goes(Errand::Name),
                Some(Edit::MoveTo) => self.goes(Errand::Place),
                Some(Edit::Delete) => self.goes(Errand::Delete),
                Some(Edit::Favorite) => {
                    let target = Target::Thing(self.path.clone());
                    let favorites = around.favorites();
                    let changed = match favorites.row(&target) {
                        Some(_) => favorites.remove(&target).map(|_| ()),
                        None => favorites.add(target, None).map(|_| ()),
                    };
                    match changed {
                        Ok(()) => Change::Moved.into(),
                        Err(code) => {
                            self.card_trouble(code).unwrap_or_else(|| self.fail(Problem::file(words::NOT_SAVED, code)))
                        }
                    }
                }
                Some(Edit::Remove) => self.remove_heard(),
                None => Change::Stay.into(),
            },
            _ => Change::Stay.into(),
        }
    }

    pub(crate) fn press_counter(&mut self) -> Step {
        let row = self.row();
        match self.screen() {
            Screen::Counter if row == 0 => {
                let (Some(counter), Some(kind)) = (self.counter(), self.kind()) else { return Change::Stay.into() };
                let lengths = digits(kind);
                let count = lengths[0];
                let text = Value::from_format(format_args!("{counter:0count$X}"));
                let keyboard = Keyboard::new(Alphabet::Hex, count).with_lengths(lengths).with_text(text.as_str());
                self.sheet = keyboard.map_or(Sheet::Nothing, Sheet::Counter);
                self.go(Screen::TypeCounter)
            }
            Screen::Counter if self.ways().len() > 1 => {
                let mode = self.mode().map_or(0, |mode| mode as usize);
                self.go_to(crate::Place::new(Screen::Moves).on_row(mode.min(self.ways().len() - 1)))
            }
            Screen::Moves => self.go(Screen::Move(row as u8)),
            Screen::Move(mode) => self.go(Screen::Changing(Counter::Moves(mode.into()))),
            Screen::FarAhead => match self.typed_counter() {
                Some(number) => self.go(Screen::Changing(Counter::Is(number))),
                None => self.leave(),
            },
            _ => Change::Stay.into(),
        }
    }

    /// What can be done with it, when that is one thing and a menu would have one row.
    fn only_edit(&self, about: About) -> Option<Edit> {
        let mut edits = self.edits(about);
        edits.next().filter(|_| edits.next().is_none())
    }

    /// Out of the list, with a way back.
    fn remove_heard(&mut self) -> Step {
        self.rows.remove(self.heard, true);
        self.leave_thing();
        self.go(Screen::Removed)
    }

    pub(crate) fn mode(&self) -> Option<u32> {
        match &self.facts()?.kind {
            Kind::Code { mode, .. } => Some(*mode),
            _ => None,
        }
    }

    pub(crate) fn was_changed(&mut self, failure: Option<ProblemCode>) -> Step {
        let Screen::Changing(to) = self.screen() else { return Change::Stay.into() };
        if let Some(code) = failure {
            if let Some(step) = self.card_trouble(code) {
                return step;
            }
            return self.fail_instead(Problem::file(words::NOT_SAVED, code).again(Screen::Changing(to)));
        }
        self.way.pop_to(|screen| screen == Screen::Counter);
        Change::Returned.into()
    }

    pub(crate) fn show_details(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let about = self.screen().about().unwrap_or(About::File);
        match self.screen() {
            Screen::Position(about) => return self.show_position(about, to, sight),
            Screen::Places(about) => return self.show_places(about, to, sight),
            _ => {}
        }
        let title = self.title_of(about, sight);
        let name = Name(title.as_str());
        match (self.facts(), self.screen()) {
            (None, _) => {
                to.view("opening", &View::new(name, Content::Loading(sight.say(common::OPENING))));
            }
            (Some(opened), Screen::Details(about)) => self.show_facts(about, name, opened, to, sight),
            _ => self.show_menu(about, name, to, sight),
        }
    }

    pub(crate) fn show_counter(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let title = self.title();
        let name = Name(title.as_str());
        if self.facts().is_none() {
            if let Screen::Changing(_) = self.screen() {
                return to.view("counter.saving", &View::new(name, Content::Loading(sight.say(words::SAVING))));
            }
            return to.view("opening", &View::new(name, Content::Loading(sight.say(common::OPENING))));
        }
        let message = |picture, heading: Both, body: Both| {
            Content::Message(Message {
                picture: Picture::Icon(picture),
                heading: sight.say(heading),
                body: sight.say(body),
                progress: None,
            })
        };
        match self.screen() {
            Screen::Counter => {
                let number = Value::from_format(format_args!("{:04X}", self.counter().unwrap_or(0)));
                let mode = self.mode().unwrap_or(0);
                let ways = self.ways();
                let moves = match ways.get(mode as usize) {
                    Some(moves) => Value::of(sight.say(moves.name)),
                    None => Value::from_format(format_args!("{mode}?")),
                };
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let change = Action::press(sight.say(common::CHANGE));
                    show(match at {
                        0 => Row::new(sight.say(NOW), change).detail(Detail::Text(number.as_str().into())),
                        _ if ways.len() > 1 => {
                            Row::new(sight.say(HOW_IT_MOVES), change).detail(Detail::Text(moves.as_str().into()))
                        }
                        _ => Row::fact(sight.say(HOW_IT_MOVES), moves.as_str()),
                    });
                };
                let list = List { count: 2, selected: self.row(), row: &row, empty: None };
                to.view("counter", &View::new(name, Content::Menu(list)));
            }
            Screen::Moves => {
                let ways = self.ways();
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let is_it = self.mode() == Some(at as u32);
                    let open = Action::press(sight.say(common::OPEN));
                    show(Row::new(sight.say(ways[at].name), open).detail(Detail::Chosen(is_it)));
                };
                let list = List { count: ways.len(), selected: self.row(), row: &row, empty: None };
                to.view("counter.moves", &View::new(sight.say(HOW_IT_MOVES), Content::List(list)));
            }
            Screen::Move(mode) => {
                let moves = self.ways().get(usize::from(mode)).copied().unwrap_or(Moves::USUAL);
                let action = Some(Action::press(sight.say(common::USE)).commits());
                let view = View::new(name, message(Icon::Turn, moves.heading, moves.body));
                to.view("counter.way", &View { action, ..view });
            }
            Screen::TypeCounter => self.show_typing("counter.value", words::COUNTER, to, sight),
            Screen::FarAhead => {
                let action = Some(Action::press(sight.say(words::SAVE)).commits());
                let view = View::new(name, message(Icon::Warning, FAR, OLD_MAY_STOP));
                to.view("counter.far", &View { action, ..view });
            }
            _ => {}
        }
    }

    fn show_menu(&self, about: About, name: Name<'_>, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let is_favorite = sight.favorites.row(&Target::Thing(self.path.clone())).is_some();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(edit) = self.edits(about).nth(at) else { return };
            let of = |words: Both| Row::of(Action::press(sight.say(words)));
            show(match edit {
                Edit::WhatIsIt => of(words::WHAT_IS_IT),
                Edit::Teach => of(words::TEACH),
                Edit::Counter => of(words::COUNTER),
                Edit::Where => of(WHERE),
                Edit::Rename => of(RENAME),
                Edit::Favorite => Row::new(sight.say(FAVORITE), Action::press(sight.say(common::CHANGE)))
                    .detail(Detail::Switch(is_favorite)),
                Edit::MoveTo => of(MOVE_TO),
                Edit::Delete => of(words::DELETE),
                Edit::Remove => of(words::REMOVE),
            });
        };
        let list = List { count: self.edits(about).count(), selected: self.row(), row: &row, empty: None };
        to.view("edit", &View::new(name, Content::Menu(list)));
    }

    fn show_facts(
        &self,
        about: About,
        name: Name<'_>,
        opened: &Opened,
        to: &mut Shown<'_>,
        sight: &Sight<'_, Options>,
    ) {
        let mut all: [(&'static str, Value); 24] = from_fn(|_| ("", Value::default()));
        let mut count = 0;
        let mut tell = |words: Both, value: Value| {
            if let Some(place) = all.get_mut(count) {
                *place = (sight.say(words), value);
                count += 1;
            }
        };
        self.each_fact(about, opened, sight, &mut tell);
        // The text of a page is what it is about, and is longer than all the other facts together.
        let text = match &opened.kind {
            Kind::Report(Report::Page(page)) if page.text.as_str().is_empty() => Some(sight.say(say::NO_TEXT)),
            Kind::Report(Report::Page(page)) => Some(page.text.as_str()),
            _ => None,
        };
        let text = text.map(|text| Shows::new(sight.say(say::TEXT), text));
        let first = usize::from(text.is_some());
        let shown: [Shows<'_>; 25] = from_fn(|at| match text {
            Some(text) if at == 0 => text,
            _ => all.get(at - first).map_or(Shows::new("", ""), |(name, value)| Shows::new(name, value.as_str())),
        });
        let details = Details { facts: &shown[..first + count], scroll: &self.scroll };
        let action = match self.only_edit(about) {
            Some(Edit::Remove) => Action::press(sight.say(words::REMOVE)).commits(),
            _ if about == About::File => Action::press(sight.say(words::EDIT)),
            _ => Action::press(sight.say(words::MORE)),
        };
        to.view("details", &View { action: Some(action), ..View::new(name, Content::Details(details)) });
    }

    fn each_fact(&self, about: About, opened: &Opened, sight: &Sight<'_, Options>, tell: &mut dyn FnMut(Both, Value)) {
        const TYPE: Both = Both("Type", "Tipo");
        const BITS: Both = Both("Bits", "Bits");
        const FOLDER_NAME: Both = Both("Folder", "Pasta");
        let number = |number: u32| Value::from_format(format_args!("{number}"));
        let tell_frequency = |tell: &mut dyn FnMut(Both, Value)| {
            // The file of a page may leave it out.
            if opened.frequency != 0 {
                tell(words::FREQUENCY, Value::of(long(opened.frequency).as_str()));
            }
        };
        match &opened.kind {
            Kind::Code { code, means, .. } => {
                tell(TYPE, Value::of(code.protocol().name()));
                tell_frequency(tell);
                let digits = usize::from(code.bits()).div_ceil(4).min(16);
                tell(Both("Code", "Código"), Value::from_format(format_args!("{:0digits$X}", code.key())));
                let place = |fact: &Fact| match fact {
                    Fact::Button(..) => 0,
                    Fact::Counter(_) => 1,
                    Fact::Serial(_) => 2,
                    _ => 3,
                };
                for at in 0..=3 {
                    if at == 3 {
                        tell(BITS, number(code.bits().into()));
                    }
                    means.facts().filter(|fact| place(fact) == at).for_each(|fact| {
                        let (words, value) = facts::row(fact, code, sight.language());
                        tell(words, value);
                    });
                }
            }
            Kind::Bits { bits, pulse } => {
                tell(TYPE, Value::of(sight.say(words::UNKNOWN)));
                tell_frequency(tell);
                tell(BITS, number(*bits));
                tell(Both("Pulse", "Pulso"), Value::from_format(format_args!("{pulse} µs")));
            }
            Kind::Recording { milliseconds, pulses } => {
                tell(TYPE, Value::of(sight.say(words::RECORDING)));
                tell_frequency(tell);
                let length = seconds(milliseconds / 100, sight.language());
                tell(Both("Length", "Duração"), Value::of(length.as_str()));
                tell(Both("Pulses", "Pulsos"), number(*pulses));
            }
            Kind::Report(report) => {
                say::each_fact(report, sight.settings, tell);
                tell(TYPE, Value::of(report.kind()));
                tell_frequency(tell);
            }
        }
        if opened.frequency != 0 {
            tell(words::MODULATION, Value::of(opened.modulation.map_or("CUSTOM", oxiflipper_ui::Choice::key)));
        }
        if let Some(place) = opened.place {
            tell(WHERE, coordinates(place));
        }
        let Stamp { year, month, day, hour, minute, second } = opened.when;
        let when = format_args!("{year}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}");
        tell(Both("Heard", "Ouvido"), Value::from_format(when));
        if about == About::Heard {
            let times = self.rows.with(self.heard).map_or(1, |row| row.times);
            tell(Both("Times", "Vezes"), number(times.into()));
        }
        if about == About::File {
            let folder = self.path.as_str().rsplit_once('/').map_or("", |(folder, _)| folder);
            let folder = folder.strip_prefix(FOLDER).map_or(folder, |inside| inside.trim_start_matches('/'));
            if !folder.is_empty() {
                tell(FOLDER_NAME, Value::of(folder));
            }
        }
        if let Kind::Code { code, .. } = &opened.kind {
            tell(Both("Can be sent", "Envia"), Value::of(sight.say(facts::yes(code.protocol().can_be_sent()))));
        }
    }
}
