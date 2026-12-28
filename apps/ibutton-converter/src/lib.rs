// SPDX-License-Identifier: GPL-3.0-only

//! Turns a saved Cyfral or Metakom key into a Dallas one, which goes on a blank that anybody can buy.

#![no_std]
#![forbid(unsafe_code)]

mod file;
mod icon;
mod words;

pub mod convert;

use oxiflipper_design::{
    Action, Content, Detail, Details, Fact, Icon, Key, LONGEST, Line, List, Message, Name, Picture, Row, Scroll, Touch,
    View, step,
};
use oxiflipper_ibutton::{Dallas, Rom};
use oxiflipper_kit::{
    About, Answer, App, Ask, Both, Card, Change, Deed, Fault, Group, Kind, Language, License, Origin, try_again,
};
use oxiflipper_kit::{Right, Rights, Scene, Step, Trouble, With, file_named, name_of};

use convert::{Source, Way};
use file::{ENDS, FOLDER};
use words::{WORDS, Words};

pub struct IButtonConverter {
    screen: Screen,
    /// The file that was chosen last, so that the list opens on it.
    last: Option<Line>,
    /// It was opened with a file, so there is no first screen to go back to.
    has_no_home: bool,
}

#[expect(clippy::large_enum_variant, reason = "there is no heap")]
enum Screen {
    Home,
    Loaded(Loaded),
    /// The file is not one that can be converted.
    Unread(Unread),
}

enum Unread {
    Fault(Fault),
    IsDallas,
}

struct Loaded {
    file: Line,
    source: Source,
    /// The way that is selected, which stays when the person comes back to try another one.
    way: usize,
    at: At,
}

#[expect(clippy::large_enum_variant, reason = "there is no heap, and there is one of it")]
enum At {
    Ways,
    Converted(Scroll),
    Saved,
    /// With the name that the person gave it.
    NotSaved(Trouble, Line),
}

impl Way {
    fn name(self, words: &Words) -> &'static str {
        match self {
            Self::Direct => words.direct,
            Self::Reversed => words.reversed,
            Self::Named(name) => name,
        }
    }
}

fn number(rom: Rom) -> Line {
    let [a, b, c, d, e, f, g, h] = rom.0;
    Line::from_format(format_args!("{a:02X} {b:02X} {c:02X} {d:02X} {e:02X} {f:02X} {g:02X} {h:02X}"))
}

impl Loaded {
    fn name(&self) -> &str {
        name_of(self.file.as_str(), ENDS)
    }

    /// The name of the key and the way, cut so that both fit.
    fn ask_name(&self, words: &Words) -> Option<Ask> {
        let way = self.source.convert(self.way)?.0.name(words);
        let mut name = Line::default();
        let room = LONGEST - 1 - way.chars().count();
        // It was a name on the card, so it has room here.
        for letter in self.name().chars().take(room).chain([' ']).chain(way.chars()) {
            name.push(letter);
        }
        let own = Some(Line::from_format(format_args!("{FOLDER}")));
        Some(Ask::Name { title: words.name, ends: ENDS, name, own })
    }

    fn save_as(&mut self, name: Line, with: &mut With<'_>) -> Change {
        self.at = match self.save(name.as_str(), with) {
            Ok(()) => At::Saved,
            Err(trouble) => At::NotSaved(trouble, name),
        };
        Change::Opened
    }

    fn save(&self, name: &str, with: &mut With<'_>) -> Result<(), Trouble> {
        let folder = Line::from_format(format_args!("{FOLDER}"));
        let file = file_named(name, ENDS, Some(&folder))?;
        let (_, rom) = self.source.convert(self.way).ok_or(Trouble::Gone)?;
        file::save(with.files, file.as_str(), Dallas::of(rom))?;
        with.device.did(Deed::SavedTyped(Kind::ContactKey));
        Ok(())
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let title = Name(self.name());
        match &self.at {
            At::Ways => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    if let Some((way, rom)) = self.source.convert(at) {
                        let detail = number(rom);
                        let row = Row::new(way.name(words), Action::press(words.see));
                        show(row.detail(Detail::Text(detail.as_str().into())));
                    }
                };
                let list = List { count: self.source.count(), selected: self.way, row: &row, empty: None };
                show(&View::new(title, Content::Menu(list)));
            }
            At::Converted(scroll) => {
                let Some((way, rom)) = self.source.convert(self.way) else { return };
                let number = number(rom);
                let facts = [
                    Fact::new(words.number, number.as_str()),
                    Fact::new(words.kind, "Dallas DS1990"),
                    Fact::new(words.way, way.name(words)),
                ];
                let details = Content::Details(Details { facts: &facts, scroll });
                show(&View { action: Some(Action::press(words.save)), ..View::new(title, details) });
            }
            At::Saved => {
                let picture = Picture::Icon(Icon::Check);
                let message = Message { picture, heading: words.saved, body: words.saved_body, progress: None };
                let view = View::new(words.title, Content::Message(message));
                show(&View { action: Some(Action::press(words.others)), ..view });
            }
            At::NotSaved(trouble, name) => {
                let view = View::new(Name(name.as_str()), Content::Message(trouble.message(language)));
                show(&View { action: Some(try_again(language)), ..view });
            }
        }
    }
}

impl IButtonConverter {
    fn load(&mut self, file: &Line, with: &mut With<'_>) -> Change {
        self.last = Some(file.clone());
        self.screen = match file::read(with.files, file.as_str()) {
            Ok(Some(source)) => Screen::Loaded(Loaded { file: file.clone(), source, way: 0, at: At::Ways }),
            Ok(None) => Screen::Unread(Unread::IsDallas),
            Err(fault) => Screen::Unread(Unread::Fault(fault)),
        };
        Change::Opened
    }

    fn choose(&self, words: &'static Words) -> Change {
        let (title, empty, at) = (words.key, words.no_keys, self.last.clone());
        Change::Ask(Ask::Browse { title, ends: &[ENDS], empty, top: "/ext/ibutton", at })
    }
}

impl App for IButtonConverter {
    const ABOUT: About = About {
        id: "ibutton_converter",
        name: Both { english: "iButton Converter", portuguese: "Conversor iButton" },
        purpose: Both {
            english: "Turns a Cyfral or Metakom key into a Dallas one",
            portuguese: "Transforma uma chave Cyfral ou Metakom em Dallas",
        },
        group: Group::IButton,
        folder: "ibutton_converter",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/ibutton_converter",
            authors: "@leptopt1los, li0ard",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const OPENS: &'static [&'static str] = &[ENDS];

    const RIGHTS: Rights = Rights::NONE.with(Right::Write);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: KEYS, steps: &[] },
        Scene { name: "the keys on the card", card: KEYS, steps: &[Step::Press(Key::Ok)] },
        Scene { name: "the ways for a Cyfral key", card: KEYS, steps: OPEN },
        Scene {
            name: "the ways for a Metakom key",
            card: KEYS,
            steps: &[Step::Press(Key::Ok), Step::Press(Key::Down), Step::Press(Key::Down), Step::Press(Key::Ok)],
        },
        Scene {
            name: "a converted key",
            card: KEYS,
            steps: &[
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
                Step::Press(Key::Down),
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
            ],
        },
        Scene {
            name: "its name",
            card: KEYS,
            steps: &[Step::Press(Key::Ok), Step::Press(Key::Ok), Step::Press(Key::Ok), Step::Press(Key::Ok)],
        },
        Scene {
            name: "it is saved",
            card: KEYS,
            steps: &[
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
                Step::Type("Garage blank"),
            ],
        },
        Scene {
            name: "a key of Dallas",
            card: KEYS,
            steps: &[Step::Press(Key::Ok), Step::Press(Key::Down), Step::Press(Key::Ok)],
        },
        Scene { name: "a file that is no key", card: Card::In(&[("/ext/ibutton/Notes.ibtn", "Hello\n")]), steps: OPEN },
        Scene { name: "no keys", card: Card::In(&[]), steps: &[Step::Press(Key::Ok)] },
        Scene { name: "no card", card: Card::Out, steps: &[Step::Press(Key::Ok)] },
        Scene {
            name: "it is not saved",
            card: KEYS,
            steps: &[
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
                Step::PullCard,
                Step::Press(Key::Ok),
                Step::Type("Garage blank"),
            ],
        },
    ];

    fn open(file: Option<&str>, with: &mut With<'_>) -> Self {
        let mut app = Self { screen: Screen::Home, last: None, has_no_home: file.is_some() };
        if let Some(file) = file {
            app.load(&Line::from_format(format_args!("{file}")), with);
        }
        app
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match &self.screen {
            Screen::Home => {
                let picture = Picture::Icon(Icon::Contact);
                let message = Message { picture, heading: words.heading, body: words.body, progress: None };
                let view = View::new(words.title, Content::Message(message));
                show(&View { action: Some(Action::press(words.choose)), ..view });
            }
            Screen::Loaded(loaded) => loaded.show(language, show),
            Screen::Unread(unread) => {
                let message = match unread {
                    Unread::Fault(fault) => fault.message(language),
                    Unread::IsDallas => {
                        let picture = Picture::Icon(Icon::Contact);
                        Message { picture, heading: words.is_dallas, body: words.is_dallas_body, progress: None }
                    }
                };
                let action = (!self.has_no_home).then_some(Action::press(words.choose));
                show(&View { action, ..View::new(words.title, Content::Message(message)) });
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let words = WORDS.of(with.language);
        let Screen::Loaded(loaded) = &mut self.screen else {
            return if is_ok { self.choose(words) } else { Change::Stay };
        };
        match &loaded.at {
            At::Ways if is_ok => {
                loaded.at = At::Converted(Scroll::default());
                Change::Opened
            }
            At::Ways => {
                loaded.way = step(loaded.way, loaded.source.count(), touch);
                Change::Moved
            }
            At::Converted(_) if is_ok => loaded.ask_name(words).map_or(Change::Stay, Change::Ask),
            At::Converted(scroll) => {
                scroll.touch(touch);
                Change::Stay
            }
            At::Saved if is_ok => {
                loaded.at = At::Ways;
                Change::Returned
            }
            At::NotSaved(_, name) if is_ok => {
                let name = name.clone();
                loaded.save_as(name, with)
            }
            At::Saved | At::NotSaved(..) => Change::Stay,
        }
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        match &mut self.screen {
            Screen::Home => return None,
            Screen::Loaded(loaded) if !matches!(loaded.at, At::Ways) => {
                let was_refused = matches!(loaded.at, At::NotSaved(..));
                loaded.at = if was_refused { At::Converted(Scroll::default()) } else { At::Ways };
            }
            _ if self.has_no_home => return None,
            Screen::Loaded(_) | Screen::Unread(_) => self.screen = Screen::Home,
        }
        Some(Change::Returned)
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        match (answer, &mut self.screen) {
            (Answer::File(file), _) => self.load(file, with),
            (Answer::Name(name), Screen::Loaded(loaded)) => {
                loaded.save_as(Line::from_format(format_args!("{name}")), with)
            }
            _ => Change::Returned,
        }
    }
}

const OPEN: &[Step] = &[Step::Press(Key::Ok), Step::Press(Key::Ok)];

const KEYS: Card = Card::In(&[
    ("/ext/ibutton/Garage.ibtn", "Filetype: Flipper iButton key\nVersion: 2\nProtocol: Cyfral\nData: A3 5C\n"),
    (
        "/ext/ibutton/Office.ibtn",
        "Filetype: Flipper iButton key\nVersion: 2\nProtocol: DS1990\nRom Data: 01 A2 B3 C4 D5 E6 00 5B\n",
    ),
    ("/ext/ibutton/Stairs.ibtn", "Filetype: Flipper iButton key\nVersion: 2\nProtocol: Metakom\nData: 27 4B 8D 12\n"),
]);
