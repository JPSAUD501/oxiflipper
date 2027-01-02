// SPDX-License-Identifier: GPL-3.0-only

//! The design system at work, with things that do not exist. Nothing here reads, sends or saves: it is where a piece is
//! seen in use, in both ways to hold the device, before a real screen needs it.

#![forbid(unsafe_code)]

use std::mem::discriminant;

use oxiflipper_design::{
    Alphabet, Dial, Frame, HOLD, Icon, Key, Keyboard, Line, Scroll, Signal, Text, Touch, Turn, Typing, free_name,
    is_same_name, leap, step, within,
};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_ui::{
    App, Change, Code, Condition, Date, Device, End, Favorites, Has, Language, Nature, Needs, NoWork, Posed as _, Says,
    Settings, Shell, Shown, Spot, Work, settings::LockAfter,
};

mod acts;
mod child;
mod draw;
mod glides;
mod guests;
mod passages;
mod pieces;
mod poses;
mod scenes;
mod shapes;

pub use acts::{ACTS, Scene};
pub use child::Child;
use draw::Drawing;
pub use glides::{GLIDES, MOMENTS};
pub use passages::{PASSAGES, PICTURES, Passage};
pub use pieces::PIECES;
pub use poses::{EXTREMES, Extreme, MOTIONS, Pose, SCREENS};
pub use scenes::{Played, SCENES};
pub use shapes::{MOVING, SHAPES};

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
const PROJECTOR: Thing = thing("Projector", "Projetor", Icon::Projector, Kind::Tv);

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
const LOCKS: [LockAfter; 3] = [LockAfter::Minute, LockAfter::Minutes5, LockAfter::Never];
/// How many digits the number of a card has.
const UIDS: [usize; 2] = [8, 14];
const TABS: [Icon; 5] = [Icon::Read, Icon::Star, Icon::Remote, Icon::Card, Icon::All];

/// What a screen of facts is about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum About {
    /// A card that was read, and not saved.
    Read,
    /// One of `HEARD`, and not saved.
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
    /// What the person sees.
    display: Frame,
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
        let settings = Settings { sound: Some(true), code: Code::new(&PASSCODE), ..Settings::new(language, turn) };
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
        shell.has = Has { volume: true, light: true, bluetooth: true, turn_off: true };
        shell.condition = Some(Condition {
            time: Text::of("14:32"),
            seconds: 8,
            date: Some(Date { weekday: 5, day: 25, month: 12 }),
            battery: Some(78),
            name: Text::of("Tuca"),
            ..Condition::default()
        });
        Self { shell, display: Frame::new(), now: 0, late: None }
    }

    /// Presses keys one after the other, named as the person sees them.
    pub fn press(mut self, keys: &[Key]) -> Self {
        keys.iter().for_each(|key| self.tap(*key));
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

    /// One of these comes by itself, and the person has the time to see it.
    fn comes(mut self, guest: &'static guests::Made) -> Self {
        self.arrives(guest);
        self.after(1000)
    }

    fn arrives(&mut self, guest: &'static guests::Made) {
        let number = self.shell.come(guest.scene());
        assert!(number.is_ok(), "there is no room for it");
    }

    /// The key as the person sees it, before any time goes by.
    fn tap(&mut self, key: Key) {
        let key = self.turn().pressed(key);
        self.down(key);
        self.shell.show_on(&mut self.display);
        self.up(key);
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
            let settings = Settings { code: Code::new(&PASSCODE), ..core::mem::take(&mut self.shell.settings) };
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
        self.keep_lock();
    }

    /// Without a memory of its own, so all that it is given stays.
    fn keep_lock(&mut self) {
        if let Some(record) = self.shell.lock_to_keep() {
            self.shell.lock_is_kept(&record, true);
        }
    }

    pub fn tick(&mut self, now: u32) {
        self.pass(now.wrapping_sub(self.now));
        self.shell.show_on(&mut self.display);
    }

    /// The same, before the display asks for the picture.
    fn pass(&mut self, milliseconds: u32) {
        self.now = self.now.wrapping_add(milliseconds);
        self.shell.tick(self.now);
        self.keep_lock();
        if self.shell.app().restarts {
            self.shell.went_on(|flows| {
                flows.restarts = false;
                Change::Stay
            });
            self.start_up();
        }
        self.give_late();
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
    LOCKS.iter().position(|after| *after == settings.lock.after).unwrap_or(0)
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

/// Whatever the made-up screens send.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sending;

impl Work for Sending {
    fn effect(&self) -> Effect {
        Effect::Sends
    }

    fn name(&self) -> &'static str {
        "gallery.send"
    }

    fn needs(&self) -> Needs {
        Needs::NOTHING
    }
}

impl App for Flows {
    type Work = Sending;
    type Found = NoWork;
    type Picture = &'static mut oxiflipper_ui::LentPicture;
    type Home = Box<oxiflipper_ui::AtHome>;

    fn at_home(&mut self) -> Self::Home {
        Box::default()
    }

    fn work(&self) -> Option<Sending> {
        Some(Sending)
    }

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
        Nature { says, end, is_awaited, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, settings: &Settings, _: &Favorites) {
        if let Some(screen) = self.stack.last() {
            Drawing { flows: self, settings }.draw(to, screen);
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, device: &mut Device<'_>) -> Change {
        let Some(mut screen) = self.stack.pop() else { return Change::Stay };
        let next = self.touch_screen(&mut screen, touch, is_ok, device.settings, device.now);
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
            Next::End => return self.end(device),
            Next::Back => {
                self.back();
                return Change::Returned;
            }
        }
        Change::Opened
    }

    fn end(&mut self, _: &mut Device<'_>) -> Change {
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

    fn stop(&mut self, _: &mut Device<'_>) -> Change {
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

    fn has(&self, area: &str) -> bool {
        area == "settings"
    }

    fn go(&mut self, _: &Spot, _: &mut Device<'_>) -> Result<Change, ProblemCode> {
        self.open(Screen::Settings { selected: 0 });
        Ok(Change::Opened)
    }

    fn home(&mut self, _: &mut Device<'_>) {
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
                settings.lock.after = LOCKS[(lock(settings) + next) % LOCKS.len()];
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
mod tests;
