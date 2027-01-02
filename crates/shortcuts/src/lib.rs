// SPDX-License-Identifier: GPL-3.0-only

//! What a favorite, a row of the main menu and an arrow can lead to: the places and the actions of the device by their
//! names, how each is shown, and the files where the three are kept. No screens are here, because more than one area shows
//! them.
//!
//! The other files that home looks at are here too: the dolphin, the reports of crashes, and what was read and waits to be
//! saved. [`Table`] keeps the card and the screens the same.
//!
//! The other firmware has a file for each of the three, and none of them has a word for our places. So each change goes to
//! a file of ours, whole, and to theirs with what they know. When they changed theirs meanwhile, [`bring`] takes over
//! their order, and each row of ours stays after the one that it was after.

#![no_std]
#![forbid(unsafe_code)]

mod crashes;
mod errands;
mod home;
mod keep;
mod momentum;
mod rows;
mod waiting;

use core::{iter, ops::Range};

use oxiflipper_design::{Icon, Label, Name, Text, cut};
use oxiflipper_packed::{Pack, Rows, packed};
use oxiflipper_ui::{Both, Language, Target};

pub use errands::{OLD_MENU, edit, keep_arrows};
pub use home::{Errand, Home, List, Places, Table};
pub use keep::{Brought, Reading, bring, each, has_target, keep_dolphin};
pub use waiting::{Waiting, waits};

/// A screen that somebody may want at hand.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    /// The same in every language, for the files and for a program.
    pub name: &'static str,
    pub words: Both,
    pub icon: Icon,
    /// Where it is, as in a [`Spot`](oxiflipper_ui::Spot).
    pub screen: &'static str,
}

impl Place {
    pub fn target(self) -> Target {
        Target::Place(Text::of(self.name))
    }

    const fn write<const ROOM: usize>(&self, to: &mut Pack<ROOM>) {
        to.text(self.name);
        self.words.write(to);
        to.count(self.icon as u32);
        let is_same = self.name.as_bytes().eq_ignore_ascii_case(self.screen.as_bytes());
        to.text(if is_same { "" } else { self.screen });
    }

    const fn read(rows: &mut Rows) -> Self {
        let (name, words, icon) = (rows.text(), Both::read(rows), Icon::at(rows.count()));
        let screen = rows.text();
        Self { name, words, icon, screen: if screen.is_empty() { name } else { screen } }
    }
}

/// Most places are called as their screens are.
const fn place(name: &'static str, words: Both, icon: Icon) -> Place {
    Place { name, words, icon, screen: name }
}

/// The tabs of home.
const TABS: [Place; 5] = [
    place("home.read", Both("Read", "Ler"), Icon::Read),
    place("home.favorites", Both("Favorites", "Favoritos"), Icon::Star),
    place("home.remotes", Both("Remotes", "Controles"), Icon::Remote),
    place("home.cards", Both("Cards", "Cartões"), Icon::Card),
    place("home.more", Both("More", "Mais"), Icon::All),
];

/// The main menu as it comes.
const MENU: [Place; 9] = [
    place("mods", Both("Mods", "Mods"), Icon::Mod),
    place("mods.games", Both("Games", "Jogos"), Icon::Game),
    place("files", Both("Files", "Arquivos"), Icon::Folder),
    Place { name: "subghz.signals", words: Both("Signals", "Sinais"), icon: Icon::Radio, screen: "subghz" },
    place("computer", Both("PC/phone", "PC/celular"), Icon::Computer),
    place("scripts", Both("Scripts", "Scripts"), Icon::Program),
    place("pins", Both("Pins", "Pinos"), Icon::Pins),
    place("login", Both("Login key", "Login"), Icon::Shield),
    place("settings", Both("Settings", "Ajustes"), Icon::Settings),
];

/// The areas by the names that people know from elsewhere.
const TECHNICAL: [Place; 7] = [
    place("nfc", Both("NFC", "NFC"), Icon::Card),
    place("rfid", Both("RFID 125 kHz", "RFID 125 kHz"), Icon::Badge),
    place("ibutton", Both("iButton", "iButton"), Icon::Contact),
    place("infrared", Both("Infrared", "Infravermelho"), Icon::Remote),
    place("subghz", Both("Sub-GHz", "Sub-GHz"), Icon::Radio),
    place("badusb", Both("BadUSB", "BadUSB"), Icon::Keyboard),
    Place { name: "gpio", words: Both("GPIO", "GPIO"), icon: Icon::Pins, screen: "pins" },
];

/// The pages of Settings. Each has its icon wherever it is put, so that "Sub-GHz" the page is not taken for the radio.
const PAGES: [Place; 20] = [
    place("settings.display", Both("Display", "Tela"), Icon::Settings),
    place("settings.sound", Both("Sound", "Som"), Icon::Settings),
    place("settings.lock", Both("Lock", "Bloqueio"), Icon::Settings),
    place("settings.home", Both("Home", "Início"), Icon::Settings),
    place("settings.line", Both("Top bar", "Barra do topo"), Icon::Settings),
    place("settings.dolphin", Both("Dolphin", "Golfinho"), Icon::Settings),
    place("look", Both("Look", "Visual"), Icon::Settings),
    place("look.animations", Both("Animations", "Animações"), Icon::Settings),
    place("look.light", Both("Color light", "Cor da luz"), Icon::Settings),
    place("settings.card", Both("SD card", "Cartão SD"), Icon::Settings),
    place("settings.card.details", Both("Free space", "Espaço livre"), Icon::SdCard),
    place("settings.card.speed", Both("SD card speed", "Velocidade SD"), Icon::SdCard),
    place("settings.card.format", Both("Format the card", "Formatar cartão"), Icon::SdCard),
    place("settings.clock", Both("Clock", "Relógio"), Icon::Settings),
    place("settings.battery", Both("Battery", "Bateria"), Icon::Settings),
    place("connection", Both("Connection", "Conexão"), Icon::Settings),
    Place { name: "settings.radio", words: Both("Sub-GHz", "Sub-GHz"), icon: Icon::Settings, screen: "subghz.radio" },
    place("settings.language", Both("Language", "Idioma"), Icon::Settings),
    place("settings.advanced", Both("Advanced", "Avançado"), Icon::Settings),
    place("settings.about", Both("About", "Sobre"), Icon::Settings),
];

/// The remotes of a computer or a phone.
const REMOTES: [Place; 11] = [
    place("computer.slides", Both("Slides", "Slides"), Icon::Computer),
    place("computer.music", Both("Music", "Música"), Icon::Computer),
    place("computer.keyboard", Both("Keyboard", "Teclado"), Icon::Keyboard),
    place("computer.meeting", Both("Meeting", "Reunião"), Icon::Computer),
    place("computer.mouse", Both("Mouse", "Mouse"), Icon::Mouse),
    place("computer.numbers", Both("Numbers", "Números"), Icon::Keyboard),
    place("computer.shorts", Both("Shorts", "Shorts"), Icon::Computer),
    place("computer.movie", Both("Movie", "Filme"), Icon::Computer),
    place("computer.awake", Both("Stay awake", "Não dormir"), Icon::Computer),
    place("computer.clicker", Both("Clicker", "Cliques"), Icon::Mouse),
    place("computer.apple_music", Both("Apple Music", "Apple Music"), Icon::Computer),
];

/// What ends the lists of remotes and of cards: more to do with them, without one that is saved.
const TOOLS: [Place; 2] = [
    place("infrared.universal", Both("Universal remote", "Controle universal"), Icon::Remote),
    place("rfid.tools", Both("Card tools", "Ferramentas"), Icon::Tools),
];

/// How many places come before the pages of Settings.
const BEFORE_PAGES: usize = TABS.len() + MENU.len() + TECHNICAL.len() + TOOLS.len() + REMOTES.len();

/// All of them, in the order in which a person looks for them.
const PLACES: Rows = packed!(Place::write, {
    let lists: [&[Place]; 6] = [&TABS, &MENU, &TECHNICAL, &TOOLS, &REMOTES, &PAGES];
    let mut all = [TABS[0]; BEFORE_PAGES + PAGES.len()];
    let (mut list, mut count) = (0, 0);
    while list < lists.len() {
        let mut at = 0;
        while at < lists[list].len() {
            all[count] = lists[list][at];
            (at, count) = (at + 1, count + 1);
        }
        list += 1;
    }
    all
});

/// Every place, in that order.
pub fn places() -> impl Iterator<Item = Place> {
    let mut rows = PLACES;
    iter::from_fn(move || (!rows.is_over()).then(|| Place::read(&mut rows)))
}

/// Every place, by its name.
pub fn find(name: &str) -> Option<Place> {
    places().find(|place| place.name == name)
}

/// The tab of home with this number, for a constant too.
pub const fn tab(number: usize) -> Place {
    let (mut rows, mut at) = (PLACES, 0);
    while at < number {
        Place::read(&mut rows);
        at += 1;
    }
    Place::read(&mut rows)
}

/// The tabs of home, in their order.
pub fn tabs() -> impl Iterator<Item = Place> {
    places().take(TABS.len())
}

/// What ends the list of remotes: more to do with them, without one that is saved.
pub const REMOTE_TOOL: &str = TOOLS[0].name;
/// The same for the cards.
pub const CARD_TOOL: &str = TOOLS[1].name;

/// The main menu as it comes.
pub fn menu() -> impl Iterator<Item = Place> {
    places().skip(TABS.len()).take(MENU.len())
}

/// The rows that the main menu comes with.
pub fn first_menu() -> impl Iterator<Item = Target> {
    menu().map(Place::target)
}

/// What the device does at once, from wherever the person put it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Shortcuts,
    /// With the passcode.
    Lock,
    LockKeys,
    LockAndTurnOff,
    Clock,
    Dolphin,
    DarkDisplay,
    ThisFlipper,
    TurnOff,
    DeleteAll,
}

impl Action {
    pub const ALL: [Self; 10] = [
        Self::Shortcuts,
        Self::Lock,
        Self::LockKeys,
        Self::LockAndTurnOff,
        Self::Clock,
        Self::Dolphin,
        Self::DarkDisplay,
        Self::ThisFlipper,
        Self::TurnOff,
        Self::DeleteAll,
    ];

    /// Its name, what it is called and its icon. Only the compiler asks for it, and the program has [`ACTIONS`].
    const fn said(self) -> (&'static str, Both, Icon) {
        match self {
            Self::Shortcuts => ("shortcuts", Both("Shortcuts", "Atalhos"), Icon::Tools),
            Self::Lock => ("lock", Both("Lock", "Bloquear"), Icon::Lock),
            Self::LockKeys => ("lock_keys", Both("Lock the keys only", "Bloquear só as teclas"), Icon::Lock),
            Self::LockAndTurnOff => {
                ("lock_and_turn_off", Both("Lock and turn off", "Bloquear e desligar"), Icon::Power)
            }
            Self::Clock => ("clock", Both("Clock", "Relógio"), Icon::Clock),
            Self::Dolphin => ("dolphin", Both("Dolphin", "Golfinho"), Icon::Dolphin),
            Self::DarkDisplay => ("dark_display", Both("Dark display", "Tela escura"), Icon::Dark),
            Self::ThisFlipper => ("this_flipper", Both("This Flipper", "Este Flipper"), Icon::Info),
            Self::TurnOff => ("turn_off", Both("Turn off", "Desligar"), Icon::Power),
            Self::DeleteAll => ("delete_all", Both("Delete all", "Apagar tudo"), Icon::Trash),
        }
    }

    const fn write<const ROOM: usize>(&self, to: &mut Pack<ROOM>) {
        let (name, words, icon) = self.said();
        to.text(name);
        words.write(to);
        to.count(icon as u32);
    }

    const fn read(rows: &mut Rows) -> (&'static str, Both, Icon) {
        (rows.text(), Both::read(rows), Icon::at(rows.count()))
    }

    fn row(self) -> (&'static str, Both, Icon) {
        let mut rows = ACTIONS;
        for _ in Self::ALL.into_iter().take_while(|action| *action != self) {
            Self::read(&mut rows);
        }
        Self::read(&mut rows)
    }

    /// The same in every language, for the files and for a program.
    pub fn name(self) -> &'static str {
        self.row().0
    }

    pub fn find(name: &str) -> Option<Self> {
        let mut rows = ACTIONS;
        Self::ALL.into_iter().find(|_| Self::read(&mut rows).0 == name)
    }

    pub fn target(self) -> Target {
        Target::Action(Text::of(self.name()))
    }

    pub fn words(self) -> Both {
        self.row().1
    }

    pub fn icon(self) -> Icon {
        self.row().2
    }

    /// It cannot be taken back, so it takes a held key.
    pub const fn is_held(self) -> bool {
        matches!(self, Self::LockAndTurnOff)
    }
}

/// Each of [`Action::ALL`], in that order.
const ACTIONS: Rows = packed!(Action::write, Action::ALL);

/// What the firmware itself has to put at hand. Each has a number: the places come first, in their order, and then the
/// actions.
#[derive(Clone, Copy)]
pub enum Ours {
    Place(Place),
    Action(Action),
}

impl Ours {
    /// The numbers of the places that are no page of Settings.
    pub const PLACES: Range<usize> = 0..BEFORE_PAGES;
    /// Those of the pages of Settings.
    pub const PAGES: Range<usize> = BEFORE_PAGES..BEFORE_PAGES + PAGES.len();
    pub const ACTIONS: Range<usize> = Self::PAGES.end..Self::PAGES.end + Action::ALL.len();
    pub const COUNT: usize = Self::ACTIONS.end;

    /// Those with these numbers.
    pub fn of(numbers: Range<usize>) -> impl Iterator<Item = Self> {
        let all = places().map(Self::Place).chain(Action::ALL.map(Self::Action));
        all.skip(numbers.start).take(numbers.len())
    }

    pub fn at(number: usize) -> Option<Self> {
        Self::of(number..Self::COUNT).next()
    }

    pub fn target(self) -> Target {
        match self {
            Self::Place(place) => place.target(),
            Self::Action(action) => action.target(),
        }
    }
}

/// What a held OK does with a thing from a list, without its screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AtOnce {
    Send,
    Use,
}

/// What a file with this name is, for the lists that have only names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Kind {
    pub end: &'static str,
    pub icon: Icon,
    pub at_once: Option<AtOnce>,
}

/// The things that people save. Of a remote nobody knows which key a held OK would send.
pub const KINDS: [Kind; 5] = [
    Kind { end: ".sub", icon: Icon::Gate, at_once: Some(AtOnce::Send) },
    Kind { end: ".ir", icon: Icon::Remote, at_once: None },
    Kind { end: ".nfc", icon: Icon::Card, at_once: Some(AtOnce::Use) },
    Kind { end: ".rfid", icon: Icon::Badge, at_once: Some(AtOnce::Use) },
    Kind { end: ".ibtn", icon: Icon::Contact, at_once: Some(AtOnce::Use) },
];

impl Kind {
    pub fn of(path: &str) -> Option<Self> {
        KINDS.into_iter().find(|kind| has_end(path, kind.end))
    }
}

/// The end of the name and the icon of a script, which is a file to open and not a thing that somebody saved.
fn script(path: &str) -> Option<(&'static str, Icon)> {
    let is_typed = path.starts_with("/ext/badusb/");
    let typed = [(".txt", Icon::Keyboard)].into_iter().filter(|_| is_typed);
    let mut scripts = typed.chain([(".js", Icon::Program), (".ts", Icon::Program)]);
    scripts.find(|(end, _)| has_end(path, end))
}

fn has_end(path: &str, end: &str) -> bool {
    path.len() > end.len() && path.as_bytes()[path.len() - end.len()..].eq_ignore_ascii_case(end.as_bytes())
}

/// The end of a name that says what the file is, and the icon that says the same.
fn said(path: &str) -> Option<(&'static str, Icon)> {
    Kind::of(path).map(|kind| (kind.end, kind.icon)).or_else(|| script(path))
}

/// The name of a thing as the person knows it: without the folders, and without the end that says what it is.
pub fn name_of(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    said(path).map_or(name, |(end, _)| cut(name, ..name.len().saturating_sub(end.len())))
}

/// What a target is called.
pub fn words(target: &Target, language: Language) -> &str {
    match target {
        Target::Thing(path) | Target::File(path) => name_of(path.as_str()),
        Target::Folder(path) => path.as_str().rsplit('/').next().unwrap_or_default(),
        Target::Mod(name) => name.as_str(),
        Target::Place(name) => find(name.as_str()).map_or(name.as_str(), |place| place.words.of(language)),
        Target::Action(name) => Action::find(name.as_str()).map_or(name.as_str(), |action| action.words().of(language)),
    }
}

/// How it is written in a row. Ours is there as a name too: the longest have no room beside an icon, and give way in the
/// middle.
pub fn label(target: &Target, language: Language) -> Label<'_> {
    Name(words(target, language)).into()
}

pub fn icon(target: &Target) -> Icon {
    match target {
        Target::Thing(path) | Target::File(path) => said(path.as_str()).map_or(Icon::File, |(_, icon)| icon),
        Target::Folder(_) => Icon::Folder,
        Target::Mod(_) => Icon::App,
        Target::Place(name) => find(name.as_str()).map_or(Icon::Warning, |place| place.icon),
        Target::Action(name) => Action::find(name.as_str()).map_or(Icon::Warning, Action::icon),
    }
}

#[cfg(test)]
mod tests {
    use oxiflipper_ui::{Arrow, Arrows};

    use super::*;

    #[test]
    fn what_the_arrows_come_with_is_there() {
        let arrows = Arrows::default();
        for target in Arrow::ALL.into_iter().filter_map(|arrow| arrows.get(arrow)) {
            let is_known = match target {
                Target::Place(name) => find(name.as_str()).is_some(),
                Target::Action(name) => Action::find(name.as_str()).is_some(),
                _ => false,
            };
            assert!(is_known, "{target:?}");
        }
    }
}
