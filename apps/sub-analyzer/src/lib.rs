// SPDX-License-Identifier: GPL-3.0-only

//! Says all that can be known of a saved Sub-GHz signal. It never sends anything.

#![no_std]
#![forbid(unsafe_code)]

mod facts;
mod icon;
mod section;
mod sheet;
mod words;

pub mod count;
pub mod numbers;
pub mod read;

use oxiflipper_design::{
    Action, Content, Details, Icon, Key, Line, List, Message, Name, Picture, Row, Scroll, Touch, View, step,
};
use oxiflipper_kit::{About, Answer, App, Ask, Both, Card, Change, Fault, Group, Language, License, Origin, Scene};
use oxiflipper_kit::{Rights, Step, With, name_of};

use count::Counting;
use read::Said;
use section::Section;
use sheet::Sheet;
use words::{WORDS, Words};

pub struct SubAnalyzer {
    screen: Screen,
    /// The file that was chosen last, so that the list opens on it.
    last: Line,
}

#[expect(clippy::large_enum_variant, reason = "there is no heap")]
enum Screen {
    Home,
    File(File),
    Problem(Fault),
}

struct File {
    said: Said,
    /// It goes on while the person reads the rest.
    counting: Option<Counting>,
    began: u32,
    selected: usize,
    /// The one that is open.
    section: Option<(Section, Scroll)>,
}

impl File {
    /// None for the row after them, which goes to another file.
    fn section_at(&self, at: usize) -> Option<Section> {
        Section::of(&self.said).nth(at)
    }

    fn count(&self) -> usize {
        Section::of(&self.said).count() + 1
    }
}

const fn message<'a>(icon: Icon, heading: &'a str, body: &'a str) -> Message<'a> {
    Message { picture: Picture::Icon(icon), heading, body, progress: None }
}

impl SubAnalyzer {
    fn choose(&self, words: &'static Words) -> Change {
        let at = (!self.last.as_str().is_empty()).then(|| self.last.clone());
        Change::Ask(Ask::Browse { title: words.which, ends: &[".sub"], empty: words.no_files, top: "/ext/subghz", at })
    }

    fn load(&mut self, file: &Line, with: &mut With<'_>) {
        self.last = file.clone();
        self.screen = match Said::read(with.files, file.as_str()) {
            Ok(said) => {
                let counting = said.recording.map(Counting::new);
                Screen::File(File { said, counting, began: with.now, selected: 0, section: None })
            }
            Err(fault) => Screen::Problem(fault),
        };
    }
}

impl App for SubAnalyzer {
    const ABOUT: About = About {
        id: "sub_analyzer",
        name: Both { english: "Sub-GHz Analyzer", portuguese: "Analisador Sub-GHz" },
        purpose: Both {
            english: "Says all that a saved signal has to say",
            portuguese: "Diz tudo o que um sinal salvo tem a dizer",
        },
        group: Group::SubGhz,
        folder: "sub_analyzer",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/sub_analyzer",
            authors: "RocketGod",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const OPENS: &'static [&'static str] = &[".sub"];

    const RIGHTS: Rights = Rights::NONE;

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: FILES, steps: &[] },
        Scene { name: "the files", card: FILES, steps: &[Step::Press(Key::Ok)] },
        Scene { name: "a code", card: FILES, steps: GATE },
        Scene { name: "its signal", card: FILES, steps: &[OK, OK, OK] },
        Scene { name: "more of its signal", card: FILES, steps: &[OK, OK, OK, RIGHT, RIGHT] },
        Scene { name: "what the code says", card: FILES, steps: &[OK, OK, DOWN, OK] },
        Scene { name: "its times", card: FILES, steps: &[OK, OK, DOWN, DOWN, OK] },
        Scene { name: "how far it goes", card: FILES, steps: &[OK, OK, DOWN, DOWN, DOWN, OK] },
        Scene { name: "its key", card: FILES, steps: &[OK, OK, DOWN, DOWN, DOWN, DOWN, OK] },
        Scene { name: "more of its key", card: FILES, steps: &[OK, OK, DOWN, DOWN, DOWN, DOWN, OK, RIGHT] },
        Scene { name: "a recording", card: FILES, steps: &[OK, DOWN, OK, DOWN, OK, Step::Wait(1_000)] },
        Scene { name: "more of a recording", card: FILES, steps: &[OK, DOWN, OK, DOWN, OK, Step::Wait(1_000), RIGHT] },
        Scene { name: "a protocol that nobody here knows", card: NEW, steps: &[OK, OK, OK] },
        Scene { name: "its times and all that is known", card: NEW, steps: &[OK, OK, DOWN, DOWN, OK] },
        Scene {
            name: "a file that is no signal",
            card: Card::In(&[("/ext/subghz/Notes.sub", "Buy batteries\n")]),
            steps: GATE,
        },
        Scene { name: "no files", card: Card::In(&[]), steps: &[OK] },
        Scene { name: "no card", card: Card::Out, steps: &[OK] },
    ];

    fn open(file: Option<&str>, with: &mut With<'_>) -> Self {
        let mut app = Self { screen: Screen::Home, last: Line::default() };
        if let Some(file) = file {
            app.load(&Line::from_format(format_args!("{file}")), with);
        }
        app
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let mut tell = |message: Message<'_>| {
            let action = Some(Action::press(words.choose));
            show(&View { action, ..View::new(words.title, Content::Message(message)) });
        };
        let file = match &self.screen {
            Screen::Home => return tell(message(Icon::Radio, words.heading, words.body)),
            Screen::Problem(fault) => return tell(fault.message(language)),
            Screen::File(file) => file,
        };
        if let Some((section, scroll)) = &file.section {
            let mut sheet = Sheet::new();
            section.write(&mut sheet, &file.said, file.counting.as_ref(), language);
            sheet.show(|facts| {
                show(&View::new(section.name(language), Content::Details(Details { facts, scroll })));
            });
            return;
        }
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            show(match file.section_at(at) {
                Some(section) => Row::new(section.name(language), Action::press(words.open)).icon(section.icon()),
                None => Row::new(words.another, Action::press(words.choose)).icon(Icon::Folder),
            });
        };
        let list = List { count: file.count(), selected: file.selected, row: &row, empty: None };
        show(&View::new(Name(name_of(self.last.as_str(), ".sub")), Content::List(list)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let words = WORDS.of(with.language);
        let Screen::File(file) = &mut self.screen else {
            return if is_ok { self.choose(words) } else { Change::Stay };
        };
        if let Some((_, scroll)) = &file.section {
            scroll.touch(touch);
            return Change::Stay;
        }
        if !is_ok {
            file.selected = step(file.selected, file.count(), touch);
            return Change::Moved;
        }
        let Some(section) = file.section_at(file.selected) else { return self.choose(words) };
        file.section = Some((section, Scroll::default()));
        Change::Opened
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        match &mut self.screen {
            Screen::Home => return None,
            Screen::File(File { section: section @ Some(_), .. }) => *section = None,
            Screen::File(_) | Screen::Problem(_) => self.screen = Screen::Home,
        }
        Some(Change::Returned)
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        let Answer::File(file) = answer else { return Change::Returned };
        self.load(file, with);
        Change::Opened
    }

    fn wakes(&self) -> Option<u32> {
        let Screen::File(File { counting: Some(counting), began, .. }) = &self.screen else { return None };
        // A time that is over is now.
        (!counting.is_over).then_some(*began)
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        let Screen::File(File { counting: Some(counting), .. }) = &mut self.screen else { return Change::Stay };
        match counting.go_on(with.files, self.last.as_str()) {
            Ok(()) => Change::Progress,
            Err(trouble) => {
                self.screen = Screen::Problem(trouble.into());
                Change::Opened
            }
        }
    }
}

const OK: Step = Step::Press(Key::Ok);
const DOWN: Step = Step::Press(Key::Down);
const RIGHT: Step = Step::Press(Key::Right);
const GATE: &[Step] = &[OK, OK];

const FILES: Card = Card::In(&[
    (
        "/ext/subghz/Garage.sub",
        "Filetype: Flipper SubGhz Key File\nVersion: 1\nFrequency: 433920000\nPreset: FuriHalSubGhzPresetOok650Async\n\
         Protocol: Princeton\nBit: 24\nKey: 00 00 00 00 00 95 D5 D4\nTE: 400\nGuard_time: 30\n",
    ),
    (
        "/ext/subghz/Heard.sub",
        "Filetype: Flipper SubGhz RAW File\nVersion: 1\nFrequency: 433920000\nPreset: FuriHalSubGhzPresetOok650Async\n\
         Protocol: RAW\nRAW_Data: 361 -1068 1097 -354 363 -1066 361 -1070 1095 -358 1091 -360 361 -11380\n\
         RAW_Data: 363 -1066 1095 -356 361 -1068 365 -1064 1097 -354 1093 -360 359 -11382\n",
    ),
]);

/// It has the fields that this app knows by name.
const NEW: Card = Card::In(&[(
    "/ext/subghz/Weather.sub",
    "Filetype: Flipper SubGhz Key File\nVersion: 1\nFrequency: 868350000\nPreset: FuriHalSubGhzPreset2FSKDev476Async\n\
     Protocol: Station 7\nBit: 40\nKey: 00 00 00 A4 1F 03 5C 77\nTe: 500\nBaud: 1000\nRepeat: 3\nDelay: 20\n\
     Id: 164\nCh: 2\nBattery_low: 0\n",
)]);
