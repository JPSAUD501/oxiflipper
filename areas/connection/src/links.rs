// SPDX-License-Identifier: GPL-3.0-only

//! Who is let in: the list, all about one of them, and the way to forget it.

use oxiflipper_design::{
    Action, Content, Detail, Details, Fact, Icon, Key, Label, List, Message, Name, Picture, Question, Row, Scroll,
    Signal, Text, Touch, Turn, View, step, within,
};
use oxiflipper_ports::{LinkWay, PEER_NAME, PeerKind, Stack, Which};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{
    Both, Change, Choice, Ending, Language, Nature, NoOptions, Says, Settings, Shown, Sight, Spot, settings::ByCable,
    words::common,
};

use crate::{
    Found, Next, Thing, Work,
    radio::Radio,
    record::Record,
    words::{
        BLUETOOTH, BY_CABLE, COMPUTER, CONNECTION, FORGET, FORGET_IT, FORGET_THEM, FORGETTING, HISTORY, KEEP, OPENING,
        name_or, paired,
    },
};

const NOW: Both = Both("Now", "Agora");
const FORGET_ALL: Both = Both("Forget all", "Esquecer todos");
const BY: Both = Both("By", "Por");
const CABLE: Both = Both("Cable", "Cabo");
const SEEN: Both = Both("Last seen", "Visto");
const NOT_FORGOTTEN: Both = Both("Not forgotten", "Não esqueceu");
const STILL_IN: Both = Both("It can still get in", "Ainda consegue entrar");
const ALL_STILL_IN: Both = Both("They can still get in", "Ainda conseguem entrar");

const HOW_TO: Both = Both("How to pair", "Como parear");
const PHONE: Both = Both("Phone", "Celular");
const PROGRAM: Both = Both("Plug in the cable and open the program", "Ligue o cabo e abra o programa");
const THIS_FLIPPER: Both = Both("This Flipper", "Este Flipper");

/// Eight programs, as many phones as the second core keeps, and what is on the cable.
const MOST: usize = 41;

/// The row of the first thing to do with one of them, after what is only there to be read.
const FIRST_TO_DO: usize = 2;

pub(crate) struct Links {
    things: [Option<Thing>; MOST],
    stack: Option<Stack>,
    page: Page,
    /// The person came for one of them, so Back from there leaves.
    is_alone: bool,
}

enum Page {
    /// Whoever is let in is on the way here.
    Opening(Goal),
    List {
        selected: usize,
        /// What came of the last thing that was done here.
        said: Option<Signal>,
    },
    Thing {
        at: usize,
        selected: usize,
    },
    /// This one, or all of them.
    Forget {
        at: Option<usize>,
        selected: usize,
    },
    Forgetting {
        at: Option<usize>,
    },
    /// It did not work, so whoever it was can still get in.
    NotForgotten {
        at: Option<usize>,
    },
    HowTo(Scroll),
}

/// Where to be once the things are here.
#[derive(Clone)]
pub(crate) enum Goal {
    Row(usize),
    ByCable,
    /// All about the one with this name, on this row.
    Thing {
        name: Text<PEER_NAME>,
        selected: usize,
    },
    /// The question whether to forget the one with this name.
    Forget(Text<PEER_NAME>),
}

/// Where another screen of this area goes back to.
pub(crate) struct Origin {
    pub goal: Goal,
    pub is_alone: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Bluetooth,
    Thing(usize),
    ByCable,
    History,
    ForgetAll,
    /// In the place of the first one until there is one, and the last row after that.
    HowTo,
}

/// What the person looks at, wherever it is in the list by now.
enum On {
    Thing(u32),
    Row(Kind),
    /// The place of the first one, while there is none.
    Nobody,
}

/// The rows of one of them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum About {
    Way,
    Seen,
    History,
    Forget,
}

impl Links {
    pub fn at(Origin { goal, is_alone }: Origin) -> Self {
        Self { things: [const { None }; MOST], stack: None, page: Page::Opening(goal), is_alone }
    }

    fn count(&self) -> usize {
        self.things.iter().flatten().count()
    }

    fn thing(&self, at: usize) -> Option<&Thing> {
        self.things.get(at)?.as_ref()
    }

    fn find(&self, name: &str) -> Option<usize> {
        self.things.iter().flatten().position(|thing| thing.name.as_str() == name)
    }

    fn rows(&self) -> usize {
        match self.count() {
            0 => 4,
            count => count + 5,
        }
    }

    fn kind(&self, row: usize) -> Kind {
        let count = self.count();
        let after = (row + 1).saturating_sub(1 + count.max(1));
        match (row, after) {
            (0, _) => Kind::Bluetooth,
            (_, 0) if count == 0 => Kind::HowTo,
            (_, 0) => Kind::Thing(row - 1),
            (_, 1) => Kind::ByCable,
            (_, 2) => Kind::History,
            (_, 3) => Kind::ForgetAll,
            _ => Kind::HowTo,
        }
    }

    fn row(&self, kind: Kind) -> usize {
        (0..self.rows()).find(|row| self.kind(*row) == kind).unwrap_or_default()
    }

    /// Whether there is a Bluetooth to turn on. Nobody knows it before the second core said so.
    fn has_bluetooth(&self) -> bool {
        self.stack.is_none_or(|stack| stack.found.is_some() && stack.is_fit)
    }

    /// The person is where they wanted to go, or as close to that as there still is.
    fn arrive(&mut self) {
        let Page::Opening(goal) = &self.page else { return };
        let list = |selected| Page::List { selected, said: None };
        self.page = match goal {
            Goal::Row(row) => list(within(*row, self.rows())),
            Goal::ByCable => list(self.row(Kind::ByCable)),
            Goal::Thing { name, selected } => match self.find(name.as_str()) {
                Some(at) => Page::Thing { at, selected: *selected },
                // One that may be here only because the cable needs no yes is not in the list.
                None if name.as_str().is_empty() => list(self.row(Kind::ByCable)),
                None => list(0),
            },
            Goal::Forget(name) => match self.find(name.as_str()) {
                Some(at) => Page::Forget { at: Some(at), selected: 0 },
                None => list(self.row(Kind::ByCable)),
            },
        };
        self.is_alone &= matches!(self.page, Page::Thing { .. } | Page::Forget { .. });
    }

    fn abouts(thing: &Thing) -> &'static [About] {
        match thing.kind {
            PeerKind::Program => &[About::Way, About::Seen, About::History, About::Forget],
            _ => &[About::Way, About::Seen, About::Forget],
        }
    }

    pub fn nature(&self) -> Nature {
        let is_only_for_person = match self.page {
            Page::List { selected, .. } => {
                matches!(self.kind(within(selected, self.rows())), Kind::ByCable | Kind::ForgetAll)
            }
            Page::Thing { .. } | Page::NotForgotten { .. } => true,
            Page::Forget { selected, .. } => selected == 1,
            Page::Opening(_) | Page::Forgetting { .. } | Page::HowTo(_) => false,
        };
        let says = match self.page {
            Page::Forgetting { .. } => Says::Signal(Signal::Working),
            Page::List { said: Some(said), .. } => Says::Signal(said),
            Page::NotForgotten { .. } => Says::Signal(Signal::Failed),
            _ => Says::Nothing,
        };
        Nature { says, is_awaited: matches!(self.page, Page::Forgetting { .. }), is_only_for_person, ..Nature::STILL }
    }

    pub fn work(&self) -> Option<Work> {
        match self.page {
            Page::Opening(_)
            | Page::List { .. }
            | Page::Thing { .. }
            | Page::Forget { .. }
            | Page::NotForgotten { .. }
            | Page::HowTo(_) => Some(Work::Look),
            Page::Forgetting { at: None } => Some(Work::Forget(Which::All)),
            Page::Forgetting { at: Some(at) } => self.thing(at).map(|thing| Work::Forget(Which::One(thing.id))),
        }
    }

    pub fn heard(&mut self, found: Found) -> Change {
        let on = self.on();
        match found {
            Found::Stack(stack) => self.stack = Some(stack),
            Found::Thing { at, thing } => self.put(at, thing),
            Found::Things(count) => {
                self.things.iter_mut().skip(count).for_each(|place| *place = None);
                if matches!(self.page, Page::Opening(_)) {
                    self.arrive();
                    return Change::Opened;
                }
            }
            Found::Count(_) | Found::Did(_) => {}
        }
        on.map_or(Change::Stay, |on| self.stay_on(on))
    }

    /// The rest moves on by one, and it leaves the place that it had.
    fn put(&mut self, at: usize, thing: Thing) {
        let is_it = |place: &Option<Thing>| place.as_ref().is_none_or(|had| had.id == thing.id);
        let from = self.things.iter().position(is_it).unwrap_or(MOST - 1);
        if at < MOST {
            self.things[from] = Some(thing);
            if from > at {
                self.things[at..=from].rotate_right(1);
            } else {
                self.things[from..=at].rotate_left(1);
            }
        }
    }

    fn on(&self) -> Option<On> {
        let kind = match self.page {
            Page::List { selected, .. } => self.kind(within(selected, self.rows())),
            Page::Thing { at, .. } | Page::Forget { at: Some(at), .. } | Page::NotForgotten { at: Some(at) } => {
                Kind::Thing(at)
            }
            Page::Forget { at: None, .. } | Page::NotForgotten { at: None } => Kind::ForgetAll,
            Page::Opening(_) | Page::Forgetting { .. } | Page::HowTo(_) => return None,
        };
        Some(match kind {
            Kind::HowTo if self.count() == 0 => On::Nobody,
            Kind::Thing(at) => On::Thing(self.thing(at)?.id),
            kind => On::Row(kind),
        })
    }

    /// The person stays on what they were on. When that is gone, they are on what took its place in the list.
    fn stay_on(&mut self, on: On) -> Change {
        let now = match on {
            On::Thing(id) => self.things.iter().flatten().position(|thing| thing.id == id).map(Kind::Thing),
            On::Row(Kind::ForgetAll) if self.count() == 0 && !matches!(self.page, Page::List { .. }) => None,
            // The first one came.
            On::Nobody if self.count() > 0 => Some(Kind::Thing(0)),
            On::Nobody => Some(Kind::HowTo),
            On::Row(kind) => Some(kind),
        };
        let row = now.map(|kind| self.row(kind));
        let last = self.count().max(1);
        match (&mut self.page, now) {
            (Page::List { selected, .. }, _) => *selected = row.unwrap_or((*selected).min(last)),
            (
                Page::Thing { at, .. } | Page::Forget { at: Some(at), .. } | Page::NotForgotten { at: Some(at) },
                Some(Kind::Thing(now)),
            ) => *at = now,
            (Page::Thing { at, .. } | Page::Forget { at: Some(at), .. } | Page::NotForgotten { at: Some(at) }, _) => {
                self.is_alone = false;
                self.page = Page::List { selected: (*at + 1).min(last), said: None };
                return Change::Returned;
            }
            (Page::Forget { at: None, .. } | Page::NotForgotten { at: None }, None) => {
                self.page = Page::List { selected: self.row(Kind::HowTo), said: None };
                return Change::Returned;
            }
            _ => {}
        }
        Change::Stay
    }

    pub fn over(&mut self, ending: Ending) -> Change {
        let Page::Forgetting { at } = self.page else { return Change::Stay };
        self.is_alone = false;
        // One that is not there any more is what the person wanted.
        if !matches!(ending, Ending::Done | Ending::Failed(ProblemCode::NotFound)) {
            self.page = Page::NotForgotten { at };
            return Change::Opened;
        }
        let selected = match at {
            // On the one that took its place.
            Some(at) => {
                self.things[at] = None;
                self.things[at..].rotate_left(1);
                (at + 1).min(self.count().max(1))
            }
            None => {
                self.things.fill(None);
                self.row(Kind::HowTo)
            }
        };
        self.page = Page::List { selected, said: Some(Signal::Done) };
        Change::Opened
    }

    pub fn stop(&mut self) -> Next {
        match self.page {
            // The person did not wait for the end of it, so nobody knows who is still there.
            Page::Forgetting { at } => {
                self.is_alone = false;
                self.page = Page::Opening(Goal::Row(at.map_or(0, |at| at + 1)));
                Next::Here(Change::Returned)
            }
            // Whoever looks for them gave up, and a list that does not change any more would say what is not so.
            _ => Next::Leaves,
        }
    }

    pub fn touch(&mut self, touch: Touch, is_ok: bool, is_back: bool, settings: &mut Settings) -> Next {
        let rows = self.rows();
        match self.page {
            Page::Opening(_) if is_back => Next::Leaves,
            Page::Opening(_) | Page::Forgetting { .. } => Next::Here(Change::Stay),
            Page::List { .. } if is_back => Next::Leaves,
            Page::List { selected, .. } => {
                let selected = within(selected, rows);
                self.touch_list(selected, touch, is_ok, settings)
            }
            Page::Thing { at, selected } => self.touch_thing(at, selected, touch, is_ok, is_back),
            Page::Forget { at, selected: 1 } | Page::NotForgotten { at } if is_ok => {
                self.page = Page::Forgetting { at };
                Next::Here(Change::Opened)
            }
            // The person came for this question alone.
            Page::Forget { .. } if (is_ok || is_back) && self.is_alone => Next::Leaves,
            Page::NotForgotten { at } if is_back => {
                let selected = at.map_or_else(|| self.row(Kind::ForgetAll), |at| at + 1);
                self.page = Page::List { selected, said: None };
                Next::Here(Change::Returned)
            }
            Page::NotForgotten { .. } => Next::Here(Change::Stay),
            Page::HowTo(_) if is_back => {
                self.page = Page::List { selected: self.row(Kind::HowTo), said: None };
                Next::Here(Change::Returned)
            }
            Page::HowTo(ref scroll) => {
                scroll.touch(touch);
                Next::Here(Change::Stay)
            }
            Page::Forget { at, .. } if is_ok || is_back => {
                self.page = match at {
                    Some(at) => Page::Thing { at, selected: usize::MAX },
                    None => Page::List { selected: self.row(Kind::ForgetAll), said: None },
                };
                Next::Here(Change::Returned)
            }
            Page::Forget { at, selected } => {
                self.page = Page::Forget { at, selected: step(selected, 2, touch) };
                Next::Here(Change::Moved)
            }
        }
    }

    fn touch_list(&mut self, selected: usize, touch: Touch, is_ok: bool, settings: &mut Settings) -> Next {
        // Only as the key goes down: one that stays down would turn it on and off.
        let is_change = is_ok || matches!(touch, Touch::Press(Key::Left | Key::Right));
        let connection = &mut settings.connection;
        let goal = Goal::Row(selected);
        match self.kind(selected) {
            Kind::Bluetooth if is_ok && !self.has_bluetooth() => {
                return Next::Opens(Radio::of(self.stack, Origin { goal, is_alone: false }).into());
            }
            Kind::Bluetooth if is_change && self.has_bluetooth() => {
                connection.bluetooth = !connection.bluetooth;
                if !connection.bluetooth {
                    let all = self.things.iter_mut().flatten();
                    all.filter(|thing| thing.way == LinkWay::Bluetooth).for_each(|thing| thing.is_here = false);
                }
            }
            Kind::ByCable if is_change => {
                connection.by_cable = match connection.by_cable {
                    ByCable::Ask => ByCable::Allow,
                    ByCable::Allow => ByCable::Ask,
                };
            }
            Kind::Thing(at) if is_ok => {
                self.page = Page::Thing { at, selected: FIRST_TO_DO };
                return Next::Here(Change::Opened);
            }
            Kind::HowTo if is_ok => {
                self.page = Page::HowTo(Scroll::default());
                return Next::Here(Change::Opened);
            }
            Kind::History if is_ok => {
                return Next::Opens(Record::new(Text::default(), Some(Origin { goal, is_alone: false })).into());
            }
            Kind::ForgetAll if is_ok => {
                self.page = Page::Forget { at: None, selected: 0 };
                return Next::Here(Change::Opened);
            }
            _ => {
                self.page = Page::List { selected: step(selected, self.rows(), touch), said: None };
                return Next::Here(Change::Moved);
            }
        }
        self.page = Page::List { selected, said: None };
        Next::Here(Change::Moved)
    }

    fn touch_thing(&mut self, at: usize, selected: usize, touch: Touch, is_ok: bool, is_back: bool) -> Next {
        if is_back && self.is_alone {
            return Next::Leaves;
        }
        let Some(thing) = self.thing(at).filter(|_| !is_back) else {
            self.page = Page::List { selected: at + 1, said: None };
            return Next::Here(Change::Returned);
        };
        let abouts = Self::abouts(thing);
        let selected = within(selected, abouts.len());
        match abouts[selected] {
            About::History if is_ok => {
                let goal = Goal::Thing { name: thing.name.clone(), selected };
                let origin = Origin { goal, is_alone: self.is_alone };
                Next::Opens(Record::new(thing.name.clone(), Some(origin)).into())
            }
            About::Forget if is_ok => {
                self.page = Page::Forget { at: Some(at), selected: 0 };
                Next::Here(Change::Opened)
            }
            _ => {
                self.page = Page::Thing { at, selected: step(selected, abouts.len(), touch) };
                Next::Here(Change::Moved)
            }
        }
    }

    /// The way back here, unless something goes on.
    pub fn fold(&self) -> Option<Spot> {
        let list = Spot::new(crate::NAME);
        match &self.page {
            Page::List { selected, .. } => Some(list.on_row(*selected)),
            Page::Thing { at, .. } => {
                let about = oxiflipper_design::Line::of(self.thing(*at)?.name.as_str());
                Some(if self.is_alone { Spot::new("connection.thing") } else { list }.about(about))
            }
            Page::HowTo(_) => Some(list.on_row(self.row(Kind::HowTo))),
            Page::Opening(_) | Page::Forget { .. } | Page::Forgetting { .. } | Page::NotForgotten { .. } => None,
        }
    }

    pub fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let settings = sight.settings;
        let language = settings.language;
        let say = |words: Both| words.of(language);
        match &self.page {
            Page::Opening(goal) => {
                let opening = Content::Loading(say(OPENING));
                match goal {
                    Goal::Thing { name, .. } | Goal::Forget(name) => {
                        to.view("thing", &View::new(title(name.as_str(), language), opening))
                    }
                    Goal::Row(_) | Goal::ByCable => to.view("", &View::new(say(CONNECTION), opening)),
                }
            }
            Page::List { selected, .. } => self.show_list(*selected, to, settings),
            Page::Thing { at, selected } => {
                if let Some(thing) = self.thing(*at) {
                    show_thing(thing, *selected, to, language);
                }
            }
            Page::Forget { at, selected } => {
                let all = paired(self.count(), language);
                let (title, thing) = match at.and_then(|at| self.thing(at)) {
                    Some(thing) => (FORGET_IT, name_or(thing.name.as_str(), COMPUTER, language)),
                    None => (FORGET_THEM, all.as_str()),
                };
                let answers = [Action::press(say(KEEP)), Action::press(say(FORGET))];
                let (thing, selected) = (Name(thing), *selected);
                let question = Question { icon: Icon::Trash, thing, words: "", by: "", answers: &answers, selected };
                to.view("forget", &View::new(say(title), Content::Question(question)));
            }
            Page::Forgetting { at } => {
                let title = match at.and_then(|at| self.thing(at)) {
                    Some(thing) => title(thing.name.as_str(), language),
                    None => say(CONNECTION).into(),
                };
                let back = Some(say(common::STOP));
                to.view("forgetting", &View { back, ..View::new(title, Content::Loading(say(FORGETTING))) });
            }
            Page::NotForgotten { at } => {
                let title = match at.and_then(|at| self.thing(at)) {
                    Some(thing) => title(thing.name.as_str(), language),
                    None => say(CONNECTION).into(),
                };
                show_not_forgotten(title, at.is_none(), to, language);
            }
            Page::HowTo(scroll) => {
                let name = sight.condition().map_or("", |condition| condition.name.as_str());
                show_how_to(name, scroll, to, language);
            }
        }
    }

    fn show_list(&self, selected: usize, to: &mut Shown<'_>, settings: &Settings) {
        let say = |words: Both| words.of(settings.language);
        let (open, change) = (Action::press(say(common::OPEN)), Action::press(say(common::CHANGE)));
        let is_upright = settings.turn == Turn::Portrait;
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            show(match self.kind(at) {
                Kind::Bluetooth => {
                    let is_on = settings.connection.bluetooth && self.has_bluetooth();
                    Row::new(say(BLUETOOTH), change).detail(Detail::Switch(is_on))
                }
                Kind::Thing(at) => {
                    let Some(thing) = self.thing(at) else { return };
                    let name = thing.name.as_str();
                    let row = Row::new(title(name, settings.language), open);
                    // Our word has to be there whole.
                    let has_icon = !(is_upright && name.is_empty());
                    let row = if has_icon { row.icon(icon(thing.kind)) } else { row };
                    if thing.is_here { row.detail(Detail::Text(say(NOW).into())) } else { row }
                }
                Kind::HowTo => Row::new(say(HOW_TO), open),
                Kind::ByCable => {
                    let now = say(settings.connection.by_cable.words());
                    Row::new(say(BY_CABLE), change).detail(Detail::Choice(now.into()))
                }
                Kind::History => Row::new(say(HISTORY), open),
                // Upright there is only room for one word, and the question says the rest.
                Kind::ForgetAll => Row::of(Action::press(say(if is_upright { FORGET } else { FORGET_ALL }))),
            });
        };
        let count = self.rows();
        let list = List { count, selected: within(selected, count), row: &row, empty: None };
        to.view("", &View::new(say(CONNECTION), Content::List(list)));
    }

    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        let when = crate::scene_time;
        let thing = |id, name: &str, kind, way, is_here| Thing {
            id,
            name: Text::of(name),
            kind,
            way,
            is_here,
            seen: when(id as u16 - 1),
        };
        let all = [
            thing(1, "Pixel da Ana", PeerKind::Phone, LinkWay::Bluetooth, true),
            thing(2, "claude-pc", PeerKind::Program, LinkWay::Cable, true),
            thing(3, "Phone 3F2A", PeerKind::Unknown, LinkWay::Bluetooth, false),
            thing(4, "Notebook", PeerKind::Computer, LinkWay::Bluetooth, false),
            thing(5, "", PeerKind::Computer, LinkWay::Cable, true),
        ];
        let stack = Stack { is_fit: true, ..crate::radio::OTHER };
        let with = |count: usize, page| {
            let mut links =
                Self { page, stack: Some(stack), ..Self::at(Origin { goal: Goal::ByCable, is_alone: false }) };
            all.iter().take(count).enumerate().for_each(|(at, thing)| links.put(at, thing.clone()));
            links
        };
        let list = |selected| Page::List { selected, said: None };
        give("", with(5, list(1)));
        give("empty", with(0, list(0)));
        give("cable", with(5, list(6)));
        give("end", with(5, list(9)));
        give("", with(5, Page::HowTo(Scroll::default())));
        give("end", with(5, Page::HowTo(Scroll::down(i32::MAX))));
        give("too-many", {
            let mut links = with(5, list(38));
            for id in 6..=MOST as u32 {
                let name = Text::<PEER_NAME>::from_format(format_args!("Phone {id:04X}"));
                links.put(id as usize - 1, thing(id, name.as_str(), PeerKind::Unknown, LinkWay::Bluetooth, false));
            }
            links
        });
        give("opening", with(0, Page::Opening(Goal::Row(0))));
        give("forgotten", with(0, Page::List { selected: 1, said: Some(Signal::Done) }));
        give("", with(5, Page::NotForgotten { at: Some(1) }));
        give("all", with(5, Page::NotForgotten { at: None }));
        give("", with(5, Page::Thing { at: 1, selected: 2 }));
        give("phone", with(5, Page::Thing { at: 2, selected: 2 }));
        give("unnamed", with(5, Page::Thing { at: 4, selected: 0 }));
        give("", with(5, Page::Forget { at: Some(0), selected: 0 }));
        give("yes", with(5, Page::Forget { at: Some(0), selected: 1 }));
        give("all", with(5, Page::Forget { at: None, selected: 0 }));
        give("", with(5, Page::Forgetting { at: Some(0) }));
    }
}

fn title(name: &str, language: Language) -> Label<'_> {
    if name.is_empty() { COMPUTER.of(language).into() } else { Name(name).into() }
}

const fn icon(kind: PeerKind) -> Icon {
    match kind {
        PeerKind::Program => Icon::Program,
        PeerKind::Phone => Icon::Phone,
        PeerKind::Computer => Icon::Computer,
        PeerKind::Unknown => Icon::Devices,
    }
}

/// The person has to know that whoever it was can still get in.
pub(crate) fn show_not_forgotten(title: Label<'_>, is_all: bool, to: &mut Shown<'_>, language: Language) {
    let say = |words: Both| words.of(language);
    let (heading, body) = (say(NOT_FORGOTTEN), say(if is_all { ALL_STILL_IN } else { STILL_IN }));
    let message = Message { picture: Picture::Icon(Icon::Warning), heading, body, progress: None };
    let action = Some(Action::press(say(common::TRY_AGAIN)).commits());
    to.view("forget.failed", &View { action, ..View::new(title, Content::Message(message)) });
}

/// `name` is what this device is called, which the other side shows.
fn show_how_to(name: &str, scroll: &Scroll, to: &mut Shown<'_>, language: Language) {
    let say = |words: Both| words.of(language);
    let phone: Text<128> = match (language, name.is_empty()) {
        (Language::English, false) => {
            Text::from_format(format_args!("Turn on Bluetooth here and choose Flipper {name} in the app"))
        }
        (Language::Portuguese, false) => {
            Text::from_format(format_args!("Ligue o Bluetooth aqui e escolha Flipper {name} no app"))
        }
        (Language::English, true) => Text::of("Turn on Bluetooth here and choose this Flipper in the app"),
        (Language::Portuguese, true) => Text::of("Ligue o Bluetooth aqui e escolha este Flipper no app"),
    };
    let facts = [
        Fact::new(say(PHONE), phone.as_str()),
        Fact::new(say(COMPUTER), say(PROGRAM)),
        Fact::new(say(THIS_FLIPPER), name),
    ];
    let facts = &facts[..facts.len() - usize::from(name.is_empty())];
    to.view("how-to", &View::new(say(HOW_TO), Content::Details(Details { facts, scroll })));
}

fn show_thing(thing: &Thing, selected: usize, to: &mut Shown<'_>, language: Language) {
    let say = |words: Both| words.of(language);
    let seen = thing.seen.short(language);
    let abouts = Links::abouts(thing);
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
        show(match abouts[at] {
            About::Way => Row::fact(say(BY), say(if thing.way == LinkWay::Bluetooth { BLUETOOTH } else { CABLE })),
            About::Seen => Row::fact(say(SEEN), if thing.is_here { say(NOW) } else { seen.as_str() }),
            About::History => Row::new(say(HISTORY), Action::press(say(common::OPEN))).detail(Detail::More),
            About::Forget => Row::of(Action::press(say(FORGET))),
        });
    };
    let list = List { count: abouts.len(), selected: within(selected, abouts.len()), row: &row, empty: None };
    to.view("thing", &View::new(title(thing.name.as_str(), language), Content::Menu(list)));
}
