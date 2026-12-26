// SPDX-License-Identifier: GPL-3.0-only

//! The dolphin of the home screen: the animations of the card, what it has to say, and how it goes up a level.

use oxiflipper_animations::{Act, Ours, Piece, Play};
use oxiflipper_design::{Action, Align, Area, Canvas, Content, LINE, Moment, Text, View, Weight, brand::MARK};
use oxiflipper_files::Place;
use oxiflipper_packs::{Bubble, Conditions, Pace, Size, Stay, Stood, Tail};
use oxiflipper_ui::{Around, Backdrop, Both, NoOptions, SdCard, Shown, Sight, settings::NextOne};

use crate::{CELEBRATES, DOLPHIN, say_level};

/// How long it says that a card works, in milliseconds.
pub const SAYS_FOR: u32 = 3_000;

/// How long it is glad about a key, how long it says what is wrong, and when it falls asleep: all of it since the last key,
/// in milliseconds. The light of the display goes out after it sleeps.
const GLAD_FOR: u32 = 2_000;
const COMPLAINS_FOR: u32 = 12_000;
const STAYS_AWAKE: u32 = 24_000;

/// A battery that holds this much of what it once did, in percent, or less. As in Momentum.
const WORN: u8 = 70;

/// What it says in the place of an animation.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Saying {
    /// Right goes up.
    NewLevel,
    NoCard,
    NotRead,
    /// One went in, and there was none before. It goes by itself.
    CardWorks,
    /// Once each time that the device starts, until a key.
    WornBattery,
    /// The card has none of what goes with the firmware.
    NoFiles,
}

impl Saying {
    /// The lines are ours, because the display held upright is only twelve letters wide.
    const fn words(self) -> Both {
        match self {
            Self::NewLevel => Both("A new level\nPress Right", "Nível novo\nDireita abre"),
            Self::NoCard => Both("No SD card", "Sem\ncartão SD"),
            Self::NotRead => Both("SD card\nnot read", "Cartão SD\nnão lido"),
            Self::CardWorks => Both("The card\nworks", "O cartão\nfunciona"),
            Self::WornBattery => Both("Battery\nworn out", "Bateria\ngasta"),
            Self::NoFiles => Both("Files\nmissing", "Faltam\narquivos"),
        }
    }

    const fn picture(self) -> Ours {
        match self {
            Self::NewLevel | Self::CardWorks => Ours::Glad,
            Self::NoCard => Ours::NoCard,
            Self::NotRead => Ours::BadCard,
            Self::WornBattery => Ours::WornBattery,
            Self::NoFiles => Ours::NoFiles,
        }
    }

    /// What is wrong is said again at each key, and not for as long as nobody is there.
    const fn is_complaint(self) -> bool {
        match self {
            Self::NewLevel | Self::CardWorks => false,
            Self::NoCard | Self::NotRead | Self::WornBattery | Self::NoFiles => true,
        }
    }
}

/// What the home screen keeps of it.
pub struct Stage {
    act: Act,
    play: Play,
    saying: Option<Saying>,
    has_card: bool,
    /// The last card did not work, or there was none, so the next one that works is news.
    was_out: bool,
    /// Nobody plays, until a key or something else asks for it again.
    is_over: bool,
    /// When the last key went down here, or the card changed.
    stirred: u32,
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
        let play = Play { theme: Text::default(), pace, conditions, pressed: 0, others: 0, goes_on: None };
        Self {
            act: Act::new(),
            play,
            saying: None,
            has_card: false,
            was_out: false,
            is_over: false,
            stirred: 0,
            knows_battery: false,
        }
    }

    /// Goes by the settings, the dolphin and the card of now.
    pub fn follow(&mut self, around: &mut Around<'_, '_, NoOptions>) {
        let dolphin = around.home().dolphin;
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
        let health = around.condition().and_then(|condition| condition.battery_health);
        let conditions = &mut self.play.conditions;
        conditions.is_battery_tired = health.is_some_and(|health| health <= WORN);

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
        self.is_over = false;
        self.stirred = around.now;
        match card {
            SdCard::Missing | SdCard::Bad(_) => {
                self.was_out = true;
                // The next card may have other files under the same names.
                self.act = Act::new();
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

    pub fn end_news(&mut self) {
        self.saying = None;
    }

    /// Any key plays the active part, also one that opens something.
    pub fn press(&mut self, now: u32) {
        self.is_over = false;
        self.stirred = now;
        if self.saying == Some(Saying::WornBattery) {
            (self.saying, self.knows_battery) = (None, true);
        }
        self.play.pressed = self.play.pressed.wrapping_add(1);
    }

    pub fn wants_another(&mut self) {
        self.is_over = false;
        self.play.others = self.play.others.wrapping_add(1);
    }

    pub fn hear(&mut self, piece: Piece) {
        self.act.hear(piece);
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

    /// What the dolphin of the firmware does now, and what it says.
    fn does(&self, moment: Moment) -> (Ours, Option<Both>) {
        let calm = moment.age.min(moment.now.wrapping_sub(self.stirred));
        match self.saying.or(self.act.lacks_files().then_some(Saying::NoFiles)) {
            Some(saying) if calm < COMPLAINS_FOR || !saying.is_complaint() => (saying.picture(), Some(saying.words())),
            _ if calm < GLAD_FOR => (Ours::Glad, None),
            _ if calm < STAYS_AWAKE => (Ours::Rests, None),
            _ => (Ours::Sleeps, None),
        }
    }

    /// The picture, and nothing to do. What the arrows open is for the person to know, who chose it.
    pub fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let marks = sight.marks();
        let status = sight.status(&marks);
        let draw = |canvas: &mut Canvas<'_>| {
            canvas.hold_arrows();
            if self.saying.is_none() && self.act.has_picture() {
                self.act.draw(canvas);
            } else {
                let (ours, words) = self.does(canvas.moment());
                ours.draw(canvas, canvas.moment().now, words.map(|words| sight.say(words)));
            }
            if let Some(status) = &status {
                status.draw_over(canvas);
            }
        };
        to.view("dolphin", &View { status, ..View::new(sight.say(DOLPHIN), Content::Drawing(&draw)) });
    }

    /// Each thing that it says, and an animation that does, for the pictures.
    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        give("", Self::new());
        for (words, saying) in [
            ("a-new-level", Saying::NewLevel),
            ("no-card", Saying::NoCard),
            ("card-not-read", Saying::NotRead),
            ("a-card-that-works", Saying::CardWorks),
            ("a-worn-battery", Saying::WornBattery),
            ("missing-files", Saying::NoFiles),
        ] {
            give(words, Self { saying: Some(saying), ..Self::new() });
        }
        let mut stage = Self::new();
        Self::made_up(&mut |piece| stage.hear(piece));
        give("an-animation", stage);
    }

    /// Our dolphin as if it were the picture of an animation, with something to say.
    fn made_up(give: &mut dyn FnMut(Piece)) {
        const WIDTH: i32 = 128;
        let Ok(size) = Size::new(128, 64) else { return };
        give(Piece::Size(size));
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

impl Backdrop for Stage {
    fn draw(&self, canvas: &mut Canvas<'_>) {
        self.act.draw(canvas);
    }
}

/// The dolphin leaps, and the level is the one that it has by now.
pub fn show_level(to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let level = say_level(sight.language(), sight.home().dolphin.level());
    let draw = |canvas: &mut Canvas<'_>| {
        let age = canvas.moment().age.min(CELEBRATES);
        let (across, down) = (canvas.width(), canvas.height());
        let words = Area::new(0, down - LINE - 2, across, LINE);
        Ours::Leaps.draw(&mut canvas.part(Area::new(0, 0, across, words.y)), age, None);
        canvas.write_lines(level.as_str(), words, Align::Center, Weight::Bold);
    };
    let view = View::new(level.as_str(), Content::Drawing(&draw));
    to.view("level", &View { action: None::<Action<'_>>, ..view });
}
