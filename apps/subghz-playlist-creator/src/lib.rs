// SPDX-License-Identifier: GPL-3.0-only

//! Puts saved signals in a playlist, and changes the ones that are there. It never sends anything.

#![no_std]
#![forbid(unsafe_code)]

mod icon;
mod playlist;
mod words;

use oxiflipper_design::{
    Action, Content, Detail, Icon, Key, Line, List, Message, Name, Picture, Question, Row, Touch, View, leap, step,
};
use oxiflipper_kit::{About, Answer, App, Ask, Both, Card, Change, Group, Language, License, Origin, Over, Scene};
use oxiflipper_kit::{Right, Rights, Step, Trouble, With, file_named, name_of};

use playlist::{ENDS, FOLDER, Playlist, Unread};
use words::{WORDS, Words};

pub struct PlaylistCreator {
    screen: Screen,
    home: usize,
    draft: Draft,
    /// The signal that was added last, so that the next one is looked for beside it.
    last: Option<Line>,
    /// It was opened with a file, so there is no first screen to go back to.
    has_no_home: bool,
}

/// The playlist that is being changed.
struct Draft {
    file: Line,
    /// It is not on the card yet.
    is_new: bool,
    has_changed: bool,
    list: Playlist,
}

#[derive(Clone, Copy)]
enum Screen {
    Home,
    /// The signals, and then [`AFTER`].
    Editor {
        selected: usize,
        /// Up and Down carry the signal to another place.
        carries: bool,
    },
    /// What can be done with one signal.
    Signal {
        at: usize,
        selected: usize,
    },
    /// The answers are those of [`answers`].
    Leaving {
        selected: usize,
    },
    Saved,
    /// It goes back to the editor when there is something to lose.
    Problem {
        problem: Problem,
        is_editing: bool,
    },
}

#[derive(Clone, Copy)]
enum Problem {
    Unread(Unread),
    Card(Trouble),
    Full,
}

#[derive(Clone, Copy)]
enum After {
    Add,
    Save,
}

const AFTER: [After; 2] = [After::Add, After::Save];

#[derive(Clone, Copy)]
enum Deed {
    Move,
    Remove,
    Folder,
}

/// One alone has no other place to go to.
const DEEDS: [Deed; 3] = [Deed::Move, Deed::Remove, Deed::Folder];

fn deeds(count: usize) -> &'static [Deed] {
    if count > 1 { &DEEDS } else { &DEEDS[1..] }
}

fn answers(words: &Words) -> [Action<'_>; 2] {
    [Action::press(words.save), Action::press(words.lose)]
}

fn line(text: &str) -> Line {
    Line::from_format(format_args!("{text}"))
}

impl Draft {
    fn new(file: Line) -> Self {
        Self { file, is_new: true, has_changed: false, list: Playlist::new() }
    }

    fn name(&self) -> &str {
        name_of(self.file.as_str(), ENDS)
    }
}

impl PlaylistCreator {
    fn show_problem(&mut self, problem: Problem, is_editing: bool) -> Change {
        self.screen = Screen::Problem { problem, is_editing };
        Change::Opened
    }

    fn edit(&mut self, draft: Draft) -> Change {
        self.draft = draft;
        self.screen = Screen::Editor { selected: 0, carries: false };
        Change::Opened
    }

    fn load(&mut self, file: &Line, with: &mut With<'_>) -> Change {
        match Playlist::read(with.files, file.as_str()) {
            Ok(list) => self.edit(Draft { file: file.clone(), is_new: false, has_changed: false, list }),
            Err(unread) => self.show_problem(Problem::Unread(unread), false),
        }
    }

    fn save(&mut self, with: &mut With<'_>) -> Change {
        let draft = &mut self.draft;
        let over = if draft.is_new { Over::Nothing } else { Over::Itself };
        if let Err(trouble) = draft.list.save(with.files, draft.file.as_str(), over) {
            return self.show_problem(Problem::Card(trouble), true);
        }
        (draft.is_new, draft.has_changed) = (false, false);
        self.screen = Screen::Saved;
        Change::Opened
    }

    fn add(&mut self, file: &Line) -> Change {
        self.last = Some(file.clone());
        if !self.draft.list.add(file.as_str()) {
            return self.show_problem(Problem::Full, true);
        }
        self.draft.has_changed = true;
        // The row to add another one.
        self.screen = Screen::Editor { selected: self.draft.list.count(), carries: false };
        Change::Returned
    }

    fn touch_editor(&mut self, selected: usize, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let words = WORDS.of(with.language);
        let count = self.draft.list.count();
        if !is_ok {
            self.screen = Screen::Editor { selected: leap(selected, count + AFTER.len(), touch), carries: false };
            return Change::Moved;
        }
        match selected.checked_sub(count).map(|after| AFTER.get(after)) {
            None => {
                self.screen = Screen::Signal { at: selected, selected: 0 };
                Change::Opened
            }
            Some(Some(After::Add)) => Change::Ask(Ask::Browse {
                title: words.signal,
                ends: &[".sub"],
                empty: words.no_signals,
                top: "/ext/subghz",
                at: self.last.clone(),
            }),
            Some(Some(After::Save)) => self.save(with),
            Some(None) => Change::Stay,
        }
    }

    fn carry(&mut self, selected: usize, touch: Touch, is_ok: bool) -> Change {
        let next = match touch {
            _ if is_ok => {
                self.screen = Screen::Editor { selected, carries: false };
                return Change::Keys;
            }
            Touch::Press(Key::Up) | Touch::Repeat(Key::Up) if selected > 0 => {
                self.draft.list.swap(selected - 1);
                selected - 1
            }
            Touch::Press(Key::Down) | Touch::Repeat(Key::Down) if selected + 1 < self.draft.list.count() => {
                self.draft.list.swap(selected);
                selected + 1
            }
            _ => return Change::Stay,
        };
        self.draft.has_changed = true;
        self.screen = Screen::Editor { selected: next, carries: true };
        Change::Moved
    }

    fn touch_signal(&mut self, at: usize, selected: usize, touch: Touch, is_ok: bool) -> Change {
        let deeds = deeds(self.draft.list.count());
        let (selected, carries) = match deeds.get(selected) {
            Some(Deed::Move) if is_ok => (at, true),
            Some(Deed::Remove) if is_ok => {
                self.draft.list.remove(at);
                self.draft.has_changed = true;
                (at, false)
            }
            _ => {
                self.screen = Screen::Signal { at, selected: step(selected, deeds.len(), touch) };
                return Change::Moved;
            }
        };
        self.screen = Screen::Editor { selected, carries };
        Change::Returned
    }

    fn show_home(&self, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            show(match at {
                0 => Row::new(words.new, Action::press(words.begin)).icon(Icon::Plus),
                _ => Row::new(words.edit, Action::press(words.open)).icon(Icon::Pencil),
            });
        };
        let list = List { count: 2, selected: self.home, row: &row, empty: None };
        show(&View::new(words.title, Content::List(list)));
    }

    fn show_editor(&self, selected: usize, carries: bool, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let count = self.draft.list.count();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(file) = self.draft.list.signal(at) else {
                return show(match AFTER[at - count] {
                    After::Add => Row::of(Action::press(words.add)).icon(Icon::Plus),
                    After::Save => Row::of(Action::press(words.save)).icon(Icon::Check),
                });
            };
            let name = Name(name_of(file, ".sub"));
            show(if carries && at == selected {
                Row::new(name, Action::press(words.done)).detail(Detail::Carried)
            } else {
                Row::new(name, Action::press(words.open))
            });
        };
        let list = List { count: count + AFTER.len(), selected, row: &row, empty: None };
        show(&View::new(Name(self.draft.name()), Content::List(list)));
    }

    fn show_signal(&self, at: usize, selected: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let deeds = deeds(self.draft.list.count());
        let file = self.draft.list.signal(at).unwrap_or_default();
        let folder = file.rsplit_once('/').map_or("", |(folder, _)| folder);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            show(match deeds[at] {
                Deed::Move => Row::of(Action::press(words.carry)).icon(Icon::Move),
                Deed::Remove => Row::of(Action::press(words.remove)).icon(Icon::Trash),
                Deed::Folder => Row::fact(words.folder, Name(folder)),
            });
        };
        let list = List { count: deeds.len(), selected, row: &row, empty: None };
        show(&View::new(Name(name_of(file, ".sub")), Content::Menu(list)));
    }
}

fn show_problem(problem: Problem, language: Language, show: &mut dyn FnMut(&View<'_>)) {
    let words = WORDS.of(language);
    let tell = |heading, body| Message { picture: Picture::Icon(Icon::Warning), heading, body, progress: None };
    let message = match problem {
        Problem::Unread(Unread::Fault(fault)) => fault.message(language),
        Problem::Unread(Unread::TooLong) => tell(words.too_long, words.too_long_body),
        Problem::Unread(Unread::NotText) => tell(words.not_text, words.not_text_body),
        Problem::Card(trouble) => trouble.message(language),
        Problem::Full => tell(words.full, words.full_body),
    };
    show(&View::new(words.title, Content::Message(message)));
}

impl App for PlaylistCreator {
    const ABOUT: About = About {
        id: "subghz_playlist_creator",
        name: Both { english: "Playlist Creator", portuguese: "Criador de playlist" },
        purpose: Both {
            english: "Puts saved Sub-GHz signals in a playlist",
            portuguese: "Junta sinais Sub-GHz salvos numa playlist",
        },
        group: Group::SubGhz,
        folder: "subghz_playlist_creator",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/subghz_playlist_creator",
            authors: "coolerUA",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const RIGHTS: Rights = Rights::NONE.with(Right::Write);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: SIGNALS, steps: &[] },
        Scene { name: "a new one", card: SIGNALS, steps: &[Step::Press(Key::Ok), Step::Type("Home")] },
        Scene {
            name: "a signal for it",
            card: SIGNALS,
            steps: &[Step::Press(Key::Ok), Step::Type("Home"), Step::Press(Key::Ok)],
        },
        Scene {
            name: "one signal is in it",
            card: SIGNALS,
            steps: &[Step::Press(Key::Ok), Step::Type("Home"), Step::Press(Key::Ok), Step::Press(Key::Ok)],
        },
        Scene { name: "one from before", card: SIGNALS, steps: EDIT },
        Scene { name: "what to do with a signal", card: SIGNALS, steps: SIGNAL },
        Scene {
            name: "a signal on its way",
            card: SIGNALS,
            steps: &[
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
                Step::Press(Key::Down),
            ],
        },
        Scene {
            name: "it was changed and not saved",
            card: SIGNALS,
            steps: &[
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Press(Key::Back),
            ],
        },
        Scene {
            name: "it is saved",
            card: SIGNALS,
            steps: &[
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
                Step::Press(Key::Up),
                Step::Press(Key::Ok),
            ],
        },
        Scene {
            name: "no signals",
            card: Card::In(&[]),
            steps: &[Step::Press(Key::Ok), Step::Type("Home"), Step::Press(Key::Ok)],
        },
        Scene { name: "no playlists", card: Card::In(&[]), steps: &[Step::Press(Key::Down), Step::Press(Key::Ok)] },
        Scene {
            name: "the card is out when it is saved",
            card: SIGNALS,
            steps: &[
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
                Step::PullCard,
                Step::Press(Key::Up),
                Step::Press(Key::Ok),
            ],
        },
    ];

    fn open(file: Option<&str>, with: &mut With<'_>) -> Self {
        let mut app = Self {
            screen: Screen::Home,
            home: 0,
            draft: Draft::new(Line::default()),
            last: None,
            has_no_home: file.is_some(),
        };
        if let Some(file) = file {
            app.load(&line(file), with);
        }
        app
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match self.screen {
            Screen::Home => self.show_home(words, show),
            Screen::Editor { selected, carries } => self.show_editor(selected, carries, words, show),
            Screen::Signal { at, selected } => self.show_signal(at, selected, words, show),
            Screen::Leaving { selected } => {
                let (thing, answers) = (Name(self.draft.name()), answers(words));
                let question = Question { icon: Icon::Pencil, thing, words: "", by: "", answers: &answers, selected };
                show(&View::new(words.changed, Content::Question(question)));
            }
            Screen::Saved => {
                let picture = Picture::Icon(Icon::Check);
                let message = Message { picture, heading: words.saved, body: words.saved_body, progress: None };
                let view = View::new(Name(self.draft.name()), Content::Message(message));
                show(&View { action: Some(Action::press(words.done)), ..view });
            }
            Screen::Problem { problem, .. } => show_problem(problem, language, show),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let words = WORDS.of(with.language);
        match self.screen {
            Screen::Home if is_ok && self.home == 0 => {
                Change::Ask(Ask::Name { title: words.name, ends: ENDS, name: Line::default(), own: Some(line(FOLDER)) })
            }
            Screen::Home if is_ok => Change::Ask(Ask::Browse {
                title: words.which,
                ends: &[ENDS],
                empty: words.none_yet,
                top: "/ext/subghz/playlist",
                at: Some(self.draft.file.clone()).filter(|file| !file.as_str().is_empty()),
            }),
            Screen::Home => {
                self.home = step(self.home, 2, touch);
                Change::Moved
            }
            Screen::Editor { selected, carries: true } => self.carry(selected, touch, is_ok),
            Screen::Editor { selected, carries: false } => self.touch_editor(selected, touch, is_ok, with),
            Screen::Signal { at, selected } => self.touch_signal(at, selected, touch, is_ok),
            Screen::Leaving { selected: 0 } if is_ok => self.save(with),
            Screen::Leaving { .. } if is_ok => {
                self.screen = Screen::Home;
                Change::Returned
            }
            Screen::Leaving { selected } => {
                self.screen = Screen::Leaving { selected: step(selected, answers(words).len(), touch) };
                Change::Moved
            }
            Screen::Saved if is_ok => {
                self.screen = Screen::Home;
                Change::Returned
            }
            Screen::Saved | Screen::Problem { .. } => Change::Stay,
        }
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        self.screen = match self.screen {
            Screen::Home => return None,
            Screen::Editor { selected, carries: true } => {
                self.screen = Screen::Editor { selected, carries: false };
                return Some(Change::Keys);
            }
            Screen::Editor { .. } if self.draft.has_changed => {
                self.screen = Screen::Leaving { selected: 0 };
                return Some(Change::Opened);
            }
            Screen::Signal { at, .. } => Screen::Editor { selected: at, carries: false },
            Screen::Leaving { .. } | Screen::Problem { is_editing: true, .. } => {
                Screen::Editor { selected: self.draft.list.count(), carries: false }
            }
            _ if self.has_no_home => return None,
            Screen::Editor { .. } | Screen::Saved | Screen::Problem { .. } => Screen::Home,
        };
        Some(Change::Returned)
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        match (answer, self.screen) {
            (Answer::File(file), Screen::Editor { .. }) => self.add(file),
            (Answer::File(file), _) => self.load(file, with),
            (Answer::Name(name), _) => match file_named(name, ENDS, Some(&line(FOLDER))) {
                Ok(file) => self.edit(Draft::new(file)),
                Err(trouble) => self.show_problem(Problem::Card(trouble), false),
            },
            _ => Change::Returned,
        }
    }
}

const EDIT: &[Step] = &[Step::Press(Key::Down), Step::Press(Key::Ok), Step::Press(Key::Ok)];
const SIGNAL: &[Step] = &[Step::Press(Key::Down), Step::Press(Key::Ok), Step::Press(Key::Ok), Step::Press(Key::Ok)];

const SIGNALS: Card = Card::In(&[
    ("/ext/subghz/Awning.sub", "Filetype: Flipper SubGhz Key File\n"),
    ("/ext/subghz/Garage.sub", "Filetype: Flipper SubGhz Key File\n"),
    ("/ext/subghz/lights/Living room.sub", "Filetype: Flipper SubGhz Key File\n"),
    (
        "/ext/subghz/playlist/Evening.txt",
        "# SubGhz Playlist\nsub: /ext/subghz/Garage.sub\nsub: /ext/subghz/lights/Living room.sub\n\
         sub: /ext/subghz/Awning.sub\n",
    ),
]);
