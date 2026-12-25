// SPDX-License-Identifier: GPL-3.0-only

//! The design system at work, with things that do not exist. Nothing here reads, sends or saves: it is where a piece is
//! seen in use, in both ways to hold the device, before a real screen needs it.

#![forbid(unsafe_code)]

use std::mem::discriminant;

use oxiflipper_design::{
    Alphabet, Canvas, Dial, Frame, HOLD, Icon, Key, Keyboard, Line, Scroll, Signal, Touch, Turn, Typing, free_name,
    is_same_name, leap, step, within,
};
use oxiflipper_ui::{App, Change, Code, Condition, End, Language, Nature, Says, Settings, Shell};

mod draw;
mod poses;

use draw::Drawing;
pub use poses::{EXTREMES, MOTIONS, Pose, SCREENS};

const fn say(language: Language, english: &'static str, portuguese: &'static str) -> &'static str {
    match language {
        Language::English => english,
        Language::Portuguese => portuguese,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Gate,
    Card,
    Tv,
    Air,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Thing {
    /// To tell apart the ones that were saved here. The made-up ones have their names for that.
    id: usize,
    names: (&'static str, &'static str),
    /// The number after its name, for one of many files.
    number: Option<usize>,
    icon: Icon,
    kind: Kind,
    /// Which of [`HEARD`] it was.
    heard: Option<usize>,
}

const fn thing(english: &'static str, portuguese: &'static str, icon: Icon, kind: Kind) -> Thing {
    Thing { id: 0, names: (english, portuguese), number: None, icon, kind, heard: None }
}

pub const GATE: Thing = thing("Gate", "Portão", Icon::Gate, Kind::Gate);
pub const BADGE: Thing = thing("Badge", "Crachá", Icon::Badge, Kind::Card);
pub const TV: Thing = thing("Living room TV", "TV da sala", Icon::Tv, Kind::Tv);
pub const AIR: Thing = thing("Bedroom AC", "Ar do quarto", Icon::Air, Kind::Air);
const GARAGE: Thing = thing("Mother's garage remote", "Controle da garagem da mãe", Icon::Car, Kind::Gate);
const GYM: Thing = thing("Gym", "Academia", Icon::Card, Kind::Card);
const INTERCOM: Thing = thing("Intercom key", "Chave do interfone", Icon::Contact, Kind::Card);
const WATER: Thing = thing("Pool cover", "Água da piscina", Icon::Radio, Kind::Gate);
const PROJECTOR: Thing = thing("Projector", "Projetor", Icon::Tv, Kind::Tv);

const FAVORITES: [Thing; 7] = [GATE, BADGE, TV, AIR, GARAGE, WATER, GYM];
const REMOTES: [Thing; 6] = [GATE, GARAGE, WATER, TV, PROJECTOR, AIR];
const CARDS: [Thing; 3] = [BADGE, GYM, INTERCOM];
const FILES: usize = 300;
const FILE: Thing = thing("Remote", "Controle", Icon::Radio, Kind::Gate);
const PASSCODE: [Key; 6] = [Key::Up, Key::Up, Key::Down, Key::Down, Key::Left, Key::Right];
const READING: [(&str, &str, Icon); 3] =
    [("Card or tag", "Cartão", Icon::Card), ("TV remote", "TV", Icon::Tv), ("Gate", "Portão", Icon::Gate)];
const MORE: [(&str, &str, Icon); 6] = [
    ("Mods", "Mods", Icon::Mod),
    ("Games", "Jogos", Icon::Game),
    ("Files", "Arquivos", Icon::Folder),
    ("Signals", "Sinais", Icon::Radio),
    ("Scripts", "Scripts", Icon::Keyboard),
    ("Settings", "Ajustes", Icon::Settings),
];
/// Where they are in it.
const SCRIPTS: usize = 4;
/// Names for a card, and for a signal.
const NAMES: [[(&str, &str, Icon); 3]; 2] = [
    [("Office", "Escritório", Icon::Badge), ("School", "Escola", Icon::Card), ("Building", "Prédio", Icon::Door)],
    [("Garage", "Garagem", Icon::Car), ("Front gate", "Portão da rua", Icon::Gate), ("Lamp", "Lâmpada", Icon::Light)],
];
/// What was heard, how strong, and the code in it.
const HEARD: [(&str, u8, &str); 4] =
    [("Princeton", 4, "5A3F01"), ("Princeton", 3, "5A3F02"), ("CAME 12 bits", 2, "5A3"), ("Princeton", 1, "7C3F01")];
/// From here on the new version is being written.
const COPIED: u8 = 60;
/// The battery that an update needs, in percent.
const ENOUGH: u8 = 30;
/// The longest name that is typed here.
const LETTERS: usize = 30;
const BUTTONS: [(&str, &str); 7] = [
    ("Power", "Liga/desl."),
    ("Mute", "Mudo"),
    ("Input", "Fonte"),
    ("Menu", "Menu"),
    ("Info", "Info"),
    ("Subtitles", "Legenda"),
    ("Timer", "Timer"),
];
const MODES: [(&str, &str); 4] = [("Cool", "Frio"), ("Heat", "Quente"), ("Dry", "Seco"), ("Fan only", "Só vento")];
/// After how long without a key it locks, in milliseconds.
const LOCKS: [Option<u32>; 3] = [Some(60_000), Some(300_000), None];
/// How many digits the number of a card has.
const UIDS: [usize; 2] = [8, 14];
const TABS: [Icon; 5] = [Icon::Read, Icon::Star, Icon::Remote, Icon::Card, Icon::All];

/// What a screen of facts is about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum About {
    /// A card that was read, and not saved.
    Read,
    /// One of [`HEARD`], and not saved.
    Signal(usize),
    Thing(Thing),
}

/// Why nothing is installed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoUpdate {
    Newest,
    Battery,
    /// The file did not come whole. The firmware is only written from one that did.
    Copy,
    /// The person stopped the copy.
    Stopped,
}

#[derive(Clone, Debug)]
pub enum Screen {
    Home {
        tab: usize,
    },
    Thing(Thing),
    Sending(About),
    Sent(About),
    /// The layer changes after the key that was pressed has shown for a moment.
    Tv {
        thing: Thing,
        layer: Layer,
        next: Option<Layer>,
        pressed: Option<Key>,
        /// OK is down, and what it sends goes on.
        is_sending: bool,
    },
    Buttons {
        thing: Thing,
        selected: usize,
        sent: Sent,
    },
    Air {
        thing: Thing,
        pressed: Option<Key>,
    },
    /// What its keys have no place for.
    AirMore {
        thing: Thing,
        selected: usize,
        is_sent: bool,
    },
    /// It answers a reader as this, until the person stops it.
    Card(About),
    Hold,
    Reading {
        parts: u8,
    },
    /// What was read or heard, and what to do with it.
    Found {
        about: About,
        selected: usize,
    },
    Names {
        about: About,
        selected: usize,
    },
    /// A name to type, or to change.
    Typing {
        about: About,
        text: Line,
    },
    /// The name to change is longer than what is typed here.
    LongName(About),
    Password,
    Hex,
    Saved {
        about: About,
        is_new: bool,
    },
    Deleted {
        name: Line,
    },
    Facts {
        about: About,
        scroll: Scroll,
    },
    /// All that can be done with it, besides using it.
    Edit {
        about: About,
        selected: usize,
    },
    /// It was in this place among the favorites before.
    Move {
        thing: Thing,
        from: usize,
    },
    Delete {
        about: About,
        selected: usize,
    },
    Moved,
    NoCard,
    LowBattery,
    Empty,
    Settings {
        selected: usize,
    },
    Files {
        selected: usize,
    },
    /// The person stopped the reading, and it can go on from there.
    Stopped {
        parts: u8,
    },
    /// Listening, before and after something comes, and once it was stopped.
    Live {
        selected: usize,
        count: usize,
        is_on: bool,
    },
    Frequency,
    /// It stops with the last strong signal on it.
    Spectrum {
        is_on: bool,
        /// Someone listened on that frequency, so it does not wait to be used any more.
        is_used: bool,
    },
    Script {
        scroll: Scroll,
    },
    Running {
        percent: u8,
    },
    /// The person stopped it, and it can go on from there.
    Paused {
        percent: u8,
    },
    Searching,
    /// Whether there is a newer version, and what is new in it.
    Checking,
    Update,
    NoUpdate(NoUpdate),
    News {
        scroll: Scroll,
    },
    /// It is copied, which can be stopped, and then it is written, which cannot.
    Updating {
        percent: u8,
    },
    Updated,
    Language {
        selected: usize,
    },
    Prompt,
    Login,
    /// The person said yes to one of them.
    Allowed {
        is_login: bool,
    },
    /// Whoever asked did not wait.
    Expired,
    Welcome,
    /// The one gesture that no other screen shows.
    Shortcuts,
    Finished,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layer {
    Volume,
    More,
    Arrows,
}

/// What became of a button of a remote.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sent {
    Nothing,
    /// For as long as OK is down.
    Sending,
    Done,
}

/// What was last sent to the air conditioner, which never answers. Anything but [`Air::Off`] turns it on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Air {
    Nothing,
    On,
    Off,
}

/// The made-up things, in the shell that the real ones run in.
pub struct Gallery {
    pub shell: Shell<Flows>,
    now: u32,
    /// What happened outside that the shell did not take yet.
    late: Option<fn(&mut Flows) -> Change>,
}

/// Where the person is, and what they changed.
pub struct Flows {
    stack: Vec<Screen>,
    /// Where the person was in each tab.
    selected: [usize; TABS.len()],
    keyboard: Keyboard,
    /// A name that was left before it was saved, and what it was to change.
    drafts: Vec<(About, Keyboard)>,
    dial: Dial,
    /// From 0 to 100.
    battery: u8,
    is_charging: bool,
    temperature: i32,
    fan: usize,
    mode: usize,
    air: Air,
    bluetooth: bool,
    favorites: Vec<Thing>,
    remotes: Vec<Thing>,
    cards: Vec<Thing>,
    files: Vec<Thing>,
    renamed: Vec<(About, Line)>,
    /// The things that signals of this time are now.
    saved: Vec<Thing>,
    /// The last one that was taken out, and from where, so that it goes back there.
    taken_out: Option<(Thing, usize)>,
    /// What was read last and is not saved, one of each kind. It waits in the first tab, so that neither Back nor the
    /// next reading throws it away.
    kept: Vec<Kept>,
    /// How far the script got that the person stopped, until they end it. "Scripts" opens it there.
    paused: Option<u8>,
    /// A new version was written, and the device begins again with it.
    restarts: bool,
    /// There is nothing newer than what it runs.
    is_newest: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kept {
    Card,
    /// Of a card that was not read to the end.
    Parts(u8),
    /// How many.
    Signals(usize),
    /// The strongest one there was.
    Frequency,
}

impl Gallery {
    pub fn new(turn: Turn, language: Language) -> Self {
        Self::start(turn, language, None)
    }

    /// Starts again, on this screen.
    pub fn show(self, screen: Screen) -> Self {
        Self::start(self.turn(), self.language(), Some(screen))
    }

    fn start(turn: Turn, language: Language, screen: Option<Screen>) -> Self {
        let settings = Settings {
            language,
            turn,
            sideways: Turn::Landscape,
            sound: Some(true),
            code: Code::new(&PASSCODE),
            lock_after: LOCKS[0],
        };
        Self::with(settings, screen)
    }

    fn with(settings: Settings, screen: Option<Screen>) -> Self {
        let mut flows = Flows {
            stack: vec![Screen::Home { tab: 1 }],
            selected: [0; _],
            keyboard: Keyboard::new(Alphabet::Name, LETTERS),
            drafts: Vec::new(),
            dial: Dial::new("433.920"),
            battery: 78,
            is_charging: false,
            temperature: 23,
            fan: 1,
            mode: 0,
            air: Air::Nothing,
            bluetooth: true,
            favorites: FAVORITES.to_vec(),
            remotes: REMOTES.to_vec(),
            cards: CARDS.to_vec(),
            files: (1..=FILES).map(|number| Thing { number: Some(number), ..FILE }).collect(),
            renamed: Vec::new(),
            saved: Vec::new(),
            taken_out: None,
            kept: Vec::new(),
            paused: None,
            restarts: false,
            is_newest: false,
        };
        if let Some(screen) = screen {
            flows.open(screen);
        }
        let mut shell = Shell::new(flows, settings);
        shell.can_turn_off = true;
        shell.condition = Some(Condition { time: line("14:32"), battery: 78, charging: false });
        Self { shell, now: 0, late: None }
    }

    /// Presses keys one after the other, named as the person sees them.
    pub fn press(mut self, keys: &[Key]) -> Self {
        for key in keys {
            let key = self.turn().pressed(*key);
            self.down(key);
            self.up(key);
        }
        self
    }

    /// The same, by a person who reads each picture before the next key.
    pub fn press_slowly(self, keys: &[Key]) -> Self {
        keys.iter().fold(self, |gallery, key| gallery.press(&[*key]).after(400))
    }

    /// The same, until it counts as held.
    pub fn hold(mut self, key: Key) -> Self {
        let key = self.turn().pressed(key);
        self.down(key);
        self = self.after(HOLD);
        self.up(key);
        self
    }

    pub fn after(mut self, milliseconds: u32) -> Self {
        for _ in 0..milliseconds / 10 {
            self.tick(self.now + 10);
        }
        self
    }

    pub fn locked(mut self) -> Self {
        self.shell.lock();
        self
    }

    /// Something happened outside, while the shell takes it.
    fn happened(mut self, event: impl FnOnce(&mut Flows) -> Change) -> Self {
        assert!(self.shell.happened(event), "nobody would hear of it");
        self
    }

    /// A computer asks to log in, whatever the person is doing.
    pub fn asked(mut self) -> Self {
        self.late = Some(|flows| {
            // It asks again for the same, and a no is for both.
            if flows.stack.iter().any(|screen| matches!(screen, Screen::Login)) {
                return Change::Stay;
            }
            // How the last one ended is no answer to this one, so it must not come back from under it.
            flows.stack.retain(|screen| !matches!(screen, Screen::Allowed { is_login: true } | Screen::Expired));
            flows.open(Screen::Login);
            Change::Opened
        });
        self.give_late();
        self
    }

    /// The computer does not wait for the answer any longer.
    pub fn expired(mut self) -> Self {
        let is_there = self.shell.app().stack.iter().any(|screen| matches!(screen, Screen::Login));
        // One that nobody saw yet only goes away.
        self.late = is_there.then_some(|flows| {
            let Some(asks) = flows.stack.last_mut().filter(|screen| matches!(screen, Screen::Login)) else {
                return Change::Stay;
            };
            *asks = Screen::Expired;
            Change::Opened
        });
        self.give_late();
        self
    }

    /// What the shell does not take now is given again until it does.
    fn give_late(&mut self) {
        self.late = self.late.filter(|event| !self.shell.happened(event));
    }

    /// The key as it is on the device.
    pub fn down(&mut self, key: Key) {
        // A device that is off starts with any of them here. The real one does with Back.
        if self.shell.is_off() {
            let settings = Settings { code: Code::new(&PASSCODE), ..self.shell.settings };
            *self = Self { now: self.now, ..Self::with(settings, None) };
            return self.start_up();
        }
        self.shell.down(key, self.now);
    }

    /// As when the device was off.
    pub fn start_up(&mut self) {
        // What a computer asked went away with the connection.
        self.late = None;
        self.shell.start_up(self.now);
    }

    pub fn up(&mut self, key: Key) {
        self.shell.up(key, self.now);
    }

    pub fn tick(&mut self, now: u32) {
        self.now = now;
        self.shell.tick(now);
        if self.shell.app().restarts {
            self.shell.went_on(|flows| {
                flows.restarts = false;
                Change::Stay
            });
            self.start_up();
        }
        self.give_late();
        self.shell.picture();
    }

    pub fn draw(&self) -> Frame {
        self.shell.draw()
    }

    fn turn(&self) -> Turn {
        self.shell.settings.turn
    }

    fn language(&self) -> Language {
        self.shell.settings.language
    }
}

/// Which of [`LOCKS`] is set.
fn lock(settings: &Settings) -> usize {
    LOCKS.iter().position(|after| *after == settings.lock_after).unwrap_or(0)
}

fn line(text: &str) -> Line {
    Line::from_format(format_args!("{text}"))
}

/// The bands this radio works in.
fn can_use(dial: &Dial) -> bool {
    let megahertz = dial.text().split('.').next().and_then(|whole| whole.parse::<u32>().ok()).unwrap_or(0);
    matches!(megahertz, 300..=347 | 387..=463 | 779..=927)
}

impl Thing {
    fn name(self, language: Language) -> Line {
        let name = say(language, self.names.0, self.names.1);
        self.number.map_or_else(|| line(name), |number| Line::from_format(format_args!("{name} {number:03}")))
    }
}

impl About {
    const fn icon(self) -> Icon {
        match self {
            Self::Read => Icon::Card,
            Self::Thing(thing) => thing.icon,
            Self::Signal(_) => Icon::Radio,
        }
    }

    fn names(self) -> &'static [(&'static str, &'static str, Icon)] {
        &NAMES[usize::from(self != Self::Read)]
    }

    fn name(self, language: Language) -> Line {
        match self {
            Self::Read => line("Mifare Classic 1K"),
            Self::Signal(index) => {
                // Many remotes are of the same type, and the end of the code tells them apart.
                let (protocol, _, code) = HEARD[index];
                let name = format!("{protocol} {}", &code[code.len().saturating_sub(4)..]);
                // It may be the end of another code as well. The one that was heard first keeps its name.
                let before = || (0..index).map(|index| Self::Signal(index).name(language));
                free_name(&name, |name| before().any(|other| is_same_name(other.as_str(), name))).unwrap_or_default()
            }
            Self::Thing(thing) => thing.name(language),
        }
    }
}

/// What can be done with a thing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Edit {
    Rename,
    Favorite,
    /// To another place among the favorites.
    Move,
    Delete,
}

impl Edit {
    const fn of(is_favorite: bool) -> &'static [Self] {
        if is_favorite {
            &[Self::Rename, Self::Favorite, Self::Move, Self::Delete]
        } else {
            &[Self::Rename, Self::Favorite, Self::Delete]
        }
    }
}

impl App for Flows {
    fn nature(&self) -> Nature {
        let Some(screen) = self.stack.last() else { return Nature::STILL };
        let says = match screen {
            Screen::Sending(_) | Screen::Tv { is_sending: true, .. } | Screen::Buttons { sent: Sent::Sending, .. } => {
                Says::SendingWhileHeld
            }
            Screen::Card(_) | Screen::Running { .. } => Says::Signal(Signal::Sending),
            Screen::Hold
            | Screen::Reading { .. }
            | Screen::Searching
            | Screen::Checking
            | Screen::Updating { percent: 0..COPIED }
            | Screen::Live { is_on: true, .. }
            | Screen::Spectrum { is_on: true, .. } => Says::Signal(Signal::Working),
            Screen::Sent(_)
            | Screen::Saved { .. }
            | Screen::Deleted { .. }
            | Screen::Allowed { .. }
            | Screen::Found { about: About::Read, .. }
            | Screen::Updated
            | Screen::Finished => Says::Signal(Signal::Done),
            Screen::Updating { .. } => Says::Critical,
            Screen::NoUpdate(NoUpdate::Newest) => Says::Signal(Signal::Done),
            Screen::NoUpdate(NoUpdate::Stopped) => Says::Nothing,
            Screen::Moved | Screen::NoCard | Screen::NoUpdate(_) => Says::Signal(Signal::Failed),
            Screen::LowBattery => Says::Signal(Signal::Attention),
            Screen::Prompt | Screen::Login => Says::Asking,
            _ => Says::Nothing,
        };
        let end = match screen {
            Screen::Hold => Some(End::Screen(1800)),
            Screen::Live { count, is_on: true, .. } if *count < HEARD.len() => Some(End::Screen(1800)),
            Screen::Reading { .. } => Some(End::Screen(120)),
            Screen::Running { .. } | Screen::Updating { .. } => Some(End::Screen(200)),
            Screen::Checking => Some(End::Screen(2400)),
            Screen::Sent(_) | Screen::Saved { .. } | Screen::Deleted { .. } => Some(End::Screen(1300)),
            // There is a sentence to read.
            Screen::Allowed { .. } | Screen::Expired => Some(End::Screen(2000)),
            Screen::Tv { pressed: Some(_), is_sending: false, .. } | Screen::Air { pressed: Some(_), .. } => {
                Some(End::Mark(200))
            }
            Screen::Buttons { sent: Sent::Done, .. } | Screen::AirMore { is_sent: true, .. } => Some(End::Mark(600)),
            _ => None,
        };
        let is_awaited = matches!(
            screen,
            Screen::Reading { .. } | Screen::Checking | Screen::Running { .. } | Screen::Updating { .. }
        );
        Nature { says, end, is_awaited }
    }

    fn draw(&self, canvas: &mut Canvas<'_>, settings: &Settings) {
        if let Some(screen) = self.stack.last() {
            Drawing { flows: self, settings }.draw(canvas, screen);
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, settings: &mut Settings, now: u32) -> Change {
        let Some(mut screen) = self.stack.pop() else { return Change::Stay };
        let next = self.touch_screen(&mut screen, touch, is_ok, settings, now);
        self.stack.push(screen);
        match next {
            Next::Stay => return Change::Stay,
            Next::Keys => return Change::Keys,
            Next::Corrected => return Change::Corrected,
            Next::Moved | Next::Sending => return Change::Moved,
            Next::Sent => return Change::Sent,
            Next::Open(screen) => self.open(screen),
            Next::Replace(screen) => {
                self.stack.pop();
                self.open(screen);
            }
            Next::Again(screen) => {
                self.open(screen);
                return Change::Returned;
            }
            Next::End => return self.end(),
            Next::Back => {
                self.back();
                return Change::Returned;
            }
        }
        Change::Opened
    }

    fn end(&mut self) -> Change {
        let next = match self.stack.last_mut() {
            Some(Screen::Hold) => Screen::Reading { parts: 1 },
            Some(Screen::Reading { parts: 16 }) => {
                // The name that was begun was for the last one, and this one takes its place.
                self.drafts.retain(|(about, _)| *about != About::Read);
                self.kept.retain(|kept| !matches!(kept, Kept::Card));
                Screen::Found { about: About::Read, selected: 0 }
            }
            Some(Screen::Reading { parts }) => {
                *parts += 1;
                return Change::Progress;
            }
            Some(Screen::Checking) if self.is_newest => Screen::NoUpdate(NoUpdate::Newest),
            Some(Screen::Checking) => Screen::Update,
            Some(Screen::Updating { percent: 100 }) => {
                (self.restarts, self.is_newest) = (true, true);
                Screen::Updated
            }
            Some(Screen::Updating { percent }) => {
                *percent = (*percent + 2).min(100);
                return Change::Progress;
            }
            Some(Screen::Running { percent: 100 }) => Screen::Finished,
            Some(Screen::Running { percent }) => {
                *percent = (*percent + 4).min(100);
                return Change::Progress;
            }
            Some(Screen::Sent(_) | Screen::Allowed { .. } | Screen::Expired) => {
                self.back();
                return Change::Returned;
            }
            Some(Screen::Saved { about, is_new }) => {
                let (about, is_new) = (*about, *is_new);
                self.stack.pop();
                if is_new {
                    self.show_saved(about);
                } else if let Some(Screen::Edit { .. }) = self.stack.last() {
                    self.stack.pop();
                }
                return Change::Returned;
            }
            Some(Screen::Deleted { .. }) => {
                // Everything over the list was about what is not there any more.
                while !matches!(
                    self.stack.last(),
                    None | Some(Screen::Home { .. } | Screen::Files { .. } | Screen::Live { .. })
                ) {
                    self.stack.pop();
                }
                return Change::Returned;
            }
            Some(Screen::Air { pressed, .. }) => {
                *pressed = None;
                return Change::Moved;
            }
            Some(Screen::Buttons { sent, .. }) => {
                *sent = Sent::Nothing;
                return Change::Moved;
            }
            Some(Screen::AirMore { is_sent, .. }) => {
                *is_sent = false;
                return Change::Moved;
            }
            Some(Screen::Live { count, .. }) => {
                if *count == 0 {
                    // These are other ones, with nothing done to them yet.
                    self.saved.clear();
                    self.kept.retain(|kept| !matches!(kept, Kept::Signals(_)));
                    self.drafts.retain(|(about, _)| !matches!(about, About::Signal(_)));
                }
                *count += 1;
                return Change::Heard(Signal::Done);
            }
            Some(Screen::Tv { layer, next, pressed, .. }) => {
                *pressed = None;
                let Some(next) = next.take() else { return Change::Moved };
                *layer = next;
                return Change::Keys;
            }
            _ => return Change::Stay,
        };
        self.stack.pop();
        self.stack.push(next);
        Change::Opened
    }

    fn stop(&mut self) -> Change {
        match self.stack.last_mut() {
            Some(Screen::Live { count: 1.., is_on, .. } | Screen::Spectrum { is_on, .. }) => *is_on = false,
            Some(screen @ Screen::Reading { .. }) => {
                let Screen::Reading { parts } = *screen else { return Change::Stay };
                *screen = Screen::Stopped { parts };
            }
            Some(screen @ Screen::Running { .. }) => {
                let Screen::Running { percent } = *screen else { return Change::Stay };
                *screen = Screen::Paused { percent };
                self.paused = Some(percent);
            }
            // Who stops this may fear that something broke.
            Some(screen @ Screen::Updating { .. }) => *screen = Screen::NoUpdate(NoUpdate::Stopped),
            // Something came while OK was down.
            Some(Screen::Tv { pressed, is_sending, .. }) => (*pressed, *is_sending) = (None, false),
            Some(Screen::Buttons { sent, .. }) => *sent = Sent::Nothing,
            _ => self.back(),
        }
        Change::Returned
    }

    fn home(&mut self) {
        // One that was not put down goes back to its place.
        if let Some(Screen::Move { thing, from }) = self.stack.last() {
            self.carry(*thing, *from);
        }
        while self.stack.len() > 1 {
            self.back();
        }
        self.back();
    }
}

impl Flows {
    fn back(&mut self) {
        match self.stack.pop() {
            Some(Screen::Typing { about, text }) if !["", text.as_str()].contains(&self.keyboard.text()) => {
                self.drafts.push((about, self.keyboard.clone()));
            }
            // Its place is kept, and it is found again where it was opened. Once it is ended, its text comes.
            Some(Screen::Paused { .. }) if self.paused.is_some() => _ = self.stack.pop(),
            Some(Screen::Found { about: About::Read, .. }) => self.keep(Kept::Card),
            Some(Screen::Stopped { parts }) => self.keep(Kept::Parts(parts)),
            Some(Screen::Spectrum { is_on: false, is_used: false }) => self.keep(Kept::Frequency),
            Some(Screen::Live { count: count @ 1.., .. }) => {
                let is_left = (0..count).any(|signal| self.saved_as(signal).is_none());
                if is_left {
                    self.keep(Kept::Signals(count));
                }
            }
            // A password is not kept a moment longer than its screen.
            Some(Screen::Password) => self.keyboard = Keyboard::new(Alphabet::Password, 63),
            Some(Screen::Home { .. }) => {
                self.stack = vec![Screen::Home { tab: 1 }];
                self.selected[1] = 0;
            }
            _ => {}
        }
    }

    /// In the place of the one before it of its kind, if there is one.
    fn keep(&mut self, kept: Kept) {
        self.kept.retain(|other| discriminant(other) != discriminant(&kept));
        self.kept.push(kept);
        self.kept.sort_unstable();
    }

    fn open(&mut self, screen: Screen) {
        match &screen {
            Screen::Typing { about, text } => {
                let draft = self.drafts.iter().position(|(before, _)| before == about);
                let draft = draft.map(|at| self.drafts.remove(at).1);
                let Some(keyboard) = draft.or_else(|| Keyboard::new(Alphabet::Name, LETTERS).with_text(text.as_str()))
                else {
                    return self.stack.push(Screen::LongName(*about));
                };
                self.keyboard = keyboard;
            }
            Screen::Running { .. } => self.paused = None,
            Screen::Paused { percent } => {
                self.paused = Some(*percent);
                // Its text is under it for when it is ended, also when it was found again in the list.
                if !matches!(self.stack.last(), Some(Screen::Script { .. })) {
                    self.stack.push(Screen::Script { scroll: Scroll::default() });
                }
            }
            Screen::Password => self.keyboard = Keyboard::new(Alphabet::Password, 63),
            Screen::Hex => self.keyboard = Keyboard::new(Alphabet::Hex, 14).with_lengths(&UIDS),
            _ => {}
        }
        self.stack.push(screen);
    }

    /// `is_ok` is whether the touch does what the picture says OK does.
    fn touch_screen(
        &mut self,
        screen: &mut Screen,
        touch: Touch,
        is_ok: bool,
        settings: &mut Settings,
        now: u32,
    ) -> Next {
        let language = settings.language;
        if let Screen::Typing { .. } | Screen::Password | Screen::Hex = &*screen {
            return match (self.keyboard.touch(touch, is_ok, settings.turn, now), &*screen) {
                (Typing::Going, _) => Next::Moved,
                (Typing::Saved, Screen::Typing { about, .. }) => {
                    let name = self.free_name(self.keyboard.text(), *about);
                    if name.as_str() != self.keyboard.text() {
                        self.keyboard.offer(name.as_str());
                        return Next::Corrected;
                    }
                    Next::Replace(if matches!(about, About::Thing(_)) {
                        self.rename(*about, name);
                        Screen::Saved { about: *about, is_new: false }
                    } else {
                        self.save(*about, name, about.icon())
                    })
                }
                (Typing::Saved | Typing::Left, _) => Next::Back,
            };
        }
        if touch == Touch::Press(Key::Back) {
            return match screen {
                Screen::Move { thing, from } => {
                    self.carry(*thing, *from);
                    Next::Back
                }
                Screen::Tv { layer: layer @ (Layer::More | Layer::Arrows), next, pressed, .. } => {
                    (*layer, *next, *pressed) = (Layer::Volume, None, None);
                    Next::Keys
                }
                Screen::Saved { .. } | Screen::Deleted { .. } => Next::End,
                _ => Next::Back,
            };
        }
        match screen {
            Screen::Home { tab } => return self.touch_home(tab, touch, is_ok),
            Screen::Thing(thing) if is_ok => return self.open_thing(*thing),
            Screen::Thing(thing) if touch == Touch::Press(Key::Down) => {
                return Next::Open(Screen::Facts { about: About::Thing(*thing), scroll: Scroll::default() });
            }
            Screen::Sent(about) if is_ok => return Next::Replace(Screen::Sending(*about)),
            Screen::Sent(about) if touch == Touch::Press(Key::Down) => {
                return Next::Replace(Screen::Facts { about: *about, scroll: Scroll::default() });
            }
            Screen::Sending(about) if touch == Touch::Release(Key::Ok) => return Next::Replace(Screen::Sent(*about)),
            Screen::Tv { thing, layer, next, pressed, is_sending } => {
                if touch == Touch::Release(Key::Ok) && *is_sending {
                    *is_sending = false;
                    return Next::Moved;
                }
                let next = self.touch_tv(*thing, layer, next, pressed, touch, is_ok);
                *is_sending = is_ok && matches!(next, Next::Sending);
                return next;
            }
            // Its reader hears nothing while the person reads about it.
            Screen::Card(About::Thing(thing)) if touch == Touch::Press(Key::Down) => {
                let facts = Screen::Facts { about: About::Thing(*thing), scroll: Scroll::default() };
                if let Some(Screen::Thing(_)) = self.stack.last() {
                    return Next::Replace(facts);
                }
                *screen = Screen::Thing(*thing);
                return Next::Open(facts);
            }
            Screen::Buttons { sent: sent @ Sent::Sending, .. } if touch == Touch::Release(Key::Ok) => {
                *sent = Sent::Done;
                return Next::Moved;
            }
            Screen::Buttons { .. } | Screen::AirMore { .. } if matches!(touch, Touch::Release(_)) => return Next::Stay,
            Screen::Buttons { thing, selected, .. } if is_ok && *selected == BUTTONS.len() => {
                return Next::Open(Screen::Facts { about: About::Thing(*thing), scroll: Scroll::default() });
            }
            Screen::Buttons { selected, sent, .. } => {
                *sent = if is_ok { Sent::Sending } else { Sent::Nothing };
                if is_ok {
                    return Next::Sending;
                }
                *selected = step(*selected, BUTTONS.len() + 1, touch);
            }
            Screen::Air { thing, .. } if is_ok => {
                return Next::Open(Screen::AirMore { thing: *thing, selected: 0, is_sent: false });
            }
            Screen::Air { pressed, .. } => return self.touch_air(touch, pressed),
            Screen::AirMore { thing, selected: 3, .. } if is_ok => {
                return Next::Open(Screen::Facts { about: About::Thing(*thing), scroll: Scroll::default() });
            }
            Screen::AirMore { selected, is_sent, .. } => {
                *is_sent = false;
                match (&*selected, touch) {
                    (0 | 1, _) if is_ok => {
                        self.air = if *selected == 0 { Air::Off } else { Air::On };
                        *is_sent = true;
                        return Next::Sent;
                    }
                    (2, Touch::Press(Key::Left)) => self.mode = (self.mode + MODES.len() - 1) % MODES.len(),
                    (2, _) if is_ok || touch == Touch::Press(Key::Right) => self.mode = (self.mode + 1) % MODES.len(),
                    _ => {
                        *selected = step(*selected, 4, touch);
                        return Next::Moved;
                    }
                }
                (self.air, *is_sent) = (Air::On, true);
                return Next::Sent;
            }
            Screen::Found { about, selected } if is_ok => {
                return Next::Open(match (selected, *about) {
                    (0, about) => Screen::Names { about, selected: 0 },
                    (1, About::Read) => Screen::Card(About::Read),
                    (1, about) => Screen::Sending(about),
                    (_, about) => Screen::Facts { about, scroll: Scroll::default() },
                });
            }
            Screen::Found { selected, .. } => {
                *selected = step(*selected, 3, touch);
                return Next::Stay;
            }
            Screen::Names { about, selected } if is_ok => {
                let Some((english, portuguese, icon)) = about.names().get(*selected) else {
                    return Next::Open(Screen::Typing { about: *about, text: Line::default() });
                };
                let name = self.free_name(say(language, english, portuguese), *about);
                return Next::Replace(self.save(*about, name, *icon));
            }
            Screen::Names { about, selected } => *selected = step(*selected, about.names().len() + 1, touch),
            Screen::Facts { about: about @ (About::Read | About::Signal(_)), .. } if is_ok => {
                return Next::Open(Screen::Names { about: *about, selected: 0 });
            }
            Screen::Facts { about, .. } if is_ok => return Next::Open(Screen::Edit { about: *about, selected: 0 }),
            Screen::Move { .. } if is_ok => return Next::Back,
            Screen::Move { thing, .. } => {
                let Some(at) = self.place_of(*thing) else { return Next::Stay };
                self.carry(*thing, step(at, self.favorites.len(), touch));
            }
            Screen::Edit { about, selected } => return self.touch_edit(*about, selected, touch, is_ok, language),
            Screen::Facts { scroll, .. } => {
                scroll.touch(touch);
                return Next::Stay;
            }
            Screen::Update | Screen::NoUpdate(NoUpdate::Battery | NoUpdate::Copy | NoUpdate::Stopped) if is_ok => {
                // Without power halfway through there would be no firmware at all.
                return Next::Replace(if self.battery < ENOUGH && !self.is_charging {
                    Screen::NoUpdate(NoUpdate::Battery)
                } else {
                    Screen::Updating { percent: 0 }
                });
            }
            Screen::Update if touch == Touch::Press(Key::Down) => {
                return Next::Open(Screen::News { scroll: Scroll::default() });
            }
            Screen::News { scroll } => {
                scroll.touch(touch);
                return Next::Stay;
            }
            Screen::Script { .. } if is_ok => return Next::Open(Screen::Running { percent: 0 }),
            Screen::Script { scroll } => {
                scroll.touch(touch);
                return Next::Stay;
            }
            Screen::Delete { selected: 0, .. } if is_ok => return Next::Back,
            Screen::Delete { about, .. } if is_ok => {
                let name = self.name_of(*about, language);
                self.delete(*about);
                return Next::Replace(Screen::Deleted { name });
            }
            Screen::Delete { selected, .. } => {
                *selected = step(*selected, 2, touch);
                return Next::Stay;
            }
            Screen::Settings { selected } => return self.touch_settings(selected, touch, is_ok, settings),
            Screen::Files { selected } if is_ok => {
                let Some(file) = self.files.get(within(*selected, self.files.len())) else { return Next::Back };
                return Next::Open(Screen::Thing(*file));
            }
            Screen::Files { selected } => *selected = leap(*selected, self.files.len(), touch),
            Screen::Running { .. } if is_ok => return Next::Back,
            // OK ends it and Right pauses it and goes on, as in Momentum.
            Screen::Running { percent } if touch == Touch::Press(Key::Right) => {
                return Next::Replace(Screen::Paused { percent: *percent });
            }
            Screen::Paused { .. } if is_ok => {
                self.paused = None;
                return Next::Back;
            }
            Screen::Paused { percent } if touch == Touch::Press(Key::Right) => {
                return Next::Replace(Screen::Running { percent: *percent });
            }
            Screen::Stopped { parts } if is_ok => return Next::Replace(Screen::Reading { parts: *parts }),
            // The row after the last one goes on listening.
            Screen::Live { selected, count, .. } if is_ok && *selected == *count => {
                return Next::Replace(Screen::Live { selected: *count - 1, count: *count, is_on: true });
            }
            Screen::Live { selected, .. } if is_ok => {
                // What was saved is a thing by now.
                return Next::Open(
                    self.saved_as(*selected)
                        .map_or(Screen::Found { about: About::Signal(*selected), selected: 0 }, Screen::Thing),
                );
            }
            Screen::Live { selected, count, is_on } => {
                *selected = step(*selected, *count + usize::from(!*is_on), touch)
            }
            Screen::Language { selected } if is_ok => {
                settings.language = Language::ALL[*selected];
                return Next::Back;
            }
            Screen::Language { selected } => *selected = step(*selected, 2, touch),
            Screen::Frequency => match touch {
                _ if is_ok => return Next::Back,
                Touch::Press(key) | Touch::Repeat(key) => self.dial.press(key),
                _ => return Next::Stay,
            },
            Screen::Prompt if is_ok => return Next::Replace(Screen::Allowed { is_login: false }),
            Screen::Login if is_ok => return Next::Replace(Screen::Allowed { is_login: true }),
            // What was found is used, or it goes on.
            Screen::Spectrum { is_on: false, is_used } if is_ok => {
                *is_used = true;
                return Next::Open(Screen::Live { selected: 0, count: 0, is_on: true });
            }
            Screen::Spectrum { is_on: false, .. } if touch == Touch::Press(Key::Right) => {
                return Next::Replace(Screen::Spectrum { is_on: true, is_used: false });
            }
            Screen::LongName(about) if is_ok => {
                return Next::Replace(Screen::Typing { about: *about, text: Line::default() });
            }
            Screen::Moved if is_ok => return Next::Replace(Screen::Hold),
            Screen::Welcome if is_ok => return Next::Replace(Screen::Shortcuts),
            Screen::Shortcuts | Screen::Finished | Screen::Updated if is_ok => return Next::Back,
            _ => return Next::Stay,
        }
        Next::Moved
    }

    fn touch_air(&mut self, touch: Touch, pressed: &mut Option<Key>) -> Next {
        match touch {
            // It is there already. Who presses the key again wants to send it again.
            Touch::Repeat(Key::Up) if self.temperature == 30 => return Next::Stay,
            Touch::Repeat(Key::Down) if self.temperature == 16 => return Next::Stay,
            Touch::Press(Key::Up) | Touch::Repeat(Key::Up) => self.temperature = (self.temperature + 1).min(30),
            Touch::Press(Key::Down) | Touch::Repeat(Key::Down) => self.temperature = (self.temperature - 1).max(16),
            Touch::Press(Key::Left) => self.fan = (self.fan + 2) % 3,
            Touch::Press(Key::Right) => self.fan = (self.fan + 1) % 3,
            _ => return Next::Stay,
        }
        if let Touch::Press(key) | Touch::Repeat(key) = touch {
            *pressed = Some(key);
        }
        self.air = Air::On;
        Next::Sent
    }

    fn touch_edit(
        &mut self,
        about: About,
        selected: &mut usize,
        touch: Touch,
        is_ok: bool,
        language: Language,
    ) -> Next {
        let rows = self.edits(about);
        let is_sideways = matches!(touch, Touch::Press(Key::Left | Key::Right));
        match (rows.get(*selected), about) {
            (Some(Edit::Rename), _) if is_ok => {
                return Next::Open(Screen::Typing { about, text: self.name_of(about, language) });
            }
            (Some(Edit::Delete), _) if is_ok => return Next::Open(Screen::Delete { about, selected: 0 }),
            (Some(Edit::Favorite), About::Thing(thing)) if is_ok || is_sideways => {
                if let Some(at) = self.place_of(thing) {
                    self.favorites.remove(at);
                    self.taken_out = Some((thing, at));
                } else {
                    let before = self.taken_out.filter(|(other, _)| *other == thing).map(|(_, at)| at);
                    self.put_back(thing, before.unwrap_or(self.favorites.len()));
                }
            }
            (Some(Edit::Move), About::Thing(thing)) if is_ok => {
                return self.place_of(thing).map_or(Next::Stay, |from| Next::Open(Screen::Move { thing, from }));
            }
            _ => *selected = step(*selected, rows.len(), touch),
        }
        Next::Moved
    }

    fn name_of(&self, about: About, language: Language) -> Line {
        let given = self.renamed.iter().rfind(|(other, _)| *other == about);
        given.map_or_else(|| about.name(language), |(_, name)| name.clone())
    }

    /// Two things with the same name look the same, and nobody knows which one is sent. So the second one gets a
    /// number. `own` is what gets the name.
    fn free_name(&self, wanted: &str, own: About) -> Line {
        let things = || [&self.favorites, &self.remotes, &self.cards, &self.files].into_iter().flatten();
        // What was only heard can be sent as well.
        let heard = || (0..HEARD.len()).map(About::Signal);
        let is_own = |other| {
            own == other
                || matches!((own, other), (About::Thing(own), About::Signal(signal)) if own.heard == Some(signal))
        };
        let others = || things().map(|thing| About::Thing(*thing)).chain(heard()).filter(|other| !is_own(*other));
        // The language may be another one tomorrow, and the names of what came with it change then.
        let is_like = |other, name: &str| {
            Language::ALL.iter().any(|language| is_same_name(self.name_of(other, *language).as_str(), name))
        };
        free_name(wanted, |name| others().any(|other| is_like(other, name))).unwrap_or_default()
    }

    /// The thing that this one of [`HEARD`] is now.
    fn saved_as(&self, signal: usize) -> Option<Thing> {
        self.saved.iter().find(|thing| thing.heard == Some(signal)).copied()
    }

    fn rename(&mut self, about: About, name: Line) {
        self.renamed.retain(|(other, _)| *other != about);
        self.renamed.push((about, name));
    }

    /// What was found is a thing from now on, and nothing is left of it to save.
    fn save(&mut self, about: About, name: Line, icon: Icon) -> Screen {
        let kind = if about == About::Read { Kind::Card } else { Kind::Gate };
        // Every one that was saved here has its name in there, also when it was deleted since.
        let ids = self.renamed.iter().map(|(about, _)| if let About::Thing(thing) = about { thing.id } else { 0 });
        let id = 1 + ids.max().unwrap_or(0);
        let heard = if let About::Signal(index) = about { Some(index) } else { None };
        let thing = Thing { id, names: ("", ""), number: None, icon, kind, heard };
        if kind == Kind::Card { &mut self.cards } else { &mut self.remotes }.push(thing);
        self.rename(About::Thing(thing), name);
        if heard.is_some() {
            self.saved.push(thing);
        }
        if let Some(found) = self.stack.iter().position(|screen| matches!(screen, Screen::Found { .. })) {
            // The screen that saves is put back over it, and then this one takes its place.
            self.stack.truncate(found);
        }
        Screen::Saved { about: About::Thing(thing), is_new: true }
    }

    /// Home, on the new thing. Among signals there may be more to save.
    fn show_saved(&mut self, about: About) {
        let Some(Screen::Home { tab }) = self.stack.last_mut() else { return };
        let is_it = |thing: &Thing| About::Thing(*thing) == about;
        for (at, things) in [(2, &self.remotes), (3, &self.cards)] {
            if let Some(index) = things.iter().position(is_it) {
                (*tab, self.selected[at]) = (at, index);
            }
        }
    }

    fn delete(&mut self, about: About) {
        match about {
            About::Thing(thing) => {
                for things in
                    [&mut self.favorites, &mut self.remotes, &mut self.cards, &mut self.files, &mut self.saved]
                {
                    things.retain(|other| *other != thing);
                }
            }
            About::Read | About::Signal(_) => {}
        }
    }

    fn edits(&self, about: About) -> &'static [Edit] {
        Edit::of(matches!(about, About::Thing(thing) if self.place_of(thing).is_some()))
    }

    /// Among the favorites, when it is one.
    fn place_of(&self, thing: Thing) -> Option<usize> {
        self.favorites.iter().position(|other| *other == thing)
    }

    fn carry(&mut self, thing: Thing, to: usize) {
        if let Some(at) = self.place_of(thing) {
            let thing = self.favorites.remove(at);
            self.put_back(thing, to);
        }
    }

    /// Among the favorites, and home begins on it.
    fn put_back(&mut self, thing: Thing, to: usize) {
        let to = to.min(self.favorites.len());
        self.favorites.insert(to, thing);
        self.selected[1] = to;
    }

    /// The things in a tab of home.
    fn things(&self, tab: usize) -> &[Thing] {
        match tab {
            1 => &self.favorites,
            2 => &self.remotes,
            3 => &self.cards,
            _ => &[],
        }
    }

    fn rows_in(&self, tab: usize) -> usize {
        [READING.len() + self.kept.len(), self.favorites.len(), self.remotes.len(), self.cards.len(), MORE.len()][tab]
    }

    /// Where the person is in a tab. One of its things may be gone since then.
    fn selected_in(&self, tab: usize) -> usize {
        within(self.selected[tab], self.rows_in(tab))
    }

    /// What OK does with a thing, from its row or from its own screen.
    fn open_thing(&self, thing: Thing) -> Next {
        Next::Open(match thing.kind {
            Kind::Gate => Screen::Sending(About::Thing(thing)),
            Kind::Card => Screen::Card(About::Thing(thing)),
            Kind::Tv => Screen::Tv { thing, layer: Layer::Volume, next: None, pressed: None, is_sending: false },
            Kind::Air => Screen::Air { thing, pressed: None },
        })
    }

    fn touch_home(&mut self, tab: &mut usize, touch: Touch, is_ok: bool) -> Next {
        let selected = self.selected_in(*tab);
        let things = self.things(*tab);
        match touch {
            Touch::Press(Key::Left) | Touch::Repeat(Key::Left) => *tab = tab.saturating_sub(1),
            Touch::Press(Key::Right) | Touch::Repeat(Key::Right) => *tab = (*tab + 1).min(TABS.len() - 1),
            _ if is_ok && things.len() > selected => return self.open_thing(things[selected]),
            // A press on what takes a hold opens the screen where it takes none.
            Touch::Press(Key::Ok) if things.len() > selected => return Next::Open(Screen::Thing(things[selected])),
            // Remotes come from more than one place, and "Read" has them.
            _ if is_ok && *tab == 2 => (*tab, self.selected[0]) = (0, 1),
            _ if is_ok => {
                if let (0, Some(at)) = (*tab, selected.checked_sub(READING.len())) {
                    // Whoever leaves it again without saving puts it back.
                    return Next::Again(match self.kept.remove(at) {
                        Kept::Card => Screen::Found { about: About::Read, selected: 0 },
                        Kept::Parts(parts) => Screen::Stopped { parts },
                        Kept::Signals(count) => Screen::Live { selected: 0, count, is_on: false },
                        Kept::Frequency => Screen::Spectrum { is_on: false, is_used: false },
                    });
                }
                return Next::Open(match (*tab, selected) {
                    (0, 0) | (3, _) => Screen::Hold,
                    (0, 1) => Screen::Searching,
                    (0, _) => Screen::Live { selected: 0, count: 0, is_on: true },
                    (_, 0) => Screen::Prompt,
                    (_, 1) => Screen::Empty,
                    (_, 2) => Screen::Files { selected: 0 },
                    (_, 3) => Screen::Spectrum { is_on: true, is_used: false },
                    (_, SCRIPTS) => match self.paused {
                        Some(percent) => Screen::Paused { percent },
                        None => Screen::Script { scroll: Scroll::default() },
                    },
                    _ => Screen::Settings { selected: 0 },
                });
            }
            _ => self.selected[*tab] = step(selected, self.rows_in(*tab), touch),
        }
        Next::Moved
    }

    fn touch_tv(
        &self,
        thing: Thing,
        layer: &mut Layer,
        next: &mut Option<Layer>,
        pressed: &mut Option<Key>,
        touch: Touch,
        is_ok: bool,
    ) -> Next {
        let key = match touch {
            _ if is_ok => Key::Ok,
            Touch::Press(Key::Ok) => return Next::Stay,
            Touch::Press(key) | Touch::Repeat(key) => key,
            _ => return Next::Stay,
        };
        // What only brings up other keys does it at once.
        let other = match (*layer, key) {
            (Layer::Volume, Key::Ok) => Some(Layer::More),
            (Layer::More, Key::Down) => Some(Layer::Arrows),
            _ => None,
        };
        if let Some(other) = other {
            (*layer, *next, *pressed) = (other, None, None);
            return Next::Keys;
        }
        if (*layer, key) == (Layer::More, Key::Ok) {
            (*next, *pressed) = (None, None);
            return Next::Open(Screen::Buttons { thing, selected: 0, sent: Sent::Nothing });
        }
        // The key that was used shows for a moment. Until then the others do what this layer says.
        *pressed = Some(key);
        *next = if *layer == Layer::More { Some(Layer::Volume) } else { None };
        if key == Key::Ok { Next::Sending } else { Next::Sent }
    }

    fn touch_settings(&mut self, selected: &mut usize, touch: Touch, is_ok: bool, settings: &mut Settings) -> Next {
        // OK changes a setting as Right does.
        let touch = if is_ok { Touch::Press(Key::Ok) } else { touch };
        match (touch, *selected) {
            (Touch::Press(Key::Ok), 0) => return Next::Open(Screen::Language { selected: settings.language as usize }),
            (Touch::Press(key @ (Key::Left | Key::Right | Key::Ok)), 1) => settings.turn_with(key),
            (Touch::Press(key @ (Key::Left | Key::Right | Key::Ok)), 2) => {
                let next = if key == Key::Left { LOCKS.len() - 1 } else { 1 };
                settings.lock_after = LOCKS[(lock(settings) + next) % LOCKS.len()];
            }
            (Touch::Press(Key::Left | Key::Right | Key::Ok), 3) => settings.sound = settings.sound.map(|is_on| !is_on),
            (Touch::Press(Key::Left | Key::Right | Key::Ok), 4) => self.bluetooth = !self.bluetooth,
            (Touch::Press(Key::Ok), 5) => return Next::Open(Screen::Checking),
            _ => *selected = step(*selected, 6, touch),
        }
        Next::Moved
    }
}

/// What a screen wants after a touch.
enum Next {
    Stay,
    Moved,
    /// The keys do something else now.
    Keys,
    /// The name that was typed got a number.
    Corrected,
    /// A key of a remote was used.
    Sent,
    /// The same, and it goes on while the key is down.
    Sending,
    Open(Screen),
    Replace(Screen),
    /// Something from before, which is no news.
    Again(Screen),
    /// What it does by itself after a while.
    End,
    Back,
}

#[cfg(test)]
mod tests {
    use oxiflipper_design::{Color, Fit};

    use oxiflipper_ui::System;

    use super::*;

    fn gallery(screen: Screen) -> Gallery {
        Gallery::new(Turn::Landscape, Language::English).show(screen)
    }

    fn screen(gallery: &Gallery) -> Option<&Screen> {
        gallery.shell.app().stack.last()
    }

    #[test]
    fn a_slow_ok_opens_too() {
        let mut gallery = gallery(Screen::Files { selected: 3 });
        gallery.down(Key::Ok);
        assert!(matches!(screen(&gallery.after(600)), Some(Screen::Thing(Thing { number: Some(4), .. }))));
    }

    #[test]
    fn everything_known_about_a_thing_can_be_reached_from_its_row() {
        for (index, thing) in FAVORITES.into_iter().enumerate() {
            let mut keys = vec![Key::Down; index];
            keys.extend(match thing.kind {
                Kind::Gate | Kind::Card => &[Key::Ok, Key::Down][..],
                Kind::Tv => &[Key::Ok, Key::Ok, Key::Ok, Key::Up, Key::Ok],
                Kind::Air => &[Key::Ok, Key::Ok, Key::Up, Key::Ok],
            });
            let gallery = keys
                .iter()
                .fold(self::gallery(Screen::Home { tab: 1 }), |gallery, key| gallery.press(&[*key]).after(300));
            let is_there =
                matches!(screen(&gallery), Some(Screen::Facts { about: About::Thing(about), .. }) if *about == thing);
            assert!(is_there, "{thing:?}: {:?}", screen(&gallery));
            let deleting = gallery.press(&[Key::Ok, Key::Up, Key::Ok]);
            assert!(matches!(screen(&deleting), Some(Screen::Delete { .. })), "{thing:?}");
        }
    }

    #[test]
    fn a_favorite_stays_where_it_was_put() {
        let edit = |keys: &[Key]| gallery(Screen::Edit { about: About::Thing(TV), selected: 1 }).press(keys);
        let order = |gallery: &Gallery| gallery.shell.app().favorites.clone();
        assert_eq!(order(&edit(&[Key::Ok, Key::Ok])), FAVORITES);
        let up = [Key::Down, Key::Ok, Key::Up, Key::Up];
        let moved = edit(&up).press(&[Key::Ok]);
        assert_eq!(order(&moved)[..4], [TV, GATE, BADGE, AIR]);
        assert_eq!(order(&edit(&up).press(&[Key::Back])), FAVORITES);
        // The quick panel begins on "Home" when it goes up from its first row.
        assert_eq!(order(&edit(&up).hold(Key::Back).press(&[Key::Up, Key::Ok])), FAVORITES);
        // Home is on the thing that was moved, and not on the one that is now in its place.
        let selected = |gallery: Gallery| gallery.shell.app().selected[1];
        assert_eq!((selected(moved), selected(edit(&up).press(&[Key::Back]))), (0, 2));
    }

    #[test]
    fn a_long_name_goes_by_once_for_the_same_thing() {
        let long: Thing = thing(
            "Backup_2023_old_remotes_of_the_beach_house_and_the_farm_that_nobody_uses_front_gate_left_side_copy_2.sub",
            "",
            Icon::Gate,
            Kind::Gate,
        );
        let offers = |gallery: &Gallery| gallery.draw().offers(Touch::Hold(Key::Ok));
        let read = gallery(Screen::Thing(long));
        assert!(!offers(&read));
        let mut sent = read.after(10_000);
        sent.down(Key::Ok);
        sent = sent.after(600);
        sent.up(Key::Ok);
        assert!(matches!(screen(&sent), Some(Screen::Sent(_))) && offers(&sent));
        let back = sent.after(1500);
        assert!(matches!(screen(&back), Some(Screen::Thing(_))) && offers(&back));
        // Another person may have it in the hand after the lock.
        assert!(!offers(&back.hold(Key::Back).press(&[Key::Back])));
    }

    #[test]
    fn a_password_does_not_show_again_after_the_quick_panel() {
        let password = |keys: &[Key]| gallery(Screen::Password).press(keys);
        let hidden = password(&[Key::Ok]).after(1500);
        let back = password(&[Key::Ok]).after(1500).hold(Key::Back).press(&[Key::Back]);
        assert!(back.draw() == hidden.draw());
    }

    #[test]
    fn a_key_of_the_remote_does_what_the_picture_says() {
        let more =
            || gallery(Screen::Tv { thing: TV, layer: Layer::More, next: None, pressed: None, is_sending: false });
        // Mute is still there for a moment after Power.
        let quick = more().press(&[Key::Up]).after(100).press(&[Key::Left]);
        assert!(matches!(
            screen(&quick),
            Some(Screen::Tv { layer: Layer::More, pressed: Some(Key::Left), next: Some(Layer::Volume), .. })
        ));
        assert!(matches!(screen(&more().hold(Key::Ok)), Some(Screen::Buttons { .. })));
        // Down was for the arrows until just now, and it is the volume from here on.
        let after = |pause| more().press(&[Key::Up]).after(pause);
        let sends = |mut gallery: Gallery| {
            gallery.down(Key::Down);
            gallery.shell.command()
        };
        assert!(!sends(after(220)) && sends(after(600)));
    }

    /// Presses a key, and says whether the device sent something for it.
    fn commands(gallery: &mut Gallery, key: Key) -> bool {
        gallery.down(key);
        let is_command = gallery.shell.command();
        gallery.up(key);
        is_command || gallery.shell.command()
    }

    #[test]
    fn every_key_of_a_remote_sends_one_command() {
        let air = || Screen::Air { thing: AIR, pressed: None };
        let tv = |layer| Screen::Tv { thing: TV, layer, next: None, pressed: None, is_sending: false };
        let arrows = [Key::Up, Key::Down, Key::Left, Key::Right];
        let sends = |screen: Screen, key| {
            let mut gallery = gallery(screen);
            let is_command = commands(&mut gallery, key);
            assert!(!gallery.shell.may_send());
            (is_command, gallery.shell.command())
        };
        for key in arrows {
            assert_eq!(sends(air(), key), (true, false));
            assert_eq!(sends(tv(Layer::Volume), key), (true, false));
        }
        let more = |selected| Screen::AirMore { thing: AIR, selected, is_sent: false };
        assert_eq!([0, 1].map(|row| sends(more(row), Key::Ok)), [(true, false); 2]);
        for key in [Key::Left, Key::Right, Key::Ok] {
            assert_eq!(sends(more(2), key), (true, false));
        }
        // It only brings up other keys, or something to read.
        for screen in [air(), more(3), tv(Layer::Volume)] {
            assert_eq!(sends(screen, Key::Ok), (false, false));
        }
        assert_eq!(sends(Screen::Home { tab: 1 }, Key::Down), (false, false));
        // Nobody took it, and then something else came.
        let late: [fn(Gallery) -> Gallery; 2] = [Gallery::asked, |gallery| gallery.after(10)];
        for then in late {
            let mut gallery = gallery(air());
            gallery.down(Key::Up);
            assert!(!then(gallery).shell.command());
        }
    }

    /// The person was still looking at the panel when the second key went down.
    #[test]
    fn a_key_pressed_over_the_panel_sends_nothing_under_it() {
        let tv = Screen::Tv { thing: TV, layer: Layer::Volume, next: None, pressed: None, is_sending: false };
        let screens = [
            (Screen::Buttons { thing: TV, selected: 0, sent: Sent::Nothing }, Key::Ok),
            (tv, Key::Up),
            (Screen::Air { thing: AIR, pressed: None }, Key::Down),
        ];
        for (screen, key) in screens {
            let is_sending = |gallery: &mut Gallery| gallery.shell.command() || gallery.shell.may_send();
            let mut gallery = gallery(screen).hold(Key::Back);
            gallery.down(Key::Back);
            gallery = gallery.after(60);
            gallery.down(key);
            for _ in 0..100 {
                gallery = gallery.after(10);
                assert!(!is_sending(&mut gallery), "{key:?} on {:?}", self::screen(&gallery));
            }
            gallery.up(Key::Back);
            gallery.up(key);
            assert!(!gallery.shell.is_locked() && !is_sending(&mut gallery));
        }
    }

    /// The arrows of a remote come back as Back goes down, and the next key was for what was there before.
    #[test]
    fn a_key_pressed_with_back_sends_nothing_from_the_keys_that_it_brings() {
        for layer in [Layer::More, Layer::Arrows] {
            for key in [Key::Up, Key::Down, Key::Left, Key::Right] {
                let mut gallery =
                    gallery(Screen::Tv { thing: TV, layer, next: None, pressed: None, is_sending: false });
                gallery.down(Key::Back);
                gallery = gallery.after(60);
                gallery.down(key);
                for _ in 0..100 {
                    assert!(!gallery.shell.command(), "{key:?}");
                    gallery = gallery.after(10);
                }
                gallery.up(Key::Back);
                gallery.up(key);
                assert!(commands(&mut gallery, key), "{key:?}");
            }
        }
    }

    /// It says nothing about the picture that is there by the time it speaks.
    #[test]
    fn a_key_sends_what_it_was_pressed_for_or_nothing() {
        // Right was pressed where it does nothing, and then Down goes to the mode.
        let mut quick = gallery(Screen::AirMore { thing: AIR, selected: 1, is_sent: false });
        let mut count = 0;
        for key in [Key::Ok, Key::Right, Key::Down] {
            quick.down(key);
            count += u32::from(quick.shell.command());
            quick = quick.after(if key == Key::Ok { 50 } else { 0 });
        }
        for _ in 0..100 {
            quick = quick.after(10);
            count += u32::from(quick.shell.command());
        }
        assert_eq!(count, 1);
        // The key goes down while the name goes by, and the arrow comes under it.
        let names = "Ar condicionado do quarto das meninas, lado norte, perto da janela, controle novo";
        let long = thing(names, names, Icon::Air, Kind::Air);
        let mut early = gallery(Screen::Air { thing: long, pressed: None });
        early.down(Key::Down);
        for _ in 0..1000 {
            early = early.after(10);
            assert!(!early.shell.command());
        }
        early.up(Key::Down);
        assert!(commands(&mut early, Key::Down));
    }

    #[test]
    fn a_gate_that_did_not_move_is_sent_to_again_from_the_list() {
        // From the favorites, and from the question about one that was just heard.
        let from = || [Screen::Home { tab: 1 }, Screen::Found { about: About::Signal(0), selected: 1 }];
        for (pause, screen) in (50..2000).step_by(50).flat_map(|pause| from().map(|screen| (pause, screen))) {
            let mut gallery = gallery(screen).after(300);
            gallery.down(Key::Ok);
            gallery = gallery.after(1000);
            gallery.up(Key::Ok);
            gallery = gallery.after(pause);
            gallery.down(Key::Ok);
            assert!(gallery.after(3000).shell.may_send(), "{pause} ms later");
        }
    }

    #[test]
    fn a_temperature_that_is_at_its_end_is_not_sent_again_and_again() {
        let mut gallery = gallery(Screen::Air { thing: AIR, pressed: None });
        gallery.down(Key::Up);
        gallery = gallery.after(5000);
        assert_eq!(gallery.shell.app().temperature, 30);
        for _ in 0..100 {
            gallery = gallery.after(10);
            assert!(!gallery.shell.command());
        }
        gallery.up(Key::Up);
        assert!(commands(&mut gallery, Key::Up));
    }

    #[test]
    fn nothing_goes_on_sending_after_what_came_over_it() {
        let back = gallery(Screen::Script { scroll: Scroll::default() }).after(300).hold(Key::Ok).after(1000).asked();
        let back = back.after(300).press(&[Key::Back]).after(20_000);
        assert!(matches!(screen(&back), Some(Screen::Paused { .. })) && !back.shell.may_send());
        // The person allows the login, and not what was there before it.
        for screen in [Screen::Script { scroll: Scroll::default() }, Screen::Thing(GATE), Screen::Thing(BADGE)] {
            let runs = matches!(screen, Screen::Script { .. });
            let mut gallery = gallery(screen).after(300);
            gallery.down(Key::Ok);
            if runs {
                gallery.up(Key::Ok);
            }
            gallery = gallery.after(600);
            assert!(gallery.shell.may_send());
            gallery = gallery.asked();
            gallery.up(Key::Ok);
            gallery = gallery.after(800);
            gallery.down(Key::Ok);
            gallery = gallery.after(50);
            gallery.up(Key::Ok);
            assert!(!matches!(self::screen(&gallery), Some(Screen::Login)) && !gallery.shell.may_send());
            assert!(!gallery.after(1000).shell.may_send());
        }
    }

    #[test]
    fn on_its_own_screen_a_thing_is_sent_for_as_long_as_ok_is_down() {
        let buttons = || Screen::Buttons { thing: TV, selected: 0, sent: Sent::Nothing };
        let arrows = || Screen::Tv { thing: TV, layer: Layer::Arrows, next: None, pressed: None, is_sending: false };
        let heard = || Screen::Found { about: About::Signal(0), selected: 1 };
        for screen in [|| Screen::Thing(GATE), heard, buttons, arrows] {
            let mut gallery = gallery(screen()).after(400);
            gallery.down(Key::Ok);
            // One whole code goes out, however short the tap is.
            assert!(gallery.shell.may_send() && gallery.shell.command(), "{:?}", screen());
            gallery = gallery.after(5000);
            assert!(gallery.shell.may_send() && !gallery.shell.command());
            gallery.up(Key::Ok);
            assert!(!gallery.shell.may_send() && !gallery.shell.command());
            // The panel takes it away as well.
            gallery = self::gallery(screen()).after(400);
            gallery.down(Key::Ok);
            gallery.down(Key::Back);
            gallery = gallery.after(1000);
            assert!(!gallery.shell.may_send());
        }
    }

    #[test]
    fn a_double_tap_only_opens_what_would_send() {
        let to = |keys: &[Key]| gallery(Screen::Home { tab: 1 }).press(keys).after(400);
        let taps = |mut gallery: Gallery, pause: u32| {
            for _ in 0..2 {
                gallery.down(Key::Ok);
                gallery = gallery.after(50);
                gallery.up(Key::Ok);
                gallery = gallery.after(pause);
            }
            gallery
        };
        let script = [Key::Right, Key::Right, Key::Right, Key::Down, Key::Down, Key::Down, Key::Down];
        for keys in [&[][..], &script] {
            assert!(matches!(screen(&taps(to(keys), 100)), Some(Screen::Thing(_) | Screen::Script { .. })));
            assert!(matches!(screen(&taps(to(keys), 400)), Some(Screen::Sent(_) | Screen::Running { .. })));
        }
        // The first one closes the panel.
        for (pause, sends) in [(100, false), (400, true)] {
            let turned = taps(gallery(Screen::Thing(GATE)).hold(Key::Back).press(&[Key::Down]), pause);
            assert_eq!(matches!(screen(&turned), Some(Screen::Sent(_))), sends, "{pause}");
        }
        // The second tap would type a letter, or answer the question that came.
        let edit = |selected| gallery(Screen::Edit { about: About::Thing(BADGE), selected }).after(400);
        let Some(Screen::Typing { .. }) = screen(&taps(edit(0), 100)) else { panic!("it is not renamed") };
        assert_eq!(taps(edit(0), 100).shell.app().keyboard.text(), "Badge");
        assert_eq!(taps(edit(0), 400).shell.app().keyboard.text(), "Badgea");
        let last = gallery(Screen::Edit { about: About::Thing(BADGE), selected: 0 }).press(&[Key::Up]).after(400);
        assert!(matches!(screen(&taps(last, 100)), Some(Screen::Delete { .. })));
        // The second tap would save the card under a name that nobody read.
        let read = gallery(Screen::Found { about: About::Read, selected: 0 }).after(400);
        assert!(matches!(screen(&taps(read, 100)), Some(Screen::Names { .. })));
    }

    /// Who knows the gate opens its screen and keeps OK down.
    #[test]
    fn a_key_that_stays_down_sends_however_soon_it_came() {
        for pause in (50..=350).step_by(50) {
            let mut gallery = gallery(Screen::Home { tab: 1 }).press(&[Key::Ok]).after(pause);
            gallery.down(Key::Ok);
            // The thumb touches the arrows around it, also before it sends.
            gallery = gallery.after(70);
            gallery.down(Key::Right);
            gallery.up(Key::Right);
            gallery = gallery.after(130);
            assert!(gallery.shell.may_send(), "{pause}");
            for key in [Key::Up, Key::Right] {
                gallery.down(key);
                gallery = gallery.after(700);
                gallery.up(key);
            }
            assert!(gallery.shell.may_send(), "{pause}");
            gallery.up(Key::Ok);
            assert!(!gallery.shell.may_send() && matches!(screen(&gallery), Some(Screen::Sent(_))), "{pause}");
        }
        // The light says so for as long, also where the screen stays the same.
        let buttons = Screen::Buttons { thing: TV, selected: 1, sent: Sent::Nothing };
        for screen in [Screen::Thing(GATE), buttons] {
            let mut gallery = gallery(screen).after(300);
            gallery.down(Key::Ok);
            gallery = gallery.after(2000);
            assert_eq!(gallery.shell.light(), Some(Color::Purple));
            gallery.up(Key::Ok);
            assert_ne!(gallery.after(1000).shell.light(), Some(Color::Purple));
        }
    }

    #[test]
    fn in_the_dark_the_first_key_only_shows_what_is_there() {
        let typed = gallery(Screen::Typing { about: About::Read, text: line("Gate x") });
        let to_save = [Key::Left, Key::Down, Key::Down, Key::Down, Key::Down];
        let shown = [
            gallery(Screen::Delete { about: About::Thing(BADGE), selected: 1 }),
            gallery(Screen::Update),
            gallery(Screen::Script { scroll: Scroll::default() }),
            typed.press(&to_save),
        ];
        // Down stops a badge in use.
        let badge = (gallery(Screen::Thing(BADGE)).press(&[Key::Ok]), Key::Down);
        for (shown, key) in shown.into_iter().map(|shown| (shown, Key::Ok)).chain([badge]) {
            let kind = |gallery: &Gallery| screen(gallery).map(std::mem::discriminant);
            let mut gallery = shown.after(40_000);
            let before = kind(&gallery);
            // Many people tap twice, and nobody reads that fast.
            for is_lit in [false, true] {
                assert!(kind(&gallery) == before && gallery.shell.is_lit() == is_lit, "{:?}", screen(&gallery));
                if is_lit && key != Key::Ok {
                    break;
                }
                gallery.down(key);
                gallery = gallery.after(50);
                gallery.up(key);
                gallery = gallery.after(90);
            }
            assert!(kind(&gallery) == before, "{:?}", screen(&gallery));
            assert!(kind(&gallery.after(700).press(&[key])) != before, "{before:?}");
        }
    }

    /// Who opens the gate does not look at the display, wherever the device knows it from.
    #[test]
    fn a_gate_that_was_just_heard_opens_in_the_dark_as_a_saved_one() {
        for screen in [Screen::Thing(GATE), Screen::Found { about: About::Signal(0), selected: 1 }] {
            let mut gallery = gallery(screen).after(40_000);
            gallery.down(Key::Ok);
            assert!(gallery.shell.may_send() && gallery.shell.command());
        }
    }

    /// Back is still down as OK goes down, and its end closes the panel.
    #[test]
    fn a_press_over_the_panel_deletes_nothing_under_it() {
        let mut gallery = gallery(Screen::Delete { about: About::Thing(BADGE), selected: 1 }).hold(Key::Back);
        gallery.down(Key::Back);
        gallery = gallery.after(50);
        gallery.down(Key::Ok);
        gallery = gallery.after(20);
        gallery.up(Key::Back);
        gallery.up(Key::Ok);
        assert!(matches!(screen(&gallery), Some(Screen::Delete { .. })));
        // Nor does the one right after it.
        assert!(matches!(screen(&gallery.after(100).press(&[Key::Ok])), Some(Screen::Delete { .. })));
    }

    #[test]
    fn a_script_is_stopped_with_ok_and_goes_on_only_after_a_pause() {
        let script = || gallery(Screen::Script { scroll: Scroll::default() }).after(300);
        let running = || script().press(&[Key::Ok]).after(1000);
        assert!(running().shell.may_send());
        let stopped = running().press(&[Key::Ok]);
        assert!(matches!(screen(&stopped), Some(Screen::Script { .. })) && !stopped.shell.may_send());
        for key in [Key::Back, Key::Right] {
            let paused = running().press(&[key]);
            assert!(matches!(screen(&paused), Some(Screen::Paused { .. })) && !paused.shell.may_send());
            assert!(paused.after(400).press(&[Key::Right]).shell.may_send());
            let ended = running().press(&[key]).after(400).press(&[Key::Ok]);
            assert!(matches!(screen(&ended), Some(Screen::Script { .. })) && !ended.shell.may_send());
        }
        // Right paused it, and its second tap does not begin it again. Neither does the one that lights the display.
        let paused = running().press(&[Key::Right]);
        assert!(!paused.after(100).press(&[Key::Right]).shell.may_send());
        let dark = running().press(&[Key::Right]).after(40_000).press(&[Key::Right]);
        assert!(dark.shell.is_lit() && !dark.shell.may_send());
        assert!(dark.after(800).press(&[Key::Right]).shell.may_send());
        // Leaving it keeps the place, and a key that only lights the display does not lose it.
        let paused = || running().press(&[Key::Back]);
        let dark = paused().after(40_000).press(&[Key::Ok]);
        assert!(matches!(screen(&dark), Some(Screen::Paused { .. })));
        assert!(matches!(screen(&dark.after(800).press(&[Key::Ok])), Some(Screen::Script { .. })));
        for left in [paused().after(100).press(&[Key::Back]), paused().after(40_000).press(&[Key::Back])] {
            assert!(matches!(screen(&left), Some(Screen::Home { .. })));
            let mut to_scripts = vec![Key::Right; TABS.len() - 2];
            to_scripts.extend([Key::Down; SCRIPTS]);
            to_scripts.push(Key::Ok);
            let found = left.after(800).press(&to_scripts).after(800);
            assert!(matches!(screen(&found), Some(Screen::Paused { .. })));
            let on = found.press(&[Key::Right]);
            assert!(matches!(screen(&on), Some(Screen::Running { percent: 1.. })) && on.shell.may_send());
            // Ended, its text is there, where Right only reads.
            let ended = on.after(400).press(&[Key::Ok]).after(800).press(&[Key::Right]);
            assert!(matches!(screen(&ended), Some(Screen::Script { .. })) && !ended.shell.may_send());
        }
        // The second half of a double tap neither stops it nor begins it again.
        assert!(script().press(&[Key::Ok]).after(100).press(&[Key::Ok]).shell.may_send());
        // However slow the first one was.
        for time in [490, 510, 1200] {
            let slow = |mut gallery: Gallery| {
                gallery.down(Key::Ok);
                let mut gallery = gallery.after(time);
                gallery.up(Key::Ok);
                gallery.after(100).press(&[Key::Ok])
            };
            assert!(slow(script()).shell.may_send() && !slow(running()).shell.may_send(), "{time}");
        }
        // Neither does another key on the way, or a slow tap that did not count.
        let ended = || running().press(&[Key::Ok]).after(100);
        assert!(!ended().press(&[Key::Up]).after(50).press(&[Key::Ok]).shell.may_send());
        for time in [50, 300, 650, 800] {
            let mut again = ended();
            again.down(Key::Ok);
            let mut again = again.after(time);
            again.up(Key::Ok);
            assert!(!again.after(100).press(&[Key::Ok]).shell.may_send(), "{time}");
        }
        for key in [Key::Right, Key::Ok] {
            let mut crossed = running();
            crossed.down(Key::Up);
            let mut crossed = crossed.after(50);
            crossed.down(key);
            let mut crossed = crossed.after(50);
            crossed.up(Key::Up);
            let mut crossed = crossed.after(900);
            crossed.up(key);
            assert!(!crossed.after(100).press(&[key]).shell.may_send(), "{key:?}");
        }
        // It ends for who saw at once that it is the wrong one.
        let hit = |gallery: Gallery, _| gallery.after(150).press(&[Key::Ok]);
        assert!(!(0..3).fold(script().press(&[Key::Ok]), hit).shell.may_send());
        // Who sees the wrong thing being typed hits OK again and again.
        for (key, pause) in
            [Key::Back, Key::Ok].into_iter().flat_map(|key| [60, 120, 250, 350, 500].map(|pause| (key, pause)))
        {
            let hit = |gallery: Gallery, _| {
                let gallery = gallery.after(pause).press(&[Key::Ok]);
                assert!(!gallery.shell.may_send(), "{key:?} {pause}");
                gallery
            };
            (0..8).fold(running().press(&[key]), hit);
        }
    }

    /// Someone goes through a list when the computer asks.
    #[test]
    fn a_login_is_not_accepted_by_a_press_for_something_else() {
        for (pause, is_allowed) in [(50, false), (600, false), (800, true)] {
            let asked = || gallery(Screen::Home { tab: 1 }).asked();
            // The mark of OK says whether there was time to read it.
            assert_eq!(asked().after(pause).shell.draw() == asked().after(2000).shell.draw(), is_allowed, "{pause}");
            let gallery = asked().after(pause).press(&[Key::Ok]);
            assert_eq!(matches!(screen(&gallery), Some(Screen::Allowed { is_login: true })), is_allowed, "{pause}");
        }
    }

    #[test]
    fn a_held_key_that_lights_the_display_allows_nothing() {
        let dark = gallery(Screen::Prompt).after(31_000);
        assert!(!dark.shell.is_lit());
        let lit = dark.hold(Key::Ok);
        assert!(lit.shell.is_lit() && matches!(screen(&lit), Some(Screen::Prompt)));
        assert!(matches!(screen(&lit.after(800).hold(Key::Ok)), Some(Screen::Allowed { .. })));
    }

    #[test]
    fn a_login_that_was_asked_for_twice_expires_once() {
        for turn in Turn::ALL {
            let mut home = gallery(Screen::Home { tab: 1 });
            home.shell.settings.turn = turn;
            let over = home.asked().after(500).asked().expired().after(3200);
            assert!(matches!(screen(&over), Some(Screen::Home { .. })) && over.shell.light().is_none(), "{turn:?}");
        }
    }

    #[test]
    fn how_a_login_ended_does_not_come_back_after_the_next_one() {
        let allowed = || gallery(Screen::Home { tab: 1 }).asked().after(1000).press(&[Key::Ok]).after(500);
        assert!(matches!(screen(&allowed()), Some(Screen::Allowed { .. })));
        let refused = allowed().asked().after(1000).press(&[Key::Back]);
        assert!(matches!(screen(&refused), Some(Screen::Home { .. })));
        let expired = allowed().asked().after(1000).expired().after(500);
        assert!(matches!(screen(&expired), Some(Screen::Expired)));
        let over = expired.asked().after(1000).expired().after(2500);
        assert!(matches!(screen(&over), Some(Screen::Home { .. })));
    }

    #[test]
    fn a_thumb_that_touches_an_arrow_does_not_end_a_hold() {
        const ARROWS: [Key; 4] = [Key::Up, Key::Down, Key::Left, Key::Right];
        let brushed = |screen, turn, brush, time: u32| {
            let mut gallery = gallery(screen);
            gallery.shell.settings.turn = turn;
            gallery = gallery.after(1000);
            gallery.down(Key::Ok);
            gallery = gallery.after(time);
            gallery.down(brush);
            gallery = gallery.after(50);
            gallery.up(brush);
            gallery.after(HOLD - time)
        };
        for (turn, brush) in Turn::ALL.into_iter().flat_map(|turn| ARROWS.map(|brush| (turn, brush))) {
            for time in [20, 200, 440] {
                let gate = brushed(Screen::Home { tab: 1 }, turn, brush, time);
                assert!(gate.shell.may_send(), "{turn:?} {brush:?} {time}");
                let allowed = brushed(Screen::Prompt, turn, brush, time);
                assert!(matches!(screen(&allowed), Some(Screen::Allowed { .. })), "{turn:?} {brush:?} {time}");
            }
        }
    }

    /// The way out only helps who knows that nothing is done yet.
    #[test]
    fn the_finger_is_seen_on_what_is_done_as_it_comes_up() {
        let name = || Screen::Typing { about: About::Read, text: line("Gate x") };
        let asking = [Screen::Login, Screen::Update, Screen::Script { scroll: Scroll::default() }]
            .map(|asking| gallery(asking).after(2000))
            .into_iter()
            .chain([gallery(Screen::Delete { about: About::Thing(GATE), selected: 1 }).after(2000)])
            .chain([gallery(name())
                .after(400)
                .press(&[Key::Left, Key::Down, Key::Down, Key::Down, Key::Down])
                .after(1000)]);
        for mut asking in asking {
            let (before, what) = (asking.draw(), screen(&asking).map(discriminant));
            asking.down(Key::Ok);
            assert!(asking.draw() != before, "{:?}", screen(&asking));
            asking = asking.after(2000);
            assert_eq!(screen(&asking).map(discriminant), what);
            asking.up(Key::Ok);
            assert!(screen(&asking).map(discriminant) != what);
        }
    }

    /// The person goes by the marks, so the display has them as soon as they are true.
    #[test]
    fn the_marks_on_the_display_are_never_late() {
        let mut login = gallery(Screen::Login);
        let mut shown = login.shell.picture().cloned();
        for step in 0..200 {
            match step {
                100 => login.down(Key::Ok),
                150 => login.down(Key::Down),
                _ => {}
            }
            shown = login.shell.picture().cloned().or(shown);
            assert!(shown.as_ref() == Some(&login.draw()), "{step}");
            login.now += 10;
            login.shell.tick(login.now);
        }
    }

    #[test]
    fn right_goes_on_with_a_script_as_it_comes_up() {
        let mut paused = gallery(Screen::Paused { percent: 40 }).after(1000);
        paused.down(Key::Right);
        paused = paused.after(1000);
        assert!(matches!(screen(&paused), Some(Screen::Paused { .. })));
        paused.up(Key::Right);
        assert!(matches!(screen(&paused), Some(Screen::Running { .. })) && paused.shell.may_send());
    }

    /// Two thumbs type faster than one, and the one on OK is often the last to come up.
    #[test]
    fn an_arrow_under_a_short_ok_counts_and_under_a_long_one_does_not() {
        for turn in Turn::ALL {
            let start = || {
                let mut typing = gallery(Screen::Typing { about: About::Read, text: line("Port") });
                typing.shell.settings.turn = turn;
                typing.after(1000)
            };
            let typed = |time| {
                let mut typing = start();
                typing.down(Key::Ok);
                typing = typing.after(40);
                typing.down(turn.pressed(Key::Right));
                typing = typing.after(60);
                typing.up(turn.pressed(Key::Right));
                typing = typing.after(time);
                typing.up(Key::Ok);
                typing.after(100).draw()
            };
            let is_same = |one: Frame, other: Gallery| one.strips().eq(other.after(100).draw().strips());
            assert!(is_same(typed(40), start().press(&[Key::Ok, Key::Right])));
            assert!(is_same(typed(HOLD), start().hold(Key::Ok)));
        }
    }

    /// Who knows the way by heart does not wait for the last key to come up.
    #[test]
    fn a_quick_thumb_gets_from_a_gate_to_its_details() {
        for (start, turn) in [Screen::Home { tab: 1 }, Screen::Thing(GATE)]
            .into_iter()
            .flat_map(|at| Turn::ALL.map(|turn| (at.clone(), turn)))
        {
            let mut gate = gallery(start);
            gate.shell.settings.turn = turn;
            gate = gate.after(1000);
            gate.down(Key::Ok);
            gate = gate.after(60);
            gate.down(turn.pressed(Key::Down));
            gate = gate.after(40);
            gate.up(Key::Ok);
            gate.up(turn.pressed(Key::Down));
            gate = gate.after(50);
            assert!(matches!(screen(&gate), Some(Screen::Facts { .. })), "{turn:?} {:?}", screen(&gate));
        }
    }

    #[test]
    fn a_key_that_comes_up_in_the_dark_gives_the_time_to_read_too() {
        let mut dark = gallery(Screen::Home { tab: 1 });
        dark.shell.settings.lock_after = None;
        dark.down(Key::Up);
        dark = dark.asked().after(60_000);
        while dark.shell.is_lit() {
            dark = dark.after(1000);
        }
        dark.up(Key::Up);
        assert!(dark.shell.is_lit());
        assert!(matches!(screen(&dark.after(10).press(&[Key::Ok])), Some(Screen::Login)));
    }

    /// Right may still be too soon to go on with it, and it is the way out all the same.
    #[test]
    fn a_key_that_does_nothing_yet_still_takes_ok_back() {
        for turn in Turn::ALL {
            let mut paused = gallery(Screen::Paused { percent: 40 });
            paused.shell.settings.turn = turn;
            let [right, ok] = [Key::Right, Key::Ok].map(|key| turn.pressed(key));
            paused = paused.after(1000).press(&[Key::Right]).after(1000);
            assert!(matches!(screen(&paused), Some(Screen::Running { .. })), "{turn:?}");
            paused.down(right);
            paused = paused.after(400);
            paused.up(right);
            paused = paused.after(50);
            paused.down(ok);
            paused = paused.after(60);
            paused.down(right);
            paused.up(right);
            paused.up(ok);
            assert!(matches!(screen(&paused.after(1000)), Some(Screen::Paused { .. })), "{turn:?}");
        }
    }

    /// A thumb on OK touches Right. The script that the person wanted to end does not go on because of it.
    #[test]
    fn the_way_out_of_what_cannot_be_taken_back_is_not_the_way_into_more_of_it() {
        for (turn, keys) in Turn::ALL.into_iter().flat_map(|turn| {
            [[Key::Ok, Key::Right], [Key::Right, Key::Ok]].map(|keys| (turn, keys.map(|key| turn.pressed(key))))
        }) {
            for (gap, last) in [20, 200].into_iter().flat_map(|gap| [0, 1].map(|last| (gap, last))) {
                let mut paused = gallery(Screen::Paused { percent: 40 });
                paused.shell.settings.turn = turn;
                paused = paused.after(1000);
                paused.down(keys[0]);
                paused = paused.after(gap);
                paused.down(keys[1]);
                paused = paused.after(gap);
                paused.up(keys[1 - last]);
                paused.up(keys[last]);
                paused = paused.after(1000);
                assert!(matches!(screen(&paused), Some(Screen::Paused { .. })), "{turn:?} {keys:?} {gap} {last}");
                assert!(matches!(screen(&paused.press(&[Key::Ok])), Some(Screen::Script { .. })));
            }
        }
    }

    #[test]
    fn what_came_back_under_the_finger_has_to_be_asked_for_again() {
        let mut deleting = gallery(Screen::Delete { about: About::Thing(BADGE), selected: 1 }).after(1000);
        deleting.down(Key::Ok);
        for thing in [GATE, BADGE] {
            deleting = deleting.after(50).happened(|flows| {
                let Some(Screen::Delete { about, .. }) = flows.stack.last_mut() else { return Change::Stay };
                *about = About::Thing(thing);
                Change::Moved
            });
        }
        deleting = deleting.after(50);
        deleting.up(Key::Ok);
        assert!(matches!(screen(&deleting), Some(Screen::Delete { .. })));
        assert!(matches!(screen(&deleting.after(500).press(&[Key::Ok])), Some(Screen::Deleted { .. })));
    }

    /// Who corrects a name goes on before the last OK is up.
    #[test]
    fn a_quick_thumb_erases_a_letter_and_goes_on() {
        let typing = gallery(Screen::Typing { about: About::Read, text: line("Gate x") }).after(400);
        let mut typing = typing.press(&[Key::Left, Key::Down]).after(400);
        let (before, picture) = (typing.shell.app().keyboard.text().chars().count(), typing.draw());
        typing.down(Key::Ok);
        typing = typing.after(60);
        typing.down(Key::Up);
        typing.up(Key::Ok);
        typing = typing.after(20);
        assert_eq!(typing.shell.app().keyboard.text().chars().count(), before - 1);
        assert!(typing.draw().takes() != picture.takes());
    }

    #[test]
    fn back_is_the_way_out_while_ok_is_still_down() {
        for (asking, turn) in [Screen::Login, Screen::Delete { about: About::Thing(GATE), selected: 1 }]
            .into_iter()
            .flat_map(|asking| Turn::ALL.map(|turn| (asking.clone(), turn)))
        {
            let mut gallery = gallery(Screen::Home { tab: 1 }).after(100);
            gallery.shell.settings.turn = turn;
            gallery = gallery.happened(|flows| {
                flows.open(asking.clone());
                Change::Opened
            });
            gallery = gallery.after(1000);
            gallery.down(Key::Ok);
            gallery = gallery.after(100);
            gallery.down(Key::Back);
            gallery = gallery.after(100);
            gallery.up(Key::Ok);
            assert_eq!(screen(&gallery).map(discriminant), Some(discriminant(&asking)), "{turn:?} {asking:?}");
            gallery.up(Key::Back);
            assert!(matches!(screen(&gallery), Some(Screen::Home { .. })), "{turn:?} {asking:?}");
        }
    }

    /// Whoever sends goes by the shell alone.
    #[test]
    fn nothing_is_sent_from_the_moment_that_back_goes_down() {
        let script = || gallery(Screen::Script { scroll: Scroll::default() }).after(1000);
        let badge = || gallery(Screen::Home { tab: 1 }).press(&[Key::Down]).after(400);
        for sending in [script(), badge()] {
            let mut sending = sending.press(&[Key::Ok]).after(1000);
            assert!(sending.shell.may_send() && sending.shell.light() == Some(Color::Purple));
            sending.down(Key::Back);
            for _ in 0..80 {
                assert!(!sending.shell.may_send() && sending.shell.light() != Some(Color::Purple));
                sending = sending.after(10);
            }
        }
    }

    #[test]
    fn a_held_key_that_lights_the_display_loses_nothing() {
        let typed = |gallery: &Gallery| gallery.shell.app().keyboard.text().to_owned();
        for turn in Turn::ALL {
            let mut typing = gallery(Screen::Typing { about: About::Read, text: Line::default() });
            typing.shell.settings.turn = turn;
            let mut typing = typing.after(300).press(&[Key::Ok, Key::Ok, Key::Ok]);
            let text = typed(&typing);
            // Wherever it is in this orientation: beside the letters, or under them.
            typing = match turn {
                Turn::Portrait => typing.press(&[Key::Up, Key::Up, Key::Up, Key::Up, Key::Right]),
                _ => typing.press(&[Key::Left, Key::Down]),
            };
            let dark = typing.after(35_000);
            assert!(!dark.shell.is_lit());
            let lit = dark.hold(Key::Ok);
            assert!(lit.shell.is_lit() && typed(&lit) == text, "{turn:?}");
            // Taps take their letters away at once.
            assert_eq!(typed(&lit.press(&[Key::Ok, Key::Ok])).len(), 1, "{turn:?}");
        }
        let panel = || gallery(Screen::Home { tab: 1 }).hold(Key::Back).press(&[Key::Down; 3]);
        for (time, is_off) in [(35_000, false), (800, true)] {
            assert_eq!(panel().after(time).hold(Key::Ok).after(1000).shell.is_off(), is_off, "{time}");
        }
    }

    #[test]
    fn a_name_that_was_begun_is_there_again_after_another_one() {
        let typing = |gallery: Gallery, thing: Thing| {
            let text = gallery.shell.app().name_of(About::Thing(thing), Language::English);
            gallery.happened(|flows| {
                flows.open(Screen::Typing { about: About::Thing(thing), text });
                Change::Opened
            })
        };
        let begun = typing(gallery(Screen::Home { tab: 1 }), GATE).after(300).press(&[Key::Ok]);
        let text = begun.shell.app().keyboard.text().to_owned();
        let other = typing(begun.press(&[Key::Back]), BADGE).after(300).press(&[Key::Back]);
        assert_eq!(typing(other, GATE).shell.app().keyboard.text(), text);
    }

    #[test]
    fn no_key_that_lights_the_display_leads_to_a_login() {
        for key in [Key::Up, Key::Down, Key::Left, Key::Right, Key::Ok] {
            let lit = || gallery(Screen::Home { tab: 1 }).asked().after(40_000).press(&[key]);
            for (pause, is_allowed) in [(100, false), (800, true)] {
                let gallery = lit().after(pause).press(&[Key::Ok]);
                let is_login = matches!(screen(&gallery), Some(Screen::Allowed { is_login: true }));
                assert_eq!(is_login, is_allowed, "{key:?} {pause}");
            }
        }
    }

    #[test]
    fn a_badge_shows_its_details_only_after_it_stopped() {
        let used = gallery(Screen::Home { tab: 1 }).press(&[Key::Down, Key::Ok]);
        assert!(used.shell.may_send());
        assert!(matches!(screen(&used.press(&[Key::Back])), Some(Screen::Home { .. })));
        let facts = gallery(Screen::Home { tab: 1 }).press(&[Key::Down, Key::Ok, Key::Down]);
        assert!(matches!(screen(&facts), Some(Screen::Facts { .. })) && !facts.shell.may_send());
        assert!(matches!(screen(&facts.press(&[Key::Back])), Some(Screen::Thing(BADGE))));
    }

    #[test]
    fn nothing_stops_an_update_halfway() {
        let mut gallery = gallery(Screen::Updating { percent: COPIED }).asked();
        for key in [Key::Ok, Key::Back, Key::Down] {
            gallery.down(key);
            gallery = gallery.after(700);
            gallery.up(key);
        }
        gallery.shell.lock();
        assert!(matches!(screen(&gallery), Some(Screen::Updating { .. })) && !gallery.shell.is_locked());
        // It starts again with the new version, and is as locked as after any start.
        let updated = gallery.after(6000);
        assert!(matches!(screen(&updated), Some(Screen::Updated)) && updated.shell.is_locked());
        // It does not begin without the battery to end it.
        for (battery, is_charging, begins) in [(20, false, false), (20, true, true), (80, false, true)] {
            let update = self::gallery(Screen::Update).happened(|flows| {
                (flows.battery, flows.is_charging) = (battery, is_charging);
                Change::Moved
            });
            let update = update.after(400).press(&[Key::Ok]);
            assert_eq!(matches!(screen(&update), Some(Screen::Updating { .. })), begins, "{battery}");
        }
        // Until then it can be stopped, also when the time for it is over while the key is down.
        for (time, held) in [5500, 5800, 5940, 5990].into_iter().flat_map(|time| [100, 600].map(|held| (time, held))) {
            let mut copying = self::gallery(Screen::Updating { percent: 0 }).after(time);
            assert!(matches!(screen(&copying), Some(Screen::Updating { percent: 0..COPIED })), "{time}");
            copying.down(Key::Back);
            let mut copying = copying.after(held);
            copying.up(Key::Back);
            assert!(!matches!(screen(&copying), Some(Screen::Updating { .. })), "{time} {held}");
        }
        // Another key ended that of Back, which is still down over what the question was over.
        let mut under = self::gallery(Screen::Updating { percent: 50 }).asked().after(800);
        under.down(Key::Back);
        under.down(Key::Right);
        under.up(Key::Right);
        let mut under = under.after(10_000);
        assert!(matches!(screen(&under), Some(Screen::Updating { percent: 50..COPIED })));
        under.up(Key::Back);
        assert!(matches!(screen(&under.after(3000)), Some(Screen::Updating { percent: COPIED.. })));
        // Who asks to log in just then is not in the way, and is heard right after.
        let mut copying = self::gallery(Screen::Updating { percent: 0 }).after(1000);
        copying.down(Key::Back);
        let mut copying = copying.asked().after(100);
        assert!(matches!(screen(&copying), Some(Screen::Updating { .. })));
        copying.up(Key::Back);
        let asked = copying.after(100);
        assert!(matches!(screen(&asked), Some(Screen::Login)));
        assert!(!matches!(screen(&asked.after(800).press(&[Key::Ok]).after(3000)), Some(Screen::Updating { .. })));
    }

    #[test]
    fn turning_it_off_and_on_again_does_not_open_it() {
        let mut gallery = gallery(Screen::Home { tab: 1 }).hold(Key::Back).press(&[Key::Down; 3]);
        assert!(!gallery.shell.is_off());
        gallery = gallery.press(&[Key::Ok]).after(2000);
        assert!(!gallery.shell.is_off(), "a press is not enough");
        let still = gallery.draw();
        gallery = gallery.press(&[Key::Ok]);
        assert!(gallery.draw() != still, "the mark says that it has to be held");
        gallery = gallery.after(1000);
        gallery = gallery.hold(Key::Ok).after(600);
        assert!(gallery.shell.is_off());
        gallery.down(Key::Back);
        gallery.up(Key::Back);
        gallery = gallery.after(100);
        let start = gallery.draw();
        gallery.down(Key::Down);
        gallery.up(Key::Down);
        assert!(gallery.shell.is_locked() && gallery.draw() != start, "a key goes on from the start");
        // Back goes on to the passcode as well.
        let lock = gallery.draw();
        gallery.start_up();
        gallery.down(Key::Back);
        gallery.up(Key::Back);
        assert!(gallery.shell.is_locked() && gallery.draw() != lock);
    }

    #[test]
    fn who_skips_the_start_goes_on_at_once() {
        for (is_skipped, wait) in [(true, 200), (false, 1530)] {
            let mut gallery = gallery(Screen::Home { tab: 1 });
            gallery.shell.settings.code = None;
            gallery.start_up();
            gallery = gallery.after(wait);
            for key in [Key::Back, Key::Ok].into_iter().skip(usize::from(!is_skipped)) {
                gallery.down(key);
                gallery = gallery.after(50);
                gallery.up(key);
                gallery = gallery.after(50);
            }
            assert_eq!(matches!(screen(&gallery), Some(Screen::Thing(GATE))), is_skipped);
        }
    }

    /// A no is silent, because the person chose it.
    #[test]
    fn a_question_that_is_over_says_how() {
        let home = || gallery(Screen::Home { tab: 1 });
        let answers = [
            home().asked().after(800).press(&[Key::Ok]),
            home().asked().expired(),
            home().asked().after(400).press(&[Key::Back]),
        ];
        let [yes, late, no] = answers.each_ref().map(Gallery::draw);
        assert!(yes != late && yes != no && late != no);
        assert!(answers.into_iter().all(|gallery| gallery.after(3000).draw() == home().after(3000).draw()));
        // It came and went in a pocket, and nothing waits there.
        let pocket = home().locked().asked().expired();
        assert!(pocket.draw() == home().locked().draw());
    }

    #[test]
    fn a_key_that_turns_the_tv_off_does_it_once() {
        for (layer, key, is_again) in
            [(Layer::More, Key::Up, false), (Layer::Volume, Key::Up, true), (Layer::Arrows, Key::Down, true)]
        {
            let mut tv = gallery(Screen::Tv { thing: TV, layer, next: None, pressed: None, is_sending: false });
            tv.down(key);
            let mut count = u32::from(tv.shell.command());
            for _ in 0..200 {
                tv = tv.after(10);
                count += u32::from(tv.shell.command());
            }
            assert!(count > 0 && (count > 1) == is_again, "{layer:?} {key:?}: {count}");
        }
    }

    #[test]
    fn a_hold_that_began_on_the_panel_does_not_clear_a_name() {
        let mut gallery = gallery(Screen::Typing { about: About::Thing(GATE), text: line("Portão 2") })
            .press(&[Key::Left, Key::Down])
            .hold(Key::Back);
        gallery.down(Key::Back);
        gallery = gallery.after(60);
        gallery.down(Key::Ok);
        gallery.up(Key::Back);
        assert_eq!(gallery.after(1000).shell.app().keyboard.text(), "Portão 2");
        let clears = self::gallery(Screen::Typing { about: About::Thing(GATE), text: line("Portão 2") })
            .press(&[Key::Left, Key::Down])
            .after(300)
            .hold(Key::Ok);
        assert_eq!(clears.shell.app().keyboard.text(), "");
    }

    /// Uses the keys as a child would.
    struct Child {
        random: u32,
    }

    impl Child {
        /// A simple generator, so that a failure comes again (Numerical Recipes).
        fn pick(&mut self, below: u32) -> u32 {
            self.random = self.random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (self.random >> 16) % below
        }

        fn play<A: App>(&mut self, mut shell: Shell<A>, name: impl Fn(&A) -> String) {
            const KEYS: [Key; 6] = [Key::Up, Key::Down, Key::Left, Key::Right, Key::Ok, Key::Back];
            let mut now = 0;
            let mut wait = |shell: &mut Shell<A>, milliseconds: u32| {
                for _ in 0..milliseconds / 10 {
                    now += 10;
                    shell.tick(now);
                    shell.picture();
                }
                now
            };
            for _ in 0..200 {
                let key = KEYS[self.pick(6) as usize];
                let now = wait(&mut shell, 10 * self.pick(40));
                shell.down(key, now);
                let now = wait(&mut shell, [50, 600][usize::from(self.pick(4) == 0)]);
                shell.up(key, now);
                assert!(shell.draw().fit() < Fit::Broken, "{}", name(shell.app()));
            }
        }
    }

    /// A pose has one row selected, and another one may have longer words.
    #[test]
    fn the_words_of_every_row_fit_when_it_is_selected() {
        const MOST: usize = 9;
        for turn in Turn::ALL {
            for language in Language::ALL {
                for (name, pose) in poses::SCREENS {
                    let mut gallery = pose(Gallery::new(turn, language));
                    for row in 0..MOST {
                        assert!(gallery.draw().fit() < Fit::Broken, "{name} {turn:?} {language:?}, {row} rows down");
                        gallery = gallery.press(&[Key::Down]).after(300);
                    }
                }
            }
        }
    }

    /// Nothing that was found is lost by leaving, and nobody has to look for where they were.
    #[test]
    fn a_thing_goes_from_found_to_deleted() {
        let home = |gallery: &Gallery| matches!(screen(gallery), Some(Screen::Home { .. }));
        let kept = [Key::Left, Key::Up, Key::Ok];
        let live = || gallery(Screen::Live { selected: 0, count: 2, is_on: true }).press(&[Key::Back]);

        // What was left before its end goes on from there.
        let stopped = gallery(Screen::Reading { parts: 15 }).press(&[Key::Back, Key::Back]);
        assert!(home(&stopped));
        assert!(matches!(screen(&stopped.press(&kept)), Some(Screen::Stopped { parts: 15 })));

        let card = gallery(Screen::Found { about: About::Read, selected: 0 }).press(&[Key::Back]).after(3000);
        assert!(home(&card));
        let card = card.press(&kept);
        assert!(card.shell.light().is_none(), "it is no news");
        // It is saved as the first name there is, and home is on it.
        let card = card.after(400).press_slowly(&[Key::Ok, Key::Ok]);
        assert!(matches!(screen(&card), Some(Screen::Saved { is_new: true, .. })));
        let card = card.after(2000);
        let flows = card.shell.app();
        assert!(matches!(screen(&card), Some(Screen::Home { tab: 3 })) && flows.selected[3] == CARDS.len());
        assert!(flows.kept.is_empty());
        // One that was left halfway does not take the place of one that is whole.
        let whole = gallery(Screen::Found { about: About::Read, selected: 0 });
        let whole = whole.press(&[Key::Back, Key::Left, Key::Ok]).after(3000);
        let halfway = whole.press(&[Key::Back, Key::Back]);
        assert!(matches!(halfway.shell.app().kept[..], [Kept::Card, Kept::Parts(_)]));

        let spectrum = gallery(Screen::Spectrum { is_on: true, is_used: false }).press(&[Key::Back, Key::Back]);
        assert!(home(&spectrum));
        let spectrum = spectrum.press(&kept);
        assert!(matches!(screen(&spectrum), Some(Screen::Spectrum { is_on: false, .. })));
        // Once someone listened on it, it does not wait any more.
        assert!(spectrum.press(&[Key::Ok, Key::Back, Key::Back]).shell.app().kept.is_empty());

        // There are more signals to save, and those that were are marked.
        assert!(matches!(screen(&live().press(&[Key::Back]).press(&kept)), Some(Screen::Live { count: 2, .. })));
        let first = live().press_slowly(&[Key::Ok; 3]).after(2000);
        assert!(matches!(screen(&first), Some(Screen::Live { .. })) && first.shell.app().saved_as(0).is_some());
        // Its row is the thing now, which nobody can save twice.
        let again = live().press_slowly(&[Key::Ok; 3]).after(2000).press(&[Key::Ok]);
        assert!(matches!(screen(&again), Some(Screen::Thing(Thing { heard: Some(0), .. }))));
        let both = first.press_slowly(&[Key::Down, Key::Ok, Key::Ok, Key::Ok]).after(2000).press(&[Key::Back]);
        assert!(home(&both) && both.shell.app().kept.is_empty());
        // The first name there is was accepted twice, and the person has to tell them apart.
        let flows = both.shell.app();
        let names = flows.remotes[REMOTES.len()..].iter();
        let names: Vec<_> = names.map(|thing| flows.name_of(About::Thing(*thing), Language::English)).collect();
        assert_eq!(names, ["Garage", "Garage 2"].map(line));
        // What is heard another time has nothing to do with what waits from before.
        let again = live().press(&[Key::Back, Key::Left, Key::Down, Key::Down, Key::Ok]).after(2200);
        let again = again.press_slowly(&[Key::Ok; 3]).after(1400).press(&[Key::Back, Key::Back]);
        assert!(again.shell.app().kept.is_empty(), "{:?}", screen(&again));
        // Remotes come from more than one place, and the empty tab brings the person to them.
        let mut empty = gallery(Screen::Home { tab: 2 });
        empty = empty.happened(|flows| {
            flows.remotes.clear();
            Change::Moved
        });
        let reading = empty.after(300).press(&[Key::Ok]);
        assert!(matches!(screen(&reading), Some(Screen::Home { tab: 0 })) && reading.shell.app().selected[0] == 1);
        // The panel comes over "Saved", and there is nothing going on under it.
        let covered = gallery(Screen::Live { selected: 0, count: 1, is_on: true }).press_slowly(&[Key::Ok; 3]);
        let covered = covered.hold(Key::Back);
        assert!(covered.shell.light().is_none() && matches!(screen(&covered), Some(Screen::Live { is_on: false, .. })));
        // The first one there can be sent as it is.
        let mut sending = live().press(&[Key::Ok, Key::Down]);
        sending.down(Key::Ok);
        assert!(sending.after(600).shell.may_send());

        // From the row of the thing, through its details, to what can be done with it.
        let to_edit = [Key::Ok, Key::Down, Key::Ok];
        let deleted = card.press(&to_edit).press(&[Key::Up, Key::Ok, Key::Down]).after(300).hold(Key::Ok);
        assert!(matches!(screen(&deleted), Some(Screen::Deleted { .. })) && deleted.shell.light().is_some());
        let deleted = deleted.after(2000);
        assert!(matches!(screen(&deleted), Some(Screen::Home { tab: 3 })));
        assert_eq!(deleted.shell.app().cards, CARDS);
    }

    #[test]
    fn files_that_are_deleted_leave_the_person_where_they_were() {
        let to_edit = [Key::Ok, Key::Down, Key::Ok];
        let mut files = gallery(Screen::Files { selected: 141 });
        for count in 1..=3 {
            files = files.press(&to_edit).press(&[Key::Up, Key::Ok, Key::Down]).after(300).hold(Key::Ok).after(2000);
            assert!(matches!(screen(&files), Some(Screen::Files { selected: 141 })));
            assert_eq!(files.shell.app().files[141].number, Some(142 + count));
        }
        // The keyboard begins with the name, and one letter more goes at its end.
        let save = [Key::Ok, Key::Left, Key::Down, Key::Down, Key::Down, Key::Down, Key::Ok];
        let renamed = files.press(&to_edit).press(&[Key::Ok]).after(400).press(&save);
        assert!(matches!(screen(&renamed), Some(Screen::Saved { is_new: false, .. })));
        let renamed = renamed.after(2000);
        let Some(Screen::Facts { about, .. }) = screen(&renamed) else { panic!("it is not where it was") };
        assert_eq!(renamed.shell.app().name_of(*about, Language::English).as_str(), "Remote 145a");
    }

    #[test]
    fn a_new_name_is_free_in_both_languages() {
        let gallery = gallery(Screen::Home { tab: 1 });
        let flows = gallery.shell.app();
        assert_eq!(flows.free_name("água da piscina", About::Read), line("água da piscina 2"));
        assert_eq!(flows.free_name("Pool cover", About::Thing(WATER)), line("Pool cover"));
        let long = "Portão da garagem do outro lad";
        assert_eq!(flows.free_name("Controle 142", About::Read), line("Controle 142 2"));
        assert_eq!(flows.free_name("princeton 3f02", About::Read), line("princeton 3f02 2"));
        assert_eq!(flows.free_name("Princeton 3F02", About::Signal(1)), line("Princeton 3F02"));
        let mut renamed = gallery;
        renamed = renamed.happened(|flows| {
            flows.rename(About::Thing(GATE), line(long));
            Change::Moved
        });
        assert_eq!(renamed.shell.app().free_name(long, About::Read), line("Portão da garagem do outro lad 2"));
    }

    #[test]
    fn the_person_sees_the_number_of_a_typed_name_before_it_is_saved() {
        let save = [Key::Left, Key::Down, Key::Down, Key::Down, Key::Down, Key::Ok];
        let typed = gallery(Screen::Typing { about: About::Read, text: line("Gate") }).after(300).press(&save);
        assert!(matches!(screen(&typed), Some(Screen::Typing { .. })));
        assert_eq!(typed.shell.app().keyboard.text(), "Gate 2");
        // "Name in use" is there until the next key.
        assert!(
            typed.draw()
                != gallery(Screen::Typing { about: About::Read, text: line("Gate 2") }).press(&save[..5]).draw()
        );
        // Nobody has read it when the second half of a double tap begins, however late that one ends.
        let mut typed = typed.after(200);
        typed.down(Key::Ok);
        let mut typed = typed.after(200);
        typed.up(Key::Ok);
        assert!(matches!(screen(&typed), Some(Screen::Typing { .. })));
        let saved = typed.after(300).press(&[Key::Ok]);
        let Some(Screen::Saved { about, .. }) = screen(&saved) else { panic!("it is not saved") };
        assert_eq!(saved.shell.app().name_of(*about, Language::English), line("Gate 2"));
    }

    #[test]
    fn the_row_that_takes_the_place_of_the_last_one_opens() {
        let delete = [Key::Ok, Key::Down, Key::Ok, Key::Up, Key::Ok, Key::Down];
        let files = gallery(Screen::Files { selected: FILES - 1 }).press(&delete).after(300).hold(Key::Ok).after(2000);
        let opened = files.press(&[Key::Ok]);
        assert!(matches!(screen(&opened), Some(Screen::Thing(file)) if file.number == Some(FILES - 1)));
    }

    /// The person cannot tell yet which one it is, so nothing answers as if it had been sent.
    #[test]
    fn a_remote_does_not_answer_while_its_name_goes_by() {
        let name = "Television of the living room, upstairs, beside the window";
        let long = thing(name, name, Icon::Tv, Kind::Tv);
        for key in [Key::Up, Key::Down, Key::Left, Key::Right, Key::Ok] {
            let remote = Screen::Tv { thing: long, layer: Layer::Arrows, next: None, pressed: None, is_sending: false };
            let mut early = gallery(remote);
            let is_command = commands(&mut early, key);
            // Nor does it begin again with the name, however slow the press is.
            let all = Screen::Buttons { thing: long, selected: 0, sent: Sent::Nothing };
            let slow = (0..8).fold(gallery(all).hold(Key::Ok), |slow, _| slow.after(500).hold(Key::Ok));
            assert!(matches!(screen(&slow), Some(Screen::Buttons { sent: Sent::Done, .. })));
            assert!(!is_command && matches!(screen(&early), Some(Screen::Tv { pressed: None, .. })));
            assert!(commands(&mut early.after(20_000), key), "{key:?}");
        }
    }

    #[test]
    fn no_way_through_it_leads_to_words_that_cannot_be_read() {
        let mut child = Child { random: 1 };
        for turn in Turn::ALL {
            for language in Language::ALL {
                let mut shell = Gallery::new(turn, language).shell;
                // Nobody finds a passcode like this.
                shell.settings.code = None;
                child.play(shell, |flows| format!("{:?}", flows.stack.last()));
                let settings = Settings {
                    language,
                    turn,
                    sideways: Turn::Landscape,
                    sound: Some(true),
                    code: None,
                    lock_after: LOCKS[0],
                };
                child.play(Shell::new(System::new(), settings), |_| "a screen of the system".to_owned());
            }
        }
    }
}
