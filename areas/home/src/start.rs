// SPDX-License-Identifier: GPL-3.0-only

//! What comes the first time that the device is on: the language, how it is held, the clock, the one key that nobody would
//! find, and what is on the card already. OK goes through all of it, and the last one leads to the first thing to do.

use oxiflipper_design::{
    Action, Content, Detail, Drawing, Icon, Key, List, Message, Picture, Row, Touch, Turn, View, drawing, step, within,
};
use oxiflipper_ui::{
    Around, Both, Change, Language, NoOptions, SdCard, Shown, Sight,
    options::Number,
    words::{self, common},
};

use crate::tabs::READ;

pub const INTRO: Both = Both("Intro", "Abertura");
const HOW: Both = Both("How to hold it", "Como vai segurar?");
const ALL_SET: Both = Both("All set", "Tudo pronto");
const CAME_ALONG: Both = Both("Your things came along", "Suas coisas vieram junto");
const SAME_PASSCODE: Both = Both("Your passcode is the same", "Seu código é o mesmo");
const FIRST_CARD: Both = Both("Shall we read your first card?", "Vamos ler seu primeiro cartão?");
const PUT_ONE_IN: Both = Both("Put in an SD card to save things", "Coloque um cartão SD para guardar");
const LATER: Both = Both("Later", "Depois");
const START: Both = Both("Start", "Começar");
const GO_ON: Both = Both("Go on", "Continuar");
const OPENING_CARD: Both = Both("Opening the card", "Abrindo o cartão");
const WHEREVER: Both = Both("On any screen", "Em toda tela");
const HOLD_BACK: Both = Both("Hold Back now", "Segure Voltar agora");
const FROM_THERE: Both = Both("From there you lock, silence and turn off", "Dali você bloqueia, silencia e desliga");
const SKIP: Both = Both("Skip", "Pular");

/// The device as it is held: its display, and where the keys are.
const KEYS_RIGHT: Drawing<'static> =
    drawing!("#########" "#.......#" "#.###...#" "#.###.#.#" "#.###...#" "#.......#" "#########");
const KEYS_LEFT: Drawing<'static> =
    drawing!("#########" "#.......#" "#...###.#" "#.#.###.#" "#...###.#" "#.......#" "#########");
const KEYS_UNDER: Drawing<'static> =
    drawing!("#######" "#.....#" "#.###.#" "#.###.#" "#.###.#" "#.....#" "#..#..#" "#.....#" "#######");

const CLOCK_PAGE: &str = "settings.clock.first";

/// Each has the number that is kept, so that a device that was turned off halfway goes on there. The clock is a page of the
/// settings, and has none: until it was seen, the grip is where to go on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Language = 0,
    Grip = 1,
    Back = 3,
    Things = 4,
}

/// What is kept once it is over.
const OVER: i32 = 5;

/// What is on the card.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Things {
    Unknown,
    Some,
    None,
    NoCard,
    /// There is a card, and nobody could say what is on it.
    NotRead,
}

/// What the last screen says.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    Opening,
    /// It is on the device, so it is the same whatever the card has.
    SamePasscode,
    Kept,
    /// It is all new, and there is a first thing to do.
    Nothing,
    NoCard,
    Unsaid,
}

pub struct Start {
    stage: Stage,
    selected: usize,
    things: Things,
    /// The page of the clock is over it.
    is_away: bool,
    /// The person wanted to see it once more, so nothing is kept of where they are.
    is_again: bool,
}

pub enum Next {
    Stays(Change),
    /// To the page of another area.
    Goes(&'static str),
    /// Home is next, or what can be read.
    IsOver {
        reads: bool,
    },
}

impl Start {
    const fn at(stage: Stage) -> Self {
        Self { stage, selected: 0, things: Things::Unknown, is_away: false, is_again: false }
    }

    /// Where the person left it.
    pub fn go_on(around: &Around<'_, '_, NoOptions>) -> Self {
        let mut start = Self::at(match around.settings().home.start.get() {
            ..=0 => Stage::Language,
            1 | 2 => Stage::Grip,
            3 => Stage::Back,
            _ => Stage::Things,
        });
        start.select(around);
        start
    }

    pub fn again(around: &Around<'_, '_, NoOptions>) -> Self {
        let mut start = Self { is_again: true, ..Self::at(Stage::Language) };
        start.select(around);
        start
    }

    /// The rows begin on what is chosen already.
    fn select(&mut self, around: &Around<'_, '_, NoOptions>) {
        let settings = around.settings();
        self.selected = match self.stage {
            Stage::Language => Language::ALL.iter().position(|language| *language == settings.language),
            Stage::Grip => Turn::ALL.iter().position(|turn| *turn == settings.turn),
            _ => None,
        }
        .unwrap_or(0);
    }

    fn go_to(&mut self, stage: Stage, around: &mut Around<'_, '_, NoOptions>) {
        self.stage = stage;
        self.select(around);
        if !self.is_again {
            around.change_device().home.start = Number::near(stage as i32);
        }
    }

    pub fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Next {
        if touch == Touch::Press(Key::Back) {
            self.go_to(
                match self.stage {
                    Stage::Language if self.is_again => return Next::IsOver { reads: false },
                    Stage::Language => return Next::Stays(Change::Stay),
                    Stage::Grip => Stage::Language,
                    Stage::Back => Stage::Grip,
                    Stage::Things if self.form(around.card(), around.settings().code.is_some()) == Form::Nothing => {
                        return self.is_over(false, around);
                    }
                    Stage::Things => Stage::Back,
                },
                around,
            );
            return Next::Stays(Change::Returned);
        }
        if !is_ok {
            return Next::Stays(self.step(touch, around));
        }
        match self.stage {
            Stage::Language => {
                around.change_device().language = Language::ALL[within(self.selected, Language::ALL.len())];
                self.go_to(Stage::Grip, around);
            }
            Stage::Grip => {
                around.change_device().turn = Turn::ALL[within(self.selected, Turn::ALL.len())];
                let is_set = around.condition().is_none_or(|condition| !condition.time.as_str().is_empty());
                if !is_set && around.has(CLOCK_PAGE) {
                    self.is_away = true;
                    return Next::Goes(CLOCK_PAGE);
                }
                self.go_to(Stage::Back, around);
            }
            Stage::Back => self.go_to(Stage::Things, around),
            Stage::Things => {
                let form = self.form(around.card(), around.settings().code.is_some());
                return self.is_over(form == Form::Nothing, around);
            }
        }
        Next::Stays(Change::Opened)
    }

    fn is_over(&self, reads: bool, around: &mut Around<'_, '_, NoOptions>) -> Next {
        if !self.is_again {
            around.change_device().home.start = Number::near(OVER);
        }
        Next::IsOver { reads }
    }

    /// The lesson is over once the person did what it says.
    pub fn is_lesson(&self) -> bool {
        self.stage == Stage::Back
    }

    pub fn did_it(&mut self, around: &mut Around<'_, '_, NoOptions>) {
        if self.is_lesson() {
            self.go_to(Stage::Things, around);
        }
    }

    fn step(&mut self, touch: Touch, around: &mut Around<'_, '_, NoOptions>) -> Change {
        let count = match self.stage {
            Stage::Language => Language::ALL.len(),
            Stage::Grip => Turn::ALL.len(),
            Stage::Back | Stage::Things => return Change::Stay,
        };
        let selected = step(self.selected, count, touch);
        if selected == self.selected {
            return Change::Stay;
        }
        self.selected = selected;
        if self.stage == Stage::Grip {
            // The person sees each way before they choose one.
            around.change_device().turn = Turn::ALL[selected];
        }
        Change::Moved
    }

    /// The page of the clock is not over it any more, whatever came of that.
    pub fn goes_on(&mut self, around: &mut Around<'_, '_, NoOptions>) {
        if core::mem::take(&mut self.is_away) {
            self.go_to(Stage::Back, around);
        }
    }

    pub fn wants_things(&self) -> bool {
        self.stage == Stage::Things && self.things == Things::Unknown
    }

    /// The card is another one, or it is out.
    pub fn looks_again(&mut self) {
        self.things = Things::Unknown;
    }

    pub fn knows(&mut self, has_some: bool) {
        self.things = if has_some { Things::Some } else { Things::None };
    }

    /// Nobody could say what is there. Nothing is said of it that may not be true.
    pub fn knows_nothing(&mut self, has_card: bool) {
        if !has_card {
            self.things = Things::NoCard;
        } else if self.wants_things() {
            self.things = Things::NotRead;
        }
    }

    fn form(&self, card: Option<SdCard>, has_code: bool) -> Form {
        match self.things {
            _ if has_code => Form::SamePasscode,
            _ if card == Some(SdCard::Missing) => Form::NoCard,
            Things::NoCard => Form::NoCard,
            Things::Some => Form::Kept,
            Things::None => Form::Nothing,
            Things::NotRead => Form::Unsaid,
            Things::Unknown => Form::Opening,
        }
    }

    pub fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let use_it = Action::press(sight.say(common::USE));
        match self.stage {
            Stage::Language => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let language = Language::ALL[at];
                    show(Row::new(language.name(), use_it).detail(Detail::Chosen(language == sight.language())));
                };
                let list = List { count: Language::ALL.len(), selected: self.selected, row: &row, empty: None };
                to.view("start.language", &View::new("Oxiflipper", Content::List(list)));
            }
            Stage::Grip => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let turn = Turn::ALL[at];
                    let picture = match turn {
                        Turn::Landscape => const { &KEYS_RIGHT },
                        Turn::LeftHanded => const { &KEYS_LEFT },
                        Turn::Portrait => const { &KEYS_UNDER },
                    };
                    show(Row::new(sight.say(words::turn(turn)), use_it).picture(picture));
                };
                let list = List { count: Turn::ALL.len(), selected: self.selected, row: &row, empty: None };
                to.view("start.grip", &View::new(sight.say(HOW), Content::List(list)));
            }
            Stage::Things => self.show_things(to, sight),
            Stage::Back => {
                let message = Message {
                    picture: Picture::Icon(Icon::Lock),
                    heading: sight.say(HOLD_BACK),
                    body: sight.say(FROM_THERE),
                    progress: None,
                };
                let action = Some(Action::press(sight.say(SKIP)));
                let view = View::new(sight.say(WHEREVER), Content::Message(message));
                to.view("start.back", &View { action, ..view });
            }
        }
    }

    fn show_things(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let (dolphin, sd_card) = (Picture::Dolphin, Picture::Icon(Icon::SdCard));
        let (name, picture, body, does) = match self.form(sight.card(), sight.settings.code.is_some()) {
            Form::SamePasscode => ("start.kept", dolphin, SAME_PASSCODE, START),
            Form::Kept => ("start.kept", dolphin, CAME_ALONG, START),
            Form::Nothing => ("start.nothing", dolphin, FIRST_CARD, READ),
            Form::NoCard => ("start.card", sd_card, PUT_ONE_IN, GO_ON),
            Form::Unsaid => ("start.ready", dolphin, Both("", ""), START),
            Form::Opening => {
                let content = Content::Loading(sight.say(OPENING_CARD));
                return to.view("start.opening", &View::new("Oxiflipper", content));
            }
        };
        let message = Message { picture, heading: sight.say(ALL_SET), body: sight.say(body), progress: None };
        let action = Some(Action::press(sight.say(does)));
        let back = (name == "start.nothing").then(|| sight.say(LATER));
        to.view(name, &View { action, back, ..View::new("Oxiflipper", Content::Message(message)) });
    }

    pub fn scenes(give: &mut dyn FnMut(Self)) {
        give(Self::at(Stage::Language));
        give(Self::at(Stage::Grip));
        give(Self::at(Stage::Back));
        for things in [Things::Unknown, Things::Some, Things::None, Things::NoCard, Things::NotRead] {
            give(Self { things, ..Self::at(Stage::Things) });
        }
    }
}
