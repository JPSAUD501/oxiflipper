// SPDX-License-Identifier: GPL-3.0-only

//! What comes the first time that the device is on: the dolphin that says hello, the language, how it is held, the clock,
//! what this is, the six keys, and where the things of the person are. OK goes through all of it, Left goes to the page
//! before, and Back leaves it at once and for good. It is one sequence, from the dark display to home: the dolphin that
//! left the name behind it leaps from each step to the next one, too.

use oxiflipper_design::{
    Act, Action, Canvas, Content, Detail, Drawing, Key, List, Message, Picture, Row, Touch, Turn, View, step,
    system::{HELLO as GREETS, cross, say_hello},
    within,
};
use oxiflipper_ui::{
    Around, Both, Change, End, Language, Nature, NoOptions, SdCard, Shown, Sight, Stays,
    options::Number,
    words::{self, card, common},
};

use crate::{
    HOUR,
    guests::GOT_IT,
    keypad::{self, turned},
};

pub const INTRO: Both = Both("Intro", "Abertura");
const HELLO: Both = Both("Nice to meet you", "Muito prazer");
const WHAT_IT_IS: Both = Both("Unofficial firmware for the Flipper Zero", "Firmware não oficial para o Flipper Zero");
const KEYS: Both = Both("Keys", "Teclas");
const ARROWS_MOVE: Both = Both("Arrows move", "Setas movem");
const OK_OPENS: Both = Both("OK opens what is selected", "OK abre o que está marcado");
const BACK: Both = Both("Back", "Voltar");
const LEAVES: Both = Both("Leaves and stops", "Sai e para tudo");
const HOLD_IT: Both = Both("Hold it to lock, turn or silence", "Segure: bloqueia, gira e silencia");
const YOUR_THINGS: Both = Both("Your things", "Suas coisas");
const THINGS_ARE_HERE: Both = Both("They came along", "Vieram junto");
const SAME_PASSCODE: Both = Both("In Cards and Remotes. Same passcode", "Em Cartões e Controles. O código é o mesmo");
const NOTHING_YET: Both = Both("Nothing yet", "Nada ainda");
const THEY_GO_THERE: Both = Both("They go here", "Ficam aqui");
const THEY_GO_TO: Both = Both("They go to the tabs Cards and Remotes", "Vão para as abas Cartões e Controles");
const IN_THE_TABS: Both = Both("In the tabs Cards and Remotes", "Nas abas Cartões e Controles");
const NEXT: Both = Both("Next", "Próximo");
const LEAVE: Both = Both("Skip", "Pular");
const OPENING_CARD: Both = Both("Opening the card", "Abrindo o cartão");

const CLOCK_PAGE: &str = "settings.clock.first";

/// Each has the number that is kept, so that a device that was turned off halfway goes on there. The clock is a page of the
/// settings, and has none: until it was seen, the grip is where to go on.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Stage {
    /// The dolphin says hello. Nobody chose a language yet, so it does in each. It is never kept: it goes by itself.
    Greeting = -1,
    Language = 0,
    Grip = 1,
    Hello = 2,
    Keys = 3,
    Back = 4,
    Things = 5,
}

/// What is kept once it is over.
const OVER: i32 = 6;

/// What is on the card.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Things {
    Unknown,
    Some,
    None,
    /// It cannot be used.
    NoCard,
    /// Nobody could say.
    Unread,
}

#[derive(Stays)]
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
            ..=0 => Stage::Greeting,
            1 => Stage::Grip,
            2 => Stage::Hello,
            3 => Stage::Keys,
            4 => Stage::Back,
            _ => Stage::Things,
        });
        start.select(around);
        start
    }

    pub fn again(around: &Around<'_, '_, NoOptions>) -> Self {
        let mut start = Self { is_again: true, ..Self::at(Stage::Greeting) };
        start.select(around);
        start
    }

    pub const fn is_again(&self) -> bool {
        self.is_again
    }

    pub const fn nature(&self) -> Nature {
        let end = if self.greets() { Some(End::Screen(GREETS)) } else { None };
        let off_after = if self.is_again { None } else { Some(HOUR) };
        Nature { end, off_after, ..Nature::STILL }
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

    const fn greets(&self) -> bool {
        matches!(self.stage, Stage::Greeting)
    }

    /// It said it, or the person goes on.
    pub fn end_greeting(&mut self, around: &mut Around<'_, '_, NoOptions>) {
        if self.greets() {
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

    fn is_over(&self, around: &mut Around<'_, '_, NoOptions>) -> Next {
        if !self.is_again {
            around.change_device().home.start = Number::near(OVER);
        }
        Next::IsOver
    }

    pub fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Next {
        if self.greets() {
            if self.is_again && touch == Touch::Press(Key::Back) {
                return Next::IsOver;
            }
            if !matches!(touch, Touch::Press(_)) {
                return Next::Stays(Change::Stay);
            }
            self.end_greeting(around);
            return Next::Stays(Change::Opened);
        }
        let is_list = matches!(self.stage, Stage::Language | Stage::Grip);
        match touch {
            Touch::Press(Key::Back) => return self.is_over(around),
            Touch::Press(Key::Left) => {
                let before = match self.stage {
                    Stage::Greeting | Stage::Language => return Next::Stays(Change::Stay),
                    Stage::Grip => Stage::Language,
                    Stage::Hello => Stage::Grip,
                    Stage::Keys => Stage::Hello,
                    Stage::Back => Stage::Keys,
                    Stage::Things => Stage::Back,
                };
                self.go_to(before, around);
                return Next::Stays(Change::Returned);
            }
            Touch::Press(Key::Right) if !is_list => {}
            _ if is_ok => {}
            _ => return Next::Stays(self.step(touch, around)),
        }
        match self.stage {
            Stage::Greeting => {}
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
                self.go_to(Stage::Hello, around);
            }
            Stage::Hello => self.go_to(Stage::Keys, around),
            Stage::Keys => self.go_to(Stage::Back, around),
            Stage::Back => self.go_to(Stage::Things, around),
            Stage::Things => return self.is_over(around),
        }
        Next::Stays(Change::Opened)
    }

    fn step(&mut self, touch: Touch, around: &mut Around<'_, '_, NoOptions>) -> Change {
        let count = match self.stage {
            Stage::Language => Language::ALL.len(),
            Stage::Grip => Turn::ALL.len(),
            _ => return Change::Stay,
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
            self.go_to(Stage::Hello, around);
        }
    }

    /// While the person reads the pages before, so that nobody waits for the last one.
    pub fn wants_things(&self) -> bool {
        !matches!(self.stage, Stage::Language | Stage::Grip) && self.things == Things::Unknown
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
    pub fn knows_nothing(&mut self, has_card: bool) {
        self.things = if has_card { Things::Unread } else { Things::NoCard };
    }

    pub fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let use_it = Action::press(sight.say(common::USE));
        match self.stage {
            Stage::Greeting => {
                let words = Language::ALL.map(|language| Both("Hello!", "Olá!").of(language));
                let draw = |canvas: &mut Canvas<'_>| say_hello(canvas, canvas.moment().age, words);
                to.view("start.greeting", &View::new("Oxiflipper", Content::Drawing(&draw)));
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
            Stage::Hello => {
                let title = Both("Oxiflipper", "Oxiflipper");
                show_page("start.hello", title, Picture::Act(Act::Floats), (HELLO, WHAT_IT_IS), NEXT, to, sight);
            }
            Stage::Keys => {
                show_keys("start.arrows", KEYS, &keypad::ARROWS, (ARROWS_MOVE, OK_OPENS), to, sight);
            }
            Stage::Back => show_keys("start.back", BACK, &keypad::BACK, (LEAVES, HOLD_IT), to, sight),
            Stage::Things => self.show_things(to, sight),
        }
        if let Some((since, is_back)) = self.leapt {
            to.over(&|canvas| cross(canvas, canvas.moment().now.wrapping_sub(since), is_back));
        }
    }

    fn show_things(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let is_out = sight.card() == Some(SdCard::Missing);
        let has_code = sight.settings.code.is_some();
        let (name, act, words) = match self.things {
            _ if has_code => ("start.kept", Act::Cheers, (THINGS_ARE_HERE, SAME_PASSCODE)),
            Things::Unknown if !is_out => {
                let content = Content::Loading(sight.say(OPENING_CARD));
                return to.view("start.opening", &View::new(sight.say(YOUR_THINGS), content));
            }
            Things::Unknown | Things::NoCard => ("start.card", Act::Misses, (card::MISSING, card::PUT_ONE_IN)),
            Things::Some => ("start.kept", Act::Cheers, (THINGS_ARE_HERE, IN_THE_TABS)),
            Things::None => ("start.nothing", Act::Floats, (NOTHING_YET, THEY_GO_TO)),
            Things::Unread => ("start.things", Act::Floats, (THEY_GO_THERE, IN_THE_TABS)),
        };
        show_page(name, YOUR_THINGS, Picture::Act(act), words, GOT_IT, to, sight);
    }

    pub fn scenes(give: &mut dyn FnMut(Self)) {
        for stage in [Stage::Greeting, Stage::Language, Stage::Grip, Stage::Hello, Stage::Keys, Stage::Back] {
            give(Self::at(stage));
        }
        for things in [Things::Unknown, Things::Some, Things::None, Things::NoCard, Things::Unread] {
            give(Self { things, ..Self::at(Stage::Things) });
        }
    }
}

/// With the keys as they are under the hand of this person.
fn show_keys(
    name: &'static str,
    title: Both,
    keys: &Drawing<'_>,
    words: (Both, Both),
    to: &mut Shown<'_>,
    sight: &Sight<'_, NoOptions>,
) {
    let mut room = [0; keypad::ROOM];
    let keys = turned(keys, sight.settings.turn, &mut room);
    show_page(name, title, Picture::Large(&keys), words, NEXT, to, sight);
}

fn show_page(
    name: &'static str,
    title: Both,
    picture: Picture<'_>,
    (heading, body): (Both, Both),
    ok: Both,
    to: &mut Shown<'_>,
    sight: &Sight<'_, NoOptions>,
) {
    let message = Message { picture, heading: sight.say(heading), body: sight.say(body), progress: None };
    let action = Some(Action::press(sight.say(ok)));
    let view = View::new(sight.say(title), Content::Message(message));
    // On the last page both keys do the same.
    let back = (ok == NEXT).then(|| sight.say(LEAVE));
    to.view(name, &View { action, back, ..view });
}
