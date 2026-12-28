// SPDX-License-Identifier: GPL-3.0-only

//! What each key does, where each screen leads, and what each one wants done.

use oxiflipper_design::{
    Alphabet, Key, Keyboard, LONGEST, Line, Scroll, Signal, Touch, Typing, free_name, leap, step, within,
};
use oxiflipper_infrared::Message;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{
    Around, CardTrouble, Change, Choice, Errand, Kinds, Language, Route, Step, Target, Thing, Title, words::common,
};

use crate::{
    ASSETS, FOLDER, Infrared, Looks, Options, REMOTE, Reason, SendFrom, Trouble,
    button::{Button, Climate, Kind, Mode},
    keys::{Called, Heard, Keys, Learned, Mark, Names, Purpose, Slot, State},
    screen::{
        ANSWERS, Asked, CARRIERS, Does, EditRow, Goal, HORIZONTAL, Heading, KeyRow, KeysRow, LIBRARIES, Layer, Library,
        Naming, OPTIONS, Pressed, ROOT, SECOND, Screen, Sent, Source, Used, VERTICAL, Wanted, Write,
    },
    words,
    work::{Edit, How, To, What, Which, Work},
};

/// A name that a new button may get.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    /// The one that it has now.
    Own,
    Button(Button),
    Climate(Climate),
    Type,
}

impl Infrared {
    pub const fn listen(selected: usize) -> Screen {
        Screen::Learn { selected, sent: Sent::Nothing, wrong: None }
    }

    pub fn kinds(kind: Kind) -> Screen {
        Screen::Kinds { selected: Kind::ALL.iter().position(|other| *other == kind).unwrap_or(0) }
    }

    pub fn naming(&self, what: Naming) -> Screen {
        let is_looked_up = self.unnamed(what).is_none();
        Screen::Naming { what, selected: 0, is_looked_up }
    }

    /// What was heard of a button that has no name yet, when a library may have one.
    fn unnamed(&self, what: Naming) -> Option<(Kind, Message)> {
        let (Naming::New(at), Keys::Learned(learned)) = (what, &self.keys) else { return None };
        match learned.heard(Slot::More(at))? {
            Heard::Known(message) if learned.has_no_name(at) => Some((learned.kind(), message)),
            _ => None,
        }
    }

    /// The library that comes with the firmware, when that is what is open.
    pub fn library(&self) -> Option<&'static Library> {
        let file = self.path.as_str().strip_prefix(ASSETS)?;
        LIBRARIES.iter().find(|library| library.file == file)
    }

    pub fn is_library_missing(&self) -> bool {
        matches!(self.screen, Screen::Problem { trouble: Trouble { reason: Reason::Gone, .. }, .. })
            && self.library().is_some()
    }

    /// Of the file, without its folder and its type.
    pub fn stem(&self) -> &str {
        let name = self.path.as_str().rsplit('/').next().unwrap_or_default();
        name.rsplit_once('.').map_or(name, |(name, _)| name)
    }

    pub fn thing(&self) -> Thing {
        Thing { path: self.path.clone(), name: Line::of(self.stem()), parts: Kinds::none() }
    }

    /// So many signals of what is open have this name. 0 when nobody counted them, because a program tries them.
    pub fn signals(&self, at: usize) -> u32 {
        match self.keys.names().and_then(|names| names.mark(at)) {
            Some(Mark::Group(count)) => count,
            _ => 1,
        }
    }

    // Where each screen leads.

    /// The remote itself: its climates or a pad when it has them, and if not all of its buttons.
    pub fn remote(&self) -> Screen {
        if let Some(at) = self.first_climate() {
            return Screen::Climate { at: self.used.climate.unwrap_or(at), pressed: None };
        }
        match Some(self.layer).filter(|layer| self.has_layer(*layer)).or(self.first_layer()) {
            Some(layer) => Screen::Pad { layer, pressed: None },
            None => Screen::Keys { selected: 0, sent: Sent::Nothing },
        }
    }

    /// One temperature is only a button.
    fn first_climate(&self) -> Option<usize> {
        let Keys::Saved(names) = &self.keys else { return None };
        let climates = || (0..self.keys.count()).filter_map(|at| Some((at, names.climate(at)?)));
        climates().find(|(_, one)| climates().filter(|(_, other)| other.mode == one.mode).count() > 1).map(|(at, _)| at)
    }

    /// The climate that a key goes to. It is always one that is saved.
    pub fn climate_after(&self, at: usize, key: Key) -> Option<usize> {
        let names = self.keys.names()?;
        let now = names.climate(at)?;
        let all = || (0..self.keys.count()).filter_map(|at| Some((at, names.climate(at)?)));
        let same = || all().filter(|(_, other)| other.mode == now.mode);
        let found = match key {
            Key::Up => same().filter(|(_, other)| other.degrees > now.degrees).min_by_key(|(_, other)| other.degrees),
            Key::Down => same().filter(|(_, other)| other.degrees < now.degrees).max_by_key(|(_, other)| other.degrees),
            Key::Left | Key::Right => {
                let count = Mode::ALL.len();
                let step = if key == Key::Right { 1 } else { count - 1 };
                (1..count).find_map(|steps| {
                    let mode = Mode::ALL[(now.mode as usize + steps * step) % count];
                    all()
                        .filter(|(_, other)| other.mode == mode)
                        .min_by_key(|(_, other)| other.degrees.abs_diff(now.degrees))
                })
            }
            Key::Ok | Key::Back => None,
        };
        found.map(|(at, _)| at)
    }

    /// The layer to begin on. There is none when no button has a place on the pad.
    pub fn first_layer(&self) -> Option<Layer> {
        [Layer::First, Layer::More, Layer::Arrows].into_iter().find(|layer| self.has_layer(*layer))
    }

    fn has_layer(&self, layer: Layer) -> bool {
        match layer {
            Layer::First => self.keys.first(VERTICAL).or(self.keys.first(HORIZONTAL)).is_some(),
            Layer::More => self.keys.find(Button::Power).is_some() || self.keys.first(SECOND).is_some(),
            Layer::Arrows => Button::ARROWS.iter().any(|button| self.keys.find(*button).is_some()),
        }
    }

    pub fn does(&self, layer: Layer, key: Key) -> Option<Does> {
        let sends = |button, repeats| self.keys.find(button).map(|at| Does::Sends { at, repeats });
        let one = |pairs: [[Button; 2]; 3], side: usize, repeats| sends(self.keys.first(pairs)?[side], repeats);
        let shows = |layer| self.has_layer(layer).then_some(Does::Shows(layer));
        let changes_channel = self.keys.first(HORIZONTAL) == Some(HORIZONTAL[0]);
        match (layer, key) {
            (_, Key::Back) => None,
            (Layer::First, Key::Up) => one(VERTICAL, 0, true),
            (Layer::First, Key::Down) => one(VERTICAL, 1, true),
            (Layer::First, Key::Left) => one(HORIZONTAL, 0, changes_channel),
            (Layer::First, Key::Right) => one(HORIZONTAL, 1, changes_channel),
            (Layer::First, Key::Ok) => shows(Layer::More).or(shows(Layer::Arrows)).or(Some(Does::ShowsAll)),
            (Layer::More, Key::Up) => sends(Button::Power, false),
            (Layer::More, Key::Down) => shows(Layer::Arrows),
            (Layer::More, Key::Left) => one(SECOND, 0, false),
            (Layer::More, Key::Right) => one(SECOND, 1, false),
            (Layer::More, Key::Ok) => Some(Does::ShowsAll),
            (Layer::Arrows, Key::Up) => sends(Button::Up, true),
            (Layer::Arrows, Key::Down) => sends(Button::Down, true),
            (Layer::Arrows, Key::Left) => sends(Button::Left, true),
            (Layer::Arrows, Key::Right) => sends(Button::Right, true),
            (Layer::Arrows, Key::Ok) => sends(Button::Ok, true).or(Some(Does::ShowsAll)),
        }
    }

    /// Goes to a screen from before.
    pub fn go(&mut self, goal: Goal) -> Step {
        let nothing = Sent::Nothing;
        self.screen = match goal {
            Goal::Leave => return Step::Leave,
            // What waits is still there for whoever comes back from it.
            Goal::Root(selected) => Screen::Root { selected, waits: (selected == ROOT).then_some(true) },
            Goal::Kinds => Self::kinds(if let Keys::Learned(learned) = &self.keys { learned.kind() } else { Kind::Tv }),
            Goal::Learn => Self::listen(if let Keys::Learned(learned) = &self.keys { learned.next() } else { 0 }),
            Goal::Learned => Screen::Learned { selected: 0 },
            Goal::More => return self.teach(Learned::more_for),
            Goal::Remote => self.remote(),
            Goal::Keys(selected) => Screen::Keys { selected, sent: nothing },
            Goal::Details => Screen::Details { scroll: Scroll::default() },
            Goal::Edit(selected) => Screen::Edit { selected },
            Goal::EditKeys(at) => Screen::EditKeys { selected: within(at, self.keys.count()) },
            Goal::Order(at) => Screen::Order { selected: within(at, self.keys.count()), carried: None },
            Goal::Key(at) => Screen::Key { at, selected: 0, is_sending: false, looks: None },
            Goal::Universal(selected) => Screen::Universal { selected },
            Goal::Library(selected) => Screen::Library { selected },
            Goal::Options(selected) => Screen::Options { selected, is_looking: false },
            Goal::Tried { at, number } => Screen::Tried { at, number, is_sending: false },
        };
        Change::Returned.into()
    }

    /// Reads the file, and then goes there. After a change this is what is true, and not what was asked for.
    pub fn reopen(&mut self, then: Goal) -> Step {
        if let Goal::Options(_) = then {
            // They are of no file.
            return self.go(then);
        }
        self.used = Used::default();
        self.keys = Keys::Saved(Names::default());
        self.screen = Screen::Opening { then };
        Change::Opened.into()
    }

    fn opened(&mut self, screen: Screen) -> Step {
        self.screen = screen;
        Change::Opened.into()
    }

    /// Out of what was begun on the first screen, if it was.
    const fn out(&self, row: usize) -> Goal {
        if self.is_rooted { Goal::Root(row) } else { Goal::Leave }
    }

    pub const fn root_rows(waits: Option<bool>) -> usize {
        ROOT + matches!(waits, Some(true)) as usize
    }

    /// What was learned and not saved.
    pub fn open_draft(&mut self) -> Step {
        self.from = self.out(ROOT);
        self.learn(Learned::new(Kind::Any));
        self.opened(Screen::Opening { then: Goal::Learned })
    }

    pub fn back(&mut self) -> Step {
        let is_learned = matches!(self.keys, Keys::Learned(_));
        let goal = match &self.screen {
            Screen::Root { .. } | Screen::Sending { .. } | Screen::Sent { .. } | Screen::Asked(_) => Goal::Leave,
            Screen::Kinds { .. } => self.out(1),
            Screen::Universal { .. } => self.out(2),
            Screen::Options { .. } => self.out(3),
            Screen::SetIt | Screen::Library { .. } | Screen::Opening { .. } => self.from,
            // What was learned waits on the first screen, and nobody has to say what becomes of it now.
            Screen::Learn { .. } | Screen::Learned { .. } => match &self.keys {
                Keys::Learned(learned) => match learned.purpose() {
                    Purpose::New if matches!(self.screen, Screen::Learn { .. }) => self.from,
                    Purpose::New if self.from == self.out(ROOT) => self.from,
                    Purpose::New => self.out(1),
                    Purpose::Add => return self.reopen(Goal::Remote),
                    Purpose::Replace(at) => return self.reopen(Goal::Key(at)),
                },
                _ => Goal::Leave,
            },
            Screen::Naming { what: Naming::Key(at), .. } | Screen::TooLong { at } => Goal::Key(*at),
            Screen::Naming { .. } => Goal::Learn,
            Screen::Typing { what: Naming::Remote(source), .. } => {
                let source = *source;
                self.screen = Self::names(source);
                return Change::Returned.into();
            }
            Screen::Typing { what: Naming::Key(at), .. } => Goal::Key(*at),
            Screen::Typing { what, .. } => {
                self.screen = self.naming(*what);
                return Change::Returned.into();
            }
            Screen::Names { source, .. } => Self::made_of(*source),
            Screen::Writing(write, _) => self.before(*write),
            Screen::Done { then: Goal::Leave, .. } => Goal::Leave,
            Screen::Done { then, .. } => {
                let then = *then;
                return self.reopen(then);
            }
            Screen::Pad { layer, .. } if Some(*layer) != self.first_layer() => {
                let layer = self.first_layer().unwrap_or(*layer);
                self.screen = Screen::Pad { layer, pressed: None };
                return Change::Keys.into();
            }
            Screen::Keys { .. } if !matches!(self.remote(), Screen::Keys { .. }) => Goal::Remote,
            Screen::Pad { .. } | Screen::Keys { .. } | Screen::Climate { .. } if is_learned => Goal::Learned,
            Screen::Pad { .. } | Screen::Keys { .. } | Screen::Climate { .. } => self.from,
            Screen::Details { .. } => Goal::Remote,
            Screen::Edit { .. } => Goal::Details,
            Screen::EditKeys { .. } => Goal::Edit(1),
            // What is carried goes back to its place.
            Screen::Order { carried: Some(from), .. } => {
                self.screen = Screen::Order { selected: *from, carried: None };
                return Change::Moved.into();
            }
            Screen::Order { .. } => Goal::Edit(2),
            Screen::Key { at, .. } => Goal::EditKeys(*at),
            Screen::Carrier { at, .. } | Screen::KeyDetails { at, .. } | Screen::DeleteKey { at, .. } => Goal::Key(*at),
            Screen::Trying { at, .. } | Screen::NoneWorked { at } | Screen::Tried { at, .. } => {
                let at = *at;
                return if self.signals(at) == 0 { self.reopen(Goal::Library(0)) } else { self.go(Goal::Library(at)) };
            }
            Screen::Problem { before, .. } | Screen::Why { before, .. } => *before,
        };
        self.go(goal)
    }

    /// Out of what went on, to where nothing begins by itself.
    pub fn cut_short(&mut self) -> Step {
        if let (Screen::Learn { .. }, Keys::Learned(learned)) = (&self.screen, &self.keys)
            && learned.purpose() != Purpose::New
        {
            return self.go(self.from);
        }
        if let Screen::Trying { at, sent, .. } = self.screen
            && self.signals(at) == 0
        {
            self.screen = Screen::Tried { at, number: sent.max(1), is_sending: false };
            return Change::Returned.into();
        }
        let step = self.back();
        if let Screen::Key { at, looks: None, .. } = self.screen {
            self.screen = Screen::EditKeys { selected: at };
        }
        step
    }

    const fn made_of(source: Source) -> Goal {
        match source {
            Source::Learned => Goal::Learned,
            Source::Library { at, number } => Goal::Tried { at, number },
        }
    }

    /// Where the person was before something was saved. Nothing that is there is lost when that does not work.
    const fn before(&self, write: Write) -> Goal {
        match write {
            Write::New(source) => Self::made_of(source),
            Write::Learned => Goal::Learned,
            Write::Rename { at } | Write::Delete { at } | Write::Carrier { at, .. } => Goal::Key(at),
            Write::Move { from, .. } => Goal::Order(from),
        }
    }

    // What is learned.

    /// Nothing that was learned before is a part of it.
    fn learn(&mut self, learned: Learned) {
        (self.keys, self.used) = (Keys::Learned(learned), Used::default());
        self.session = self.session.wrapping_add(1);
    }

    /// More buttons for the remote that is open, or another signal for one of them.
    fn teach(&mut self, learned: impl FnOnce(&Names) -> Learned) -> Step {
        let Some(learned) = self.keys.names().map(learned) else { return Change::Stay.into() };
        let next = learned.next();
        self.learn(learned);
        self.opened(Self::listen(next))
    }

    /// Something was heard on this row, so the next one waits.
    pub fn was_heard(&mut self, slot: Slot) -> Step {
        let Keys::Learned(learned) = &self.keys else { return Change::Stay.into() };
        match (learned.purpose(), slot) {
            (Purpose::Replace(_), _) => self.opened(Screen::Learned { selected: 0 }),
            // A program has no name for it yet, and wants to hear the others.
            (_, Slot::More(at)) if learned.has_no_name(at) && self.most.is_none() => {
                let naming = self.naming(Naming::New(at));
                self.opened(naming)
            }
            _ => {
                self.screen = Self::listen(learned.next());
                Change::Heard(Signal::Done).into()
            }
        }
    }

    /// A library has a name for the one that is new. Whatever the person got to in the meantime stays selected.
    pub fn was_found(&mut self, name: &Line) -> Step {
        let Screen::Naming { what: what @ Naming::New(at), selected, .. } = self.screen else {
            return Change::Stay.into();
        };
        let before = self.offer(what, selected);
        if let Keys::Learned(learned) = &mut self.keys {
            learned.suggest(at, name.as_str());
        }
        let row = (0..self.offer_count(what)).find(|row| self.offer(what, *row) == before);
        self.screen = Screen::Naming { what, selected: row.unwrap_or(0), is_looked_up: true };
        Change::Moved.into()
    }

    /// The names that a button may get, by their row.
    pub fn offer(&self, what: Naming, row: usize) -> Option<Offer> {
        let own = usize::from(matches!(what, Naming::New(_)));
        let named = |learned: &Learned| {
            let climates = learned.free_climates().filter(|_| learned.kind() == Kind::Air).map(Offer::Climate);
            learned.free_buttons().map(Offer::Button).chain(climates).chain([Offer::Type]).nth(row - own)
        };
        match (&self.keys, what) {
            (_, Naming::New(_)) if row == 0 => Some(Offer::Own),
            (Keys::Learned(learned), _) => named(learned),
            (Keys::Saved(names), _) => named(&Learned::more_for(names)),
            (Keys::Library(_) | Keys::Asked(_), _) => None,
        }
    }

    pub fn offer_count(&self, what: Naming) -> usize {
        (0..).take_while(|row| self.offer(what, *row).is_some()).count()
    }

    pub fn keyboard(text: &str) -> Keyboard {
        let empty = || Keyboard::new(Alphabet::File, LONGEST);
        empty().with_text(text).unwrap_or_else(empty)
    }

    /// The names that a new remote may get at first: what it is for, and where it is.
    pub fn offers(&self, source: Source, language: Language) -> [Line; 1 + words::PLACES.len()] {
        let kind = match (source, &self.keys) {
            (Source::Learned, Keys::Learned(learned)) => Line::of(learned.kind().file().of(language)),
            _ => match self.library() {
                Some(Library { kind: Kind::Any, words, .. }) => Line::of(words.of(language)),
                Some(library) => Line::of(library.kind.file().of(language)),
                None => Line::of(self.stem()),
            },
        };
        core::array::from_fn(|at| match at.checked_sub(1).and_then(|at| words::PLACES.get(at)) {
            Some(place) => Line::from_format(format_args!("{} {}", kind.as_str(), place.of(language))),
            None => kind.clone(),
        })
    }

    pub fn names(source: Source) -> Screen {
        Screen::Names { source, selected: 0, made: Line::default(), taken: 0, is_ready: false }
    }

    /// The names that nothing has, a row for each: the one that was made for it, and then those of the offers. It is
    /// empty when nobody could make one.
    pub fn free_offers(
        &self,
        source: Source,
        made: &Line,
        taken: u8,
        language: Language,
    ) -> impl Iterator<Item = Line> {
        let made = Some(made.clone()).filter(|made| !made.as_str().is_empty());
        let offers = self.offers(source, language).into_iter().enumerate();
        made.into_iter().chain(offers.filter(move |(at, _)| taken >> at & 1 == 0).map(|(_, offer)| offer))
    }

    // The rows of the menus.

    pub fn keys_row(&self, row: usize) -> Option<KeysRow> {
        let count = self.keys.count();
        let Keys::Saved(names) = &self.keys else { return (row < count).then_some(KeysRow::Button(row)) };
        match row.checked_sub(count) {
            None => Some(KeysRow::Button(row)),
            Some(0) if names.is_cut() => Some(KeysRow::NotAll),
            Some(more) => [KeysRow::Add, KeysRow::Details].get(more - usize::from(names.is_cut())).copied(),
        }
    }

    pub fn keys_rows(&self) -> usize {
        (self.keys.count()..).find(|row| self.keys_row(*row).is_none()).unwrap_or(0)
    }

    pub fn key_row(&self, at: usize, row: usize) -> Option<KeyRow> {
        let state = self.keys.names().and_then(|names| names.state(at));
        let all = [
            (KeyRow::Send, state != Some(State::Broken)),
            (KeyRow::Learn, true),
            (KeyRow::Carrier, state == Some(State::Raw)),
            (KeyRow::Rename, true),
            (KeyRow::Details, true),
            (KeyRow::Delete, true),
        ];
        all.into_iter().filter(|(_, is_there)| *is_there).nth(row).map(|(row, _)| row)
    }

    pub fn key_rows(&self, at: usize) -> usize {
        (0..).take_while(|row| self.key_row(at, *row).is_some()).count()
    }

    /// The button on a row while one of them is carried.
    pub const fn carried_row(row: usize, selected: usize, carried: Option<usize>) -> usize {
        let Some(from) = carried else { return row };
        if row == selected {
            return from;
        }
        // The others close the gap that it left, and make one where it is.
        let row = if row > selected { row - 1 } else { row };
        if row >= from { row + 1 } else { row }
    }

    // What the keys do.

    pub fn act(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        let is_back = touch == Touch::Press(Key::Back);
        let turn = around.settings().turn;
        if let Screen::Typing { what, keyboard } = &mut self.screen {
            let what = *what;
            return match keyboard.touch(touch, is_ok, turn, around.now) {
                Typing::Going => Change::Moved.into(),
                Typing::Left => self.back(),
                Typing::Saved => {
                    let name = Line::of(keyboard.text());
                    self.typed(what, &name)
                }
            };
        }
        if is_back {
            return self.back();
        }
        if touch == Touch::Release(Key::Ok) && !is_ok {
            return self.let_go();
        }
        if is_ok {
            return self.ok(around);
        }
        // What came up with a key goes with it.
        if !matches!(touch, Touch::Press(_) | Touch::Repeat(_)) {
            return Change::Stay.into();
        }
        self.arrow(touch, around)
    }

    fn let_go(&mut self) -> Step {
        match &mut self.screen {
            Screen::Pad { pressed, .. } => *pressed = None,
            Screen::Learn { sent, .. } | Screen::Keys { sent, .. } if *sent == Sent::Now => *sent = Sent::Done,
            Screen::Key { is_sending: is_sending @ true, .. } | Screen::Tried { is_sending: is_sending @ true, .. } => {
                *is_sending = false;
            }
            _ => return Change::Stay.into(),
        }
        Change::Moved.into()
    }

    fn arrow(&mut self, touch: Touch, around: &mut Around<'_, '_, Options>) -> Step {
        let sideways = match touch {
            Touch::Press(key @ (Key::Left | Key::Right)) => Some(key),
            _ => None,
        };
        let count = self.keys.count();
        let rows = match &self.screen {
            Screen::Learn { .. } => match &self.keys {
                Keys::Learned(learned) => learned.rows() + 1,
                _ => 0,
            },
            Screen::Naming { what, .. } => self.offer_count(*what),
            Screen::Keys { .. } => self.keys_rows(),
            Screen::Key { at, .. } => self.key_rows(*at),
            _ => 0,
        };
        match &mut self.screen {
            Screen::Root { selected, waits } => *selected = step(*selected, Self::root_rows(*waits), touch),
            Screen::Kinds { selected } => *selected = step(*selected, Kind::ALL.len(), touch),
            Screen::Learn { selected, sent, wrong } => {
                if let (true, Some(key)) = (*selected + 1 == rows, sideways) {
                    around.options.hear_as = beside(around.options.hear_as, key);
                } else {
                    (*selected, *sent, *wrong) = (leap(*selected, rows, touch), Sent::Nothing, None);
                }
            }
            Screen::Naming { selected, .. } => *selected = leap(*selected, rows, touch),
            Screen::Learned { selected } => *selected = step(*selected, 3, touch),
            Screen::Names { selected, made, taken, .. } => {
                let offered =
                    usize::from(!made.as_str().is_empty()) + words::PLACES.len() + 1 - taken.count_ones() as usize;
                *selected = step(*selected, offered + 1, touch);
            }
            Screen::Keys { selected, sent } if count == 0 && touch == Touch::Press(Key::Down) => {
                (*selected, *sent) = (0, Sent::Nothing);
                return self.opened(Screen::Details { scroll: Scroll::default() });
            }
            Screen::Keys { selected, sent } => (*selected, *sent) = (leap(*selected, rows, touch), Sent::Nothing),
            Screen::Details { scroll } | Screen::KeyDetails { scroll, .. } | Screen::Why { scroll, .. } => {
                scroll.touch(touch);
                return Change::Stay.into();
            }
            Screen::Edit { selected } => *selected = step(*selected, EditRow::ALL.len(), touch),
            Screen::EditKeys { selected } | Screen::Order { selected, .. } => *selected = leap(*selected, count, touch),
            Screen::Key { selected, .. } => *selected = step(*selected, rows, touch),
            Screen::Carrier { selected, .. } => *selected = step(*selected, CARRIERS.len(), touch),
            Screen::DeleteKey { selected, .. } => *selected = step(*selected, ANSWERS, touch),
            Screen::Universal { selected } => *selected = leap(*selected, LIBRARIES.len() + 1, touch),
            Screen::Library { selected } => *selected = leap(*selected, count + 1, touch),
            Screen::Options { selected, .. } => match (selected, sideways) {
                (0, Some(key)) => {
                    around.options.send_from = beside(around.options.send_from, key);
                    self.has_module = None;
                }
                (2, Some(key)) => around.options.hear_as = beside(around.options.hear_as, key),
                (selected, _) => *selected = step(*selected, OPTIONS, touch),
            },
            Screen::Pad { layer, .. } => {
                let layer = *layer;
                return self.touch_pad(layer, touch, around);
            }
            Screen::Climate { at, .. } => {
                let (at, Touch::Press(key) | Touch::Repeat(key)) = (*at, touch) else { return Change::Stay.into() };
                let Some(at) = self.climate_after(at, key) else { return Change::Stay.into() };
                self.screen = Screen::Climate { at, pressed: Some(key) };
                self.used = Used { button: Some(at), climate: Some(at) };
                return Change::Sent.into();
            }
            Screen::Tried { at, number, .. } => {
                let (at, number) = (*at, *number);
                return self.touch_tried(at, number, touch);
            }
            Screen::SetIt
            | Screen::Typing { .. }
            | Screen::TooLong { .. }
            | Screen::Writing(..)
            | Screen::Done { .. }
            | Screen::Opening { .. }
            | Screen::Trying { .. }
            | Screen::NoneWorked { .. }
            | Screen::Sending { .. }
            | Screen::Sent { .. }
            | Screen::Asked(_)
            | Screen::Problem { .. } => return Change::Stay.into(),
        }
        Change::Moved.into()
    }

    fn touch_pad(&mut self, layer: Layer, touch: Touch, around: &mut Around<'_, '_, Options>) -> Step {
        let (Touch::Press(key) | Touch::Repeat(key)) = touch else { return Change::Stay.into() };
        let is_held = key == Key::Ok;
        match self.does(layer, key) {
            None => Change::Stay.into(),
            Some(Does::Sends { repeats: false, .. }) if matches!(touch, Touch::Repeat(_)) => Change::Stay.into(),
            Some(Does::Sends { at, .. }) => {
                self.screen = Screen::Pad { layer, pressed: Some(Pressed { key, at, is_held }) };
                (self.used.button, around.options.layer) = (Some(at), layer);
                if is_held { Change::Moved } else { Change::Sent }.into()
            }
            Some(Does::Shows(layer)) => {
                self.screen = Screen::Pad { layer, pressed: None };
                Change::Keys.into()
            }
            Some(Does::ShowsAll) => {
                let selected = self.used.button.unwrap_or(0);
                self.opened(Screen::Keys { selected, sent: Sent::Nothing })
            }
        }
    }

    fn touch_tried(&mut self, at: usize, number: u32, touch: Touch) -> Step {
        let (Touch::Press(key) | Touch::Repeat(key @ (Key::Left | Key::Right))) = touch else {
            return Change::Stay.into();
        };
        let most = match self.signals(at) {
            0 => u32::MAX,
            count => count,
        };
        match key {
            Key::Left | Key::Right => {
                let step = if key == Key::Left { number.saturating_sub(1) } else { number + 1 };
                let number = step.clamp(1, most);
                self.screen = Screen::Tried { at, number, is_sending: false };
                Change::Moved.into()
            }
            Key::Up => self.opened(Self::names(Source::Library { at, number })),
            Key::Down if number < most => {
                self.opened(Screen::Trying { at, from: number + 1, sent: number, to: None, model: Line::default() })
            }
            Key::Down => self.opened(Screen::NoneWorked { at }),
            Key::Ok | Key::Back => Change::Stay.into(),
        }
    }

    fn ok(&mut self, around: &mut Around<'_, '_, Options>) -> Step {
        let language = around.settings().language;
        match &mut self.screen {
            Screen::Root { selected, .. } => match *selected {
                0 => Self::pick(words::WHICH, None),
                1 => self.opened(Self::kinds(around.options.kind)),
                2 => self.opened(Screen::Universal { selected: 0 }),
                3 => self.opened(Screen::Options { selected: 0, is_looking: false }),
                _ => self.open_draft(),
            },
            Screen::Kinds { selected } => {
                let kind = Kind::ALL[within(*selected, Kind::ALL.len())];
                around.options.kind = kind;
                self.from = Goal::Kinds;
                self.learn(Learned::new(kind));
                self.opened(if kind == Kind::Air { Screen::SetIt } else { Self::listen(0) })
            }
            Screen::SetIt => self.opened(Self::listen(0)),
            Screen::Learn { selected, sent, .. } => {
                let Keys::Learned(learned) = &self.keys else { return Change::Stay.into() };
                if *selected == learned.rows() {
                    around.options.hear_as = beside(around.options.hear_as, Key::Right);
                } else {
                    *sent = Sent::Now;
                }
                Change::Moved.into()
            }
            Screen::Naming { what, selected, .. } => {
                let (what, selected) = (*what, *selected);
                self.name(what, selected)
            }
            Screen::Learned { selected } => {
                let (selected, Keys::Learned(learned)) = (*selected, &self.keys) else { return Change::Stay.into() };
                match (selected, learned.purpose()) {
                    (0, Purpose::New) => self.opened(Self::names(Source::Learned)),
                    (0, _) => self.opened(Screen::Writing(Write::Learned, Line::default())),
                    (1, _) => {
                        let remote = self.remote();
                        self.opened(remote)
                    }
                    _ => {
                        let next = learned.next();
                        // From here on it is for the person.
                        self.most = None;
                        self.opened(Self::listen(next))
                    }
                }
            }
            // Nobody sees yet which ones are free.
            Screen::Names { is_ready: false, .. } => Change::Stay.into(),
            Screen::Names { source, selected, made, taken, .. } => {
                let (source, selected, made, taken) = (*source, *selected, made.clone(), *taken);
                let name = self.free_offers(source, &made, taken, language).nth(selected);
                match name {
                    Some(name) => self.opened(Screen::Writing(Write::New(source), name)),
                    None => {
                        let keyboard = Self::keyboard("").with_suggestion(made.as_str());
                        self.opened(Screen::Typing { what: Naming::Remote(source), keyboard })
                    }
                }
            }
            Screen::Keys { selected, .. } if self.keys.count() == 0 => {
                *selected = 0;
                self.teach(Learned::more_for)
            }
            Screen::Keys { selected, .. } => {
                let row = *selected;
                match self.keys_row(row) {
                    Some(KeysRow::Button(at)) => {
                        self.used.button = Some(at);
                        self.screen = Screen::Keys { selected: row, sent: Sent::Now };
                        Change::Moved.into()
                    }
                    Some(KeysRow::Add) => self.teach(Learned::more_for),
                    Some(KeysRow::Details) => self.opened(Screen::Details { scroll: Scroll::default() }),
                    Some(KeysRow::NotAll) | None => Change::Stay.into(),
                }
            }
            Screen::Climate { .. } => {
                // The first thing that is looked for there is how to turn it off.
                let selected = self.keys.find(Button::Off).unwrap_or(0);
                self.opened(Screen::Keys { selected, sent: Sent::Nothing })
            }
            Screen::Details { .. } => self.opened(Screen::Edit { selected: 0 }),
            Screen::Edit { selected } => {
                let row = EditRow::ALL[within(*selected, EditRow::ALL.len())];
                self.edit(row, around)
            }
            Screen::EditKeys { selected } => {
                let at = *selected;
                self.go(Goal::Key(at));
                Change::Opened.into()
            }
            Screen::Order { selected, carried } => match *carried {
                None => {
                    *carried = Some(*selected);
                    Change::Moved.into()
                }
                Some(from) if from == *selected => {
                    *carried = None;
                    Change::Moved.into()
                }
                Some(from) => {
                    let to = *selected;
                    self.opened(Screen::Writing(Write::Move { from, to }, Line::default()))
                }
            },
            Screen::Key { at, selected, looks, .. } => {
                let (at, selected, looks) = (*at, *selected, *looks);
                self.key(at, selected, looks)
            }
            Screen::Carrier { at, selected, .. } => {
                let write = Write::Carrier { at: *at, frequency: CARRIERS[within(*selected, CARRIERS.len())] };
                self.opened(Screen::Writing(write, Line::default()))
            }
            Screen::DeleteKey { at, selected, .. } => match (*selected, *at) {
                (0, _) => self.back(),
                (_, at) => self.opened(Screen::Writing(Write::Delete { at }, Line::default())),
            },
            Screen::TooLong { at } => {
                let what = Naming::Key(*at);
                self.opened(Screen::Typing { what, keyboard: Keyboard::new(Alphabet::Name, LONGEST) })
            }
            Screen::Universal { selected } => match LIBRARIES.get(*selected) {
                Some(library) => {
                    self.from = Goal::Universal(*selected);
                    self.path = Line::from_format(format_args!("{ASSETS}{}", library.file));
                    self.reopen(Goal::Library(0))
                }
                None => {
                    let last = Some(&self.path).filter(|path| !path.as_str().is_empty() && self.library().is_none());
                    Self::pick(words::OTHER_FILE, last)
                }
            },
            Screen::Library { selected } if *selected < self.keys.count() => {
                let at = *selected;
                self.opened(Screen::Trying { at, from: 1, sent: 0, to: None, model: Line::default() })
            }
            Screen::Library { .. } => self.turn_favorite(around),
            Screen::Trying { at, from, sent, .. } => {
                // It takes a person a moment to press the key, and one more went out by then.
                let (at, number) = (*at, sent.saturating_sub(1).max(*from));
                self.opened(Screen::Tried { at, number, is_sending: false })
            }
            Screen::NoneWorked { .. } => {
                let kind = self.library().map_or(Kind::Any, |library| library.kind);
                self.learn(Learned::new(kind));
                self.opened(if kind == Kind::Air { Screen::SetIt } else { Self::listen(0) })
            }
            Screen::Tried { is_sending, .. } => {
                *is_sending = true;
                Change::Moved.into()
            }
            Screen::Options { selected: 3, .. } => Step::Go(Route::to("diagnostics.infrared")),
            Screen::Options { selected, is_looking } => {
                match *selected {
                    0 => {
                        around.options.send_from = beside(around.options.send_from, Key::Right);
                        self.has_module = None;
                    }
                    1 if around.options.send_from == SendFrom::Automatic => *is_looking = true,
                    1 => around.options.power_module = !around.options.power_module,
                    _ => around.options.hear_as = beside(around.options.hear_as, Key::Right),
                }
                Change::Moved.into()
            }
            Screen::Pad { layer, .. } => {
                let layer = *layer;
                self.touch_pad(layer, Touch::Press(Key::Ok), around)
            }
            Screen::Problem { again: Some((write, name)), .. } => {
                let screen = Screen::Writing(*write, name.clone());
                self.opened(screen)
            }
            // Nothing is sent by that alone: the next key does it.
            Screen::Problem { trouble: Trouble { reason: Reason::PinInUse, .. }, before, .. } => {
                let before = *before;
                self.takes_over = true;
                self.go(before)
            }
            Screen::Problem { trouble, before, .. } => {
                let (trouble, before) = (*trouble, *before);
                if self.is_library_missing() {
                    return self.back();
                }
                self.opened(Screen::Why { trouble, before, scroll: Scroll::default() })
            }
            Screen::Typing { .. }
            | Screen::Writing(..)
            | Screen::Done { .. }
            | Screen::Opening { .. }
            | Screen::KeyDetails { .. }
            | Screen::Sending { .. }
            | Screen::Sent { .. }
            | Screen::Asked(_)
            | Screen::Why { .. } => Change::Stay.into(),
        }
    }

    /// A row of the menu of a remote.
    fn edit(&mut self, row: EditRow, around: &mut Around<'_, '_, Options>) -> Step {
        match row {
            EditRow::Add => self.teach(Learned::more_for),
            EditRow::Button => self.opened(Screen::EditKeys { selected: 0 }),
            EditRow::Order => self.opened(Screen::Order { selected: 0, carried: None }),
            EditRow::Rename => Step::Go(Route::Errand(Errand::Name(self.thing()))),
            EditRow::Favorite => self.turn_favorite(around),
            EditRow::Place => Step::Go(Route::Errand(Errand::Place(self.thing()))),
            EditRow::Delete => Step::Go(Route::Errand(Errand::Delete(self.thing()))),
        }
    }

    fn turn_favorite(&mut self, around: &mut Around<'_, '_, Options>) -> Step {
        let target = Target::Thing(self.path.clone());
        let favorites = around.favorites();
        let changed = match favorites.row(&target) {
            Some(_) => favorites.remove(&target).map(drop),
            None => favorites.add(target, None).map(drop),
        };
        match changed {
            Ok(()) => Change::Moved.into(),
            Err(code) => {
                let before = match &self.screen {
                    Screen::Library { selected } => Goal::Library(*selected),
                    _ => Goal::Edit(4),
                };
                // Here it is the list that is full.
                if code != ProblemCode::Full
                    && let Some(step) = self.card(code)
                {
                    return step;
                }
                let (heading, trouble) = match code {
                    ProblemCode::Full => (words::TOO_MANY_FAVORITES, Reason::Unsaid),
                    code => (words::NOTHING_CHANGED, Reason::of(code)),
                };
                let (heading, trouble) = (Heading::Words(heading.into()), trouble.into());
                self.opened(Screen::Problem { heading, trouble, before, again: None })
            }
        }
    }

    /// A row of the menu of a button.
    fn key(&mut self, at: usize, selected: usize, looks: Option<Looks>) -> Step {
        let Some(row) = self.key_row(at, selected) else { return Change::Stay.into() };
        let screen = match row {
            KeyRow::Send => {
                self.screen = Screen::Key { at, selected, looks, is_sending: true };
                return Change::Moved.into();
            }
            KeyRow::Learn => return self.teach(|names| Learned::again(names, at)),
            KeyRow::Carrier => match looks {
                Some(Looks::Raw { frequency, .. }) => {
                    let selected = CARRIERS.iter().position(|carrier| *carrier == frequency).unwrap_or(3);
                    Screen::Carrier { at, selected, now: frequency }
                }
                // It is known in a moment.
                _ => return Change::Stay.into(),
            },
            KeyRow::Rename => self.naming(Naming::Key(at)),
            KeyRow::Details => Screen::KeyDetails { at, looks, scroll: Scroll::default() },
            KeyRow::Delete => Screen::DeleteKey { at, looks, selected: 0 },
        };
        self.opened(screen)
    }

    /// The person chose a name for a button.
    fn name(&mut self, what: Naming, row: usize) -> Step {
        let called = match self.offer(what, row) {
            // It has that name.
            Some(Offer::Own) => return self.go(Goal::Learn),
            Some(Offer::Button(button)) => Called::Button(button),
            Some(Offer::Climate(climate)) => Called::Climate(climate),
            Some(Offer::Type) => return self.type_name(what),
            None => return Change::Stay.into(),
        };
        match (what, &mut self.keys) {
            (Naming::New(at), Keys::Learned(learned)) => {
                learned.call(at, called);
                self.go(Goal::Learn)
            }
            (Naming::Key(at), _) => {
                let name = match called {
                    Called::Button(button) => Line::of(button.name()),
                    Called::Climate(climate) => climate.name(),
                    Called::Own | Called::Typed(_) => return Change::Stay.into(),
                };
                self.opened(Screen::Writing(Write::Rename { at }, name))
            }
            _ => Change::Stay.into(),
        }
    }

    /// With the name that it has now, to be changed.
    fn type_name(&mut self, what: Naming) -> Step {
        let now = match (what, &self.keys) {
            (Naming::New(at), Keys::Learned(learned)) => learned.name(Slot::More(at)),
            (Naming::Key(at), keys) => keys.name(at),
            _ => Line::default(),
        };
        match (Keyboard::new(Alphabet::Name, LONGEST).with_text(now.as_str()), what) {
            (Some(keyboard), _) => self.opened(Screen::Typing { what, keyboard }),
            (None, Naming::Key(at)) => self.opened(Screen::TooLong { at }),
            (None, _) => {
                let keyboard = Keyboard::new(Alphabet::Name, LONGEST);
                self.opened(Screen::Typing { what, keyboard })
            }
        }
    }

    fn typed(&mut self, what: Naming, name: &Line) -> Step {
        let wanted = name.as_str();
        let free = match (what, &self.keys) {
            (Naming::New(at), Keys::Learned(learned)) => learned.free(wanted, at),
            (Naming::Key(at), Keys::Saved(names)) => {
                let is_taken = |name: &str| names.has(name) && !oxiflipper_design::is_same_name(names.name(at), name);
                free_name(wanted, is_taken)
            }
            _ => Some(name.clone()),
        };
        if let (Some(free), Screen::Typing { keyboard, .. }) = (&free, &mut self.screen)
            && free != name
        {
            keyboard.offer(free.as_str());
            return Change::Corrected.into();
        }
        match (what, &mut self.keys) {
            (Naming::New(at), Keys::Learned(learned)) => {
                let called = learned.typed(wanted);
                learned.call(at, called.unwrap_or(Called::Own));
                let next = learned.next();
                let wrong = called.is_none().then(|| common::NOT_ALL.into());
                self.opened(Screen::Learn { selected: next, sent: Sent::Nothing, wrong })
            }
            (Naming::Key(at), _) => self.opened(Screen::Writing(Write::Rename { at }, name.clone())),
            (Naming::Remote(source), _) => self.opened(Screen::Writing(Write::New(source), name.clone())),
            _ => Change::Stay.into(),
        }
    }

    // What is done.

    pub fn wants(&self) -> Option<Work> {
        let path = || self.path.clone();
        let from = self.through;
        let send = |what, how| Work::Send { what, how, from };
        let place = |at| match self.keys.names()?.mark(at)? {
            Mark::Signal { place, .. } => Some(place),
            Mark::Group(_) => None,
        };
        match &self.screen {
            Screen::Root { waits: None, .. } => Some(Work::Waits),
            Screen::Options { is_looking: true, .. } => Some(Work::Module),
            Screen::Opening { .. } if matches!(self.keys, Keys::Learned(_)) => {
                Some(Work::Draft { session: self.session })
            }
            Screen::Opening { .. } => Some(Work::Open { path: path() }),
            Screen::Learn { selected, sent: Sent::Now, .. } => {
                let Keys::Learned(learned) = &self.keys else { return None };
                Some(send(What::Learned(learned.heard(learned.slot(*selected))?), How::Held))
            }
            Screen::Learn { .. } => {
                let (hear_as, session, most) = (self.hear_as, self.session, self.most);
                let learned = match &self.keys {
                    // Of what a program asks for nobody lost anything.
                    Keys::Learned(learned) if most.is_none() && learned.count() > 0 => Some(learned),
                    _ => None,
                };
                // Another signal for one button is over with the first one.
                let learned = learned.filter(|learned| !matches!(learned.purpose(), Purpose::Replace(_)));
                let is_added = learned.is_some_and(|learned| learned.purpose() == Purpose::Add);
                let path = if is_added { path() } else { Line::default() };
                let language = self.names.language();
                Some(Work::Learn { hear_as, session, most, learned: learned.cloned(), path, language })
            }
            Screen::Naming { what, is_looked_up: false, .. } => {
                self.unnamed(*what).map(|(kind, message)| Work::Name { kind, message })
            }
            Screen::Names { source, is_ready: false, .. } => {
                let [word, ..] = self.offers(*source, self.names.language());
                Some(Work::Names { word, names: self.names })
            }
            Screen::Writing(write, name) => self.writes(*write, name),
            Screen::Pad { pressed: Some(Pressed { at, is_held, .. }), .. } => {
                let how = if *is_held { How::Held } else { How::Times(1) };
                Some(send(self.keys.what(*at, &self.path)?, how))
            }
            Screen::Keys { selected, sent: Sent::Now } => {
                Some(send(self.keys.what(within(*selected, self.keys.count()), &self.path)?, How::Held))
            }
            Screen::Climate { at, pressed: Some(_), .. } => Some(send(self.keys.what(*at, &self.path)?, How::Times(1))),
            Screen::Key { at, is_sending: true, .. } => Some(send(self.keys.what(*at, &self.path)?, How::Held)),
            Screen::Key { at, looks: None, .. }
            | Screen::KeyDetails { at, looks: None, .. }
            | Screen::DeleteKey { at, looks: None, .. } => Some(Work::Look { path: path(), place: place(*at)? }),
            Screen::Trying { at, from: number, to, .. } => {
                Some(Work::Try { path: path(), name: self.keys.name(*at), number: *number, to: *to, from })
            }
            Screen::Tried { at, number, is_sending: true } => {
                let what = What::Numbered { path: path(), name: self.keys.name(*at), number: *number };
                Some(send(what, How::Held))
            }
            Screen::Sending { what, how } => {
                let what = match what {
                    Wanted::Named(name) => What::Named { path: path(), name: name.clone() },
                    Wanted::Given(signal) => What::Given(signal.clone()),
                };
                Some(send(what, *how))
            }
            Screen::Asked(Asked::List { name, from }) => {
                Some(Work::List { path: path(), name: name.clone(), from: *from })
            }
            Screen::Asked(Asked::Libraries { from }) => Some(Work::Libraries { from: *from }),
            Screen::Asked(Asked::Edit(revision)) => {
                let Keys::Asked(edit) = &self.keys else { return None };
                Some(Work::Edit { path: path(), edit: edit.clone(), revision: Some(*revision) })
            }
            _ => None,
        }
    }

    fn writes(&self, write: Write, name: &Line) -> Option<Work> {
        let path = self.path.clone();
        let new = Self::new_path(name);
        let edit = |edit| Work::Edit { path: self.path.clone(), edit, revision: None };
        Some(match (write, &self.keys) {
            (Write::New(Source::Learned), Keys::Learned(learned)) => {
                Work::Save { to: To::New(new), learned: learned.clone() }
            }
            (Write::Learned, Keys::Learned(learned)) => Work::Save { to: To::Path(path), learned: learned.clone() },
            (Write::New(Source::Library { at, number }), keys) => {
                Work::Collect { path, name: keys.name(at), number, to: new }
            }
            (Write::Rename { at }, _) => edit(Edit::Rename { which: Which::At(at), name: name.clone() }),
            (Write::Delete { at }, _) => edit(Edit::Delete { which: Which::At(at) }),
            (Write::Move { from, to }, _) => edit(Edit::Move { which: Which::At(from), to }),
            (Write::Carrier { at, frequency }, _) => edit(Edit::Carrier { which: Which::At(at), frequency }),
            _ => return None,
        })
    }

    fn new_path(name: &Line) -> Line {
        Line::from_format(format_args!("{FOLDER}/{}{REMOTE}", name.as_str()))
    }

    /// A work came to its end.
    pub fn over(&mut self) -> Step {
        match &mut self.screen {
            Screen::Root { waits: waits @ None, .. } => {
                *waits = Some(false);
                Change::Moved.into()
            }
            Screen::Opening { then } => {
                let then = *then;
                match (&self.keys, then) {
                    // The file decides what it is.
                    (Keys::Library(_), Goal::Remote | Goal::Keys(_)) => self.go(Goal::Library(0)),
                    _ => self.go(then),
                };
                Change::Opened.into()
            }
            Screen::Naming { is_looked_up, .. } => {
                *is_looked_up = true;
                Change::Stay.into()
            }
            Screen::Names { is_ready, .. } => {
                *is_ready = true;
                Change::Moved.into()
            }
            // There may be more of them than a program wanted.
            Screen::Trying { at, sent, to: Some(_), .. } => {
                let (at, number) = (*at, (*sent).max(1));
                self.opened(Screen::Tried { at, number, is_sending: false })
            }
            Screen::Trying { at, .. } => {
                let at = *at;
                self.opened(Screen::NoneWorked { at })
            }
            // All that a program wanted to hear is there.
            Screen::Learn { sent: Sent::Nothing, .. } if self.most.is_some() => {
                self.opened(Screen::Learned { selected: 0 })
            }
            Screen::Sending { .. } => self.opened(Screen::Sent { is_stopped: false }),
            Screen::Options { selected, is_looking: true } if self.has_module == Some(true) => {
                let (heading, body) = (words::MODULE_THERE.into(), words::NOTHING.into());
                let then = Goal::Options(*selected);
                self.opened(Screen::Done { heading, body, then })
            }
            Screen::Options { is_looking, .. } => {
                *is_looking = false;
                Change::Moved.into()
            }
            Screen::Asked(asked) => {
                let heading = match asked {
                    Asked::List { .. } | Asked::Libraries { .. } => words::READ,
                    Asked::Edit(_) => words::SAVED,
                };
                let (heading, body) = (heading.into(), words::NOTHING.into());
                self.opened(Screen::Done { heading, body, then: Goal::Leave })
            }
            Screen::Writing(write, name) => {
                let (write, name) = (*write, name.clone());
                self.written(write, &name)
            }
            _ => Change::Stay.into(),
        }
    }

    fn written(&mut self, write: Write, name: &Line) -> Step {
        let (heading, body, then) = match write {
            Write::New(source) => {
                self.path = Self::new_path(name);
                if source == Source::Learned {
                    self.from = self.out(0);
                }
                (words::SAVED, words::IN_REMOTES, Goal::Remote)
            }
            Write::Learned => {
                let purpose = if let Keys::Learned(learned) = &self.keys { learned.purpose() } else { Purpose::Add };
                if self.from == self.out(ROOT) {
                    // Nothing waits there any more.
                    self.from = self.out(0);
                }
                let then = if let Purpose::Replace(at) = purpose { Goal::Key(at) } else { Goal::Remote };
                (words::SAVED, words::NOTHING, then)
            }
            Write::Rename { at } => (words::RENAMED, words::NOTHING, Goal::Key(at)),
            Write::Delete { at } => (words::DELETED, words::NOTHING, Goal::EditKeys(at)),
            Write::Move { to, .. } => return self.reopen(Goal::Order(to)),
            Write::Carrier { at, .. } => return self.reopen(Goal::Key(at)),
        };
        self.opened(Screen::Done { heading: heading.into(), body: body.into(), then })
    }

    /// The screen that all areas share, when the card is why something failed. What is open stays under it.
    fn card(&self, code: ProblemCode) -> Option<Step> {
        let trouble = CardTrouble::of(code)?;
        Some(Step::Card(match self.library() {
            Some(library) => trouble.titled(Title::Ours(library.words.into())),
            None if self.path.as_str().is_empty() => trouble,
            None => trouble.titled(Title::Theirs(Line::of(self.stem()))),
        }))
    }

    /// A work did not come to its end. The person goes back to where nothing is lost.
    pub fn fail(&mut self, work: &Work, code: ProblemCode) -> Step {
        let trouble = self.trouble.take().unwrap_or(Reason::of(code).into());
        if let Screen::Root { waits: waits @ None, .. } = &mut self.screen {
            *waits = Some(false);
            return Change::Moved.into();
        }
        if let Screen::Naming { is_looked_up, .. } = &mut self.screen {
            *is_looked_up = true;
            return Change::Stay.into();
        }
        if let Screen::Pad { .. } | Screen::Climate { .. } | Screen::Keys { .. } = &self.screen {
            // Nothing says that it was sent.
            self.used.button = None;
        }
        if let Some(step) = self.card(code) {
            return step;
        }
        let (words, before) = match &self.screen {
            Screen::Opening { .. } if self.library().is_some() && trouble.reason == Reason::Gone => {
                (words::LIBRARY_MISSING, self.from)
            }
            Screen::Opening { .. } => (words::DOES_NOT_OPEN, self.from),
            Screen::Learn { sent: Sent::Now, .. } => (words::NOT_SENT, Goal::Learn),
            Screen::Learn { .. } => (words::NOT_READ, if self.keys.count() > 0 { Goal::Learned } else { self.from }),
            Screen::Names { source, .. } => (words::NOT_SAVED, Self::made_of(*source)),
            Screen::Writing(write, name) => {
                let heading = match write {
                    Write::New(_) | Write::Learned => words::NOT_SAVED,
                    Write::Delete { .. } => words::NOT_DELETED,
                    Write::Rename { .. } | Write::Move { .. } | Write::Carrier { .. } => words::NOTHING_CHANGED,
                };
                // Of what is known now it would go wrong again.
                let is_unsaid = trouble.reason == Reason::Unsaid;
                let (before, again) = (self.before(*write), is_unsaid.then(|| (*write, name.clone())));
                return self.opened(Screen::Problem {
                    heading: Heading::Words(heading.into()),
                    trouble,
                    before,
                    again,
                });
            }
            Screen::Pad { .. } | Screen::Climate { .. } | Screen::Keys { .. } => {
                let before =
                    if let Screen::Keys { selected, .. } = &self.screen { Goal::Keys(*selected) } else { Goal::Remote };
                (words::NOT_SENT, before)
            }
            Screen::Key { at, .. } => (words::NOT_SENT, Goal::Key(*at)),
            Screen::KeyDetails { at, .. } | Screen::DeleteKey { at, .. } => (words::NOT_READ, Goal::Key(*at)),
            Screen::Trying { at, .. } => (words::NOT_SENT, Goal::Library(*at)),
            Screen::Tried { at, number, .. } => (words::NOT_SENT, Goal::Tried { at: *at, number: *number }),
            Screen::Sending { .. } => (words::NOT_SENT, Goal::Leave),
            Screen::Asked(Asked::List { .. } | Asked::Libraries { .. }) => (words::NOT_READ, Goal::Leave),
            Screen::Asked(Asked::Edit(_)) => match self.keys {
                Keys::Asked(Edit::Insert { .. }) => (words::NOT_SAVED, Goal::Leave),
                _ => (words::NOTHING_CHANGED, Goal::Leave),
            },
            _ => return Change::Stay.into(),
        };
        let at = match (work, &self.keys) {
            (Work::Send { what: What::Saved { place, .. }, .. }, Keys::Saved(names)) => (0..self.keys.count())
                .find(|at| matches!(names.mark(*at), Some(Mark::Signal { place: own, .. }) if own == *place)),
            _ => None,
        };
        let is_broken = matches!(trouble.reason, Reason::Damaged | Reason::NotSendable | Reason::TooLong);
        let words = if let Reason::NoPower(_) = trouble.reason { words::NO_POWER } else { words };
        let heading = at.filter(|_| is_broken).map_or(Heading::Words(words.into()), Heading::Damaged);
        self.opened(Screen::Problem { heading, trouble, before, again: None })
    }
}

/// The next choice, or the one before. It goes round.
fn beside<C: Choice>(now: C, key: Key) -> C {
    let count = C::ALL.len();
    let at = C::ALL.iter().position(|choice| *choice == now).unwrap_or(0);
    C::ALL[(at + if key == Key::Left { count - 1 } else { 1 }) % count]
}
