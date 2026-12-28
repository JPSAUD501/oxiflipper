// SPDX-License-Identifier: GPL-3.0-only

//! What comes the first time that the device is on: the dolphin that says hello, the language, how it is held, the clock,
//! what this is, the six keys, and what is on the card already. OK goes through all of it, and the last page leads to the
//! first thing to do. Left goes to the page before, and Back leaves it at once and for good, but where the person learns to
//! hold it. It is one sequence, from the dark display to home: the dolphin that left the name behind it leaps from each step
//! to the next one, too.

use oxiflipper_design::{
    Act, Action, Canvas, Content, Detail, Drawing, Icon, Key, List, Message, Picture, Row, Touch, Turn, View, drawing,
    step,
    system::{HELLO as GREETS, cross, say_hello},
    within,
};
use oxiflipper_ui::{
    Around, Change, End, Language, Nature, NoOptions, SdCard, Shown, Sight, Stays,
    options::Number,
    words::{self as shared},
};

use crate::{
    HOUR,
    keypad::{self, turned},
    words::*,
};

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
    /// Home is next, or what can be read.
    IsOver {
        reads: bool,
    },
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
        let off_after = if self.is_again { None } else { Some(HOUR) };
        let end = match self.stage {
            Stage::Greeting => Some(End::Screen(GREETS)),
            // No time ends the lesson. The quick panel over it does.
            Stage::Back => Some(End::Screen(u32::MAX)),
            _ => None,
        };
        Nature { off_after, end, ..Nature::STILL }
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

    fn go_to(&mut self, stage: Stage, around: &mut Around<'_, '_, NoOptions>) {
        self.leapt = Some((around.now, (stage as i32) < self.stage as i32));
        self.stage = stage;
        self.select(around);
        if !self.is_again {
            around.change_device().home.start = Number::near(stage as i32);
        }
    }

    /// Where the person learns that Back can be held. It is over once they did what it says.
    const fn is_lesson(&self) -> bool {
        matches!(self.stage, Stage::Back)
    }

    /// It said hello, or the person held Back where they learn that.
    pub fn goes_by_itself(&mut self, around: &mut Around<'_, '_, NoOptions>) {
        match self.stage {
            Stage::Greeting => self.go_to(Stage::Language, around),
            Stage::Back => self.go_to(Stage::Things, around),
            _ => {}
        }
    }

    fn is_over(&self, reads: bool, around: &mut Around<'_, '_, NoOptions>) -> Next {
        if !self.is_again {
            around.change_device().home.start = Number::near(OVER);
        }
        Next::IsOver { reads }
    }

    pub fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Next {
        if self.greets() {
            if self.is_again && touch == Touch::Press(Key::Back) {
                return Next::IsOver { reads: false };
            }
            if !matches!(touch, Touch::Press(_)) {
                return Next::Stays(Change::Stay);
            }
            self.goes_by_itself(around);
            return Next::Stays(Change::Opened);
        }
        let is_list = matches!(self.stage, Stage::Language | Stage::Grip);
        match touch {
            // It was not held for long enough yet.
            Touch::Press(Key::Back) if !self.is_lesson() => return self.is_over(false, around),
            Touch::Press(Key::Left | Key::Back) => {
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
            Stage::Things => {
                let form = self.form(around.card(), around.settings().code.is_some());
                return self.is_over(form == Form::Nothing, around);
            }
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

    fn form(&self, card: Option<SdCard>, has_code: bool) -> Form {
        match self.things {
            _ if has_code => Form::SamePasscode,
            _ if card == Some(SdCard::Missing) => Form::NoCard,
            Things::NoCard => Form::NoCard,
            Things::Some => Form::Kept,
            Things::None => Form::Nothing,
            Things::Unread => Form::Unsaid,
            Things::Unknown => Form::Opening,
        }
    }

    pub fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let use_it = Action::press(sight.say(USE));
        match self.stage {
            Stage::Greeting => {
                let words = Language::ALL.map(|language| HELLO_THERE.of(language));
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
                    let turn = Turn::ALL[at];
                    let picture = match turn {
                        Turn::Landscape => const { &KEYS_RIGHT },
                        Turn::LeftHanded => const { &KEYS_LEFT },
                        Turn::Portrait => const { &KEYS_UNDER },
                    };
                    show(Row::new(sight.say(shared::turn(turn)), use_it).picture(picture))
                };
                let list = List { count: Turn::ALL.len(), selected: self.selected, row: &row, empty: None };
                to.view("start.grip", &View::new(sight.say(HOW), Content::List(list)));
            }
            Stage::Hello => {
                show_page("start.hello", OXIFLIPPER, Picture::Act(Act::Floats), (HELLO, WHAT_IT_IS), NEXT, to, sight);
            }
            Stage::Keys => {
                show_keys("start.arrows", KEYS, &keypad::ARROWS, (ARROWS_MOVE, OK_OPENS), to, sight);
            }
            // Upright, the words leave no room for the keys.
            Stage::Back if sight.settings.turn == Turn::Portrait => {
                let lock = Picture::Icon(Icon::Lock);
                show_page("start.back", WHEREVER, lock, (HOLD_BACK, FROM_THERE), SKIP, to, sight);
            }
            Stage::Back => show_keys("start.back", WHEREVER, &keypad::BACK, (HOLD_BACK, FROM_THERE), to, sight),
            Stage::Things => self.show_things(to, sight),
        }
        if let Some((since, is_back)) = self.leapt {
            to.over(&|canvas| cross(canvas, canvas.moment().now.wrapping_sub(since), is_back));
        }
    }

    fn show_things(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let (name, act, body, does) = match self.form(sight.card(), sight.settings.code.is_some()) {
            Form::SamePasscode => ("start.kept", Act::Cheers, SAME_PASSCODE, START),
            Form::Kept => ("start.kept", Act::Cheers, CAME_ALONG, START),
            Form::Nothing => ("start.nothing", Act::Floats, FIRST_CARD, READ),
            Form::NoCard => ("start.card", Act::Misses, SAVES_ON_CARD, GO_ON),
            Form::Unsaid => ("start.ready", Act::Floats, NOTHING_MORE, START),
            Form::Opening => {
                let content = Content::Loading(sight.say(OPENING_CARD));
                return to.view("start.opening", &View::new(sight.say(OXIFLIPPER), content));
            }
        };
        let picture = Picture::Act(act);
        let message = Message { picture, heading: sight.say(ALL_SET), body: sight.say(body), progress: None };
        let action = Some(Action::press(sight.say(does)));
        // On the others both keys do the same.
        let back = (name == "start.nothing").then(|| sight.say(LATER));
        to.view(name, &View { action, back, ..View::new(sight.say(OXIFLIPPER), Content::Message(message)) });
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
    title: Word,
    keys: &Drawing<'_>,
    words: (Word, Word),
    to: &mut Shown<'_>,
    sight: &Sight<'_, NoOptions>,
) {
    let mut room = [0; keypad::ROOM];
    let keys = turned(keys, sight.settings.turn, &mut room);
    let ok = if name == "start.back" { SKIP } else { NEXT };
    show_page(name, title, Picture::Large(&keys), words, ok, to, sight);
}

fn show_page(
    name: &'static str,
    title: Word,
    picture: Picture<'_>,
    (heading, body): (Word, Word),
    ok: Word,
    to: &mut Shown<'_>,
    sight: &Sight<'_, NoOptions>,
) {
    let message = Message { picture, heading: sight.say(heading), body: sight.say(body), progress: None };
    let action = Some(Action::press(sight.say(ok)));
    let view = View::new(sight.say(title), Content::Message(message));
    // Where the person learns to hold Back, OK is what goes past it.
    let back = (ok == NEXT).then(|| sight.say(SKIP));
    to.view(name, &View { action, back, ..view });
}
