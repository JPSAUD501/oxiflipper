// SPDX-License-Identifier: GPL-3.0-only

//! The device as a keyboard, a mouse or a remote of a computer or a phone, by its cable or by Bluetooth.
//!
//! Every remote needs somebody at the other end, so the link and what is said without one are in one place, [`on`]. The
//! area only says what is to be done, as [`Work`], and [`work`] does it with a [`Computer`](oxiflipper_ports::computer::Computer).

#![no_std]
#![forbid(unsafe_code)]

mod acting;
mod doing;
mod meeting;
mod on;
mod pad;
mod settings;
mod typing;
mod work;

use oxiflipper_design::{
    Action, Alphabet, Commands, Content, Detail, Icon, Key, Keyboard, List, Message, Name, Picture, Row, Signal, Text,
    Touch, Typing, View, leap, step,
};
use oxiflipper_protocol::oxi::{JobFound, Operation, ProblemCode, Request};
use oxiflipper_ui::{
    Area, Around, At, Both, Card, CardTrouble, Change, Choice, Deed, Entry, Nature, Returned, Route, Says, Shown,
    Sight, Spot, Stays, Step, Target, Title, To, Told, Words, words::common,
};

use crate::{acting::Acting, on::On, settings::turned};

pub use doing::{Tools, work};
pub use meeting::Program;
pub use settings::Options;
pub use work::{Does, Found, Known, Now, Work};

const PC_OR_PHONE: Both = Both("PC or phone", "PC ou celular");
const OPTIONS: Both = Both("Options", "Opções");
const FAVORITES: Both = Both("Favorites", "Favoritos");
const CONNECTION: Both = Both("Connection", "Conexão");
const ITS_KEYBOARD: Both = Both("Its keyboard", "Teclado dele");
const CONNECT_BY: Both = Both("Connect by", "Conectar por");
const SHOWN_AS: Both = Both("Shown as", "Aparece como");
const PC: Both = Both("PC", "PC");
const MOUSE_SPEED: Both = Both("Mouse speed", "Veloc. mouse");
const ON_THE_CABLE: Both = Both("On the cable", "No cabo");
const MOVE_EVERY: Both = Both("Move every", "Mexer a cada");
const AT_LEAST: Both = Both("At least", "No mínimo");
const AT_MOST: Both = Both("At most", "No máximo");
const A_SECOND: Both = Both("A second", "Por segundo");
const BUTTON: Both = Both("Button", "Botão");
const DOES_NOT_OPEN: Both = Both("It does not open", "Não abre");
const NOTHING: Both = Both("", "");

/// The remotes in the order of the list, and the options after them.
const ENTRIES: [Entry; 12] = [
    Entry { name: "slides", words: Both("Slides", "Slides") },
    Entry { name: "music", words: Both("Music", "Música") },
    Entry { name: "keyboard", words: Both("Keyboard", "Teclado") },
    Entry { name: "meeting", words: Both("Meeting", "Reunião") },
    Entry { name: "mouse", words: Both("Mouse", "Mouse") },
    Entry { name: "numbers", words: Both("Numbers", "Números") },
    Entry { name: "shorts", words: Both("Shorts", "Shorts") },
    Entry { name: "movie", words: Both("Movie", "Filme") },
    Entry { name: "awake", words: Both("Stay awake", "Não dormir") },
    Entry { name: "clicker", words: Both("Clicker", "Cliques") },
    Entry { name: "apple_music", words: Both("Apple Music", "Apple Music") },
    Entry { name: "options", words: OPTIONS },
];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Remote {
    Slides,
    Music,
    Keyboard,
    Meeting,
    Mouse,
    Numbers,
    Shorts,
    Movie,
    Awake,
    Clicker,
    AppleMusic,
}

impl Choice for Remote {
    const ALL: &'static [Self] = &[
        Self::Slides,
        Self::Music,
        Self::Keyboard,
        Self::Meeting,
        Self::Mouse,
        Self::Numbers,
        Self::Shorts,
        Self::Movie,
        Self::Awake,
        Self::Clicker,
        Self::AppleMusic,
    ];

    fn key(self) -> &'static str {
        ENTRIES[self as usize].name
    }

    fn words(self) -> Both {
        ENTRIES[self as usize].words
    }
}

impl Remote {
    fn favorite(self) -> Target {
        Target::Place(Text::from_format(format_args!("computer.{}", self.key())))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Setting {
    By,
    Name,
    System,
    Layout,
    Speed,
    Identity,
    Favorites,
    Connection,
}

impl Setting {
    const ALL: [Self; 8] = [
        Self::By,
        Self::Name,
        Self::System,
        Self::Layout,
        Self::Speed,
        Self::Identity,
        Self::Favorites,
        Self::Connection,
    ];
}

#[derive(Stays)]
pub struct Computer {
    screen: Screen,
    known: Option<Known>,
    /// Back leads to the list, and not to whoever opened this.
    is_from_list: bool,
}

#[allow(clippy::large_enum_variant, reason = "there is no heap to put the keyboard in")]
#[derive(Stays)]
enum Screen {
    List {
        selected: usize,
    },
    On(On),
    Acting(Acting),
    Options {
        selected: usize,
    },
    /// The name of the person's and the usual one.
    Names {
        selected: usize,
        now: Text<19>,
    },
    Naming {
        keyboard: Keyboard,
        is_too_long: bool,
    },
    Favorites {
        selected: usize,
    },
    Problem {
        heading: Words,
        why: Words,
        before: Before,
    },
}

/// Where Back leads from a problem.
#[derive(Clone, Copy, Stays)]
enum Before {
    Options(usize),
    Favorites(usize),
}

impl Default for Computer {
    fn default() -> Self {
        Self { screen: Screen::List { selected: 0 }, known: None, is_from_list: true }
    }
}

impl Computer {
    fn naming(&self, options: &Options) -> Keyboard {
        let mut keyboard = Keyboard::new(Alphabet::Name, 19);
        let usual = self.known.map(|known| known.usual);
        let now = if options.name.as_str().is_empty() {
            usual.as_ref().map_or("", |usual| usual.as_str())
        } else {
            options.name.as_str()
        };
        if let Some(with) = keyboard.clone().with_text(now) {
            keyboard = with;
        }
        keyboard
    }

    /// Back from a remote or from the options.
    fn leave(&mut self, selected: usize) -> Step {
        if !self.is_from_list {
            return Step::Leave;
        }
        self.screen = Screen::List { selected };
        Change::Returned.into()
    }

    fn opens(&mut self, screen: Screen) -> Step {
        self.screen = screen;
        Change::Opened.into()
    }

    fn setting(&mut self, at: usize, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        let sideways = match touch {
            Touch::Press(Key::Left) => Some(true),
            Touch::Press(Key::Right) => Some(false),
            _ if is_ok => Some(false),
            _ => None,
        };
        let options = &mut *around.options;
        match (Setting::ALL[at], sideways) {
            (Setting::By, Some(is_back)) => options.by = turned(options.by, is_back),
            (Setting::System, Some(is_back)) => options.system = turned(options.system, is_back),
            (Setting::Speed, Some(is_back)) => options.speed = turned(options.speed, is_back),
            (Setting::Identity, Some(is_back)) => options.identity = turned(options.identity, is_back),
            (Setting::Name, _) if is_ok && !options.name.as_str().is_empty() => {
                let now = options.name.clone();
                return self.opens(Screen::Names { selected: 0, now });
            }
            (Setting::Name, _) if is_ok => {
                let keyboard = self.naming(options);
                return self.opens(Screen::Naming { keyboard, is_too_long: false });
            }
            (Setting::Layout, _) if is_ok => return Step::Go(Route::to("badusb.layout")),
            (Setting::Connection, _) if is_ok => return Step::Go(Route::to("connection")),
            (Setting::Favorites, _) if is_ok => return self.opens(Screen::Favorites { selected: 0 }),
            _ => self.screen = Screen::Options { selected: step(at, Setting::ALL.len(), touch) },
        }
        Change::Moved.into()
    }
}

impl Area for Computer {
    const CARD: Card = Card {
        name: "computer",
        title: Both("PC/phone", "PC/cel."),
        icon: Icon::Computer,
        is_in_menu: true,
        entries: &ENTRIES,
        files: &[],
        operations: &[
            Operation::ComputerConnect,
            Operation::ComputerPress,
            Operation::ComputerType,
            Operation::ComputerPoint,
            Operation::ComputerClick,
            Operation::ComputerKeepAwake,
            Operation::MeetingPress,
            Operation::ComputerRead,
            Operation::ComputerLeave,
        ],
        guests: &[],
    };
    type Options = Options;
    type Work = Work;
    type Found = Found;
    type Held = ();

    fn open(&mut self, to: To<'_>, around: &mut Around<'_, '_, Options>) -> Option<()> {
        let To::Screen(At { entry, about, row }) = to else { return None };
        let remote = |name: &str| Remote::ALL.iter().copied().find(|remote| remote.key() == name);
        self.is_from_list = entry.is_empty();
        self.screen = match (entry, about) {
            ("", "options") | ("options", _) => Screen::Options { selected: row.unwrap_or(0) },
            ("", about) => match remote(about) {
                Some(remote) => Screen::On(On::new(remote, around.options)),
                None => Screen::List { selected: row.unwrap_or(around.options.last as usize) },
            },
            (name, _) => Screen::On(On::new(remote(name)?, around.options)),
        };
        Some(())
    }

    fn nature(&self) -> Nature {
        match &self.screen {
            Screen::On(on) => on.nature(),
            Screen::Acting(acting) => acting.nature(),
            Screen::Problem { .. } => Nature { says: Says::Signal(Signal::Attention), ..Nature::STILL },
            _ => Nature::STILL,
        }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        match &self.screen {
            Screen::List { selected } => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    show(Row::new(sight.say(ENTRIES[at].words), Action::press(sight.say(common::OPEN))));
                };
                let list = List { count: ENTRIES.len(), selected: *selected, row: &row, empty: None };
                to.view("", &View::new(sight.say(PC_OR_PHONE), Content::List(list)));
            }
            Screen::On(on) => on.show(to, sight, self.known.as_ref()),
            Screen::Acting(acting) => acting.show(to, sight, self.known.as_ref()),
            Screen::Options { selected } => {
                let options = sight.options;
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let change = |words| Row::new(sight.say(words), Action::press(sight.say(common::CHANGE)));
                    let choice = |words, now: Both| change(words).detail(Detail::Choice(sight.say(now).into()));
                    let open =
                        |words| Row::new(sight.say(words), Action::press(sight.say(common::OPEN))).detail(Detail::More);
                    match Setting::ALL[at] {
                        Setting::By => show(choice(CONNECT_BY, options.by.words())),
                        Setting::Name => {
                            let usual = self.known.map(|known| known.usual);
                            let name = match (options.name.as_str(), &usual) {
                                ("", Some(usual)) => usual.as_str(),
                                (name, _) => name,
                            };
                            show(change(SHOWN_AS).detail(Detail::Text(Name(name).into())));
                        }
                        Setting::System => show(choice(PC, options.system.words())),
                        // The word leaves no room for an arrow in portrait.
                        Setting::Layout => show(change(ITS_KEYBOARD)),
                        Setting::Speed => show(choice(MOUSE_SPEED, options.speed.words())),
                        Setting::Identity => show(choice(ON_THE_CABLE, options.identity.words())),
                        Setting::Favorites => show(open(FAVORITES)),
                        Setting::Connection => show(open(CONNECTION)),
                    }
                };
                let list = List { count: Setting::ALL.len(), selected: *selected, row: &row, empty: None };
                to.view("options", &View::new(sight.say(OPTIONS), Content::List(list)));
            }
            Screen::Names { selected, now } => {
                let usual = self.known.map(|known| known.usual);
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let (name, action) = match at {
                        0 => (now.as_str(), Both("Edit", "Editar")),
                        _ => (usual.as_ref().map_or("", |usual| usual.as_str()), common::USE),
                    };
                    show(Row::new(Name(name), Action::press(sight.say(action))).detail(Detail::Chosen(at == 0)));
                };
                let list = List { count: 2, selected: *selected, row: &row, empty: None };
                to.view("name.choose", &View::new(sight.say(SHOWN_AS), Content::List(list)));
            }
            Screen::Naming { keyboard, is_too_long } => {
                let words = Commands {
                    save: sight.say(Both("Save", "Salvar")),
                    space: sight.say(Both("Space", "Espaço")),
                    erase: sight.say(Both("Erase", "Apagar")),
                    all: sight.say(Both("All", "Tudo")),
                    taken: if *is_too_long { sight.say(Both("Too long", "Longo demais")) } else { "" },
                };
                to.view("name", &View::new(sight.say(SHOWN_AS), Content::Keyboard { keyboard, words }));
            }
            Screen::Favorites { selected } => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let remote = Remote::ALL[at];
                    let is_one = sight.favorites.row(&remote.favorite()).is_some();
                    let row = Row::new(sight.say(remote.words()), Action::press(sight.say(common::CHANGE)));
                    // A switch would take the room of the longer names in portrait.
                    let now = if is_one { Both("Yes", "Sim") } else { common::NO };
                    show(row.detail(Detail::Choice(sight.say(now).into())));
                };
                let list = List { count: Remote::ALL.len(), selected: *selected, row: &row, empty: None };
                to.view("favorites", &View::new(sight.say(FAVORITES), Content::List(list)));
            }
            Screen::Problem { heading, why, .. } => show_problem(to, sight, heading, why),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        let is_back = touch == Touch::Press(Key::Back);
        match &mut self.screen {
            Screen::List { .. } if is_back => Step::Leave,
            Screen::List { selected } if is_ok => {
                let Some(remote) = Remote::ALL.get(*selected).copied() else {
                    return self.opens(Screen::Options { selected: 0 });
                };
                around.options.last = remote;
                self.known = None;
                self.opens(Screen::On(On::new(remote, around.options)))
            }
            Screen::List { selected } => {
                *selected = leap(*selected, ENTRIES.len(), touch);
                Change::Moved.into()
            }
            Screen::On(on) => {
                let row = on.remote as usize;
                on.touch(touch, is_ok, around).unwrap_or_else(|| self.leave(row))
            }
            Screen::Acting(_) if is_back => Step::Leave,
            Screen::Acting(_) => Change::Stay.into(),
            Screen::Options { .. } if is_back => self.leave(Remote::ALL.len()),
            Screen::Options { selected } => {
                let at = *selected;
                self.setting(at, touch, is_ok, around)
            }
            Screen::Names { .. } if is_back => {
                self.screen = Screen::Options { selected: 1 };
                Change::Returned.into()
            }
            Screen::Names { selected: 0, .. } if is_ok => {
                let keyboard = self.naming(around.options);
                self.opens(Screen::Naming { keyboard, is_too_long: false })
            }
            Screen::Names { .. } if is_ok => {
                around.options.name = Text::default();
                self.screen = Screen::Options { selected: 1 };
                Change::Returned.into()
            }
            Screen::Names { selected, .. } => {
                *selected = step(*selected, 2, touch);
                Change::Moved.into()
            }
            Screen::Naming { keyboard, is_too_long } => {
                match keyboard.touch(touch, is_ok, around.settings().turn, around.now) {
                    Typing::Going => {
                        *is_too_long = false;
                        Change::Moved.into()
                    }
                    Typing::Saved => {
                        let name = keyboard.text();
                        let Some(name) = Text::whole(name) else {
                            let name = Text::<96>::of(name);
                            keyboard.offer(name.as_str());
                            *is_too_long = true;
                            return Change::Corrected.into();
                        };
                        // The usual one is no choice, so it goes on with the name of the device.
                        let is_usual = self.known.is_some_and(|known| known.usual.as_str() == name.as_str());
                        around.options.name = if is_usual { Text::default() } else { name };
                        self.screen = Screen::Options { selected: 1 };
                        Change::Returned.into()
                    }
                    Typing::Left => {
                        self.screen = Screen::Options { selected: 1 };
                        Change::Returned.into()
                    }
                }
            }
            Screen::Favorites { .. } if is_back => {
                self.screen = Screen::Options { selected: 6 };
                Change::Returned.into()
            }
            Screen::Favorites { selected } => {
                let at = *selected;
                if !is_ok && !matches!(touch, Touch::Press(Key::Left | Key::Right)) {
                    *selected = step(at, Remote::ALL.len(), touch);
                    return Change::Moved.into();
                }
                let (favorite, favorites) = (Remote::ALL[at].favorite(), around.favorites());
                let done = match favorites.row(&favorite) {
                    Some(_) => favorites.remove(&favorite).map(|_| ()),
                    None => favorites.add(favorite, None).map(|_| ()),
                };
                match done {
                    Ok(()) => Change::Moved.into(),
                    Err(ProblemCode::Full) => self.opens(Screen::Problem {
                        heading: IS_FULL.into(),
                        why: TAKE_ONE_OUT.into(),
                        before: Before::Favorites(at),
                    }),
                    // Without a card in its way, the one before is still being written, and the switch stays as it is.
                    Err(code) => CardTrouble::of(code).map_or(Change::Stay.into(), |trouble| {
                        Step::Card(trouble.titled(Title::Ours(FAVORITES.into())))
                    }),
                }
            }
            Screen::Problem { before, .. } if is_back => {
                self.screen = match *before {
                    Before::Options(selected) => Screen::Options { selected },
                    Before::Favorites(selected) => Screen::Favorites { selected },
                };
                Change::Returned.into()
            }
            Screen::Problem { .. } => Change::Stay.into(),
        }
    }

    fn end(&mut self, _: &mut Around<'_, '_, Options>) -> Step {
        match &mut self.screen {
            Screen::On(on) => on.end().into(),
            Screen::Acting(_) => Step::Leave,
            _ => Change::Stay.into(),
        }
    }

    fn stop(&mut self, _: &mut Around<'_, '_, Options>) -> Step {
        match &mut self.screen {
            Screen::On(on) => {
                let row = on.remote as usize;
                on.stop().map_or_else(|| self.leave(row), Step::from)
            }
            Screen::Acting(_) => Step::Leave,
            _ => self.leave(Remote::ALL.len()),
        }
    }

    fn work(&self) -> Option<Work> {
        match &self.screen {
            Screen::On(on) => on.work(),
            Screen::Acting(acting) => Some(acting.work()),
            // Only the rest of the device knows what the usual name is.
            Screen::Options { .. } if self.known.is_none() => {
                Some(Work { role: Options::default().role(None), does: Does::Asks })
            }
            _ => None,
        }
    }

    fn begins(&mut self, work: &Work) {
        if let (Screen::On(on), Does::Waits { .. }) = (&mut self.screen, &work.does) {
            on.begins();
        }
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, Options>) -> Step {
        if let Told::Found(Found::Known(known)) = told {
            self.known = Some(known);
        }
        match &mut self.screen {
            Screen::On(on) => {
                let change = on.heard(work, told, around.options);
                if on.is_first_time() {
                    around.did(Deed::OpenedMod);
                }
                change.into()
            }
            Screen::Acting(acting) => acting.heard(told),
            _ => Change::Stay.into(),
        }
    }

    fn returned(&mut self, with: Returned<'_>, _: &mut Around<'_, '_, Options>) -> Step {
        match (&self.screen, with) {
            // The program went on to something else, and does not wait here any more.
            (Screen::Acting(_), _) => Step::Leave,
            (Screen::Options { selected }, Returned::NotOpened(code)) => {
                let before = Before::Options(*selected);
                self.opens(Screen::Problem { heading: DOES_NOT_OPEN.into(), why: why(code).into(), before })
            }
            _ => Change::Returned.into(),
        }
    }

    fn fold(&self) -> Option<Spot> {
        let (inside, outside) = (Spot::new("computer"), Spot::new("computer.options"));
        match &self.screen {
            Screen::List { selected } => Some(inside.on_row(*selected)),
            Screen::Options { selected } if self.is_from_list => {
                Some(inside.about(oxiflipper_design::Line::of("options")).on_row(*selected))
            }
            Screen::Options { selected } => Some(outside.on_row(*selected)),
            _ => None,
        }
    }

    fn is_unsaved(&self) -> bool {
        matches!(self.screen, Screen::Naming { .. })
    }

    fn ask(&mut self, request: &Request<'_>, around: &mut Around<'_, '_, Options>) -> Result<(), ProblemCode> {
        self.screen = Screen::Acting(Acting::new(request, around.options)?);
        self.is_from_list = false;
        Ok(())
    }

    fn does(request: &Request<'_>, around: &mut Around<'_, '_, Options>) -> Option<Result<Work, ProblemCode>> {
        let Request::ComputerRead = request else { return None };
        let Options { program, system, .. } = *around.options;
        Some(Ok(Work { role: around.options.role(None), does: Does::Looks { program, system } }))
    }

    fn gave(found: &Found) -> JobFound<'_> {
        match found {
            Found::Now(now) => acting::now(now),
            _ => JobFound::Unknown,
        }
    }

    fn found(&self) -> JobFound<'_> {
        match &self.screen {
            Screen::Acting(acting) => acting.found(self.known.as_ref()),
            _ => JobFound::Unknown,
        }
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        let options = Options::default();
        let name = oxiflipper_hid::Name::new("Control Abcde");
        let known = Some(Known { name, usual: name, signs: 0 });
        let mut give = |words, screen| give(words, Self { screen, known, ..Self::default() });
        give("", Screen::List { selected: 0 });
        on::scenes(&options, &mut |words, on| give(words, Screen::On(on)));
        give("", Screen::Options { selected: 0 });
        give("name", Screen::Options { selected: 1 });
        give("", Screen::Names { selected: 0, now: Text::of("Living room") });
        let keyboard = Keyboard::new(Alphabet::Name, 19);
        if let Some(keyboard) = keyboard.with_text(name.as_str()) {
            give("", Screen::Naming { keyboard, is_too_long: false });
        }
        give("", Screen::Favorites { selected: 0 });
        // The one that sends is not here, because it only comes from a program that asks for it.
        give("", Screen::Acting(Acting::connected(&options)));
        for (words, heading, why) in [
            ("", DOES_NOT_OPEN, NOTHING),
            ("too-many", DOES_NOT_OPEN, common::TOO_MANY),
            ("full", IS_FULL, TAKE_ONE_OUT),
        ] {
            give(words, Screen::Problem { heading: heading.into(), why: why.into(), before: Before::Options(0) });
        }
    }

    fn scenes_with(give: &mut dyn FnMut(&'static str, Self, Options)) {
        let options = Options { awake: settings::Awake::Random, ..Options::default() };
        let screen = Screen::On(On::new(Remote::Awake, &options).here());
        give("at-random", Self { screen, ..Self::default() }, options);
    }
}

const IS_FULL: Both = Both("It is full", "Está cheio");
const TAKE_ONE_OUT: Both = Both("Take one out first", "Tire um antes");

/// What the person can do about something that did not open.
fn why(code: ProblemCode) -> Both {
    if code == ProblemCode::TooManyOpen { common::TOO_MANY } else { NOTHING }
}

fn show_problem(to: &mut Shown<'_>, sight: &Sight<'_, Options>, heading: &Words, why: &Words) {
    let message = Message {
        picture: Picture::Icon(Icon::Warning),
        heading: heading.of(sight.language()),
        body: why.of(sight.language()),
        progress: None,
    };
    to.view("problem", &View::new(sight.say(PC_OR_PHONE), Content::Message(message)));
}
