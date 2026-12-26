// SPDX-License-Identifier: GPL-3.0-only

//! What comes the first time that the device is on: the dolphin that says hello, the language, how it is held, the clock,
//! what is on the card already, and the one key that nobody would find. OK goes through all of it. It is one sequence,
//! from the dark display to home: the dolphin that left the name behind it leaps from each step to the next one, too.

use oxiflipper_design::{
    Act, Action, Canvas, Content, Detail, Icon, Key, List, Message, Picture, Row, Touch, Turn, View, step,
    system::{cross, say_hello},
    within,
};
use oxiflipper_ui::{
    Around, Both, Change, Language, NoOptions, SdCard, Shown, Sight,
    options::Number,
    words::{self, card, common},
};

use crate::guests::GOT_IT;

pub const INTRO: Both = Both("Intro", "Abertura");
const THINGS_ARE_HERE: Both = Both("Your things are here", "Suas coisas estão aqui");
const CAME_ALONG: Both = Both("Cards, remotes and shortcuts came along", "Cartões, controles e atalhos vieram junto");
const SAME_PASSCODE: Both = Both("Your passcode is the same", "Seu código é o mesmo");
const HELLO: Both = Both("Nice to meet you", "Muito prazer");
const FIRST_CARD: Both = Both("Let us read your first card", "Vamos ler seu primeiro cartão");
const NEXT: Both = Both("Next", "Próximo");
const OPENING_CARD: Both = Both("Opening the card", "Abrindo o cartão");
const WHEREVER: Both = Both("Wherever you are", "Em qualquer tela");
const HOLD_BACK: Both = Both("Hold Back", "Segure Voltar");
const TO_LOCK: Both = Both("To lock, turn or silence", "Bloqueia, gira e silencia");

const CLOCK_PAGE: &str = "settings.clock.first";

/// Each has the number that is kept, so that a device that was turned off halfway goes on there. The clock is a page of the
/// settings, and has none: until it was seen, the grip is where to go on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// Nobody chose a language yet, so it says it in each. It is never kept: it goes by itself.
    Hello = -1,
    Language = 0,
    Grip = 1,
    Things = 3,
    Back = 4,
}

/// What is kept once it is over.
const OVER: i32 = 5;

/// What is on the card.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Things {
    Unknown,
    Some,
    None,
    /// It cannot be used.
    NoCard,
}

pub struct Start {
    stage: Stage,
    selected: usize,
    things: Things,
    /// The page of the clock is over it.
    is_away: bool,
    /// The person wanted to see it once more, so nothing is kept of where they are.
    is_again: bool,
    /// When the dolphin began to leap from the step before this one, and whether it went back.
    leapt: Option<(u32, bool)>,
}

pub enum Next {
    Stays(Change),
    /// To the page of another area.
    Goes(&'static str),
    IsOver,
}

impl Start {
    const fn at(stage: Stage) -> Self {
        Self { stage, selected: 0, things: Things::Unknown, is_away: false, is_again: false, leapt: None }
    }

    /// Where the person left it.
    pub fn go_on(around: &Around<'_, '_, NoOptions>) -> Self {
        let mut start = Self::at(match around.settings().home.start.get() {
            ..=0 => Stage::Hello,
            1 | 2 => Stage::Grip,
            3 => Stage::Things,
            _ => Stage::Back,
        });
        start.select(around);
        start
    }

    pub fn again(around: &Around<'_, '_, NoOptions>) -> Self {
        let mut start = Self { is_again: true, ..Self::at(Stage::Hello) };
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

    pub fn says_hello(&self) -> bool {
        self.stage == Stage::Hello
    }

    /// It said it, or the person goes on.
    pub fn end_hello(&mut self, around: &mut Around<'_, '_, NoOptions>) {
        if self.says_hello() {
            self.go_to(Stage::Language, around);
        }
    }

    fn go_to(&mut self, stage: Stage, around: &mut Around<'_, '_, NoOptions>) {
        self.leapt = Some((around.now, (stage as i32) < self.stage as i32));
        self.stage = stage;
        self.select(around);
        if !self.is_again {
            around.change_device().home.start = Number::near(stage as i32);
        }
    }

    pub fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Next {
        if self.says_hello() {
            if self.is_again && touch == Touch::Press(Key::Back) {
                return Next::IsOver;
            }
            if !matches!(touch, Touch::Press(_)) {
                return Next::Stays(Change::Stay);
            }
            self.end_hello(around);
            return Next::Stays(Change::Opened);
        }
        if touch == Touch::Press(Key::Back) {
            self.go_to(
                match self.stage {
                    Stage::Language if self.is_again => return Next::IsOver,
                    Stage::Hello | Stage::Language => return Next::Stays(Change::Stay),
                    Stage::Grip => Stage::Language,
                    Stage::Things => Stage::Grip,
                    Stage::Back => Stage::Things,
                },
                around,
            );
            return Next::Stays(Change::Returned);
        }
        if !is_ok {
            return Next::Stays(self.step(touch, around));
        }
        match self.stage {
            Stage::Hello => {}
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
                self.go_to(Stage::Things, around);
            }
            Stage::Things => self.go_to(Stage::Back, around),
            Stage::Back => {
                if !self.is_again {
                    around.change_device().home.start = Number::near(OVER);
                }
                return Next::IsOver;
            }
        }
        Next::Stays(Change::Opened)
    }

    fn step(&mut self, touch: Touch, around: &mut Around<'_, '_, NoOptions>) -> Change {
        let count = match self.stage {
            Stage::Language => Language::ALL.len(),
            Stage::Grip => Turn::ALL.len(),
            Stage::Hello | Stage::Things | Stage::Back => return Change::Stay,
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
            self.go_to(Stage::Things, around);
        }
    }

    pub fn wants_things(&self) -> bool {
        self.stage == Stage::Things && self.things == Things::Unknown
    }

    /// The card is another one, or it is out.
    pub fn looks_again(&mut self) {
        self.things = Things::Unknown;
    }

    pub fn knows(&mut self, has_some: bool, around: &mut Around<'_, '_, NoOptions>) {
        if has_some && !self.is_again {
            // Whoever brings their things along has had a first one of each.
            let home = &mut around.change_device().home;
            (home.had_card, home.had_remote, home.had_gate) = (true, true, true);
        }
        self.things = if has_some { Things::Some } else { Things::None };
    }

    /// Nobody could say what is there. Nothing is said of it that may not be true.
    pub fn knows_nothing(&mut self, has_card: bool, around: &mut Around<'_, '_, NoOptions>) {
        if !has_card {
            self.things = Things::NoCard;
        } else if self.wants_things() {
            self.go_to(Stage::Back, around);
        }
    }

    pub fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let use_it = Action::press(sight.say(common::USE));
        match self.stage {
            Stage::Hello => {
                let words = Language::ALL.map(|language| Both("Hello!", "Olá!").of(language));
                let draw = |canvas: &mut Canvas<'_>| say_hello(canvas, canvas.moment().age, words);
                to.view("start.hello", &View::new("Oxiflipper", Content::Drawing(&draw)));
            }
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
                    show(Row::new(sight.say(words::turn(Turn::ALL[at])), use_it))
                };
                let list = List { count: Turn::ALL.len(), selected: self.selected, row: &row, empty: None };
                to.view("start.grip", &View::new(sight.say(words::GRIP), Content::List(list)));
            }
            Stage::Things => self.show_things(to, sight),
            Stage::Back => {
                let message = Message {
                    picture: Picture::Icon(Icon::Lock),
                    heading: sight.say(HOLD_BACK),
                    body: sight.say(TO_LOCK),
                    progress: None,
                };
                let action = Some(Action::press(sight.say(GOT_IT)));
                let view = View::new(sight.say(WHEREVER), Content::Message(message));
                to.view("start.back", &View { action, ..view });
            }
        }
        if let Some((since, is_back)) = self.leapt {
            to.over(&|canvas| cross(canvas, canvas.moment().now.wrapping_sub(since), is_back));
        }
    }

    fn show_things(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let is_out = sight.card() == Some(SdCard::Missing);
        let has_code = sight.settings.code.is_some();
        let (name, picture, heading, body) = match self.things {
            _ if is_out && !has_code => ("start.card", Picture::Act(Act::Misses), card::MISSING, card::PUT_ONE_IN),
            _ if has_code => ("start.kept", Picture::Act(Act::Cheers), THINGS_ARE_HERE, SAME_PASSCODE),
            Things::NoCard => ("start.card", Picture::Act(Act::Misses), card::MISSING, card::PUT_ONE_IN),
            Things::Some => ("start.kept", Picture::Act(Act::Cheers), THINGS_ARE_HERE, CAME_ALONG),
            Things::None => ("start.nothing", Picture::Act(Act::Floats), HELLO, FIRST_CARD),
            Things::Unknown => {
                return to.view("start.opening", &View::new("Oxiflipper", Content::Loading(sight.say(OPENING_CARD))));
            }
        };
        let message = Message { picture, heading: sight.say(heading), body: sight.say(body), progress: None };
        let action = Some(Action::press(sight.say(NEXT)));
        to.view(name, &View { action, ..View::new("Oxiflipper", Content::Message(message)) });
    }

    pub fn scenes(give: &mut dyn FnMut(Self)) {
        give(Self::at(Stage::Hello));
        give(Self::at(Stage::Language));
        give(Self::at(Stage::Grip));
        for things in [Things::Unknown, Things::Some, Things::None, Things::NoCard] {
            give(Self { things, ..Self::at(Stage::Things) });
        }
        give(Self::at(Stage::Back));
    }
}
