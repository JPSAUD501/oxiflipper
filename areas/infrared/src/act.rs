// SPDX-License-Identifier: GPL-3.0-only

//! What the keys and the works have in common in all parts: where each screen leads, and what a remote offers.

use oxiflipper_design::{Alphabet, Key, Keyboard, LONGEST, Line, Scroll, Touch, Typing, is_same_name, within};
use oxiflipper_infrared::Message;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Around, CardTrouble, Change, Choice, Kinds, Language, Step, Target, Thing, Title};

use crate::{
    ASSETS, FOLDER, Infrared, Options, REMOTE, Reason, Trouble,
    button::{Button, Climate, Kind, Mode},
    keys::{Heard, Keys, Learned, Mark, Names, Purpose, Slot, State},
    screen::{
        Again, Asked, Does, EditRow, Goal, HORIZONTAL, Heading, KeyRow, KeysRow, LIBRARIES, Layer, Library, Models,
        Naming, Pressed, ROOT, SECOND, Screen, Sent, Source, TriedRow, Used, VERTICAL, Write,
    },
    words,
    work::{Edit, How, What, Work},
};

/// A name that a new button may get.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    /// The one that it has now, which is what a library calls it.
    Own,
    Button(Button),
    Climate(Climate),
    Type,
    /// It only gets a number.
    NoName,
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
    pub fn unnamed(&self, what: Naming) -> Option<(Kind, Message)> {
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

    /// What a held OK sends: how to turn it off, which is what most people take a remote for. A lamp has that on an
    /// arrow, and so do the other pages of a pad.
    pub fn turns_off(&self) -> Option<(Button, usize)> {
        let all = match &self.screen {
            Screen::Climate { .. } => [Button::Off, Button::TurnOff, Button::Power],
            Screen::Pad { layer: Layer::First, .. }
                if self.keys.first(HORIZONTAL).is_none_or(|[one, _]| one != Button::TurnOff) =>
            {
                [Button::Power, Button::Off, Button::TurnOff]
            }
            _ => return None,
        };
        all.into_iter().find_map(|button| Some((button, self.keys.find(button)?)))
    }

    /// Goes to a screen from before.
    pub fn go(&mut self, goal: Goal) -> Step {
        let nothing = Sent::Nothing;
        self.screen = match goal {
            Goal::Leave => return Step::Leave,
            // What waits is still there for whoever comes back from it.
            Goal::Root(selected) => {
                let count = if selected == ROOT { self.keys.count() } else { 0 };
                Screen::Root { selected, waits: (count > 0).then_some(count) }
            }
            Goal::Kinds => Self::kinds(if let Keys::Learned(learned) = &self.keys { learned.kind() } else { Kind::Tv }),
            Goal::Learn => Self::listen(if let Keys::Learned(learned) = &self.keys { learned.next() } else { 0 }),
            Goal::Learned => Screen::Learned { selected: 0 },
            Goal::Remote => self.remote(),
            Goal::Rest => return self.teach(Learned::more_for),
            Goal::Keys(selected) => Screen::Keys { selected, sent: nothing },
            Goal::Details => Screen::Details { scroll: Scroll::default() },
            Goal::Edit(selected) => Screen::Edit { selected },
            Goal::EditKeys(at) => Screen::EditKeys { selected: within(at, self.keys.count()) },
            Goal::Order(at) => Screen::Order { selected: within(at, self.keys.count()), carried: None },
            Goal::Key(at) => Screen::Key { at, selected: 0, is_sending: false, looks: None },
            Goal::Universal(selected) => Screen::Universal { selected },
            Goal::Library(selected) => Screen::Library { selected },
            Goal::Options(selected) => Screen::Options { selected, is_looking: false },
            Goal::Tried { at, number } => Self::tried(at, number, Models::default()),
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

    pub const fn tried(at: usize, number: u32, models: Models) -> Screen {
        Screen::Tried { at, number, selected: 0, is_sending: false, models }
    }

    pub fn opened(&mut self, screen: Screen) -> Step {
        self.screen = screen;
        Change::Opened.into()
    }

    /// Out of what was begun on the first screen, if it was.
    const fn out(&self, row: usize) -> Goal {
        if self.is_rooted { Goal::Root(row) } else { Goal::Leave }
    }

    /// What waits has a row, and whoever comes back from it is still there while it is counted.
    pub const fn root_rows(selected: usize, waits: Option<usize>) -> usize {
        ROOT + match waits {
            Some(count) => (count > 0) as usize,
            None => (selected == ROOT) as usize,
        }
    }

    /// Nobody found anything that waits.
    pub fn nothing_waits(&mut self) {
        if let Screen::Root { selected, waits: waits @ None } = &mut self.screen {
            (*selected, *waits) = ((*selected).min(ROOT - 1), Some(0));
        }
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
            Screen::SavedSome => return self.reopen(Goal::Remote),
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
            Screen::EditKeys { .. } => EditRow::Button.goal(),
            // What is carried goes back to its place.
            Screen::Order { carried: Some(from), .. } => {
                self.screen = Screen::Order { selected: *from, carried: None };
                return Change::Moved.into();
            }
            Screen::Order { .. } => EditRow::Order.goal(),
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

    /// Out of what went on, to where nothing but reading begins by itself.
    pub fn cut_short(&mut self) -> Step {
        if let Screen::Trying { at, sent, models, .. } = &self.screen
            && self.signals(*at) == 0
        {
            self.screen = Self::tried(*at, (*sent).max(1), models.until(*sent));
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
    pub fn learn(&mut self, learned: Learned) {
        (self.keys, self.used) = (Keys::Learned(learned), Used::default());
        self.session = self.session.wrapping_add(1);
    }

    /// More buttons for the remote that is open, or another signal for one of them.
    pub fn teach(&mut self, learned: impl FnOnce(&Names) -> Learned) -> Step {
        let Some(learned) = self.keys.names().map(learned) else { return Change::Stay.into() };
        let next = learned.next();
        self.learn(learned);
        self.opened(Self::listen(next))
    }

    /// The names that a button may get, by their row.
    pub fn offer(&self, what: Naming, row: usize) -> Option<Offer> {
        let named = |learned: &Learned| {
            let climates = learned.free_climates().filter(|_| learned.kind() == Kind::Air).map(Offer::Climate);
            let (own, no_name) = match what {
                Naming::New(at) => ((!learned.has_no_name(at)).then_some(Offer::Own), Some(Offer::NoName)),
                Naming::Key(_) | Naming::Remote(_) => (None, None),
            };
            let common = learned.free_buttons().map(Offer::Button).chain(climates);
            own.into_iter().chain(common).chain([Offer::Type]).chain(no_name).nth(row)
        };
        match (&self.keys, what) {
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

    /// For the name of a button.
    pub fn no_name() -> Keyboard {
        Keyboard::new(Alphabet::Name, LONGEST)
    }

    /// With this name on it, or none when it is longer than one that can be typed.
    pub fn keyboard_for(name: &Line) -> Option<Keyboard> {
        Self::no_name().with_text(name.as_str())
    }

    /// The names that a new remote may get at first: what it is for, and where it is.
    pub fn offers(&self, source: Source, language: Language) -> [Line; 1 + words::PLACES.len()] {
        let ours = match (source, &self.keys) {
            (Source::Learned, Keys::Learned(learned)) => Some(learned.kind().file()),
            _ => self.library().map(|library| match library.kind {
                Kind::Any => library.words,
                kind => kind.file(),
            }),
        };
        let kind = ours.map_or(self.stem(), |words| words.of(language));
        // In English it comes after the place, and only a name keeps its capital: "Bedroom air", and "Bedroom TV".
        let is_name = ours.is_none() || kind.bytes().skip(1).any(|letter| !letter.is_ascii_lowercase());
        let mut rest = kind.chars();
        let inside = match rest.next() {
            Some(first) if language == Language::English && !is_name => {
                Line::from_format(format_args!("{}{}", first.to_ascii_lowercase(), rest.as_str()))
            }
            _ => Line::of(kind),
        };
        core::array::from_fn(|at| match at.checked_sub(1).and_then(|at| words::PLACES.get(at)) {
            Some(place) => words::with(*place, inside.as_str(), language),
            None => Line::of(kind),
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

    /// The keys of the keyboard, when it is on. `typed` gets the name, once it is whole.
    pub fn type_in(
        &mut self,
        touch: Touch,
        is_ok: bool,
        around: &Around<'_, '_, Options>,
        typed: fn(&mut Self, Naming, &Line) -> Step,
    ) -> Option<Step> {
        let turn = around.settings().turn;
        let Screen::Typing { what, keyboard } = &mut self.screen else { return None };
        let what = *what;
        Some(match keyboard.touch(touch, is_ok, turn, around.now) {
            Typing::Going => Change::Moved.into(),
            Typing::Left => self.back(),
            Typing::Saved => {
                let name = Line::of(keyboard.text());
                typed(self, what, &name)
            }
        })
    }

    /// Puts a free name in the place of the one that was typed, when that is taken. It says whether it did.
    pub fn corrects(&mut self, name: &Line, free: Option<&Line>) -> bool {
        match (free, &mut self.screen) {
            (Some(free), Screen::Typing { keyboard, .. }) if free != name => {
                keyboard.offer(free.as_str());
                true
            }
            _ => false,
        }
    }

    /// The person typed what a new remote is called.
    pub fn named(&mut self, source: Source, name: &Line) -> Step {
        self.opened(Screen::Writing(Write::New(source), name.clone()))
    }

    /// OK on what a new remote may be called.
    pub fn takes_name(&mut self, language: Language) -> Step {
        // Nobody sees yet which ones are free.
        let Screen::Names { source, selected, made, taken, is_ready: true } = &self.screen else {
            return Change::Stay.into();
        };
        let (source, selected, made, taken) = (*source, *selected, made.clone(), *taken);
        let name = self.free_offers(source, &made, taken, language).nth(selected);
        match name {
            Some(name) => self.named(source, &name),
            None => {
                let keyboard = Self::keyboard("").with_suggestion(made.as_str());
                self.opened(Screen::Typing { what: Naming::Remote(source), keyboard })
            }
        }
    }

    /// A remote that is saved has this name, which may be one that is offered.
    pub fn is_taken(&mut self, name: &Line, language: Language) {
        let Screen::Names { source, .. } = self.screen else { return };
        let offers = self.offers(source, language);
        let bit = offers.iter().position(|offer| is_same_name(offer.as_str(), name.as_str()));
        if let (Some(bit), Screen::Names { taken, .. }) = (bit, &mut self.screen) {
            *taken |= 1 << bit;
        }
    }

    /// The name that the person gave a new remote is taken, and this one is not.
    pub fn is_free(&mut self, name: &Line) -> Step {
        let Screen::Writing(Write::New(source), _) = self.screen else { return Change::Stay.into() };
        let mut keyboard = Self::keyboard(name.as_str());
        keyboard.offer(name.as_str());
        self.opened(Screen::Typing { what: Naming::Remote(source), keyboard })
    }

    /// How many rows there are to choose a name for a new remote from.
    pub fn name_rows(made: &Line, taken: u8) -> usize {
        usize::from(!made.as_str().is_empty()) + words::PLACES.len() + 2 - taken.count_ones() as usize
    }

    /// An arrow on a screen that every part has.
    pub fn arrow_any(&mut self, touch: Touch) -> Step {
        match &mut self.screen {
            Screen::Why { scroll, .. } => scroll.touch(touch),
            Screen::Problem { heading: Heading::Damaged(_), .. } if touch == Touch::Press(Key::Down) => {
                return self.tells_why();
            }
            _ => {}
        }
        Change::Stay.into()
    }

    fn tells_why(&mut self) -> Step {
        let Screen::Problem { trouble, before, .. } = self.screen else { return Change::Stay.into() };
        self.opened(Screen::Why { trouble, before, scroll: Scroll::default() })
    }

    /// OK on a screen that every part has.
    pub fn ok_any(&mut self) -> Step {
        match &self.screen {
            Screen::Problem { again: Some(Again::Save(write, name)), .. } => {
                let screen = Screen::Writing(*write, name.clone());
                self.opened(screen)
            }
            Screen::Problem { again: Some(Again::Send { key, at }), before, .. } => {
                let (key, at, before) = (*key, *at, *before);
                self.go(before);
                self.sends_again(key, at)
            }
            Screen::Problem { again: Some(Again::Name(what, name)), .. } => {
                let keyboard = match what {
                    Naming::Remote(_) => Self::keyboard(name.as_str()),
                    Naming::New(_) | Naming::Key(_) => Self::keyboard_for(name).unwrap_or_else(Self::no_name),
                };
                let what = *what;
                self.opened(Screen::Typing { what, keyboard })
            }
            Screen::Problem { heading: Heading::Damaged(at), .. } => {
                let at = *at;
                self.teach(|names| Learned::again(names, at))
            }
            // Nothing is sent by that alone: the next key does it.
            Screen::Problem { trouble: Trouble { reason: Reason::PinInUse, .. }, before, .. } => {
                let before = *before;
                self.takes_over = true;
                self.go(before)
            }
            Screen::Problem { .. } if self.is_library_missing() => self.back(),
            Screen::Problem { trouble: Trouble { line: Some(_), .. }, .. } => self.tells_why(),
            _ => Change::Stay.into(),
        }
    }

    /// One whole command, as the arrow gave before it. What OK sends for as long as it is down goes out once.
    fn sends_again(&mut self, key: Key, at: usize) -> Step {
        match &mut self.screen {
            Screen::Pad { pressed, .. } => *pressed = Some(Pressed { key, at, is_held: false }),
            Screen::Climate { pressed, .. } => *pressed = Some(Pressed { key, at, is_held: false }),
            _ => return Change::Returned.into(),
        }
        self.used.button = Some(at);
        Change::Sent.into()
    }

    /// OK on what was learned.
    pub fn ok_learned(&mut self) -> Step {
        let (Screen::Learned { selected }, Keys::Learned(learned)) = (&self.screen, &self.keys) else {
            return Change::Stay.into();
        };
        let selected = *selected;
        match (selected, learned.purpose()) {
            (0, Purpose::New) => self.opened(Infrared::names(Source::Learned)),
            (0, _) => self.opened(Screen::Writing(Write::Learned, Line::default())),
            (1, _) => {
                let remote = self.remote();
                self.opened(remote)
            }
            _ => {
                let next = learned.next();
                // From here on it is for the person.
                self.most = None;
                self.opened(Infrared::listen(next))
            }
        }
    }

    pub fn let_go(&mut self) -> Step {
        match &mut self.screen {
            Screen::Pad { pressed, .. } => *pressed = None,
            Screen::Learn { sent, .. } | Screen::Keys { sent, .. } if *sent == Sent::Now => *sent = Sent::Done,
            Screen::Key { is_sending: is_sending @ true, .. } => *is_sending = false,
            // It worked or it did not, and mostly the first one.
            Screen::Tried { is_sending: is_sending @ true, selected, .. } => {
                (*is_sending, *selected) = (false, TriedRow::Save as usize);
            }
            _ => return Change::Stay.into(),
        }
        Change::Moved.into()
    }

    pub fn turn_favorite(&mut self, around: &mut Around<'_, '_, Options>) -> Step {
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
                    _ => EditRow::Favorite.goal(),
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

    // What is done.

    pub fn sends(&self, what: What, how: How) -> Work {
        Work::Send { what, how, from: self.through }
    }

    pub fn saves(&self, edit: Edit) -> Work {
        Work::Edit { path: self.path.clone(), edit, revision: None }
    }

    pub fn new_path(name: &Line) -> Line {
        Line::from_format(format_args!("{FOLDER}/{}{REMOTE}", name.as_str()))
    }

    /// A work came to its end.
    pub fn over(&mut self) -> Step {
        match &mut self.screen {
            Screen::Root { waits: None, .. } => {
                self.nothing_waits();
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
            Screen::Trying { at, sent, to: Some(_), models, .. } => {
                let tried = Self::tried(*at, (*sent).max(1), models.until(*sent));
                self.opened(tried)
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
                if source != Source::Learned {
                    return self.opened(Screen::SavedSome);
                }
                self.from = self.out(0);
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
        let mut trouble = self.trouble.take().unwrap_or(Reason::of(code).into());
        if let Screen::Root { waits: None, .. } = self.screen {
            self.nothing_waits();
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
            Screen::Learn { .. } => {
                let before = if self.keys.count() > 0 { Goal::Learned } else { self.from };
                if (trouble.reason, code) == (Reason::Unsaid, ProblemCode::Failed) {
                    trouble = Reason::NoEar.into();
                    (words::NOT_LISTENING, before)
                } else {
                    (words::NOT_READ, before)
                }
            }
            Screen::Names { source, .. } => (words::NOT_SAVED, Self::made_of(*source)),
            Screen::Writing(write, name) => {
                let heading = match write {
                    Write::New(_) | Write::Learned => words::NOT_SAVED,
                    Write::Delete { .. } => words::NOT_DELETED,
                    Write::Rename { .. } | Write::Move { .. } | Write::Carrier { .. } => words::NOTHING_CHANGED,
                };
                let naming = match *write {
                    Write::New(source) => Some(Naming::Remote(source)),
                    Write::Rename { at } => Some(Naming::Key(at)),
                    _ => None,
                };
                let (heading, again) = match (trouble.reason, naming) {
                    (Reason::Unsaid, _) => (heading, Some(Again::Save(*write, name.clone()))),
                    (Reason::Taken, Some(what)) => (words::IN_USE, Some(Again::Name(what, name.clone()))),
                    // Of what is known now it would go wrong again.
                    _ => (heading, None),
                };
                let before = self.before(*write);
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
            Screen::KeyDetails { at, .. } => (words::NOT_READ, Goal::Key(*at)),
            Screen::Trying { at, .. } => (words::NOT_SENT, Goal::Library(*at)),
            Screen::Tried { at, number, .. } => (words::NOT_SENT, Goal::Tried { at: *at, number: *number }),
            Screen::Sending { .. } => (words::NOT_SENT, Goal::Leave),
            Screen::Asked(Asked::List { .. } | Asked::Libraries { .. }) => (words::NOT_READ, Goal::Leave),
            Screen::Asked(Asked::Edit(_)) => match self.keys {
                Keys::Asked(Edit::Insert { .. }) => (words::NOT_SAVED, Goal::Leave),
                _ if trouble.reason == Reason::Changed => (words::NOT_SAVED, Goal::Leave),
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
        let words = match trouble.reason {
            Reason::NoPower(_) => words::NO_POWER,
            Reason::Gone if self.library().is_none() => words::NOT_FOUND,
            _ => words,
        };
        let heading = at.filter(|_| is_broken).map_or(Heading::Words(words.into()), Heading::Damaged);
        // What goes out for as long as OK is down is not begun from here: nobody would hold it.
        let again = match (&self.screen, trouble.reason) {
            (
                Screen::Pad { pressed: Some(Pressed { key, at, .. }), .. }
                | Screen::Climate { pressed: Some(Pressed { key, at, .. }), .. },
                Reason::Late,
            ) => Some(Again::Send { key: *key, at: *at }),
            _ => None,
        };
        self.opened(Screen::Problem { heading, trouble, before, again })
    }
}

/// The next choice, or the one before. It goes round.
pub(crate) fn beside<C: Choice>(now: C, key: Key) -> C {
    let count = C::ALL.len();
    let at = C::ALL.iter().position(|choice| *choice == now).unwrap_or(0);
    C::ALL[(at + if key == Key::Left { count - 1 } else { 1 }) % count]
}
