// SPDX-License-Identifier: GPL-3.0-only

//! The dolphin of the home screen: the animations of the card, what it has to say, and how it goes up a level.

use oxiflipper_animations::{Act, Does, Hour, Ours, Picture, Piece, Play, Says, Thing, World};
use oxiflipper_design::{Canvas, Content, Key, LevelUp, Name, Text, Turn, View, brand::MARK};
use oxiflipper_files::Place;
use oxiflipper_packs::{Bubble, Conditions, Form, Pace, Size, Stay, Stood, Tail};
use oxiflipper_ui::{
    Around, Backdrop, Condition, Mood, NoOptions, SdCard, Shown, Sight, Stays, say_level, settings::NextOne,
};

use crate::{CARD_PAGE, words::*};

/// How long it says that a card works, in milliseconds.
pub const SAYS_FOR: u32 = 3_000;

/// How long it says what is wrong after each key, in milliseconds.
const COMPLAINS_FOR: u32 = 12_000;

/// What it says in the place of an animation.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
pub enum Saying {
    /// Right goes up.
    NewLevel,
    NoCard,
    NotRead,
    /// Those that came with this version are not on the card. OK puts them back.
    NoFiles,
    /// One went in, and there was none before. It goes by itself.
    CardWorks,
    /// Once each time that the device starts, until a key.
    WornBattery,
}

impl Saying {
    /// The lines are ours, because the display held upright is only twelve letters wide.
    const fn words(self) -> Word {
        match self {
            Self::NewLevel => NEW_LEVEL_HERE,
            Self::NoCard => NO_CARD_HERE,
            Self::NotRead => NOT_READ_HERE,
            Self::NoFiles => NO_FILES_HERE,
            Self::CardWorks => CARD_WORKS_HERE,
            Self::WornBattery => WORN_BATTERY_HERE,
        }
    }

    /// What is wrong is there beside it, and is said again at each key, but not for as long as nobody is there.
    const fn thing(self) -> Option<Thing> {
        match self {
            Self::NewLevel | Self::CardWorks => None,
            Self::NoCard => Some(Thing::NoCard),
            Self::NotRead => Some(Thing::BadCard),
            Self::WornBattery => Some(Thing::WornBattery),
            Self::NoFiles => Some(Thing::NoFiles),
        }
    }

    /// The page that puts it right, which Right opens in the place of what the person has on it.
    pub const fn page(self) -> Option<&'static str> {
        match self {
            Self::NoCard | Self::NotRead => Some(CARD_PAGE),
            Self::NewLevel | Self::NoFiles | Self::CardWorks | Self::WornBattery => None,
        }
    }
}

/// What the home screen keeps of it.
#[derive(Stays)]
pub struct Stage {
    act: Act,
    play: Play,
    saying: Option<Saying>,
    has_card: bool,
    /// The last card did not work, or there was none, so the next one that works is news.
    was_out: bool,
    /// The person saw that this card lacks our files. OK is also the way to the menu, so it only says so until a key.
    knows_of_files: bool,
    /// Nobody plays, until a key or something else asks for it again.
    is_over: bool,
    ours: Ours,
    /// The person knows that the battery is worn.
    knows_battery: bool,
}

impl Stage {
    pub fn new() -> Self {
        let conditions = Conditions {
            butthurt: 0,
            level: 1,
            shows_all: false,
            is_battery_tired: false,
            // Without one nothing plays.
            has_card: true,
        };
        let pace = Pace { speed: 100, stay: Stay::AsItSays };
        let play =
            Play { theme: Text::default(), form: Form::Wide, pace, conditions, pressed: 0, others: 0, goes_on: None };
        Self {
            act: Act::new(),
            play,
            saying: None,
            has_card: false,
            was_out: false,
            knows_of_files: false,
            is_over: false,
            ours: Ours::new(),
            knows_battery: false,
        }
    }

    /// Goes by the settings, the dolphin and the card of now.
    pub fn follow(&mut self, around: &mut Around<'_, '_, NoOptions>) {
        let dolphin = around.home().dolphin;
        self.play.form = match around.settings().turn {
            Turn::Portrait => Form::Upright,
            Turn::Landscape | Turn::LeftHanded => Form::Wide,
        };
        let look = &around.settings().look;
        if self.play.theme.as_str() != look.theme.as_str() {
            self.play.theme = look.theme.clone();
        }
        let stay = match look.next {
            NextOne::Never => Stay::Forever,
            next => next.seconds().map_or(Stay::AsItSays, Stay::Seconds),
        };
        self.play.pace = Pace { speed: look.speed.get().unsigned_abs() as u16, stay };
        let conditions = &mut self.play.conditions;
        (conditions.butthurt, conditions.level) = (dolphin.anger(), dolphin.level());
        conditions.shows_all = look.show_all;
        conditions.is_battery_tired = around.condition().is_some_and(|condition| condition.is_battery_tired);

        let card = around.card();
        self.has_card = matches!(card, Some(SdCard::Ready { .. }));
        self.saying = match card {
            _ if dolphin.is_ready() => Some(Saying::NewLevel),
            Some(SdCard::Missing) => Some(Saying::NoCard),
            Some(SdCard::Bad(_)) => Some(Saying::NotRead),
            _ if self.saying == Some(Saying::CardWorks) => self.saying,
            _ if self.play.conditions.is_battery_tired && !self.knows_battery => Some(Saying::WornBattery),
            _ => None,
        };
    }

    /// A card went in or out.
    pub fn hear_of_card(&mut self, card: SdCard, around: &mut Around<'_, '_, NoOptions>) {
        (self.is_over, self.knows_of_files) = (false, false);
        self.ours.turns_to(Does::Rests, around.now);
        match card {
            SdCard::Missing | SdCard::Bad(_) => {
                self.was_out = true;
                // The next card may have other files under the same names.
                self.act.clear();
            }
            SdCard::Ready { .. } if self.was_out => {
                (self.was_out, self.saying) = (false, Some(Saying::CardWorks));
            }
            SdCard::Ready { .. } | SdCard::Reading => {}
        }
        self.follow(around);
    }

    /// Whether what it says goes by itself.
    pub fn is_news(&self) -> bool {
        self.saying == Some(Saying::CardWorks)
    }

    /// The page that Right opens now, because of what it says.
    pub fn leads(&self) -> Option<&'static str> {
        self.saying.and_then(Saying::page)
    }

    pub fn end_news(&mut self, now: u32) {
        self.saying = None;
        self.ours.turns_to(Does::Rests, now);
    }

    /// Whether it says that our files are not on the card.
    pub fn lacks_files(&self, condition: Option<&Condition>) -> bool {
        let has_them = condition.and_then(|condition| condition.has_our_files);
        has_them == Some(false) && self.has_card && !self.knows_of_files && self.saying.is_none()
    }

    /// Any key plays the active part, also one that opens something.
    pub fn press(&mut self, key: Key, now: u32) {
        self.is_over = false;
        self.ours.turns_to(Does::Looks(key), now);
        if self.saying == Some(Saying::WornBattery) {
            (self.saying, self.knows_battery) = (None, true);
        }
        self.play.pressed = self.play.pressed.wrapping_add(1);
        self.knows_of_files = true;
    }

    /// The dolphin of the firmware has no other animation, but it can leap.
    pub fn wants_another(&mut self, now: u32) {
        self.is_over = false;
        self.ours.turns_to(Does::Leaps, now);
        self.play.others = self.play.others.wrapping_add(1);
    }

    pub fn hear(&mut self, piece: Piece, next: &mut Picture) {
        self.act.hear(piece, next);
    }

    pub fn is_over(&mut self) {
        self.is_over = true;
    }

    pub fn try_again(&mut self) {
        self.is_over = false;
    }

    /// It goes on where it stood when the screen is there again.
    pub fn work(&self) -> Option<Play> {
        self.plays().filter(|_| matches!(self.saying, None | Some(Saying::CardWorks)))
    }

    /// Behind the lock it says nothing of its own, so it plays there whatever it has to say here.
    pub fn plays(&self) -> Option<Play> {
        (self.has_card && !self.is_over).then(|| Play { goes_on: self.act.paused(), ..self.play.clone() })
    }

    pub fn has_picture(&self) -> bool {
        self.act.has_picture()
    }

    /// The picture, and nothing to do. What the arrows open is for the person to know, who chose it.
    pub fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let marks = sight.marks();
        let status = sight.status(&marks);
        let saying = self.saying.or(self.lacks_files(sight.condition()).then_some(Saying::NoFiles));
        let has_key =
            saying == Some(Saying::NewLevel) || saying.and_then(Saying::page).is_some_and(|page| sight.has(page));
        let press = has_key.then(|| sight.say(PRESS));
        let saying = saying.map(|saying| (saying, sight.say(saying.words())));
        let draw = |canvas: &mut Canvas<'_>| {
            canvas.hold_arrows();
            if saying.is_none() && self.act.has_picture() {
                self.act.draw(canvas);
            } else {
                let says = saying.map(|(saying, words)| {
                    let thing = saying.thing();
                    Says { words, press, thing, lasts: thing.map(|_| COMPLAINS_FOR) }
                });
                self.ours.draw(canvas, world(sight), says);
            }
            if let Some(status) = &status {
                status.draw_over(canvas);
            }
        };
        let view = View { status, ..View::new(sight.say(DOLPHIN), Content::Drawing(&draw)) };
        match (saying, self.act.says()) {
            (Some((_, words)), _) => to.speaking("dolphin", &view, words.into(), false),
            // The animation came from somebody else, and so did its words.
            (None, Some(words)) => to.speaking("dolphin", &view, Name(words).into(), true),
            (None, None) => to.view("dolphin", &view),
        }
    }

    /// Each thing that it says, and an animation that does, for the pictures.
    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        give("", Self::new());
        for (words, saying) in [
            ("a-new-level", Saying::NewLevel),
            ("no-card", Saying::NoCard),
            ("card-not-read", Saying::NotRead),
            ("no-files", Saying::NoFiles),
            ("a-card-that-works", Saying::CardWorks),
            ("a-worn-battery", Saying::WornBattery),
        ] {
            give(words, Self { saying: Some(saying), ..Self::new() });
        }
        let (mut stage, mut next) = (Self::new(), Picture::new());
        Self::made_up(&mut |piece| stage.hear(piece, &mut next));
        give("an-animation", stage);
    }

    /// Our dolphin as if it were the picture of an animation, with something to say.
    fn made_up(give: &mut dyn FnMut(Piece)) {
        const WIDTH: i32 = 128;
        let Ok(size) = Size::new(128, 64) else { return };
        give(Piece::Size { size, form: Form::Wide, stays: false });
        for at in 0..4 {
            let mut dots = [0; Piece::DOTS];
            for (place, dot) in (0..).map(|dot| i32::from(at) * 2048 + dot).zip(0..2048) {
                let (x, y) = (place % WIDTH, place / WIDTH);
                if MARK.is_dark((x - 8) / 2, y / 2) {
                    dots[dot / 8] |= 1 << (dot % 8);
                }
            }
            give(Piece::Dots { at, dots });
        }
        let Some(text) = oxiflipper_packs::Text::new("Hello!\nAny key\nwakes me") else { return };
        let tail = Some(Tail::LeftCenter);
        give(Piece::Bubble(Some(Bubble { slot: 0, x: 76, y: 16, text, tail, first: 0, last: 0, next: Place::START })));
        give(Piece::Shows { is_other: true, speaks: true, stood: Stood::default() });
    }
}

/// How things are around the dolphin of the firmware.
fn world(sight: &Sight<'_, NoOptions>) -> World {
    let (condition, dolphin) = (sight.condition(), &sight.home().dolphin);
    World {
        hour: Hour::of(condition.map_or(0, |condition| condition.clock)),
        is_charging: condition.is_some_and(|condition| condition.charging),
        is_weary: dolphin.mood() != Mood::Happy,
        points: dolphin.points(),
    }
}

impl Backdrop for Stage {
    fn draw(&self, canvas: &mut Canvas<'_>) {
        self.act.draw(canvas);
    }
}

/// The level is the one that it has by now.
pub fn show_level(to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let level = sight.home().dolphin.level();
    let words = say_level(sight.language(), level);
    let more = sight.say(match level {
        11 => GREW_UP,
        21 => OLD_AND_WISE,
        _ => IT_GREW,
    });
    let draw = |canvas: &mut Canvas<'_>| LevelUp { level, words: words.as_str(), more }.draw(canvas);
    to.view("level", &View::new(words.as_str(), Content::Drawing(&draw)));
}
