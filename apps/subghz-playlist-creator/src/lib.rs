// SPDX-License-Identifier: GPL-3.0-only

//! Puts saved signals in a playlist, and changes the ones that are there. It never sends anything.

#![no_std]
#![forbid(unsafe_code)]

mod folder;
mod icon;
mod playlist;
mod words;

use oxiflipper_design::{
    Action, Content, Detail, Icon, Key, Line, List, Message, Name, Picture, Progress, Question, Row, Touch, View, leap,
    step,
};
use oxiflipper_kit::{About, Answer, App, Ask, Both, Card, Change, Group, Language, License, Origin, Over, Scene};
use oxiflipper_kit::{Right, Rights, Step, Trouble, With, file_named, name_of, path_in};

use folder::{Folders, Gathering, TOP};
use playlist::{ENDS, FOLDER, Playlist, Unread};
use words::{WORDS, Words};

pub struct PlaylistCreator {
    screen: Screen,
    home: usize,
    draft: Draft,
    /// The signal that was added last, so that the next one is looked for beside it.
    last: Option<Line>,
    /// The folder that is open to add all of it, and what is in the works of adding.
    folders: Option<Folders>,
    gathering: Option<Gathering>,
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
    /// All that is in the folder, the folders in it, and that there are more of these when they are too many.
    Folders {
        selected: usize,
    },
    Gathering {
        since: u32,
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
    /// The folder has none.
    Nothing,
    Part {
        added: usize,
        left_out: u32,
    },
}

#[derive(Clone, Copy)]
enum After {
    Add,
    Folder,
    Save,
}

const AFTER: [After; 3] = [After::Add, After::Folder, After::Save];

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

    /// Shows what is in a folder. Coming back from one of those in it, that one is selected.
    fn open_folder(&mut self, path: Line, from: Option<&str>, with: &mut With<'_>) -> Change {
        self.folders = None;
        match Folders::read(with.files, path) {
            Ok(folders) => {
                let place = from.and_then(|from| folders.iter().position(|name| name == from));
                self.screen = Screen::Folders { selected: place.map_or(0, |place| place + 1) };
                self.folders = Some(folders);
                if from.is_some() { Change::Returned } else { Change::Opened }
            }
            Err(Trouble::Gone) => self.show_problem(Problem::Nothing, true),
            Err(trouble) => self.show_problem(Problem::Card(trouble), true),
        }
    }

    fn touch_folders(&mut self, selected: usize, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let Some(folders) = &self.folders else { return Change::Stay };
        if !is_ok {
            let count = 1 + folders.iter().count() + usize::from(folders.is_cut);
            self.screen = Screen::Folders { selected: leap(selected, count, touch) };
            return Change::Moved;
        }
        let opened = match selected.checked_sub(1) {
            None => Gathering::new(&folders.path, &self.draft.list).map(|gathering| {
                self.gathering = Some(gathering);
                self.screen = Screen::Gathering { since: with.now };
                None
            }),
            Some(at) => {
                let Some(name) = folders.iter().nth(at) else { return Change::Stay };
                path_in(folders.path.as_str(), name).map(Some)
            }
        };
        match opened {
            Ok(None) => Change::Opened,
            Ok(Some(path)) => self.open_folder(path, None, with),
            Err(trouble) => self.show_problem(Problem::Card(trouble), true),
        }
    }

    fn gather(&mut self, with: &mut With<'_>) -> Change {
        let Some(gathering) = &mut self.gathering else { return Change::Stay };
        let list = &mut self.draft.list;
        match gathering.step(with.files, list) {
            Ok(true) => return Change::Progress,
            Ok(false) => {}
            Err(trouble) => {
                gathering.undo(list);
                self.gathering = None;
                return self.show_problem(Problem::Card(trouble), true);
            }
        }
        let (added, left_out) = (gathering.added(list), gathering.left_out());
        self.gathering = None;
        self.draft.has_changed |= added > 0;
        match (added, left_out) {
            (0, 0) => self.show_problem(Problem::Nothing, true),
            (_, 0) => {
                self.screen = Screen::Editor { selected: self.draft.list.count(), carries: false };
                Change::Returned
            }
            _ => self.show_problem(Problem::Part { added, left_out }, true),
        }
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
            Some(Some(After::Folder)) => self.open_folder(line(TOP), None, with),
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
                    After::Folder => Row::of(Action::press(words.add_folder)).icon(Icon::Folder),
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

    fn show_folders(&self, selected: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let Some(folders) = &self.folders else { return };
        let count = 1 + folders.iter().count();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            show(match at.checked_sub(1).map(|at| folders.iter().nth(at)) {
                None => Row::of(Action::press(words.add_all)).icon(Icon::Plus),
                Some(Some(name)) => Row::new(Name(name), Action::press(words.open)).icon(Icon::Folder),
                Some(None) => Row::fact(words.more_folders, ""),
            });
        };
        let list = List { count: count + usize::from(folders.is_cut), selected, row: &row, empty: None };
        show(&View::new(Name(name_of(folders.path.as_str(), "")), Content::List(list)));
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
    let counts;
    let tell = |heading, body| Message { picture: Picture::Icon(Icon::Warning), heading, body, progress: None };
    let message = match problem {
        Problem::Unread(Unread::Fault(fault)) => fault.message(language),
        Problem::Unread(Unread::TooLong) => tell(words.too_long, words.too_long_body),
        Problem::Unread(Unread::NotText) => tell(words.not_text, words.not_text_body),
        Problem::Card(trouble) => trouble.message(language),
        Problem::Full => tell(words.full, words.full_body),
        Problem::Nothing => tell(words.nothing, words.no_signals),
        Problem::Part { added, left_out } => {
            counts = Line::from_format(format_args!("{added} {}, {left_out} {}", words.added, words.left_out));
            tell(words.part, counts.as_str())
        }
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

    const RIGHTS: Rights = Rights::NONE.with(Right::AllFiles).with(Right::Write);
    const OPENS: &'static [&'static str] = &["subghz/playlist/*.txt"];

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
        Scene { name: "a whole folder", card: SIGNALS, steps: FOLDERS },
        Scene {
            name: "a folder in it",
            card: SIGNALS,
            steps: &[
                Step::Press(Key::Ok),
                Step::Type("Home"),
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
            ],
        },
        Scene {
            name: "a folder without signals",
            card: SIGNALS,
            steps: &[
                Step::Press(Key::Ok),
                Step::Type("Home"),
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Press(Key::Up),
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
                Step::Wait(500),
            ],
        },
        Scene {
            name: "a folder longer than what fits",
            card: LONG,
            steps: &[
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
                Step::Wait(500),
            ],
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
            folders: None,
            gathering: None,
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
            Screen::Folders { selected } => self.show_folders(selected, words, show),
            Screen::Gathering { .. } => {
                let (picture, progress) = (Picture::Icon(Icon::Folder), Some(Progress::Unknown));
                let message = Message { picture, heading: words.adding, body: "", progress };
                let view = View::new(Name(self.draft.name()), Content::Message(message));
                show(&View { back: Some(words.stop), ..view });
            }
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
                let name = with.new_name("Playlist");
                Change::Ask(Ask::Name { title: words.name, ends: ENDS, name, own: Some(line(FOLDER)) })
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
            Screen::Folders { selected } => self.touch_folders(selected, touch, is_ok, with),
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
            Screen::Gathering { .. } | Screen::Saved | Screen::Problem { .. } => Change::Stay,
        }
    }

    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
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
            Screen::Folders { .. } => {
                let path = self.folders.as_ref().map(|folders| folders.path.clone()).unwrap_or_default();
                match self.folders.as_ref().and_then(Folders::above) {
                    Some(above) => return Some(self.open_folder(above, Some(name_of(path.as_str(), "")), with)),
                    None => Screen::Editor { selected: self.draft.list.count() + 1, carries: false },
                }
            }
            Screen::Gathering { .. } => {
                if let Some(gathering) = self.gathering.take() {
                    gathering.undo(&mut self.draft.list);
                }
                Screen::Folders { selected: 0 }
            }
            Screen::Problem { problem: Problem::Nothing, .. } if self.folders.is_some() => {
                Screen::Folders { selected: 0 }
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

    fn wakes(&self) -> Option<u32> {
        // A time that is over is now.
        if let Screen::Gathering { since } = self.screen { Some(since) } else { None }
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        self.gather(with)
    }
}

const FOLDERS: &[Step] = &[Step::Press(Key::Ok), Step::Type("Home"), Step::Press(Key::Down), Step::Press(Key::Ok)];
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

/// There is no room for all three after the notes in this one.
const LONG: Card = Card::In(&[
    ("/ext/subghz/Awning.sub", "Filetype: Flipper SubGhz Key File\n"),
    ("/ext/subghz/Garage.sub", "Filetype: Flipper SubGhz Key File\n"),
    ("/ext/subghz/lights/Living room.sub", "Filetype: Flipper SubGhz Key File\n"),
    ("/ext/subghz/playlist/Evening.txt", NOTES),
]);
const NOTES: &str = match str::from_utf8(&[b'#'; 4000]) {
    Ok(notes) => notes,
    Err(_) => "",
};
