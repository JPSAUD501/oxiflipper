// SPDX-License-Identifier: GPL-3.0-only

//! The design system at work, with things that do not exist. Nothing here reads, sends or saves: it is where a piece is
//! seen in use, in both ways to hold the device, before a real screen needs it.

#![forbid(unsafe_code)]

use std::mem::discriminant;

use oxiflipper_design::{
    Alphabet, Canvas, Dial, Frame, Icon, Key, Keyboard, Line, Scroll, Signal, Touch, Turn, Typing, free_name,
    is_same_name, leap, step, within,
};
use oxiflipper_ui::{App, Change, Code, Condition, End, Language, Nature, Says, Settings, Shell};

mod draw;
mod poses;

use draw::Drawing;
pub use poses::{EXTREMES, Pose, SCREENS};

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
/// Names for a card, and for a signal.
const NAMES: [[(&str, &str, Icon); 3]; 2] = [
    [("Office", "Escritório", Icon::Badge), ("School", "Escola", Icon::Card), ("Building", "Prédio", Icon::Door)],
    [("Garage", "Garagem", Icon::Car), ("Front gate", "Portão da rua", Icon::Gate), ("Lamp", "Lâmpada", Icon::Light)],
];
/// What was heard, how strong, and the code in it.
const HEARD: [(&str, u8, &str); 4] =
    [("Princeton", 4, "5A3F01"), ("Princeton", 3, "5A3F02"), ("CAME 12 bits", 2, "5A3"), ("Princeton", 1, "7C3F01")];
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
    },
    Buttons {
        thing: Thing,
        selected: usize,
        is_sent: bool,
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
    Searching,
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
}

/// Where the person is, and what they changed.
pub struct Flows {
    stack: Vec<Screen>,
    /// Where the person was in each tab.
    selected: [usize; TABS.len()],
    keyboard: Keyboard,
    /// A name that was left before it was saved, and what it was to change.
    draft: Option<(About, Keyboard)>,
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
    /// What was read last and is not saved, one of each kind. It waits in the first tab, so that neither Back nor the next
    /// reading throws it away.
    kept: Vec<Kept>,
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
        let mut flows = Flows {
            stack: vec![Screen::Home { tab: 1 }],
            selected: [0; _],
            keyboard: Keyboard::new(Alphabet::Name, LETTERS),
            draft: None,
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
        };
        if let Some(screen) = screen {
            flows.open(screen);
        }
        let settings = Settings {
            language,
            turn,
            sideways: Turn::Landscape,
            sound: Some(true),
            code: Code::new(&PASSCODE),
            lock_after: LOCKS[0],
        };
        let mut shell = Shell::new(flows, settings);
        shell.condition = Some(Condition { time: line("14:32"), battery: 78, charging: false });
        Self { shell, now: 0 }
    }

    /// Presses keys one after the other, named as the person sees them.
    pub fn press(mut self, keys: &[Key]) -> Self {
        keys.iter().for_each(|key| self.shell.touch(Touch::Press(*key)));
        self
    }

    pub fn hold(mut self, key: Key) -> Self {
        self.shell.touch(Touch::Hold(key));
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

    /// A computer asks to log in, whatever the person is doing.
    pub fn asked(mut self) -> Self {
        self.shell.happened(|flows| {
            flows.open(Screen::Login);
            Change::Opened
        });
        self
    }

    /// The computer does not wait for the answer any longer.
    pub fn expired(mut self) -> Self {
        self.shell.happened(|flows| {
            let Some(asks) = flows.stack.last_mut().filter(|screen| matches!(screen, Screen::Login)) else {
                return Change::Stay;
            };
            *asks = Screen::Expired;
            Change::Opened
        });
        self
    }

    /// The key as it is on the device.
    pub fn down(&mut self, key: Key) {
        self.shell.down(key, self.now);
    }

    pub fn up(&mut self, key: Key) {
        self.shell.up(key, self.now);
    }

    pub fn tick(&mut self, now: u32) {
        self.now = now;
        self.shell.tick(now);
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
            Screen::Sending(_) => Says::SendingWhileHeld,
            Screen::Card(_) | Screen::Running { .. } => Says::Signal(Signal::Sending),
            Screen::Hold
            | Screen::Reading { .. }
            | Screen::Searching
            | Screen::Live { is_on: true, .. }
            | Screen::Spectrum { is_on: true, .. } => Says::Signal(Signal::Working),
            Screen::Sent(_)
            | Screen::Saved { .. }
            | Screen::Deleted { .. }
            | Screen::Allowed { .. }
            | Screen::Found { about: About::Read, .. }
            | Screen::Finished => Says::Signal(Signal::Done),
            Screen::Moved | Screen::NoCard => Says::Signal(Signal::Failed),
            Screen::LowBattery => Says::Signal(Signal::Attention),
            Screen::Prompt | Screen::Login => Says::Asking,
            _ => Says::Nothing,
        };
        let end = match screen {
            Screen::Hold => Some(End::Screen(1800)),
            Screen::Live { count, is_on: true, .. } if *count < HEARD.len() => Some(End::Screen(1800)),
            Screen::Reading { .. } => Some(End::Screen(120)),
            Screen::Running { .. } => Some(End::Screen(200)),
            Screen::Sent(_) | Screen::Saved { .. } | Screen::Deleted { .. } => Some(End::Screen(1300)),
            // There is a sentence to read.
            Screen::Allowed { .. } | Screen::Expired => Some(End::Screen(2000)),
            Screen::Tv { pressed: Some(_), .. } | Screen::Air { pressed: Some(_), .. } => Some(End::Mark(200)),
            Screen::Buttons { is_sent: true, .. } | Screen::AirMore { is_sent: true, .. } => Some(End::Mark(600)),
            _ => None,
        };
        Nature { says, end }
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
            Next::Moved => return Change::Moved,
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
                // The name that was begun was for the last one.
                self.draft = self.draft.take().filter(|(about, _)| *about != About::Read);
                Screen::Found { about: About::Read, selected: 0 }
            }
            Some(Screen::Reading { parts }) => {
                *parts += 1;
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
            Some(Screen::Buttons { is_sent, .. } | Screen::AirMore { is_sent, .. }) => {
                *is_sent = false;
                return Change::Moved;
            }
            Some(Screen::Live { count, .. }) => {
                if *count == 0 {
                    // These are other ones, with nothing done to them yet.
                    self.saved.clear();
                    self.kept.retain(|kept| !matches!(kept, Kept::Signals(_)));
                    self.draft = self.draft.take().filter(|(about, _)| !matches!(about, About::Signal(_)));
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
            Some(Screen::Card(About::Thing(thing))) => {
                let thing = *thing;
                self.stack.pop();
                // One step from using it again, however it began.
                if !matches!(self.stack.last(), Some(Screen::Thing(_))) {
                    self.stack.push(Screen::Thing(thing));
                }
            }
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
            Some(Screen::Typing { about, .. }) if !self.keyboard.text().is_empty() => {
                self.draft = Some((about, self.keyboard.clone()));
            }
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
                let draft = self.draft.take().filter(|(before, _)| before == about).map(|(_, keyboard)| keyboard);
                let Some(keyboard) = draft.or_else(|| Keyboard::new(Alphabet::Name, LETTERS).with_text(text.as_str()))
                else {
                    return self.stack.push(Screen::LongName(*about));
                };
                self.keyboard = keyboard;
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
            Screen::Sending(about) if touch == Touch::Release(Key::Ok) => return Next::Replace(Screen::Sent(*about)),
            Screen::Tv { thing, layer, next, pressed } => {
                return self.touch_tv(*thing, layer, next, pressed, touch, is_ok);
            }
            Screen::Buttons { .. } | Screen::AirMore { .. } if matches!(touch, Touch::Release(_)) => return Next::Stay,
            Screen::Buttons { thing, selected, .. } if is_ok && *selected == BUTTONS.len() => {
                return Next::Open(Screen::Facts { about: About::Thing(*thing), scroll: Scroll::default() });
            }
            Screen::Buttons { selected, is_sent, .. } => {
                *is_sent = is_ok;
                if is_ok {
                    return Next::Sent;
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
            Screen::Spectrum { is_on: false, .. } if touch == Touch::Press(Key::Down) => {
                return Next::Replace(Screen::Spectrum { is_on: true, is_used: false });
            }
            Screen::LongName(about) if is_ok => {
                return Next::Replace(Screen::Typing { about: *about, text: Line::default() });
            }
            Screen::Moved if is_ok => return Next::Replace(Screen::Hold),
            Screen::Welcome if is_ok => return Next::Replace(Screen::Shortcuts),
            Screen::Shortcuts | Screen::Finished if is_ok => return Next::Back,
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

    /// Two things with the same name look the same, and nobody knows which one is sent. So the second one gets a number.
    /// `own` is what gets the name.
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
            Kind::Tv => Screen::Tv { thing, layer: Layer::Volume, next: None, pressed: None },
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
            // A short OK on what takes a hold shows how it is done.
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
                    (_, 4) => Screen::Script { scroll: Scroll::default() },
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
            return Next::Open(Screen::Buttons { thing, selected: 0, is_sent: false });
        }
        // The key that was used shows for a moment. Until then the others do what this layer says.
        *pressed = Some(key);
        *next = if *layer == Layer::More { Some(Layer::Volume) } else { None };
        Next::Sent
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
            _ => *selected = step(*selected, 5, touch),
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
    use oxiflipper_design::Fit;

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
        let more = || gallery(Screen::Tv { thing: TV, layer: Layer::More, next: None, pressed: None });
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

    #[test]
    fn every_key_of_a_remote_sends_one_command() {
        let air = || Screen::Air { thing: AIR, pressed: None };
        let tv = |layer| Screen::Tv { thing: TV, layer, next: None, pressed: None };
        let arrows = [Key::Up, Key::Down, Key::Left, Key::Right];
        let sends = |screen: Screen, key| {
            let mut gallery = gallery(screen).press(&[key]);
            assert!(!gallery.shell.may_send());
            (gallery.shell.command(), gallery.shell.command())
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
        assert!(!gallery(air()).press(&[Key::Up]).asked().shell.command());
        assert!(!gallery(air()).press(&[Key::Up]).after(10).shell.command());
    }

    /// The person was still looking at the panel when the second key went down.
    #[test]
    fn a_key_pressed_over_the_panel_sends_nothing_under_it() {
        let tv = Screen::Tv { thing: TV, layer: Layer::Volume, next: None, pressed: None };
        let screens = [
            (Screen::Buttons { thing: TV, selected: 0, is_sent: false }, Key::Ok),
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
                let mut gallery = gallery(Screen::Tv { thing: TV, layer, next: None, pressed: None });
                gallery.down(Key::Back);
                gallery = gallery.after(60);
                gallery.down(key);
                for _ in 0..100 {
                    assert!(!gallery.shell.command(), "{key:?}");
                    gallery = gallery.after(10);
                }
                gallery.up(Key::Back);
                gallery.up(key);
                assert!(gallery.press(&[key]).shell.command(), "{key:?}");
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
        assert!(early.press(&[Key::Down]).shell.command());
    }

    #[test]
    fn a_gate_that_did_not_move_is_sent_to_again_from_the_list() {
        // From the favorites, and from the question about one that was just heard.
        let from = || [Screen::Home { tab: 1 }, Screen::Found { about: About::Signal(0), selected: 1 }];
        for (pause, screen) in (50..2000).step_by(50).flat_map(|pause| from().map(|screen| (pause, screen))) {
            let mut gallery = gallery(screen);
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
        assert!(gallery.press(&[Key::Up]).shell.command());
    }

    #[test]
    fn nothing_goes_on_sending_after_what_came_over_it() {
        let back = gallery(Screen::Script { scroll: Scroll::default() }).hold(Key::Ok).after(1000).asked();
        let back = back.after(300).press(&[Key::Back]).after(20_000);
        assert!(matches!(screen(&back), Some(Screen::Script { .. })));
        // The person allows the login, and not what was there before it.
        for screen in [Screen::Script { scroll: Scroll::default() }, Screen::Thing(GATE), Screen::Thing(BADGE)] {
            let mut gallery = gallery(screen);
            gallery.down(Key::Ok);
            gallery = gallery.after(600);
            assert!(gallery.shell.may_send());
            gallery = gallery.asked();
            gallery.up(Key::Ok);
            gallery = gallery.after(400);
            gallery.down(Key::Ok);
            gallery = gallery.after(600);
            assert!(!matches!(self::screen(&gallery), Some(Screen::Login)) && !gallery.shell.may_send());
            gallery.up(Key::Ok);
            assert!(!gallery.after(1000).shell.may_send());
        }
    }

    /// A no is silent, because the person chose it.
    #[test]
    fn a_question_that_is_over_says_how() {
        let home = || gallery(Screen::Home { tab: 1 });
        let answers = [
            home().asked().after(400).hold(Key::Ok),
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
            let mut tv = gallery(Screen::Tv { thing: TV, layer, next: None, pressed: None });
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
        let card = card.press(&[Key::Ok, Key::Ok]);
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
        let first = live().press(&[Key::Ok, Key::Ok, Key::Ok]).after(2000);
        assert!(matches!(screen(&first), Some(Screen::Live { .. })) && first.shell.app().saved_as(0).is_some());
        // Its row is the thing now, which nobody can save twice.
        let again = live().press(&[Key::Ok, Key::Ok, Key::Ok]).after(2000).press(&[Key::Ok]);
        assert!(matches!(screen(&again), Some(Screen::Thing(Thing { heard: Some(0), .. }))));
        let both = first.press(&[Key::Down, Key::Ok, Key::Ok, Key::Ok]).after(2000).press(&[Key::Back]);
        assert!(home(&both) && both.shell.app().kept.is_empty());
        // The first name there is was accepted twice, and the person has to tell them apart.
        let flows = both.shell.app();
        let names = flows.remotes[REMOTES.len()..].iter();
        let names: Vec<_> = names.map(|thing| flows.name_of(About::Thing(*thing), Language::English)).collect();
        assert_eq!(names, ["Garage", "Garage 2"].map(line));
        // What is heard another time has nothing to do with what waits from before.
        let again = live().press(&[Key::Back, Key::Left, Key::Down, Key::Down, Key::Ok]).after(2200);
        let again = again.press(&[Key::Ok, Key::Ok, Key::Ok]).after(1400).press(&[Key::Back, Key::Back]);
        assert!(again.shell.app().kept.is_empty(), "{:?}", screen(&again));
        // Remotes come from more than one place, and the empty tab brings the person to them.
        let mut empty = gallery(Screen::Home { tab: 2 });
        empty.shell.happened(|flows| {
            flows.remotes.clear();
            Change::Moved
        });
        let reading = empty.after(300).press(&[Key::Ok]);
        assert!(matches!(screen(&reading), Some(Screen::Home { tab: 0 })) && reading.shell.app().selected[0] == 1);
        // The panel comes over "Saved", and there is nothing going on under it.
        let covered = gallery(Screen::Live { selected: 0, count: 1, is_on: true }).press(&[Key::Ok, Key::Ok, Key::Ok]);
        let covered = covered.hold(Key::Back);
        assert!(covered.shell.light().is_none() && matches!(screen(&covered), Some(Screen::Live { is_on: false, .. })));
        // The first one there can be sent as it is.
        let mut sending = live().press(&[Key::Ok, Key::Down]);
        sending.down(Key::Ok);
        assert!(sending.after(600).shell.may_send());

        // From the row of the thing, through its details, to what can be done with it.
        let to_edit = [Key::Ok, Key::Down, Key::Ok];
        let deleted = card.press(&to_edit).press(&[Key::Up, Key::Ok, Key::Down]).hold(Key::Ok);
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
            files = files.press(&to_edit).press(&[Key::Up, Key::Ok, Key::Down]).hold(Key::Ok).after(2000);
            assert!(matches!(screen(&files), Some(Screen::Files { selected: 141 })));
            assert_eq!(files.shell.app().files[141].number, Some(142 + count));
        }
        // The keyboard begins with the name, and one letter more goes at its end.
        let save = [Key::Ok, Key::Left, Key::Down, Key::Down, Key::Down, Key::Down, Key::Ok];
        let renamed = files.press(&to_edit).press(&[Key::Ok]).press(&save);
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
        renamed.shell.happened(|flows| {
            flows.rename(About::Thing(GATE), line(long));
            Change::Moved
        });
        assert_eq!(renamed.shell.app().free_name(long, About::Read), line("Portão da garagem do outro lad 2"));
    }

    #[test]
    fn the_person_sees_the_number_of_a_typed_name_before_it_is_saved() {
        let save = [Key::Left, Key::Down, Key::Down, Key::Down, Key::Down, Key::Ok];
        let typed = gallery(Screen::Typing { about: About::Read, text: line("Gate") }).press(&save);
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
        let saved = typed.press(&[Key::Ok]);
        let Some(Screen::Saved { about, .. }) = screen(&saved) else { panic!("it is not saved") };
        assert_eq!(saved.shell.app().name_of(*about, Language::English), line("Gate 2"));
    }

    #[test]
    fn the_row_that_takes_the_place_of_the_last_one_opens() {
        let delete = [Key::Ok, Key::Down, Key::Ok, Key::Up, Key::Ok, Key::Down];
        let files = gallery(Screen::Files { selected: FILES - 1 }).press(&delete).hold(Key::Ok).after(2000);
        let opened = files.press(&[Key::Ok]);
        assert!(matches!(screen(&opened), Some(Screen::Thing(file)) if file.number == Some(FILES - 1)));
    }

    /// The person cannot tell yet which one it is, so nothing answers as if it had been sent.
    #[test]
    fn a_remote_does_not_answer_while_its_name_goes_by() {
        let name = "Television of the living room, upstairs, beside the window";
        let long = thing(name, name, Icon::Tv, Kind::Tv);
        for key in [Key::Up, Key::Down, Key::Left, Key::Right, Key::Ok] {
            let remote = Screen::Tv { thing: long, layer: Layer::Arrows, next: None, pressed: None };
            let mut early = gallery(remote).press(&[key]);
            // Nor does it begin again with the name, however slow the press is.
            let all = Screen::Buttons { thing: long, selected: 0, is_sent: false };
            let slow = (0..8).fold(gallery(all).hold(Key::Ok), |slow, _| slow.after(500).hold(Key::Ok));
            assert!(matches!(screen(&slow), Some(Screen::Buttons { is_sent: true, .. })));
            assert!(!early.shell.command() && matches!(screen(&early), Some(Screen::Tv { pressed: None, .. })));
            assert!(early.after(20_000).press(&[key]).shell.command(), "{key:?}");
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
