// SPDX-License-Identifier: GPL-3.0-only

//! Says what the messages of a CAN bus mean. A person describes the signals once, and then types a message or opens a
//! log of a computer. It is connected to no bus and sends nothing.
//!
//! The signals are the files of Momentum's CAN Tools, and what the numbers mean is in `protocols/can`.

#![no_std]
#![forbid(unsafe_code)]

mod editor;
mod kept;
mod reading;
mod scenes;
mod show;
mod words;

use oxiflipper_can::{Id, Message};
use oxiflipper_design::{Drawing, Key, Line, Scroll, Signal as Tell, Touch, View, drawing, step, within};
use oxiflipper_kit::{About, Answer, App, Ask, Both, Bytes, Change, Group, Language, Origin, Scene, Trouble, With};

use editor::{Draft, Field, Lack};
use kept::{FileName, Kept};
use reading::{Reading, State};
use words::{WORDS, Words};

pub struct CanTools {
    screen: Screen,
    home: usize,
    kept: Kept,
    draft: Draft,
    /// What the person was asked for.
    asked: Asked,
    /// What was typed last. The next message is often almost the same.
    bytes: Bytes,
    log: Option<Reading>,
    /// When the work that goes on in pieces began.
    since: u32,
    /// Where the person was looking for a log the last time.
    last_log: Option<Line>,
    /// It was opened with a file, so there is no first screen to go back to.
    has_no_home: bool,
}

enum Screen {
    Home,
    /// Their order comes first, and then the signals.
    Signals {
        selected: usize,
    },
    /// The file in this place cannot be read.
    Damaged {
        at: usize,
    },
    Editor {
        selected: usize,
    },
    Dbc(Scroll),
    Sure {
        doubt: Doubt,
        selected: usize,
    },
    Deleted {
        at: usize,
    },
    Problem(Problem),
    /// There is nothing to read a message with.
    NoSignals,
    /// Which one: those that have signals.
    Messages {
        selected: usize,
    },
    /// Its bytes come first, and then the signals.
    Values {
        message: Message,
        selected: usize,
    },
    /// How far it is comes first, and then the signals.
    Log {
        selected: usize,
    },
    LogCounts(Scroll),
    /// All that the log says of the signal in this place.
    LogSignal {
        at: usize,
        scroll: Scroll,
    },
    NoMessages,
    NoLog(Trouble),
}

#[derive(Clone, Copy)]
enum Doubt {
    /// The file in this place.
    Delete {
        at: usize,
    },
    Undo,
    Leave,
}

/// Why a signal was not saved, or not deleted.
#[derive(Clone, Copy)]
enum Problem {
    Card(Trouble),
    /// The file in this place.
    IsStillThere {
        at: usize,
        trouble: Trouble,
    },
    DoesNotFit,
    NameInUse,
}

#[derive(Clone, Copy)]
enum Asked {
    Field(Field),
    Bytes(Id),
    Log,
}

/// The rows of the first screen, in order.
#[derive(Clone, Copy)]
enum Home {
    Message,
    Log,
    Signals,
    New,
}

const HOME: [Home; 4] = [Home::Message, Home::Log, Home::Signals, Home::New];
const FOLDER: &str = "/ext/apps_data/dbc_signals/";

/// What the app is waiting for, before a screen that needs the signals can say anything.
enum Waits {
    ForSignals,
    /// They cannot be read, and nothing can be saved.
    ForCard(Trouble),
}

impl CanTools {
    fn waits(&self) -> Option<Waits> {
        if matches!(self.screen, Screen::Home) {
            return None;
        }
        match self.kept.trouble {
            Some(trouble) => Some(Waits::ForCard(trouble)),
            None => (!self.kept.is_ready()).then_some(Waits::ForSignals),
        }
    }

    fn open_to(&mut self, screen: Screen) -> Change {
        self.screen = screen;
        Change::Opened
    }

    /// Where the person is when they are done with what they opened.
    fn go_back_to(&mut self, screen: Screen) -> Change {
        self.screen = screen;
        Change::Returned
    }

    fn open_file(&mut self, file: &str, with: &mut With<'_>) {
        if let Ok(signal) = kept::read(with.files, file) {
            let name = file.strip_prefix(FOLDER).filter(|name| !name.contains('/'));
            self.draft = Draft::of(name.and_then(FileName::whole), &signal);
            self.screen = Screen::Editor { selected: 0 };
        } else {
            self.begin_log(&Line::of(file), with);
        }
    }

    fn begin_log(&mut self, file: &Line, with: &mut With<'_>) -> Change {
        self.last_log = Some(file.clone());
        match Reading::new(with.files, file) {
            Ok(reading) => {
                (self.log, self.since) = (Some(reading), with.now);
                self.open_to(Screen::Log { selected: 0 })
            }
            Err(trouble) => self.open_to(Screen::NoLog(trouble)),
        }
    }

    fn ask_log(&mut self, words: &'static Words) -> Change {
        self.asked = Asked::Log;
        let (title, empty, at) = (words.which_log, words.no_logs, self.last_log.clone());
        Change::Ask(Ask::Browse { title, ends: &[".log", ".txt"], empty, top: "/ext", at })
    }

    fn ask_bytes(&mut self, id: Id, words: &'static Words) -> Change {
        self.asked = Asked::Bytes(id);
        Change::Ask(Ask::Hex { title: words.bytes, least: 1, most: Message::LONGEST, bytes: self.bytes })
    }

    fn ask_field(&mut self, field: Field, words: &'static Words) -> Change {
        let Some(ask) = self.draft.question(field, words) else { return Change::Stay };
        self.asked = Asked::Field(field);
        Change::Ask(ask)
    }

    fn save(&mut self, with: &mut With<'_>) -> Change {
        let draft = &mut self.draft;
        let signal = match draft.signal() {
            Ok(signal) => signal,
            // What is missing is asked for, and then Save is pressed again.
            Err(Lack::Field(field)) => return self.ask_field(field, WORDS.of(with.language)),
            Err(Lack::Room) => return self.open_to(Screen::Problem(Problem::DoesNotFit)),
        };
        if self.kept.has_name(draft.name(), draft.file.as_ref()) {
            return self.open_to(Screen::Problem(Problem::NameInUse));
        }
        let has_new_name = draft.has_new_name();
        if let Err(trouble) = self.kept.save(with.files, &mut draft.file, signal, has_new_name) {
            return self.open_to(Screen::Problem(Problem::Card(trouble)));
        }
        let place = draft.file.as_ref().and_then(|file| self.kept.place_of(file));
        (self.draft, self.has_no_home) = (Draft::new(), false);
        self.open_to(Screen::Signals { selected: place.map_or(0, |at| at + 1) })
    }

    fn delete(&mut self, at: usize, with: &mut With<'_>) -> Change {
        match self.kept.delete(with.files, at) {
            Ok(()) => {
                (self.draft, self.has_no_home) = (Draft::new(), false);
                self.open_to(Screen::Deleted { at })
            }
            Err(trouble) => self.open_to(Screen::Problem(Problem::IsStillThere { at, trouble })),
        }
    }

    /// Where the row of the signal in this place is, or of the one that took it.
    fn row_of(&self, at: usize) -> Screen {
        Screen::Signals { selected: within(at + 1, self.kept.count() + 1) }
    }

    fn leave_editor(&mut self) -> Option<Change> {
        if self.has_no_home {
            return None;
        }
        let place = self.draft.file.as_ref().and_then(|file| self.kept.place_of(file));
        let screen = place.map_or(Screen::Home, |at| self.row_of(at));
        self.draft = Draft::new();
        Some(self.go_back_to(screen))
    }

    fn touch_home(&mut self, touch: Touch, is_ok: bool, words: &'static Words) -> Change {
        let Some(row) = HOME.get(self.home).filter(|_| is_ok) else {
            self.home = step(self.home, HOME.len(), touch);
            return Change::Moved;
        };
        match row {
            Home::Message => self.open_to(Screen::Messages { selected: 0 }),
            // Without signals a log says nothing, so the person hears that before they look for one.
            Home::Log if self.kept.is_ready() && self.kept.signals().next().is_none() => {
                self.open_to(Screen::NoSignals)
            }
            Home::Log => self.ask_log(words),
            Home::Signals => self.open_to(Screen::Signals { selected: 0 }),
            Home::New => self.describe(),
        }
    }

    fn describe(&mut self) -> Change {
        self.draft = Draft::new();
        self.open_to(Screen::Editor { selected: 0 })
    }

    fn touch_signals(&mut self, selected: usize, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if self.kept.count() == 0 {
            return if is_ok { self.describe() } else { Change::Stay };
        }
        let is_aside = matches!(touch, Touch::Press(Key::Left | Key::Right));
        if selected == 0 && (is_ok || is_aside) {
            self.kept.change_order(with.files);
            return Change::Moved;
        }
        if let Some(entry) = selected.checked_sub(1).and_then(|at| self.kept.get(at))
            && is_ok
        {
            return match &entry.signal {
                Ok(signal) => {
                    self.draft = Draft::of(Some(entry.file.clone()), signal);
                    self.open_to(Screen::Editor { selected: 0 })
                }
                Err(_) => self.open_to(Screen::Damaged { at: selected - 1 }),
            };
        }
        self.screen = Screen::Signals { selected: step(selected, show::count_signals(&self.kept), touch) };
        Change::Moved
    }

    fn touch_editor(&mut self, selected: usize, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if let Some(field) = self.draft.field(selected) {
            if self.draft.change(field, touch, is_ok) {
                return Change::Moved;
            }
            let sure = |doubt| Screen::Sure { doubt, selected: 0 };
            match field {
                Field::Save if is_ok => return self.save(with),
                Field::Dbc if is_ok => return self.open_to(Screen::Dbc(Scroll::default())),
                Field::Undo if is_ok => return self.open_to(sure(Doubt::Undo)),
                Field::Delete if is_ok => {
                    let place = self.draft.file.as_ref().and_then(|file| self.kept.place_of(file));
                    return place.map_or(Change::Stay, |at| self.open_to(sure(Doubt::Delete { at })));
                }
                _ if is_ok => return self.ask_field(field, WORDS.of(with.language)),
                _ => {}
            }
        }
        self.screen = Screen::Editor { selected: step(selected, self.draft.count(), touch) };
        Change::Moved
    }

    fn answer(&mut self, doubt: Doubt, is_yes: bool, with: &mut With<'_>) -> Change {
        match doubt {
            Doubt::Delete { at } if is_yes => self.delete(at, with),
            Doubt::Undo => {
                if is_yes {
                    self.draft.undo();
                }
                self.go_back_to(Screen::Editor { selected: 0 })
            }
            Doubt::Leave if is_yes => self.leave_editor().unwrap_or(Change::Leave),
            Doubt::Delete { at } => self.keep(at),
            Doubt::Leave => self.go_back_to(Screen::Editor { selected: 0 }),
        }
    }

    /// It was not deleted after all.
    fn keep(&mut self, at: usize) -> Change {
        let is_damaged = self.kept.get(at).is_some_and(|entry| entry.signal.is_err());
        let selected = self.draft.place_of(Field::Delete);
        self.go_back_to(if is_damaged { self.row_of(at) } else { Screen::Editor { selected } })
    }

    fn touch_log(&mut self, selected: usize, touch: Touch, is_ok: bool, now: u32) -> Change {
        let Some(log) = &mut self.log else { return Change::Stay };
        match (selected, log.state) {
            (0, State::Stopped) if is_ok => {
                (log.state, self.since) = (State::Running, now);
                Change::Moved
            }
            (0, State::Over) if is_ok => self.open_to(Screen::LogCounts(Scroll::default())),
            (1.., _) if is_ok => self.open_to(Screen::LogSignal { at: selected - 1, scroll: Scroll::default() }),
            _ => {
                self.screen = Screen::Log { selected: step(selected, self.kept.signals().count() + 1, touch) };
                Change::Moved
            }
        }
    }

    fn read_log(&mut self, with: &mut With<'_>) -> Change {
        let Some(log) = &mut self.log else { return Change::Stay };
        if let Err(trouble) = log.go_on(with.files, &self.kept) {
            self.log = None;
            self.screen = Screen::NoLog(trouble);
            return Change::Says(Tell::Failed);
        }
        if log.state != State::Over {
            return Change::Progress;
        }
        if log.counts.messages == 0 {
            self.log = None;
            self.screen = Screen::NoMessages;
            return Change::Says(Tell::Failed);
        }
        Change::Says(Tell::Done)
    }

    /// Goes home, or closes the app when it was opened with a file.
    fn leave_log(&mut self) -> Option<Change> {
        self.log = None;
        if self.has_no_home { None } else { Some(self.go_back_to(Screen::Home)) }
    }
}

impl App for CanTools {
    const ABOUT: About = About {
        id: "can_tools",
        name: Both { english: "CAN Tools", portuguese: "CAN Tools" },
        purpose: Both {
            english: "Says what the messages of a CAN bus mean",
            portuguese: "Diz o que significam as mensagens de um barramento CAN",
        },
        group: Group::Tools,
        folder: "dbc_signals",
        old_folder: None,
        origin: Origin::Behavior {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/can_tools",
            authors: "MatthewKuKanich",
        },
    };

    /// The two wires of a bus as a bit goes over them.
    const ICON: Option<Drawing<'static>> = Some(drawing!(
        "..#####.."
        "..#...#.."
        "..#...#.."
        "###...###"
        "........."
        "###...###"
        "..#...#.."
        "..#...#.."
        "..#####.."
    ));

    const SCENES: &'static [Scene] = scenes::SCENES;

    fn open(file: Option<&str>, with: &mut With<'_>) -> Self {
        let mut app = Self {
            screen: Screen::Home,
            home: 0,
            kept: Kept::new(with.files),
            draft: Draft::new(),
            asked: Asked::Log,
            bytes: Bytes::default(),
            log: None,
            since: with.now,
            last_log: None,
            has_no_home: file.is_some(),
        };
        if let Some(file) = file {
            app.open_file(file, with);
        }
        app
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        self.show_screen(language, show);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if self.waits().is_some() {
            return Change::Stay;
        }
        let words = WORDS.of(with.language);
        match &mut self.screen {
            Screen::Home => self.touch_home(touch, is_ok, words),
            Screen::Signals { selected } => {
                let selected = *selected;
                self.touch_signals(selected, touch, is_ok, with)
            }
            Screen::Editor { selected } => {
                let selected = *selected;
                self.touch_editor(selected, touch, is_ok, with)
            }
            Screen::Damaged { at } if is_ok => {
                let doubt = Doubt::Delete { at: *at };
                self.open_to(Screen::Sure { doubt, selected: 0 })
            }
            Screen::Dbc(scroll) | Screen::LogCounts(scroll) | Screen::LogSignal { scroll, .. } => {
                scroll.touch(touch);
                Change::Stay
            }
            Screen::Sure { doubt, selected } if is_ok => {
                let (doubt, is_yes) = (*doubt, *selected == 1);
                self.answer(doubt, is_yes, with)
            }
            Screen::Sure { selected, .. } => {
                *selected = step(*selected, 2, touch);
                Change::Moved
            }
            Screen::Deleted { at } if matches!(touch, Touch::Press(_)) => {
                let at = *at;
                let screen = self.row_of(at);
                self.go_back_to(screen)
            }
            Screen::NoSignals if is_ok => self.describe(),
            Screen::Messages { selected } => {
                let selected = *selected;
                let id = self.kept.ids().nth(selected);
                match id {
                    None if is_ok => self.describe(),
                    Some(id) if is_ok => self.ask_bytes(id, words),
                    _ => {
                        self.screen = Screen::Messages { selected: step(selected, self.kept.ids().count(), touch) };
                        Change::Moved
                    }
                }
            }
            Screen::Values { message, selected } => {
                let id = message.id;
                // Only the bytes have something to do.
                if is_ok {
                    return self.ask_bytes(id, words);
                }
                let count = self.kept.signals().filter(|signal| signal.id == id).count() + 1;
                *selected = step(*selected, count, touch);
                Change::Moved
            }
            Screen::Log { selected } => {
                let selected = *selected;
                self.touch_log(selected, touch, is_ok, with.now)
            }
            Screen::NoMessages | Screen::NoLog(_) if is_ok => self.ask_log(words),
            Screen::Damaged { .. }
            | Screen::Deleted { .. }
            | Screen::Problem(_)
            | Screen::NoSignals
            | Screen::NoMessages
            | Screen::NoLog(_) => Change::Stay,
        }
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        let screen = match &self.screen {
            Screen::Home => return None,
            // What was typed waits for the card.
            Screen::Editor { .. } if self.waits().is_none() && self.draft.has_changed() => {
                return Some(self.open_to(Screen::Sure { doubt: Doubt::Leave, selected: 0 }));
            }
            Screen::Editor { .. } => return self.leave_editor(),
            Screen::Damaged { at } | Screen::Deleted { at } => self.row_of(*at),
            Screen::Dbc(_) => Screen::Editor { selected: self.draft.place_of(Field::Dbc) },
            Screen::Problem(Problem::DoesNotFit) => Screen::Editor { selected: self.draft.place_of(Field::Length) },
            Screen::Problem(Problem::NameInUse) => Screen::Editor { selected: self.draft.place_of(Field::Name) },
            Screen::Problem(Problem::IsStillThere { at, .. }) => {
                let at = *at;
                return Some(self.keep(at));
            }
            Screen::Problem(Problem::Card(_)) => Screen::Editor { selected: self.draft.place_of(Field::Save) },
            Screen::Sure { doubt, .. } => {
                return Some(match *doubt {
                    Doubt::Delete { at } => self.keep(at),
                    Doubt::Undo | Doubt::Leave => self.go_back_to(Screen::Editor { selected: 0 }),
                });
            }
            Screen::Values { message, .. } => {
                let place = self.kept.ids().position(|id| id == message.id);
                Screen::Messages { selected: place.unwrap_or(0) }
            }
            Screen::Log { .. } => {
                // The first one stops it, and what was found stays.
                if let Some(log) = self.log.as_mut().filter(|log| log.state == State::Running) {
                    log.state = State::Stopped;
                    self.screen = Screen::Log { selected: 0 };
                    return Some(Change::Moved);
                }
                return self.leave_log();
            }
            Screen::NoMessages | Screen::NoLog(_) => return self.leave_log(),
            Screen::LogCounts(_) => Screen::Log { selected: 0 },
            Screen::LogSignal { at, .. } => Screen::Log { selected: at + 1 },
            Screen::Signals { .. } | Screen::NoSignals | Screen::Messages { .. } => Screen::Home,
        };
        Some(self.go_back_to(screen))
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        let words = WORDS.of(with.language);
        match (self.asked, answer) {
            (_, Answer::Nothing) => {}
            (Asked::Field(field), answer) => {
                if let (Field::Name, Answer::Text(name)) = (field, answer)
                    && self.kept.has_name(name, self.draft.file.as_ref())
                {
                    return Change::Refused(words.name_in_use);
                }
                // Rows come and go with what is in the others, and Save asks for what it needs.
                let Screen::Editor { selected } = &mut self.screen else { return Change::Returned };
                let row = self.draft.field(*selected);
                if let Err(why) = self.draft.take(field, answer, words) {
                    return Change::Refused(why);
                }
                *selected = row.map_or(0, |row| self.draft.place_of(row));
            }
            (Asked::Bytes(id), Answer::Hex(bytes)) => {
                self.bytes = Bytes::new(bytes).unwrap_or_default();
                if let Some(message) = Message::new(id, bytes) {
                    return self.open_to(Screen::Values { message, selected: 0 });
                }
            }
            (Asked::Log, Answer::File(file)) => return self.begin_log(file, with),
            _ => {}
        }
        Change::Returned
    }

    fn wakes(&self) -> Option<u32> {
        let is_reading = self.log.as_ref().is_some_and(|log| log.state == State::Running);
        // A time that is over is now.
        (!self.kept.is_ready() || is_reading).then_some(self.since)
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        if self.kept.is_ready() {
            return self.read_log(with);
        }
        let was_waiting = self.waits().is_some();
        self.kept.go_on(with.files);
        match self.screen {
            _ if !self.kept.is_ready() || !was_waiting => Change::Stay,
            Screen::Log { .. } if self.kept.trouble.is_none() && self.kept.signals().next().is_none() => {
                self.log = None;
                self.open_to(Screen::NoSignals)
            }
            _ => Change::Opened,
        }
    }

    /// The signals of the other card are others. What was typed stays.
    fn card_changed(&mut self, with: &mut With<'_>) -> Change {
        (self.kept, self.log, self.since) = (Kept::new(with.files), None, with.now);
        match self.screen {
            Screen::Home => Change::Stay,
            Screen::Editor { .. } | Screen::Dbc(_) => Change::Moved,
            _ if self.draft.has_changed() => self.go_back_to(Screen::Editor { selected: 0 }),
            _ => {
                self.has_no_home = false;
                self.go_back_to(Screen::Home)
            }
        }
    }
}
