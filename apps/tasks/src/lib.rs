// SPDX-License-Identifier: GPL-3.0-only

//! A list of tasks, and one of those that are done. Its files are those of Momentum's Tasks, which it follows: see
//! NOTICE.

#![no_std]
#![forbid(unsafe_code)]

mod icon;
pub mod lists;
mod words;

use oxiflipper_design::{
    Action, Content, Icon, Key, Line, List, Message, Name, Page, Picture, Question, Row, Scroll, Tabs, Touch, View,
    step, within,
};
use oxiflipper_kit::{
    About, Answer, App, Ask, Both, Card, Change, Group, Language, License, Origin, Scene, Step, Trouble, With,
};

use lists::{Kind, Lists, Problem, Task};
use words::{WORDS, Words};

/// As many letters as the keyboard of Momentum's app takes.
const LONGEST: usize = 127;

pub struct Tasks {
    lists: Lists,
    kind: Kind,
    selected: usize,
    screen: Screen,
    asked: Option<Asked>,
}

enum Screen {
    List,
    /// What can be done with the task that is selected.
    Task {
        selected: usize,
    },
    About(Scroll),
    Sure {
        selected: usize,
    },
    /// The lists could not be read, and until they are nothing is written over them.
    NotRead(Problem),
    /// A change is only here yet. It is tried again with the next one, and as the app closes.
    NotSaved(Trouble),
    NoRoom,
}

#[derive(Clone, Copy)]
enum Asked {
    New,
    Name,
    About,
}

/// In the order of the rows.
#[derive(Clone, Copy)]
enum Entry {
    About,
    Mark,
    Rename,
    Delete,
}

fn line(text: &str) -> Line {
    Line::from_format(format_args!("{text}"))
}

const ENTRIES: [Entry; 4] = [Entry::About, Entry::Mark, Entry::Rename, Entry::Delete];

impl Tasks {
    fn task(&self) -> Task<'_> {
        self.lists.task(self.kind, self.selected)
    }

    /// Those of the list, and the one for a new task under those to do.
    fn rows(&self) -> usize {
        match (self.kind, self.lists.count(self.kind)) {
            (_, 0) => 0,
            (Kind::ToDo, count) => count + 1,
            (Kind::Done, count) => count,
        }
    }

    fn load(&mut self, with: &mut With<'_>) {
        self.screen = match self.lists.read(with.files) {
            Ok(()) => Screen::List,
            Err(problem) => Screen::NotRead(problem),
        };
    }

    /// Shows this screen, or why the card did not take the change.
    fn save(&mut self, then: Screen, with: &mut With<'_>) -> Change {
        self.screen = match self.lists.save(with.files) {
            Ok(()) => then,
            Err(trouble) => Screen::NotSaved(trouble),
        };
        Change::Opened
    }

    fn ask(&mut self, asked: Asked, words: &'static Words) -> Change {
        let task = self.task();
        // One that was written on a computer may be longer, and all of it is there to be changed.
        let longest = |text: &str| LONGEST.max(text.chars().count()).min(Ask::LONGEST);
        let ask = match asked {
            Asked::New => Ask::Text { title: words.name, longest: LONGEST, text: Line::default() },
            Asked::Name => Ask::Text { title: words.name, longest: longest(task.name), text: line(task.name) },
            Asked::About => Ask::Optional { title: words.about, longest: longest(task.about), text: line(task.about) },
        };
        self.asked = Some(asked);
        Change::Ask(ask)
    }

    fn mark(&mut self, with: &mut With<'_>) -> Change {
        self.lists.mark(self.kind, self.selected);
        self.selected = within(self.selected, self.lists.count(self.kind));
        self.save(Screen::List, with)
    }

    fn delete(&mut self, with: &mut With<'_>) -> Change {
        self.lists.remove(self.kind, self.selected);
        self.selected = within(self.selected, self.lists.count(self.kind));
        self.save(Screen::List, with)
    }

    fn touch_list(&mut self, touch: Touch, is_ok: bool, words: &'static Words) -> Change {
        if let Touch::Press(Key::Left | Key::Right) = touch {
            (self.kind, self.selected) = (self.kind.other(), 0);
            return Change::Returned;
        }
        if !is_ok {
            self.selected = step(self.selected, self.rows(), touch);
            return Change::Moved;
        }
        if self.selected >= self.lists.count(self.kind) {
            return self.ask(Asked::New, words);
        }
        self.screen = Screen::Task { selected: 0 };
        Change::Opened
    }

    fn touch_task(&mut self, selected: usize, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let words = WORDS.of(with.language);
        self.screen = match ENTRIES.get(selected) {
            Some(Entry::Mark) if is_ok => return self.mark(with),
            // Without any there is nothing to read, so it is written at once.
            Some(Entry::About) if is_ok && self.task().about.is_empty() => return self.ask(Asked::About, words),
            Some(Entry::About) if is_ok => Screen::About(Scroll::default()),
            Some(Entry::Rename) if is_ok => return self.ask(Asked::Name, words),
            Some(Entry::Delete) if is_ok => Screen::Sure { selected: 0 },
            _ => {
                self.screen = Screen::Task { selected: step(selected, ENTRIES.len(), touch) };
                return Change::Moved;
            }
        };
        Change::Opened
    }

    fn show_list(&self, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let count = self.lists.count(self.kind);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            if at < count {
                show(Row::new(Name(self.lists.task(self.kind, at).name), Action::press(words.open)));
            } else {
                show(Row::of(Action::press(words.new)).icon(Icon::Plus));
            }
        };
        let (title, heading, body, action) = match self.kind {
            Kind::ToDo => (words.to_do, words.no_task, "", Some(Action::press(words.new))),
            Kind::Done => (words.done, words.none_done, words.how_done, None),
        };
        let empty = Some(Message { picture: Picture::Dolphin, heading, body, progress: None });
        let list = List { count: self.rows(), selected: self.selected, row: &row, empty };
        let tabs = Some(Tabs { icons: &[Icon::Pencil, Icon::Check], selected: self.kind as usize });
        show(&View { tabs, action, ..View::new(title, Content::List(list)) });
    }

    fn show_task(&self, selected: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let task = self.task();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let (label, icon) = match ENTRIES[at] {
                Entry::Mark if self.kind == Kind::ToDo => (words.mark_done, Icon::Check),
                Entry::Mark => (words.mark_to_do, Icon::Turn),
                Entry::About if task.about.is_empty() => (words.about, Icon::Plus),
                Entry::About => (words.about, Icon::Eye),
                Entry::Rename => (words.rename, Icon::Pencil),
                Entry::Delete => (words.delete, Icon::Trash),
            };
            show(Row::of(Action::press(label)).icon(icon));
        };
        let list = List { count: ENTRIES.len(), selected, row: &row, empty: None };
        show(&View::new(Name(task.name), Content::Menu(list)));
    }
}

fn message<'a>(heading: &'a str, body: &'a str) -> Content<'a> {
    Content::Message(Message { picture: Picture::Icon(Icon::Warning), heading, body, progress: None })
}

impl App for Tasks {
    const ABOUT: About = About {
        id: "tasks",
        name: Both { english: "Tasks", portuguese: "Tarefas" },
        purpose: Both { english: "Keeps what you have to do", portuguese: "Guarda o que você tem para fazer" },
        group: Group::Tools,
        folder: "tasks",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/MadLadSquad/FlipperTasks",
            authors: "Stanislav Vasilev (Madman10K)",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: EXAMPLES, steps: &[] },
        Scene { name: "the end of the list", card: EXAMPLES, steps: &[Step::Press(Key::Up)] },
        Scene { name: "what is done", card: EXAMPLES, steps: &[Step::Press(Key::Right)] },
        Scene { name: "a task", card: EXAMPLES, steps: &[Step::Press(Key::Ok)] },
        Scene { name: "what it is about", card: EXAMPLES, steps: &[Step::Press(Key::Ok), Step::Press(Key::Ok)] },
        Scene {
            name: "to delete it",
            card: EXAMPLES,
            steps: &[Step::Press(Key::Ok), Step::Press(Key::Up), Step::Press(Key::Ok)],
        },
        Scene {
            name: "a task that is done",
            card: EXAMPLES,
            steps: &[Step::Press(Key::Right), Step::Press(Key::Ok), Step::Press(Key::Down)],
        },
        Scene { name: "no task", card: Card::In(&[]), steps: &[] },
        Scene {
            name: "a new task",
            card: Card::In(&[]),
            steps: &[Step::Press(Key::Ok), Step::Type("Water the plants")],
        },
        Scene { name: "nothing is done", card: Card::In(&[]), steps: &[Step::Press(Key::Right)] },
        Scene { name: "no card", card: Card::Out, steps: &[] },
        Scene {
            name: "a change that is not saved",
            card: EXAMPLES,
            steps: &[Step::Press(Key::Ok), Step::Press(Key::Down), Step::PullCard, Step::Press(Key::Ok)],
        },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        let mut new =
            Self { lists: Lists::default(), kind: Kind::ToDo, selected: 0, screen: Screen::List, asked: None };
        new.load(with);
        new
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let task = self.task();
        match &self.screen {
            Screen::List => self.show_list(words, show),
            Screen::Task { selected } => self.show_task(*selected, words, show),
            Screen::About(scroll) => {
                let action = Some(Action::press(words.edit));
                let page = Content::Page(Page::new(task.about, scroll));
                show(&View { action, ..View::new(Name(task.name), page) });
            }
            Screen::Sure { selected } => {
                let answers = [Action::press(words.keep), Action::press(words.delete)];
                let (icon, thing) = (Icon::Trash, Name(task.name));
                let question = Question { icon, thing, words: "", by: "", answers: &answers, selected: *selected };
                show(&View::new(words.delete_question, Content::Question(question)));
            }
            Screen::NotRead(Problem::Card(trouble)) => {
                let action = Some(Action::press(words.try_again));
                show(&View { action, ..View::new(words.title, Content::Message(trouble.message(language))) });
            }
            Screen::NotRead(Problem::TooLong) => {
                show(&View::new(words.title, message(words.too_long, words.too_long_body)));
            }
            Screen::NotSaved(trouble) => {
                let action = Some(Action::press(words.try_again));
                show(&View { action, ..View::new(words.not_saved, Content::Message(trouble.message(language))) });
            }
            Screen::NoRoom => show(&View::new(words.title, message(words.no_room, words.no_room_body))),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        match &mut self.screen {
            Screen::List => self.touch_list(touch, is_ok, WORDS.of(with.language)),
            Screen::Task { selected } => {
                let selected = *selected;
                self.touch_task(selected, touch, is_ok, with)
            }
            Screen::About(_) if is_ok => self.ask(Asked::About, WORDS.of(with.language)),
            Screen::About(scroll) => {
                scroll.touch(touch);
                Change::Stay
            }
            Screen::Sure { selected } if !is_ok => {
                *selected = step(*selected, 2, touch);
                Change::Moved
            }
            Screen::Sure { selected: 1 } => self.delete(with),
            Screen::Sure { .. } => {
                self.screen = Screen::Task { selected: 0 };
                Change::Returned
            }
            Screen::NotRead(Problem::Card(_)) if is_ok => {
                self.load(with);
                Change::Opened
            }
            Screen::NotSaved(_) if is_ok => self.save(Screen::List, with),
            Screen::NotRead(_) | Screen::NotSaved(_) | Screen::NoRoom => Change::Stay,
        }
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        let (Some(asked), Answer::Text(text)) = (self.asked.take(), answer) else { return Change::Returned };
        let has_room = match asked {
            Asked::New => self.lists.add(text),
            Asked::Name => self.lists.change(self.kind, self.selected, Some(text), None),
            Asked::About => self.lists.change(self.kind, self.selected, None, Some(text)),
        };
        if !has_room {
            self.screen = Screen::NoRoom;
            return Change::Opened;
        }
        if let Asked::New = asked {
            self.selected = self.lists.count(self.kind).saturating_sub(1);
        }
        // After the name of a new task comes what it is about, and with Back there is no more to say.
        let selected = if let Asked::Name = asked { Entry::Rename as usize } else { Entry::About as usize };
        self.save(Screen::Task { selected }, with)
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        self.screen = match self.screen {
            Screen::List | Screen::NotRead(_) => return None,
            Screen::About(_) | Screen::Sure { .. } => Screen::Task { selected: 0 },
            Screen::Task { .. } | Screen::NotSaved(_) | Screen::NoRoom => Screen::List,
        };
        Some(Change::Returned)
    }

    fn leave(&mut self, with: &mut With<'_>) {
        // The person knows already, and there is no screen any more to say it on.
        let _ = self.lists.save(with.files);
    }
}

const EXAMPLES: Card = Card::In(&[
    (
        "todo.save",
        "+ New task\nDescribes a new task\nBuy milk\nTwo liters, and bread for the weekend\nDentist\n\n\
        Books\nBack to the library before Friday\nPlants\nThe large one in the hall too",
    ),
    ("done.save", "Passport\nIt is valid until 2036\nFix the bike\n"),
]);
