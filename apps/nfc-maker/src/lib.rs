// SPDX-License-Identifier: GPL-3.0-only

//! Makes NFC tags with a link, a contact, a network and the like, as the `.nfc` files that the NFC area uses and writes.

#![no_std]
#![forbid(unsafe_code)]

mod draft;
mod icon;
mod words;

pub mod message;
pub mod tag;

use oxiflipper_design::{
    Action, Content, Detail, Icon, Key, Line, List, Message, Name, Picture, Question, Row, Touch, View, step,
};
use oxiflipper_kit::{
    About, Answer, App, Ask, Both, Bytes, Card, Change, Group, Language, License, Origin, Right, try_again,
};
use oxiflipper_kit::{Rights, Scene, Step, Trouble, With, file_named};

use draft::{Draft, Entry, Field, Kind};
use message::{Encryption, ROOM, Security};
use tag::{Numbers, Tag};
use words::{WORDS, Words};

/// Where the NFC area has its files.
const FOLDER: &str = "/ext/nfc/";
const ENDS: &str = ".nfc";
/// How long the name of a network is at most, in bytes. The keyboard counts letters.
const NETWORK: usize = 32;

pub struct NfcMaker {
    screen: Screen,
    home: usize,
    draft: Draft,
}

#[derive(Clone, Copy)]
enum Screen {
    Home,
    Form {
        row: usize,
    },
    Tags {
        selected: usize,
    },
    /// Whether to lose what was not saved.
    Sure {
        selected: usize,
    },
    Saved,
    Problem(Problem),
}

#[derive(Clone, Copy)]
enum Problem {
    Card(Trouble),
    LongNetwork,
    /// Of this many bytes.
    Small(Tag, usize),
    SmallAll,
    /// A SLIX cannot have the number that was typed.
    Number(Tag, [u8; 4]),
}

/// The one before or after this one, and round at the ends.
fn turned<T: Copy + PartialEq>(all: &[T], now: T, touch: Touch) -> T {
    let steps = if touch == Touch::Press(Key::Left) { all.len() - 1 } else { 1 };
    let at = all.iter().position(|other| *other == now).unwrap_or(0);
    all[(at + steps) % all.len()]
}

impl NfcMaker {
    fn begin(&mut self, kind: Kind, with: &mut With<'_>) -> Change {
        let mut random = || with.random.below(256) as u8;
        // The number of NXP comes first. The fourth byte may not be 88, and the last starts with 8 in all that were seen.
        let short = [4, random(), random(), random() | 1, random(), random(), random() & 0x0F | 0x80];
        // How that of a SLIX begins is known when the person chooses one.
        let slix = [0, 0, 0, 0, random(), random(), random(), random()];
        self.draft = Draft::new(kind, Numbers { short, slix });
        self.draft.measure(with.language);
        self.screen = Screen::Form { row: 0 };
        // The first thing that the person has to say is asked for at once.
        match self.draft.missing() {
            Some(entry) => self.ask(entry, with.language),
            None => Change::Opened,
        }
    }

    fn ask(&mut self, entry: Entry, language: Language) -> Change {
        let words = WORDS.of(language);
        let hex = |title, bytes: &[u8]| {
            let count = bytes.len();
            Change::Ask(Ask::Hex { title, least: count, most: count, bytes: Bytes::new(bytes).unwrap_or_default() })
        };
        match entry {
            Entry::Address => hex(words.address, &self.draft.address.unwrap_or_default()),
            Entry::Uid => hex("UID", self.draft.numbers.of(self.draft.tag)),
            Entry::Text(field) => {
                let text = match self.draft.text(field) {
                    "" if field == Field::Phone => "+",
                    text => text,
                };
                let text = Line::from_format(format_args!("{text}"));
                let (title, longest) = ((words.field)(field), field.longest());
                Change::Ask(if !self.draft.is_needed(field) {
                    Ask::Optional { title, longest, text }
                } else if field.is_exact() {
                    Ask::Exact { title, longest, text }
                } else {
                    Ask::Text { title, longest, text }
                })
            }
            Entry::Security | Entry::Encryption | Entry::Tag | Entry::Save => Change::Stay,
        }
    }

    /// Something that the message says is another now.
    fn changed(&mut self, language: Language) {
        self.draft.has_changed = true;
        self.draft.measure(language);
    }

    fn problem(&mut self, problem: Problem) -> Change {
        self.screen = Screen::Problem(problem);
        Change::Opened
    }

    fn is_network_too_long(&self) -> bool {
        self.draft.text(Field::Network).len() > NETWORK
    }

    fn save(&mut self, language: Language) -> Change {
        if let Some(entry) = self.draft.missing() {
            self.screen = Screen::Form { row: self.draft.row_of(entry) };
            return self.ask(entry, language);
        }
        if self.is_network_too_long() {
            return self.problem(Problem::LongNetwork);
        }
        match (self.draft.length, self.draft.chosen_tag()) {
            (Some(length), Some(tag)) if tag.has_room(length) => {
                let words = WORDS.of(language);
                let name = match self.draft.name.as_str() {
                    "" => self.draft.own_name((words.kind)(self.draft.kind)),
                    _ => self.draft.name.clone(),
                };
                let own = Some(Line::from_format(format_args!("{FOLDER}")));
                Change::Ask(Ask::Name { title: words.name, ends: ENDS, name, own })
            }
            (Some(length), Some(tag)) => self.problem(Problem::Small(tag, tag.takes(length))),
            _ => self.problem(Problem::SmallAll),
        }
    }

    fn save_as(&mut self, name: &str, with: &mut With<'_>) -> Change {
        self.draft.name = Line::from_format(format_args!("{name}"));
        let mut message = [0; ROOM];
        let Some((tag, length)) = self.draft.chosen_tag().zip(self.draft.write(with.language, &mut message)) else {
            return self.problem(Problem::SmallAll);
        };
        let folder = Line::from_format(format_args!("{FOLDER}"));
        let saved = file_named(name, ENDS, Some(&folder))
            .and_then(|file| tag.save(with.files, file.as_str(), self.draft.numbers, &mut message, length));
        match saved {
            Ok(()) => {
                self.draft.has_changed = false;
                self.screen = Screen::Saved;
                Change::Opened
            }
            Err(trouble) => self.problem(Problem::Card(trouble)),
        }
    }

    fn touch_form(&mut self, row: usize, touch: Touch, is_ok: bool, language: Language) -> Change {
        let is_turned = is_ok || matches!(touch, Touch::Press(Key::Left | Key::Right));
        match self.draft.entry(row) {
            Some(Entry::Security) if is_turned => {
                self.draft.security = turned(&Security::ALL, self.draft.security, touch);
                self.changed(language);
            }
            Some(Entry::Encryption) if is_turned => {
                self.draft.encryption = turned(&Encryption::ALL, self.draft.encryption, touch);
                self.changed(language);
            }
            Some(Entry::Tag) if is_ok => {
                let chosen = self.draft.tag.and_then(|tag| Tag::ALL.iter().position(|other| *other == tag));
                self.screen = Screen::Tags { selected: chosen.map_or(0, |at| at + 1) };
                return Change::Opened;
            }
            Some(Entry::Save) if is_ok => return self.save(language),
            Some(entry) if is_ok => return self.ask(entry, language),
            _ => self.screen = Screen::Form { row: step(row, self.draft.count(), touch) },
        }
        Change::Moved
    }

    /// The row for which something was typed, and then the one where the person goes on.
    fn typed(&mut self, answer: Answer<'_>, row: usize, language: Language) -> Change {
        let Some(entry) = self.draft.entry(row) else { return Change::Returned };
        let was_given = self.draft.is_given(entry);
        match (entry, answer) {
            (Entry::Text(field), Answer::Text(text)) => {
                // A country's plus is only there to begin with.
                let text = if field == Field::Phone && text == "+" { "" } else { text };
                if text.is_empty() && self.draft.is_needed(field) {
                    return Change::Returned;
                }
                self.draft.set(field, text);
                self.changed(language);
                if self.is_network_too_long() {
                    return self.problem(Problem::LongNetwork);
                }
            }
            (Entry::Address, Answer::Hex(bytes)) => self.draft.address = bytes.try_into().ok(),
            (Entry::Uid, Answer::Hex(bytes)) => {
                let tag = self.draft.tag;
                if !self.draft.numbers.set(tag, bytes)
                    && let Some((tag, start)) = tag.and_then(|tag| Some((tag, tag.start()?)))
                {
                    return self.problem(Problem::Number(tag, start));
                }
            }
            _ => return Change::Returned,
        }
        self.changed(language);
        if !was_given {
            let next = match self.draft.entry(row + 1) {
                Some(Entry::Text(_)) => row + 1,
                _ => self.draft.row_of(Entry::Save),
            };
            self.screen = Screen::Form { row: next };
        }
        Change::Returned
    }

    fn show_home(&self, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            show(Row::new((words.kind)(Kind::ALL[at]), Action::press(words.begin)));
        };
        let list = List { count: Kind::ALL.len(), selected: self.home, row: &row, empty: None };
        show(&View::new(words.title, Content::List(list)));
    }

    fn show_form(&self, row: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let draft = &self.draft;
        let rows = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(entry) = draft.entry(at) else { return };
            let action = Action::press(if draft.is_given(entry) { words.change } else { words.add });
            let mut with_bytes = |name, bytes: Option<&[u8]>| {
                let mut line = Line::default();
                for (at, byte) in bytes.unwrap_or_default().iter().enumerate() {
                    let gap = if at == 0 { "" } else { " " };
                    line = Line::from_format(format_args!("{}{gap}{byte:02X}", line.as_str()));
                }
                show(Row::new(name, action).detail(Detail::Text(Name(line.as_str()).into())));
            };
            match entry {
                Entry::Address => with_bytes(words.address, draft.address.as_ref().map(<[u8; 6]>::as_slice)),
                Entry::Uid => with_bytes("UID", Some(draft.numbers.of(draft.tag))),
                Entry::Text(field) => {
                    let text = Name(draft.text(field));
                    show(Row::new((words.field)(field), action).detail(Detail::Text(text.into())));
                }
                Entry::Security => {
                    let value = (words.security_of)(draft.security);
                    show(Row::new(words.security, action).detail(Detail::Choice(value.into())));
                }
                Entry::Encryption => {
                    let value = words.encryption_of(draft.encryption);
                    show(Row::new(words.encryption, action).detail(Detail::Choice(value.into())));
                }
                Entry::Tag => {
                    let tag = draft.chosen_tag().map_or("", Tag::name);
                    show(Row::new(words.tag, action).detail(Detail::Text(tag.into())));
                }
                Entry::Save => show(Row::of(Action::press(words.save).commits())),
            }
        };
        let list = List { count: draft.count(), selected: row, row: &rows, empty: None };
        show(&View::new((words.kind)(draft.kind), Content::List(list)));
    }

    fn show_tags(&self, selected: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let rows = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let tag = at.checked_sub(1).and_then(|at| Tag::ALL.get(at)).copied();
            let icon = if tag == self.draft.tag { Icon::Check } else { Icon::Card };
            let choose = Action::press(words.choose);
            match tag {
                None => show(Row::new(words.smallest, choose).icon(icon)),
                Some(tag) => {
                    let room = Line::from_format(format_args!("{} B", tag.room()));
                    let detail = Detail::Text(room.as_str().into());
                    show(Row::new(tag.short_name(), choose).icon(icon).detail(detail));
                }
            }
        };
        let list = List { count: Tag::ALL.len() + 1, selected, row: &rows, empty: None };
        show(&View::new(words.tag, Content::List(list)));
    }

    fn show_problem(problem: Problem, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let mut tell = |heading, body: &str, action| {
            let message = Message { picture: Picture::Icon(Icon::Warning), heading, body, progress: None };
            show(&View { action, ..View::new(words.title, Content::Message(message)) });
        };
        match problem {
            Problem::Card(trouble) => {
                let view = View::new(words.title, Content::Message(trouble.message(language)));
                show(&View { action: Some(try_again(language)), ..view });
            }
            Problem::LongNetwork => tell(words.too_long, words.too_long_body, Some(Action::press(words.change))),
            Problem::Small(tag, takes) => {
                let ([before, after], tag, room) = (words.too_much_body, tag.name(), tag.room());
                let body = Line::from_format(format_args!("{tag}{before}{room}{after}{takes}"));
                tell(words.too_much, body.as_str(), Some(Action::press(words.choose)));
            }
            Problem::SmallAll => tell(words.too_much_for_all, words.too_much_for_all_body, None),
            Problem::Number(tag, [a, b, c, d]) => {
                let ([before, after], tag) = (words.other_number_body, tag.name());
                let body = Line::from_format(format_args!("{before}{tag}{after}{a:02X} {b:02X} {c:02X} {d:02X}"));
                tell(words.other_number, body.as_str(), Some(Action::press(words.change)));
            }
        }
    }

    /// Back to the form, on the row with this.
    fn return_to(&mut self, entry: Entry) -> Change {
        self.screen = Screen::Form { row: self.draft.row_of(entry) };
        Change::Returned
    }
}

impl App for NfcMaker {
    const ABOUT: About = About {
        id: "nfc_maker",
        name: Both { english: "NFC Maker", portuguese: "Criador NFC" },
        purpose: Both {
            english: "Makes a tag with a link, a contact, a Wi-Fi network and more",
            portuguese: "Cria uma tag com um link, um contato, uma rede Wi-Fi e mais",
        },
        group: Group::Nfc,
        folder: "nfc_maker",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/nfc_maker",
            authors: "WillyJL",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    /// The files are for the NFC area, so they go in its folder.
    const RIGHTS: Rights = Rights::NONE.with(Right::Write);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: EMPTY, steps: &[] },
        Scene { name: "the end of the list", card: EMPTY, steps: &[Step::Press(Key::Up)] },
        Scene { name: "a link is asked for", card: EMPTY, steps: &[Step::Press(Key::Ok)] },
        Scene { name: "a link to save", card: EMPTY, steps: &[Step::Press(Key::Ok), Step::Type("example.org")] },
        Scene {
            name: "its row",
            card: EMPTY,
            steps: &[Step::Press(Key::Ok), Step::Type("example.org/a/long/way"), Step::Press(Key::Down)],
        },
        Scene {
            name: "its number",
            card: EMPTY,
            steps: &[Step::Press(Key::Ok), Step::Type("example.org"), Step::Press(Key::Up)],
        },
        Scene {
            name: "its name",
            card: EMPTY,
            steps: &[Step::Press(Key::Ok), Step::Type("example.org/a"), Step::Press(Key::Ok)],
        },
        Scene {
            name: "it is saved",
            card: EMPTY,
            steps: &[Step::Press(Key::Ok), Step::Type("example.org"), Step::Press(Key::Ok), Step::Type("Garden")],
        },
        Scene {
            name: "the tags",
            card: EMPTY,
            steps: &[
                Step::Press(Key::Ok),
                Step::Type("example.org"),
                Step::Press(Key::Up),
                Step::Press(Key::Up),
                Step::Press(Key::Ok),
            ],
        },
        Scene {
            name: "the last tag",
            card: EMPTY,
            steps: &[
                Step::Press(Key::Ok),
                Step::Type("example.org"),
                Step::Press(Key::Up),
                Step::Press(Key::Up),
                Step::Press(Key::Ok),
                Step::Press(Key::Up),
            ],
        },
        Scene {
            name: "the number of a SLIX2",
            card: EMPTY,
            steps: &[SLIX2[0], SLIX2[1], SLIX2[2], SLIX2[3], SLIX2[4], SLIX2[5], SLIX2[6], SLIX2[7]],
        },
        Scene { name: "a number that no SLIX2 has", card: EMPTY, steps: SLIX2 },
        Scene { name: "a contact", card: EMPTY, steps: CONTACT },
        Scene { name: "a network", card: EMPTY, steps: NETWORK_STEPS },
        Scene {
            name: "its security",
            card: EMPTY,
            steps: &[
                NETWORK_STEPS[0],
                NETWORK_STEPS[1],
                NETWORK_STEPS[2],
                NETWORK_STEPS[3],
                NETWORK_STEPS[4],
                Step::Press(Key::Down),
                Step::Press(Key::Down),
            ],
        },
        Scene {
            name: "its encryption",
            card: EMPTY,
            steps: &[
                NETWORK_STEPS[0],
                NETWORK_STEPS[1],
                NETWORK_STEPS[2],
                NETWORK_STEPS[3],
                NETWORK_STEPS[4],
                Step::Press(Key::Down),
                Step::Press(Key::Down),
                Step::Press(Key::Down),
            ],
        },
        Scene {
            name: "an open network",
            card: EMPTY,
            steps: &[
                NETWORK_STEPS[0],
                NETWORK_STEPS[1],
                NETWORK_STEPS[2],
                NETWORK_STEPS[3],
                NETWORK_STEPS[4],
                Step::Press(Key::Down),
                Step::Press(Key::Down),
                Step::Press(Key::Left),
                Step::Press(Key::Up),
            ],
        },
        Scene {
            name: "a network with a name that is too long",
            card: EMPTY,
            steps: &[
                NETWORK_STEPS[0],
                NETWORK_STEPS[1],
                NETWORK_STEPS[2],
                NETWORK_STEPS[3],
                Step::Type("São João, Conceição e Assunção"),
            ],
        },
        Scene {
            name: "a long text",
            card: EMPTY,
            steps: &[Step::Press(Key::Down), Step::Press(Key::Ok), Step::Type(LONG)],
        },
        Scene {
            name: "too much for the tag",
            card: EMPTY,
            steps: &[
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Type(LONG),
                // To the tags, and then the one with the least room.
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Press(Key::Up),
                Step::Press(Key::Up),
                Step::Press(Key::Ok),
                Step::Press(Key::Down),
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
            ],
        },
        Scene {
            name: "an address",
            card: EMPTY,
            steps: &[
                Step::Press(Key::Up),
                Step::Press(Key::Up),
                Step::Press(Key::Up),
                Step::Press(Key::Ok),
                Step::Type("A4C138112233"),
                Step::Press(Key::Down),
            ],
        },
        Scene { name: "an empty tag", card: EMPTY, steps: &[Step::Press(Key::Up), Step::Press(Key::Ok)] },
        Scene {
            name: "it was not saved",
            card: EMPTY,
            steps: &[Step::Press(Key::Ok), Step::Type("example.org"), Step::Press(Key::Back)],
        },
        Scene {
            name: "no card",
            card: Card::Out,
            steps: &[Step::Press(Key::Ok), Step::Type("example.org"), Step::Press(Key::Ok), Step::Type("Garden")],
        },
    ];

    fn open(_file: Option<&str>, _with: &mut With<'_>) -> Self {
        Self { screen: Screen::Home, home: 0, draft: Draft::new(Kind::Web, Numbers::default()) }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match self.screen {
            Screen::Home => self.show_home(words, show),
            Screen::Form { row } => self.show_form(row, words, show),
            Screen::Tags { selected } => self.show_tags(selected, words, show),
            Screen::Sure { selected } => {
                let answers = [Action::press(words.go_on), Action::press(words.leave)];
                let thing = Name((words.kind)(self.draft.kind));
                let question = Question { icon: Icon::Card, thing, words: "", by: "", answers: &answers, selected };
                show(&View::new(words.lose_it, Content::Question(question)));
            }
            Screen::Saved => {
                let picture = Picture::Icon(Icon::Check);
                let message = Message { picture, heading: words.saved, body: words.saved_body, progress: None };
                let view = View::new(Name(self.draft.name.as_str()), Content::Message(message));
                show(&View { action: Some(Action::press(words.another)), ..view });
            }
            Screen::Problem(problem) => Self::show_problem(problem, language, show),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        match self.screen {
            Screen::Home if is_ok => {
                let kind = Kind::ALL.get(self.home).copied().unwrap_or(Kind::Web);
                self.begin(kind, with)
            }
            Screen::Home => {
                self.home = step(self.home, Kind::ALL.len(), touch);
                Change::Moved
            }
            Screen::Form { row } => self.touch_form(row, touch, is_ok, with.language),
            Screen::Tags { selected } if is_ok => {
                self.draft.choose(selected.checked_sub(1).and_then(|at| Tag::ALL.get(at)).copied());
                self.return_to(Entry::Tag)
            }
            Screen::Tags { selected } => {
                self.screen = Screen::Tags { selected: step(selected, Tag::ALL.len() + 1, touch) };
                Change::Moved
            }
            Screen::Sure { selected: 1 } if is_ok => {
                self.screen = Screen::Home;
                Change::Returned
            }
            Screen::Sure { .. } if is_ok => self.return_to(Entry::Save),
            Screen::Sure { selected } => {
                self.screen = Screen::Sure { selected: step(selected, 2, touch) };
                Change::Moved
            }
            Screen::Saved if is_ok => {
                self.screen = Screen::Home;
                Change::Returned
            }
            Screen::Problem(Problem::Card(_)) if is_ok => {
                let name = self.draft.name.clone();
                self.save_as(name.as_str(), with)
            }
            Screen::Problem(Problem::Small(..)) if is_ok => {
                self.screen = Screen::Tags { selected: 0 };
                Change::Opened
            }
            Screen::Problem(Problem::LongNetwork) if is_ok => {
                self.screen = Screen::Form { row: 0 };
                self.ask(Entry::Text(Field::Network), with.language)
            }
            Screen::Problem(Problem::Number(..)) if is_ok => {
                self.screen = Screen::Form { row: self.draft.row_of(Entry::Uid) };
                self.ask(Entry::Uid, with.language)
            }
            Screen::Saved | Screen::Problem(_) => Change::Stay,
        }
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        Some(match self.screen {
            Screen::Home => return None,
            Screen::Form { .. } if self.draft.has_changed => {
                self.screen = Screen::Sure { selected: 0 };
                Change::Opened
            }
            Screen::Form { .. } => {
                self.screen = Screen::Home;
                Change::Returned
            }
            Screen::Tags { .. } => self.return_to(Entry::Tag),
            // The same one can be saved again, with another tag or another name.
            Screen::Sure { .. } | Screen::Saved | Screen::Problem(_) => self.return_to(Entry::Save),
        })
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        match (answer, self.screen) {
            (Answer::Name(name), _) => self.save_as(name, with),
            // They went back before there was anything.
            (Answer::Nothing, Screen::Form { .. }) if !self.draft.has_changed && self.draft.missing().is_some() => {
                self.screen = Screen::Home;
                Change::Returned
            }
            (answer, Screen::Form { row }) => self.typed(answer, row, with.language),
            _ => Change::Returned,
        }
    }
}

const EMPTY: Card = Card::In(&[]);
/// More than the smallest tag has room for.
const LONG: &str = "The key is under the third stone on the left, beside the old wall. Come in, and mind the dog: she \
                    is asleep in the kitchen. The water is under the sink, and there is wood behind the house.";

/// To the last of the tags, and then a number that a SLIX has.
const SLIX2: &[Step] = &[
    Step::Press(Key::Ok),
    Step::Type("example.org"),
    Step::Press(Key::Up),
    Step::Press(Key::Up),
    Step::Press(Key::Ok),
    Step::Press(Key::Up),
    Step::Press(Key::Ok),
    Step::Press(Key::Down),
    Step::Press(Key::Ok),
    Step::Type("E004011012345678"),
];
const CONTACT: &[Step] = &[
    Step::Press(Key::Down),
    Step::Press(Key::Down),
    Step::Press(Key::Ok),
    Step::Type("Ana"),
    Step::Press(Key::Ok),
    Step::Type("Souza"),
];
const NETWORK_STEPS: &[Step] = &[
    Step::Press(Key::Down),
    Step::Press(Key::Down),
    Step::Press(Key::Down),
    Step::Press(Key::Ok),
    Step::Type("Garden"),
];
