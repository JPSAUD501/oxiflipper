// SPDX-License-Identifier: GPL-3.0-only

//! What a person can see, hear and feel of the device: its keys, its light, its motor, its speaker and its battery.

use oxiflipper_design::{
    Action, Axis, Content, Detail, Icon, Key, Line, List, Message, Name, Pad, Picture, Progress, Row, Side, Signal,
    Text, Touch, View, step,
};
use oxiflipper_ports::bench::{Charging, Power, Rgb};
use oxiflipper_protocol::oxi::{
    JobFound, KeysFollowResult, KeysFollowResultKey, KeysFollowResultPressed, SoundPlayResult,
};
use oxiflipper_ui::{
    Answer, Around, Both, Change, Errand, Kinds, Nature, Pick, Returned, Route, Settings, Shown, Sight, Stays, Title,
    words::common,
};

use crate::{
    Give, Options, Place, Screen, What,
    page::{MOVED, Page, STAY, Then, at_work, fill, icon, turned},
    start::LinkList,
    tune::Mistake,
    work::{Found, Lamp, Melody, Strokes},
};

pub(crate) const DEVICE: Both = Both("Device", "Aparelho");
pub(crate) const KEYS: Both = Both("Keys", "Teclas");
pub(crate) const LIGHT: Both = Both("Light", "Luz");
pub(crate) const VIBRATION: Both = Both("Vibration", "Vibração");
pub(crate) const SOUND: Both = Both("Sound", "Som");
pub(crate) const BATTERY: Both = Both("Battery", "Bateria");

pub(crate) const LINKS: LinkList = LinkList {
    name: "device",
    title: DEVICE,
    rows: &[
        (KEYS, Place::Keys),
        (crate::display::DISPLAY, Place::Display),
        (crate::display::SPEED_OF_IT, Place::Speed),
        (LIGHT, Place::Light),
        (VIBRATION, Place::Vibration),
        (SOUND, Place::Sound),
        (BATTERY, Place::Battery),
    ],
};

/// Whether the settings keep it silent and still.
pub(crate) fn is_silent(settings: &Settings) -> bool {
    settings.sound == Some(false)
}

/// Counts each key.
#[derive(Stays)]
pub(crate) struct Keys {
    counts: [u32; 5],
    pressed: [KeysFollowResultPressed; Self::KEPT],
    kept: usize,
    /// The one that is down, or was the last.
    last: Option<Key>,
    /// A program waits for them.
    is_followed: bool,
    strokes: Strokes,
}

impl Keys {
    const KEPT: usize = 32;

    pub fn new() -> Self {
        let pressed = [KeysFollowResultPressed::default(); Self::KEPT];
        Self { counts: [0; 5], pressed, kept: 0, last: None, is_followed: false, strokes: Strokes::default() }
    }

    pub fn followed() -> Self {
        Self { is_followed: true, ..Self::new() }
    }

    fn keep(&mut self, key: Key, is_held: bool, now: u32) {
        let key = match key {
            Key::Up => KeysFollowResultKey::Up,
            Key::Down => KeysFollowResultKey::Down,
            Key::Left => KeysFollowResultKey::Left,
            Key::Right => KeysFollowResultKey::Right,
            Key::Ok => KeysFollowResultKey::Ok,
            Key::Back => KeysFollowResultKey::Back,
        };
        if self.kept == Self::KEPT {
            self.pressed.rotate_left(1);
            self.kept -= 1;
        }
        self.pressed[self.kept] = KeysFollowResultPressed { key, is_held, at_ms: now };
        self.kept += 1;
    }

    fn has_any(&self) -> bool {
        self.counts != [0; 5]
    }
}

impl Page for Keys {
    fn nature(&self) -> Nature {
        if self.is_followed { at_work(Signal::Waiting) } else { Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        const WORDS: [Both; 5] = [
            Both("Up {}", "Cima {}"),
            Both("Down {}", "Baixo {}"),
            Both("Left {}", "Esq. {}"),
            Both("Right {}", "Dir. {}"),
            Both("OK {}", "OK {}"),
        ];
        let mut texts = [const { None::<Text<24>> }; 5];
        for ((text, words), count) in texts.iter_mut().zip(WORDS).zip(self.counts) {
            *text = Some(fill(sight.say(words), &[&count]));
        }
        let words = |at: usize| texts[at].as_ref().map_or("", Text::as_str);
        let axis = |one, other| Axis::Pair(Some(Side::shows(words(one))), Some(Side::shows(words(other))));
        let center = Action::at_once(words(4));
        let pad = Pad { vertical: axis(0, 1), horizontal: axis(2, 3), center, pressed: self.last };
        let back = match (self.is_followed, self.has_any()) {
            (true, _) => Some(sight.say(common::STOP)),
            (false, true) => Some(sight.say(Both("Clear", "Zerar"))),
            (false, false) => None,
        };
        // The keys and what Back does need all of the height. Whoever pressed one knows what the screen is for.
        let title = if back.is_some() { "" } else { sight.say(Both("Press the keys", "Aperte as teclas")) };
        to.view("keys", &View { back, ..View::new(title, Content::Pad(pad)) });
    }

    fn touch(&mut self, touch: Touch, _: bool, around: &mut Around<'_, '_, Options>) -> Then {
        self.strokes.push(touch);
        let (key, is_held) = match touch {
            Touch::Press(Key::Back) => {
                (self.counts, self.last) = ([0; 5], None);
                return MOVED;
            }
            Touch::Release(_) => {
                self.last = None;
                return STAY;
            }
            Touch::Press(key) => (key, false),
            Touch::Repeat(key) => (key, true),
            // It goes down, and is not held yet.
            Touch::Hold(key) => (key, false),
            Touch::Letter(_) | Touch::Edit(_) => return STAY,
        };
        self.last = Some(key);
        self.keep(key, is_held, around.now);
        if !is_held && let Some(count) = self.counts.get_mut(key as usize) {
            *count = count.saturating_add(1);
        }
        MOVED
    }

    fn takes_back(&self) -> bool {
        self.has_any() && !self.is_followed
    }

    fn stop(&mut self) -> Change {
        // Those from before are in the log, and what comes after is for whoever writes it from now on.
        (self.is_followed, self.strokes) = (false, Strokes::default());
        Change::Keys
    }

    fn what(&self) -> Option<What> {
        Some(What::Keys(self.strokes))
    }

    fn told(&self) -> JobFound<'_> {
        let [up, down, left, right, ok] = self.counts;
        JobFound::KeysFollow(KeysFollowResult { up, down, left, right, ok, pressed: &self.pressed[..self.kept] })
    }
}

const fn steady(red: u8, green: u8, blue: u8) -> Lamp {
    Lamp::Steady(Rgb([red, green, blue]))
}

const fn blinks(red: u8, green: u8, blue: u8) -> Lamp {
    Lamp::Blinks(Rgb([red, green, blue]))
}

const LAMPS: [(Both, Lamp); 10] = [
    (Both("Red", "Vermelho"), steady(255, 0, 0)),
    (Both("Green", "Verde"), steady(0, 255, 0)),
    (Both("Blue", "Azul"), steady(0, 0, 255)),
    (Both("Yellow", "Amarelo"), steady(255, 255, 0)),
    (Both("Cyan", "Ciano"), steady(0, 255, 255)),
    (Both("Magenta", "Magenta"), steady(255, 0, 255)),
    (Both("White", "Branco"), steady(255, 255, 255)),
    (Both("Blink red", "Pisca verm."), blinks(255, 0, 0)),
    (Both("Blink green", "Pisca verde"), blinks(0, 255, 0)),
    (Both("Blink blue", "Pisca azul"), blinks(0, 0, 255)),
];

pub(crate) const TURNS: [Lamp; LAMPS.len() + 1] = {
    let mut turns = [Lamp::Off; LAMPS.len() + 1];
    let mut at = 0;
    while at < LAMPS.len() {
        turns[at] = LAMPS[at].1;
        at += 1;
    }
    turns
};

/// Its light is the test itself, so nothing of the shell may be in it: the screen says nothing, and takes Back itself.
#[derive(Stays)]
pub(crate) struct Light {
    selected: usize,
    on: Option<usize>,
    /// What a program asked for, which is on no row.
    asked: Option<Lamp>,
}

impl Light {
    /// All in turn, each lamp, and off.
    const ROWS: usize = LAMPS.len() + 2;

    pub fn new(row: usize) -> Self {
        Self { selected: row.min(Self::ROWS - 1), on: None, asked: None }
    }

    pub fn asked(lamp: Lamp) -> Self {
        Self { asked: Some(lamp), ..Self::new(0) }
    }

    fn lamp(row: usize) -> Lamp {
        match row.checked_sub(1) {
            None => Lamp::Turns,
            Some(at) => LAMPS.get(at).map_or(Lamp::Off, |(_, lamp)| *lamp),
        }
    }
}

impl Page for Light {
    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let show_it = Action::press(sight.say(Both("Show", "Mostrar")));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let words = match at.checked_sub(1) {
                None => Both("All in turn", "Todas"),
                Some(at) => LAMPS.get(at).map_or(Both("Off", "Desligada"), |(words, _)| *words),
            };
            show(Row::new(sight.say(words), show_it).detail(Detail::Chosen(self.on == Some(at))));
        };
        let back = self.what().map(|_| sight.say(common::STOP));
        let list = List { count: Self::ROWS, selected: self.selected, row: &row, empty: None };
        to.view("light", &View { back, ..View::new(sight.say(LIGHT), Content::List(list)) });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Around<'_, '_, Options>) -> Then {
        if touch == Touch::Press(Key::Back) {
            return Then::Here(self.stop());
        }
        if is_ok {
            self.asked = None;
            self.on = Some(self.selected).filter(|row| *row < Self::ROWS - 1);
        }
        self.selected = step(self.selected, Self::ROWS, touch);
        MOVED
    }

    fn takes_back(&self) -> bool {
        self.what().is_some()
    }

    fn stop(&mut self) -> Change {
        (self.on, self.asked) = (None, None);
        Change::Keys
    }

    fn what(&self) -> Option<What> {
        self.asked.or(self.on.map(Self::lamp)).map(What::Lamp)
    }

    fn told(&self) -> JobFound<'_> {
        JobFound::LightSet
    }

    fn row(&self) -> Option<usize> {
        Some(self.selected)
    }
}

#[derive(Stays)]
pub(crate) struct Vibration {
    pub is_on: bool,
}

impl Vibration {
    pub fn new() -> Self {
        Self { is_on: false }
    }
}

impl Page for Vibration {
    fn nature(&self) -> Nature {
        if self.is_on { at_work(Signal::Working) } else { Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        // The person reads that, and this one test goes past the setting.
        let (body, action) = if is_silent(sight.settings) {
            (Both("Vibration is off in Settings", "A vibração está desligada nos Ajustes"), Both("Test", "Testar"))
        } else {
            (Both("It vibrates while you hold it", "Vibra enquanto você segura"), Both("Vibrate", "Vibrar"))
        };
        let said = icon(Icon::Devices, sight.say(Both("Hold OK", "Segure OK")), sight.say(body));
        let action = Some(Action::at_once(sight.say(action)));
        to.view("vibration", &View { action, ..View::new(sight.say(VIBRATION), Content::Invite(said)) });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Around<'_, '_, Options>) -> Then {
        match touch {
            Touch::Hold(Key::Ok) if is_ok => self.is_on = true,
            Touch::Release(Key::Ok) => self.is_on = false,
            _ => return STAY,
        }
        STAY
    }

    fn stop(&mut self) -> Change {
        self.is_on = false;
        Change::Moved
    }

    fn what(&self) -> Option<What> {
        self.is_on.then_some(What::Shake)
    }

    fn told(&self) -> JobFound<'_> {
        JobFound::VibrationSet
    }
}

/// From 100 Hz to 10,000 Hz, ten for each time ten.
const TONES: [u16; 21] = [
    100, 126, 158, 200, 251, 316, 398, 501, 631, 794, 1000, 1259, 1585, 1995, 2512, 3162, 3981, 5012, 6310, 7943,
    10_000,
];

#[derive(Stays)]
pub(crate) struct Sound {
    selected: usize,
    tone: usize,
    /// In percent.
    volume: u8,
    playing: Option<Melody>,
    /// It is over the list, about the tune with this name.
    mistake: Option<(Text<64>, Mistake)>,
    /// Of what plays, in milliseconds.
    done: u32,
}

impl Sound {
    /// Loud enough to hear, and no more: the person wanted it silent.
    const LOW: u8 = 20;
    /// Of what a program brings, in milliseconds.
    pub const LONGEST: u32 = 300_000;

    pub fn new(row: usize) -> Self {
        Self { selected: row.min(2), tone: 10, volume: 0, playing: None, mistake: None, done: 0 }
    }

    pub fn play(tune: Melody, volume: u8) -> Self {
        Self { playing: Some(tune), volume, ..Self::new(0) }
    }

    pub fn is_silent(settings: &Settings) -> bool {
        is_silent(settings) || settings.speaker.volume.get() == 0
    }

    pub fn how_loud(settings: &Settings) -> u8 {
        if Self::is_silent(settings) { Self::LOW } else { settings.speaker.volume.get() as u8 }
    }

    fn start(&mut self, tune: Melody, settings: &Settings) {
        (self.playing, self.volume, self.done) = (Some(tune), Self::how_loud(settings), 0);
    }

    /// The row of what plays, if it is on one. OK there stops it.
    fn row_that_plays(&self) -> Option<usize> {
        match self.playing.as_ref()? {
            Melody::Test => Some(0),
            Melody::Tone(tone, _) => (*tone == TONES[self.tone]).then_some(1),
            Melody::File(_) => Some(2),
            Melody::Text(_) => None,
        }
    }
}

impl Page for Sound {
    fn nature(&self) -> Nature {
        match (&self.mistake, &self.playing) {
            (Some(_), _) => Nature { says: oxiflipper_ui::Says::Signal(Signal::Failed), ..Nature::STILL },
            (None, Some(_)) => at_work(Signal::Working),
            (None, None) => Nature::STILL,
        }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        if let Some((name, mistake)) = &self.mistake {
            let body = sight.say(Both("At letter {}: {}", "Na letra {}: {}"));
            let body: Text<64> = fill(body, &[&mistake.at, &mistake.letters.as_str()]);
            let heading = sight.say(Both("This tune has a mistake", "A música tem um erro"));
            let content = Content::Message(icon(Icon::Sound, heading, body.as_str()));
            let action = Some(Action::press(sight.say(crate::GOT_IT)));
            return to.view("sound.tune", &View { action, ..View::new(Name(name.as_str()), content) });
        }
        let is_silent = Self::is_silent(sight.settings);
        let words = if is_silent { Both("Play now", "Tocar já") } else { Both("Play", "Tocar") };
        let tone = Text::<12>::from_format(format_args!("{} Hz", TONES[self.tone]));
        let plays = self.row_that_plays();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let is_playing = plays == Some(at);
            let act = Action::press(sight.say(match at {
                _ if is_playing => common::STOP,
                2 => common::OPEN,
                _ => words,
            }));
            show(match at {
                0 => Row::new(sight.say(Both("Test tune", "Música")), act).detail(Detail::Chosen(is_playing)),
                1 => Row::new(sight.say(Both("Tone", "Tom")), act).detail(Detail::Choice(tone.as_str().into())),
                2 => {
                    let detail = if is_playing { Detail::Chosen(true) } else { Detail::More };
                    Row::new(sight.say(Both("From a file", "De arquivo")), act).detail(detail)
                }
                _ => Row::fact(sight.say(Both("The Flipper is silent", "O Flipper está mudo")), ""),
            });
        };
        let back = self.playing.as_ref().map(|_| sight.say(common::STOP));
        let list = List { count: 3 + usize::from(is_silent), selected: self.selected, row: &row, empty: None };
        to.view("sound", &View { back, ..View::new(sight.say(SOUND), Content::List(list)) });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Then {
        if self.mistake.is_some() {
            if is_ok || touch == Touch::Press(Key::Back) {
                self.mistake = None;
                return Then::Here(Change::Returned);
            }
            return STAY;
        }
        if is_ok && self.row_that_plays() == Some(self.selected) {
            return Then::Here(self.stop());
        }
        match (self.selected, turned(touch, is_ok)) {
            (0, _) if is_ok => self.start(Melody::Test, around.settings()),
            (1, _) if is_ok => self.start(Melody::Tone(TONES[self.tone], 1000), around.settings()),
            (1, Some(by)) => {
                self.tone = self.tone.saturating_add_signed(by).min(TONES.len() - 1);
                self.playing = None;
            }
            (2, _) if is_ok => {
                // It plays as soon as the person is back with it.
                (self.playing, self.volume) = (None, Self::how_loud(around.settings()));
                let title = Title::Ours(Both("Which tune", "Qual música").into());
                let files = Kinds::new(&[".txt", ".rtttl"]).unwrap_or_default();
                let pick = Pick::new(title, files, Line::of("/ext"));
                return Then::Go(Route::Errand(Errand::Pick(pick)));
            }
            _ => {
                let count = 3 + usize::from(Self::is_silent(around.settings()));
                self.selected = step(self.selected, count, touch);
            }
        }
        MOVED
    }

    fn takes_back(&self) -> bool {
        self.mistake.is_some()
    }

    fn stop(&mut self) -> Change {
        self.playing = None;
        Change::Keys
    }

    fn what(&self) -> Option<What> {
        self.playing.clone().map(|tune| What::Play { tune, volume: self.volume })
    }

    fn found(&mut self, found: Found, _: &mut Around<'_, '_, Options>) -> Change {
        let Found::Mistake(mistake) = found else { return Change::Stay };
        let name = match &self.playing {
            Some(Melody::File(path)) => Text::of(path.as_str().rsplit('/').next().unwrap_or_default()),
            _ => Text::of("RTTTL"),
        };
        self.mistake = Some((name, mistake));
        Change::Opened
    }

    fn progress(&mut self, done: u32, _: u32) -> Change {
        self.done = done;
        Change::Stay
    }

    fn over(&mut self, ending: oxiflipper_ui::Ending) -> Change {
        self.playing = None;
        // The person hears that it is over, and only what failed has more to say, unless the mistake is on the screen.
        let is_told = self.mistake.is_some() || !matches!(ending, oxiflipper_ui::Ending::Failed(_));
        if is_told { Change::Keys } else { Change::Stay }
    }

    fn returned(&mut self, with: Returned<'_>) -> Change {
        if let Returned::Answer(Answer::Path(path)) = with {
            self.playing = Some(Melody::File(path.clone()));
        }
        Change::Returned
    }

    fn told(&self) -> JobFound<'_> {
        let (wrong_at, wrong) =
            self.mistake.as_ref().map_or((0, ""), |(_, mistake)| (mistake.at, mistake.letters.as_str()));
        JobFound::SoundPlay(SoundPlayResult { lasts_ms: self.done, wrong_at, wrong })
    }

    fn row(&self) -> Option<usize> {
        Some(self.selected)
    }
}

/// How full the battery is, and what goes on with it. The volts are one key further.
#[derive(Stays)]
pub(crate) struct Battery {
    power: Option<Power>,
}

impl Battery {
    /// In milliamps. More than this is a lot for a device that does nothing.
    const LITTLE: u32 = 100;
    /// In percent.
    const EMPTY: u8 = 10;

    pub fn new() -> Self {
        Self { power: None }
    }
}

impl Page for Battery {
    fn nature(&self) -> Nature {
        // The display stays lit, so a battery can be watched to its end.
        // It says how much is left itself.
        Nature { is_awaited: true, keeps_notices: true, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let Some(power) = &self.power else {
            let reading = sight.say(Both("Reading the battery", "Lendo a bateria"));
            return to.view("battery", &View::new(sight.say(BATTERY), Content::Loading(reading)));
        };
        const MILLIAMPS: Both = Both("{}\u{a0}mA", "{}\u{a0}mA");
        // Lying down there is one line under the number and the bar, so the title says how it is.
        let (title, body) = match power {
            Power { state: Charging::Charges, .. } => (Both("Charging", "Carregando"), MILLIAMPS),
            Power { state: Charging::Full, is_limited: true, .. } => (
                Both("Full at its limit", "Cheia até o limite"),
                Both("So that it lasts longer", "Para ela durar mais"),
            ),
            Power { state: Charging::Full, .. } => {
                (Both("Full", "Cheia"), Both("You can unplug it", "Pode tirar o cabo"))
            }
            Power { percent: 0..Self::EMPTY, .. } => {
                (Both("Almost empty", "Quase vazia"), Both("Plug in the cable", "Ligue o cabo"))
            }
            Power { milliamps: 0..=Self::LITTLE, .. } => (BATTERY, Both("Using {}\u{a0}mA", "Gastando {}\u{a0}mA")),
            _ => (Both("Using a lot", "Gastando muito"), MILLIAMPS),
        };
        let body: Text<64> = fill(sight.say(body), &[&power.milliamps]);
        let percent = Text::<4>::from_format(format_args!("{}%", power.percent));
        // Something only goes through the bar while something goes into the battery.
        let is_charging = power.state == Charging::Charges;
        let bar = if is_charging { Progress::Known(power.percent) } else { Progress::Paused(power.percent) };
        let content = Content::Message(Message {
            picture: Picture::Number(percent.as_str()),
            heading: "",
            body: body.as_str(),
            progress: Some(bar),
        });
        let more = Some(sight.say(Both("All values", "Valores")));
        to.view("battery", &View { more, ..View::new(sight.say(title), content) });
    }

    fn touch(&mut self, touch: Touch, _: bool, _: &mut Around<'_, '_, Options>) -> Then {
        if touch == Touch::Press(Key::Down) && self.power.is_some() {
            return Then::Go(Route::to("settings.battery.details"));
        }
        STAY
    }

    fn what(&self) -> Option<What> {
        Some(What::Power)
    }

    fn found(&mut self, found: Found, _: &mut Around<'_, '_, Options>) -> Change {
        let Found::Power(power) = found else { return Change::Stay };
        let is_first = self.power.replace(power).is_none();
        if is_first { Change::Keys } else { Change::Stay }
    }
}

pub(crate) fn scenes(give: &mut Give<'_>) {
    give("", Place::Keys, Screen::Keys(Keys::new()));
    let counts = [3, 12, 1, 0, 108];
    give("pressed", Place::Keys, Screen::Keys(Keys { counts, last: Some(Key::Down), ..Keys::new() }));
    give("", Place::Light, Screen::Light(Light::new(0)));
    give("on", Place::Light, Screen::Light(Light { on: Some(1), ..Light::new(1) }));
    give("", Place::Vibration, Screen::Vibration(Vibration::new()));
    give("", Place::Sound, Screen::Sound(Sound::new(0)));
    give("playing", Place::Sound, Screen::Sound(Sound::play(Melody::Test, 100)));
    let mistake = Mistake { at: 27, letters: Text::of("8x5") };
    let mistake = Some((Text::of("Mario.rtttl"), mistake));
    give("", Place::Sound, Screen::Sound(Sound { mistake, ..Sound::new(2) }));

    let power = |percent, state, milliamps, is_limited| {
        let (battery_millivolts, input_millivolts) = (3_912, 4_870);
        let limit_millivolts = if is_limited { 4_096 } else { 4_208 };
        let power =
            Power { percent, state, milliamps, battery_millivolts, input_millivolts, limit_millivolts, is_limited };
        Screen::Battery(Battery { power: Some(power) })
    };
    give("reading", Place::Battery, Screen::Battery(Battery::new()));
    give("", Place::Battery, power(84, Charging::Drains, 64, false));
    give("uses-a-lot", Place::Battery, power(84, Charging::Drains, 312, false));
    give("almost-empty", Place::Battery, power(7, Charging::Drains, 64, false));
    give("charging", Place::Battery, power(52, Charging::Charges, 890, false));
    give("charged", Place::Battery, power(100, Charging::Full, 0, false));
    give("charged-to-its-limit", Place::Battery, power(80, Charging::Full, 0, true));
}
