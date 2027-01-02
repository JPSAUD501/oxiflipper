// SPDX-License-Identifier: GPL-3.0-only

//! The kinds of screens that a script can make, with what each of them has.
//!
//! A screen keeps its values by their place among the names here. Whoever reads one knows its place from when the firmware
//! was built, so only the code that [fills](super::views) a screen has the names with it.

use oxiflipper_script::{Choice, Kind};

use super::texts::parts;

/// A kind of screen that a script can make.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Loading,
    Empty,
    Submenu,
    Menu,
    Buttons,
    Values,
    Text,
    Bytes,
    Number,
    Page,
    Question,
    Popup,
    Widget,
    Panel,
}

/// What a kind of screen has.
pub struct Traits {
    /// Its name, and behind a space the member that says what the person did on it.
    names: &'static str,
    properties: Names,
    /// What can be on it, if anything can.
    pub things: Option<&'static Things>,
}

/// Names with a space between them, and what each has to be.
pub struct Names {
    text: &'static str,
    are: &'static [Is],
}

/// The things on a screen. Without a name a thing is only a text.
pub struct Things {
    pub names: Names,
    /// If there is more than one, then the first of the names says which of them a thing is.
    pub elements: &'static [Element],
}

/// A kind of thing.
pub struct Element {
    /// The words for it, with a space between them.
    words: &'static str,
    /// A bit for each name that it cannot do without.
    needs: u32,
}

/// What a value has to be.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Is {
    Text,
    Number,
    Flag,
    /// How many bytes a question for bytes has.
    Length,
    Data,
    List,
    Picture,
    /// How the letters of a page are.
    Font,
    /// Where a page begins.
    Focus,
    /// The letters of a thing.
    Letters,
    /// Which way a thing goes from its place.
    Align,
    /// The key for a button.
    Key,
}

impl Is {
    pub const fn kind(self) -> Kind {
        match self {
            Self::Number | Self::Length => Kind::Number,
            Self::Flag => Kind::Boolean,
            Self::Data => Kind::Buffer,
            Self::List => Kind::Array,
            Self::Picture => Kind::Object,
            _ => Kind::Text,
        }
    }

    /// The only words that it can be, if it cannot be any.
    pub const fn words(self) -> Option<&'static str> {
        Some(match self {
            Self::Font => "text hex",
            Self::Focus => "start end",
            Self::Letters => "primary secondary keyboard big_numbers bit_numbers",
            Self::Align => "tl tm tr cl cm cr bl bm br",
            Self::Key => "left center right",
            _ => return None,
        })
    }
}

/// Whether one of these words is this one.
pub fn has_word(words: &str, word: &[u8]) -> bool {
    parts(words, b' ').any(|one| one.as_bytes() == word)
}

impl Names {
    const NONE: Self = Self::new("", &[]);

    /// As many names as there are kinds.
    const fn new(text: &'static str, are: &'static [Is]) -> Self {
        let (bytes, mut count, mut at) = (text.as_bytes(), !text.is_empty() as usize, 0);
        while at < bytes.len() {
            count += (bytes[at] == b' ') as usize;
            at += 1;
        }
        assert!(count == are.len());
        Self { text, are }
    }

    /// All of them, in the order of their places.
    pub fn all(&self) -> impl Iterator<Item = (&'static str, Is)> {
        parts(self.text, b' ').zip(self.are.iter().copied())
    }

    /// The place of a name that is there.
    const fn place(&self, name: &str) -> usize {
        let (all, name, mut place, mut at) = (self.text.as_bytes(), name.as_bytes(), 0, 0);
        while at < all.len() {
            let mut same = 0;
            while same < name.len() && at + same < all.len() && all[at + same] == name[same] {
                same += 1;
            }
            at += same;
            if same == name.len() && (at == all.len() || all[at] == b' ') {
                return place;
            }
            while at < all.len() && all[at] != b' ' {
                at += 1;
            }
            (place, at) = (place + 1, at + 1);
        }
        panic!("there is no such name")
    }

    /// The bits of some of them.
    const fn bits(&self, some: &str) -> u32 {
        let (bytes, mut bits, mut from, mut at) = (some.as_bytes(), 0, 0, 0);
        while at <= bytes.len() {
            if at == bytes.len() || bytes[at] == b' ' {
                let (before, _) = some.split_at(at);
                let (_, name) = before.split_at(from);
                bits |= 1 << self.place(name);
                from = at + 1;
            }
            at += 1;
        }
        bits
    }
}

impl Things {
    const TEXTS: &'static Self = &Self { names: Names::NONE, elements: &[] };
}

impl Element {
    /// One that the names of its screen tell apart by these words, and that needs these of them.
    const fn new(names: &Names, words: &'static str, needs: &str) -> Self {
        Self { words, needs: names.bits(needs) }
    }

    pub fn is(&self, word: &[u8]) -> bool {
        has_word(self.words, word)
    }

    /// Whether it cannot do without the name at this place.
    pub const fn needs(&self, place: usize) -> bool {
        self.needs >> place & 1 == 1
    }
}

const LIST: Names = Names::new("icon label", &[Is::Picture, Is::Text]);
const BUTTONS: Names = Names::new("type label", &[Is::Text, Is::Text]);
const VALUES: Names = Names::new("label variants defaultSelected", &[Is::Text, Is::List, Is::Number]);
const WIDGET: Names = Names::new(
    "element x y w h x1 y1 x2 y2 align font text button iconData radius fill stripToDots",
    &[
        Is::Text,
        Is::Number,
        Is::Number,
        Is::Number,
        Is::Number,
        Is::Number,
        Is::Number,
        Is::Number,
        Is::Number,
        Is::Align,
        Is::Letters,
        Is::Text,
        Is::Key,
        Is::Picture,
        Is::Number,
        Is::Flag,
        Is::Flag,
    ],
);
const PANEL: Names = Names::new(
    "type x y matrixX matrixY icon iconSelected font text",
    &[Is::Text, Is::Number, Is::Number, Is::Number, Is::Number, Is::Picture, Is::Picture, Is::Letters, Is::Text],
);

const TRAITS: &[Traits; 14] = &[
    Traits { names: "loading", properties: Names::NONE, things: None },
    Traits { names: "empty_screen", properties: Names::NONE, things: None },
    Traits { names: "submenu chosen", properties: Names::new("header", &[Is::Text]), things: Some(Things::TEXTS) },
    Traits {
        names: "menu chosen",
        properties: Names::NONE,
        things: Some(&Things { names: LIST, elements: &[Element::new(&LIST, "", "icon label")] }),
    },
    Traits {
        names: "button_menu input",
        properties: Names::new("header", &[Is::Text]),
        things: Some(&Things {
            names: BUTTONS,
            elements: &[Element::new(&BUTTONS, "common", "label"), Element::new(&BUTTONS, "control", "label")],
        }),
    },
    Traits {
        names: "vi_list valueUpdate",
        properties: Names::NONE,
        things: Some(&Things { names: VALUES, elements: &[Element::new(&VALUES, "", "label variants")] }),
    },
    Traits {
        names: "text_input input",
        properties: Names::new(
            "header minLength maxLength defaultText defaultTextClear illegalSymbols",
            &[Is::Text, Is::Number, Is::Number, Is::Text, Is::Flag, Is::Flag],
        ),
        things: None,
    },
    Traits {
        names: "byte_input input",
        properties: Names::new("header length defaultData", &[Is::Text, Is::Length, Is::Data]),
        things: None,
    },
    Traits {
        names: "number_input input",
        properties: Names::new(
            "header minValue maxValue defaultValue",
            &[Is::Text, Is::Number, Is::Number, Is::Number],
        ),
        things: None,
    },
    Traits {
        names: "text_box",
        properties: Names::new("text font focus", &[Is::Text, Is::Font, Is::Focus]),
        things: None,
    },
    Traits {
        names: "dialog input",
        properties: Names::new("header text left center right", &[Is::Text; 5]),
        things: None,
    },
    Traits {
        names: "popup timeout",
        properties: Names::new("header text timeout", &[Is::Text, Is::Text, Is::Number]),
        things: None,
    },
    Traits {
        names: "widget button",
        properties: Names::NONE,
        things: Some(&Things {
            names: WIDGET,
            elements: &[
                Element::new(&WIDGET, "string string_multiline", "x y align font text"),
                Element::new(&WIDGET, "text_box", "x y w h align text"),
                Element::new(&WIDGET, "text_scroll", "x y w h text"),
                Element::new(&WIDGET, "button", "button text"),
                Element::new(&WIDGET, "icon", "x y iconData"),
                Element::new(&WIDGET, "rect", "x y w h radius fill"),
                Element::new(&WIDGET, "circle", "x y radius fill"),
                Element::new(&WIDGET, "line", "x1 y1 x2 y2"),
            ],
        }),
    },
    Traits {
        names: "button_panel input",
        properties: Names::new("matrixSizeX matrixSizeY", &[Is::Number, Is::Number]),
        things: Some(&Things {
            names: PANEL,
            elements: &[
                Element::new(&PANEL, "button", "x y matrixX matrixY icon iconSelected"),
                Element::new(&PANEL, "label", "x y font text"),
                Element::new(&PANEL, "icon", "x y icon"),
            ],
        }),
    },
];

impl Sort {
    const ALL: [Self; 14] = [
        Self::Loading,
        Self::Empty,
        Self::Submenu,
        Self::Menu,
        Self::Buttons,
        Self::Values,
        Self::Text,
        Self::Bytes,
        Self::Number,
        Self::Page,
        Self::Question,
        Self::Popup,
        Self::Widget,
        Self::Panel,
    ];

    /// The one that a script means with this name.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|sort| parts(sort.traits().names, b' ').next() == Some(name))
    }

    pub const fn numbered(number: u32) -> Option<Self> {
        if number < Self::ALL.len() as u32 { Some(Self::ALL[number as usize]) } else { None }
    }

    pub const fn traits(self) -> &'static Traits {
        &TRAITS[self as usize]
    }

    /// The member that says what the person did on it.
    pub fn hears(self) -> Option<&'static str> {
        parts(self.traits().names, b' ').nth(1)
    }

    /// All of its properties, in the order of their places.
    pub fn properties(self) -> impl Iterator<Item = (&'static str, Is)> {
        self.traits().properties.all()
    }

    /// The place of a property that it has.
    pub const fn property(self, name: &str) -> usize {
        self.traits().properties.place(name)
    }

    /// The place of what a thing on it has.
    pub const fn thing(self, name: &str) -> usize {
        self.traits().things.expect("nothing is on it").names.place(name)
    }
}

/// The place of a property, which is known when the firmware is built: `property!(Popup.timeout)`.
macro_rules! property {
    ($sort:ident.$name:ident) => {
        const { super::kinds::Sort::$sort.property(stringify!($name)) }
    };
}

/// The same of what a thing has.
macro_rules! thing {
    ($sort:ident.$name:ident) => {
        const { super::kinds::Sort::$sort.thing(stringify!($name)) }
    };
}

pub(super) use {property, thing};

/// Where the screens of a script are: over the page with what it printed, or under it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Front,
    Back,
}

impl Choice for Side {
    const CHOICES: &'static [(&'static str, Self)] = &[("front", Self::Front), ("back", Self::Back)];
}
