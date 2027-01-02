// SPDX-License-Identifier: GPL-3.0-only

//! What comes the first time that the device is on: the dolphin that says hello, the language, how it is held, the clock,
//! what this is, the six keys, and what is on the card already. OK goes through all of it, and the last page leads to the
//! first thing to do. Left goes to the page before, and Back leaves it at once and for good, but where the person learns to
//! hold it. It is one sequence, from the dark display to home: the dolphin that left the name behind it leaps from each step
//! to the next one, too.

use oxiflipper_design::{
    Action, Canvas, Content, Detail, Drawing, Key, List, Picture, Row, Touch, Turn, View, drawing, step,
    system::{HELLO as GREETS, cross, say_hello},
    within,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{
    Around, Change, End, Ending, Language, Nature, NoOptions, Now, Route, SdCard, Shown, Sight, Spot, Stays,
    options::Number,
    words::{self as shared},
};

use crate::{HOUR, home::STARTED_PAGE, tabs::row_of_cards};

use super::{
    keypad::{self, turned},
    notes::{self, Note},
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
impl Stage {
    /// Those that have a number to keep.
    const KEPT: [Self; 6] = [Self::Language, Self::Grip, Self::Hello, Self::Keys, Self::Back, Self::Things];

    fn near(number: i32) -> Self {
        Self::KEPT[number.clamp(0, Self::KEPT.len() as i32 - 1) as usize]
    }

    fn next(self) -> Self {
        Self::near(self as i32 + 1)
    }
}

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
            kept => Stage::near(kept),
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
        if matches!(self.stage, Stage::Greeting | Stage::Back) {
            self.go_to(self.stage.next(), around);
        }
    }

    /// To home, and there to what can be read when that is the first thing to do.
    pub fn leads(&self, reads: bool, around: &Around<'_, '_, NoOptions>) -> Route {
        let home = Spot::new(if self.is_again { "home.read" } else { STARTED_PAGE });
        Route::Spot(if reads { home.on_row(row_of_cards(around)) } else { home })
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
                if matches!(self.stage, Stage::Greeting | Stage::Language) {
                    return Next::Stays(Change::Stay);
                }
                self.go_to(Stage::near(self.stage as i32 - 1), around);
                return Next::Stays(Change::Returned);
            }
            Touch::Press(Key::Right) if !is_list => {}
            _ if is_ok => {}
            _ => return Next::Stays(self.step(touch, around)),
        }
        match self.stage {
            Stage::Language => {
                around.change_device().language = Language::ALL[within(self.selected, Language::ALL.len())];
            }
            Stage::Grip => {
                around.change_device().turn = Turn::ALL[within(self.selected, Turn::ALL.len())];
                let is_set = around.condition().is_none_or(|condition| !condition.time.as_str().is_empty());
                if !is_set && around.has(CLOCK_PAGE) {
                    self.is_away = true;
                    return Next::Goes(CLOCK_PAGE);
                }
            }
            Stage::Things => {
                let has_first_thing = self.things == Things::None
                    && around.card() != Some(SdCard::Missing)
                    && around.settings().code.is_none();
                return self.is_over(has_first_thing, around);
            }
            Stage::Greeting | Stage::Hello | Stage::Keys | Stage::Back => {}
        }
        self.go_to(self.stage.next(), around);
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

    /// The card was looked at, and may have said nothing.
    pub fn has_looked(&mut self, ending: Ending) {
        if ending != Ending::Done {
            self.knows_nothing(ending != Ending::Failed(ProblemCode::NoCard));
        }
    }

    /// Nobody could say what is there. Nothing is said of it that may not be true.
    pub fn knows_nothing(&mut self, has_card: bool) {
        self.things = if has_card { Things::Unread } else { Things::NoCard };
    }

    /// What the last page says, once it is known.
    fn last_note(&self, card: Option<SdCard>, has_code: bool) -> Option<&'static Note> {
        Some(match self.things {
            // It is on the device, so it is the same whatever the card has.
            _ if has_code => &notes::SAME_AS_EVER,
            _ if card == Some(SdCard::Missing) => &notes::WITHOUT_CARD,
            Things::NoCard => &notes::WITHOUT_CARD,
            Things::Some => &notes::ALL_CAME_ALONG,
            Things::None => &notes::FIRST_THING,
            Things::Unread => &notes::READY,
            Things::Unknown => return None,
        })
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
            Stage::Hello => notes::HELLOS.show(&Now::default(), to, sight.language()),
            Stage::Keys => show_keys(&notes::SIX_KEYS, &keypad::ARROWS, to, sight),
            // Upright, the words leave no room for the keys.
            Stage::Back if sight.settings.turn == Turn::Portrait => {
                notes::HOLDS_BACK.show(&Now::default(), to, sight.language());
            }
            Stage::Back => show_keys(&notes::HOLDS_BACK, &keypad::BACK, to, sight),
            Stage::Things => match self.last_note(sight.card(), sight.settings.code.is_some()) {
                Some(note) => note.show(&Now::default(), to, sight.language()),
                None => {
                    let content = Content::Loading(sight.say(OPENING_CARD));
                    to.view("start.opening", &View::new(sight.say(OXIFLIPPER), content));
                }
            },
        }
        if let Some((since, is_back)) = self.leapt {
            to.over(&|canvas| cross(canvas, canvas.moment().now.wrapping_sub(since), is_back));
        }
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
fn show_keys(note: &Note, keys: &Drawing<'_>, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let mut room = [0; keypad::ROOM];
    let keys = turned(keys, sight.settings.turn, &mut room);
    note.show(&Now { picture: Some(Picture::Large(&keys)), ..Now::default() }, to, sight.language());
}
