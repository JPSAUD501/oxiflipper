// SPDX-License-Identifier: GPL-3.0-only

//! The pages that are lists: which rows each one has, when a row is there, and what it says. What a row changes is a
//! setting of the device, so its words, its values and who may change it come from there.

use oxiflipper_design::{Action, Detail, Icon, Name, Row, Text};
use oxiflipper_ports::machine::CardIs;
use oxiflipper_ui::{
    Both, By, Dolphin, Groups, Language, Mood, Settings as Device, Sight, Target,
    options::{Kind, LONGEST, NoOptions, Setting},
    settings::{Alarms, DateOrder, Hours, NamesBy},
    words::{LANGUAGE, card, common},
};

use crate::{
    Known,
    say::{self, NOTHING, Short, short},
};

pub(crate) const SETTINGS: Both = Both("Settings", "Ajustes");
pub(crate) const ABOUT: Both = Both("About", "Sobre");
pub(crate) const BATTERY: Both = Both("Battery", "Bateria");
pub(crate) const TURN_OFF: Both = Both("Turn off", "Desligar");
pub(crate) const CHARGE: Both = Both("Charge", "Carga");
pub(crate) const SPEED: Both = Both("Speed", "Velocidade");
pub(crate) const FORMAT: Both = Both("Format", "Formatar");
pub(crate) const RESET: Both = Both("Reset settings", "Zerar ajustes");
pub(crate) const RECOVERY: Both = Both("Recovery mode", "Modo de recuperação");
/// The same where the device is held upright.
pub(crate) const RECOVERY_SHORT: Both = Both("Recovery", "Recuperar");
pub(crate) const RESTART: Both = Both("Restart", "Reiniciar");
pub(crate) const DELETE: Both = Both("Delete", "Apagar");
pub(crate) const DELETE_ALL: Both = Both("Delete all", "Apagar tudo");
pub(crate) const NAME: Both = Both("Name", "Nome");
pub(crate) const PASSCODE: Both = Both("Passcode", "Código");
pub(crate) const TIME: Both = Both("Time", "Hora");
pub(crate) const POINTS: Both = Both("Points", "Pontos");
pub(crate) const SAVE: Both = Both("Save", "Salvar");
pub(crate) const USE_IT: Both = Both("Use it", "Usar");
pub(crate) const NEXT: Both = Both("Next", "Próximo");
pub(crate) const NEW: Both = Both("New", "Novo");
const NEW_ALARM: Both = Both("New alarm", "Novo alarme");
pub(crate) const HOME: Both = Both("Home", "Início");
pub(crate) const OFF: Both = Both("Off", "Desligado");
const NONE: Both = Both("None", "Nenhum");
const REPEATS: Both = Both("Repeats", "Repete");
const NEW_PASSCODE: Both = Both("New passcode", "Novo código");

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Page {
    Index,
    Lock,
    LockShows,
    Passcode,
    /// How many keys a new one has.
    Length,
    Home,
    Card,
    Clock,
    /// As the first start of the device shows it.
    FirstClock,
    Date,
    Alarms,
    Alarm,
    Days,
    Display,
    Battery,
    /// The same page, on the row that turns the device off.
    Off,
    Line,
    Dolphin,
    Sound,
    /// What other areas have to set about what they send, and about the pins.
    Signals,
    Advanced,
    Name,
    Language,
}

/// One row, whatever it says right now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Item {
    Open(Page),
    /// A screen of another area, which this device may not have.
    Area(&'static str, Both),
    /// A setting of the device, by its name. OK, Left and Right change it.
    Set(&'static str),
    /// The same, and no program may change it.
    Person(&'static str),
    Favorite,
    Language(Language),
    Time,
    Date,
    Save,
    Day,
    Month,
    Year,
    Weekday,
    Alarm(usize),
    NewAlarm,
    AlarmTime,
    AlarmOn,
    Repeats,
    DeleteAlarm,
    On(usize),
    Charge,
    Restart,
    TurnOff,
    NoCard,
    ReadingCard,
    NotRead,
    UseCard,
    FreeSpace,
    TakeOut,
    Speed,
    NewNames,
    Format,
    RealName,
    TypeName,
    Recovery,
    Reset,
    Wipe,
    About,
    Passcode,
    NewPasscode,
    RemovePasscode,
    LockKeys,
    LockAndTurnOff,
    Steps(usize),
    Level,
    Points,
    Anger,
}

/// Names of settings that more than one place here asks for.
pub(crate) const LOCK_USB: &str = "lock.usb";
pub(crate) const LOCK_BLUETOOTH: &str = "lock.bluetooth";
pub(crate) const ERASE_AFTER_TEN: &str = "lock.erase_after_ten";
const CONTRAST: &str = "display.contrast";
const KEYS_VIBRATE: &str = "vibration.keys";
const ANGRIER_AFTER: &str = "dolphin.angrier_after";
const LOCK_SECONDS: &str = "lock_shows.seconds";
const DATE_ORDER: &str = "clock.date";
const VIBRATION: &str = "vibration.on";

const REMOTES: Item = Item::Area("infrared.options", Both("Remotes", "Controles"));
const RADIO: Item = Item::Area("subghz.radio", Both("Sub-GHz", "Sub-GHz"));
const PINS: Item = Item::Area("pins.modules", Both("Pins", "Pinos"));

impl Page {
    /// Those that open by name.
    const ENTRIES: [Self; 18] = [
        Self::Lock,
        Self::LockShows,
        Self::Home,
        Self::Card,
        Self::Clock,
        Self::FirstClock,
        Self::Alarms,
        Self::Display,
        Self::Battery,
        Self::Off,
        Self::Line,
        Self::Dolphin,
        Self::Sound,
        Self::Signals,
        Self::Advanced,
        Self::Name,
        Self::Language,
        Self::Index,
    ];

    pub fn of(entry: &str) -> Option<Self> {
        Self::ENTRIES.into_iter().find(|page| page.name() == entry)
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Index => "",
            Self::Lock => "lock",
            Self::LockShows => "lock.shows",
            Self::Passcode => "lock.passcode",
            Self::Length => "lock.passcode.length",
            Self::Home => "home",
            Self::Card => "card",
            Self::Clock => "clock",
            Self::FirstClock => "clock.first",
            Self::Date => "clock.date",
            Self::Alarms => "alarms",
            Self::Alarm => "alarm",
            Self::Days => "alarm.days",
            Self::Display => "display",
            Self::Battery => "battery",
            Self::Off => "battery.off",
            Self::Line => "line",
            Self::Dolphin => "dolphin",
            Self::Sound => "sound",
            Self::Signals => "signals",
            Self::Advanced => "advanced",
            Self::Name => "name",
            Self::Language => "language",
        }
    }

    /// The same, for whoever opens it from anywhere.
    pub fn spot(self) -> &'static str {
        match self {
            Self::Index | Self::Date | Self::Alarm | Self::Days | Self::Passcode | Self::Length => "settings",
            Self::Lock => "settings.lock",
            Self::LockShows => "settings.lock.shows",
            Self::Home => "settings.home",
            Self::Card => "settings.card",
            Self::Clock => "settings.clock",
            Self::FirstClock => "settings.clock.first",
            Self::Alarms => "settings.alarms",
            Self::Display => "settings.display",
            Self::Battery => "settings.battery",
            Self::Off => "settings.battery.off",
            Self::Line => "settings.line",
            Self::Dolphin => "settings.dolphin",
            Self::Sound => "settings.sound",
            Self::Signals => "settings.signals",
            Self::Advanced => "settings.advanced",
            Self::Name => "settings.name",
            Self::Language => "settings.language",
        }
    }

    pub const fn title(self) -> Both {
        match self {
            Self::Index => SETTINGS,
            Self::Lock => Both("Lock", "Bloqueio"),
            Self::LockShows => Both("What it shows", "O que mostra"),
            Self::Passcode => PASSCODE,
            Self::Length => Both("How many keys?", "Quantas teclas?"),
            Self::Home => HOME,
            Self::Card => card::TITLE,
            Self::Clock => Both("Clock", "Relógio"),
            Self::FirstClock => Both("Date and time", "Data e hora"),
            Self::Date => Both("Date", "Data"),
            Self::Alarms => Both("Alarms", "Alarmes"),
            Self::Alarm => Both("Alarm", "Alarme"),
            Self::Days => REPEATS,
            Self::Display => Both("Display", "Tela"),
            Self::Battery | Self::Off => BATTERY,
            Self::Line => Both("Top bar", "Barra do topo"),
            Self::Dolphin => Both("Dolphin", "Golfinho"),
            Self::Sound => Both("Sound", "Som"),
            Self::Signals => Both("Signals and pins", "Sinais e pinos"),
            Self::Advanced => Both("Advanced", "Avançado"),
            Self::Name => NAME,
            Self::Language => LANGUAGE,
        }
    }

    /// All rows that it can have.
    pub const fn items(self, order: DateOrder) -> &'static [Item] {
        match self {
            // What a person comes for most often is first.
            Self::Index => &[
                Item::Open(Self::Display),
                Item::Open(Self::Sound),
                Item::Open(Self::Lock),
                Item::Open(Self::Battery),
                Item::Open(Self::Clock),
                Item::Area("connection", Both("Connection", "Conexão")),
                Item::Open(Self::Card),
                Item::Open(Self::Home),
                Item::Area("look", Both("Look", "Visual")),
                Item::Open(Self::Language),
                Item::Area("update", Both("Update", "Atualização")),
                Item::Area("find", Both("Find Flipper", "Achar Flipper")),
                Item::Open(Self::Signals),
                Item::Open(Self::Advanced),
                Item::About,
            ],
            Self::Signals => &[REMOTES, RADIO, PINS],
            Self::Lock => &[
                Item::Passcode,
                Item::Set("lock.after"),
                Item::Set("lock.asks"),
                Item::Set("lock.waits_for_link"),
                Item::Person("lock.at_start"),
                Item::Set("lock.turns_off"),
                Item::Open(Self::LockShows),
                Item::Person(LOCK_USB),
                Item::Person(LOCK_BLUETOOTH),
                Item::Person(ERASE_AFTER_TEN),
                Item::LockKeys,
                Item::LockAndTurnOff,
            ],
            Self::LockShows => &[
                Item::Set("lock_shows.time"),
                Item::Set(LOCK_SECONDS),
                Item::Set("lock_shows.date"),
                Item::Set("lock_shows.line"),
                Item::Set("lock_shows.hint"),
                Item::Set("lock_shows.dolphin"),
                Item::Set("lock_shows.motion"),
            ],
            Self::Passcode => &[Item::NewPasscode, Item::RemovePasscode],
            Self::Length => &[
                Item::Steps(4),
                Item::Steps(5),
                Item::Steps(6),
                Item::Steps(7),
                Item::Steps(8),
                Item::Steps(9),
                Item::Steps(10),
            ],
            Self::Home => &[
                Item::Set("home.opens_on"),
                Item::Area("home.edit.favorites", Both("Favorites", "Favoritos")),
                Item::Area("home.edit.menu", Both("Menu", "Menu")),
                Item::Area("home.edit.arrows", Both("Arrows", "Setas")),
            ],
            Self::Card => &[
                Item::NoCard,
                Item::ReadingCard,
                Item::NotRead,
                Item::UseCard,
                Item::FreeSpace,
                Item::TakeOut,
                Item::Speed,
                Item::NewNames,
                Item::Area("files.options", Both("File list", "Lista de arquivos")),
                Item::Format,
                Item::Favorite,
            ],
            Self::Clock => &[
                Item::Time,
                Item::Date,
                Item::Open(Self::Alarms),
                Item::Set("clock.hours"),
                Item::Set("clock.midnight"),
                Item::Set(DATE_ORDER),
                Item::Favorite,
            ],
            Self::FirstClock => &[Item::Time, Item::Date, Item::Save],
            Self::Date => match order {
                DateOrder::DayFirst => &[Item::Day, Item::Month, Item::Year, Item::Weekday],
                DateOrder::MonthFirst => &[Item::Month, Item::Day, Item::Year, Item::Weekday],
                DateOrder::YearFirst => &[Item::Year, Item::Month, Item::Day, Item::Weekday],
            },
            Self::Alarms => &[
                Item::Alarm(0),
                Item::Alarm(1),
                Item::Alarm(2),
                Item::Alarm(3),
                Item::Alarm(4),
                Item::Alarm(5),
                Item::Alarm(6),
                Item::Alarm(7),
                Item::NewAlarm,
            ],
            Self::Alarm => &[Item::AlarmTime, Item::AlarmOn, Item::Repeats, Item::DeleteAlarm],
            Self::Days => &[Item::On(0), Item::On(1), Item::On(2), Item::On(3), Item::On(4), Item::On(5), Item::On(6)],
            Self::Display => &[
                Item::Set("display.stays_lit"),
                Item::Set("device.grip"),
                Item::Set("display.dark"),
                Item::Set("display.light"),
                Item::Set(CONTRAST),
                Item::Set("display.status_light"),
                Item::Favorite,
            ],
            Self::Battery | Self::Off => &[
                Item::Charge,
                Item::Set("power.off_after"),
                Item::Set("power.charge_up_to"),
                Item::Restart,
                Item::TurnOff,
                Item::Favorite,
            ],
            Self::Line => &[
                Item::Set("line.battery"),
                Item::Set("line.clock"),
                Item::Set("line.marks"),
                Item::Set("line.frame"),
                Item::Set("line.dark_band"),
            ],
            Self::Dolphin => {
                &[Item::Level, Item::Points, Item::Anger, Item::Set(ANGRIER_AFTER), Item::Set("dolphin.always_happy")]
            }
            Self::Sound => &[
                Item::Set("device.sound"),
                Item::Set("speaker.volume"),
                Item::Set(VIBRATION),
                Item::Set(KEYS_VIBRATE),
                Item::Set("vibration.when"),
                Item::Favorite,
            ],
            Self::Advanced => &[
                Item::Open(Self::Name),
                Item::Person("mods.send"),
                Item::Set("advanced.units"),
                Item::Set("advanced.long_names"),
                Item::Set("advanced.case_color"),
                Item::Recovery,
                Item::Area("diagnostics", Both("Developer", "Técnico")),
                Item::Reset,
                Item::Wipe,
                Item::Favorite,
            ],
            Self::Name => &[Item::RealName, Item::TypeName, Item::Set("identity.address")],
            Self::Language => &[Item::Language(Language::English), Item::Language(Language::Portuguese)],
        }
    }

    /// The row that it opens on.
    pub fn first(self, settings: &Device) -> Item {
        match self {
            Self::Language => Item::Language(settings.language),
            Self::Off => Item::TurnOff,
            Self::Name => Item::TypeName,
            Self::Length => Item::Steps(6),
            _ => self.items(settings.clock.date)[0],
        }
    }

    /// The favorite that leads here.
    pub fn target(self) -> Target {
        Target::Place(Text::of(self.spot()))
    }
}

/// What decides which rows are there.
pub(crate) struct Seen<'a> {
    pub settings: &'a Device,
    pub known: &'a Known,
    pub alarms: &'a Alarms,
    pub has: &'a dyn Fn(&str) -> bool,
}

impl Seen<'_> {
    pub fn rows(&self, page: Page) -> impl Iterator<Item = Item> + '_ {
        page.items(self.settings.clock.date).iter().copied().filter(|item| self.has(*item))
    }

    /// Where a row is by now, or the one that took its place, and what is there.
    pub fn find(&self, page: Page, wanted: Item) -> (usize, Item) {
        let all = page.items(self.settings.clock.date).iter().copied();
        let before = all.take_while(|item| *item != wanted).filter(|item| self.has(*item)).count();
        let at = before.min(self.rows(page).count().saturating_sub(1));
        (at, self.rows(page).nth(at).unwrap_or(wanted))
    }

    fn has(&self, item: Item) -> bool {
        let settings = self.settings;
        let has_code = settings.code.is_some();
        let card = self.known.card.as_ref();
        match item {
            Item::Area(screen, _) => (self.has)(screen),
            Item::Open(Page::Signals) => self.rows(Page::Signals).next().is_some(),
            Item::Set("device.sound") => settings.sound.is_some(),
            Item::Set("vibration.when") => settings.vibration.keys.get() > 0,
            Item::Set("clock.midnight") => settings.clock.hours == Hours::H12,
            Item::Set("identity.address") => settings.identity.name.get().is_some(),
            // Without a passcode there is nothing that it would do without.
            Item::Set("lock.asks" | "lock.turns_off")
            | Item::Person("lock.at_start" | ERASE_AFTER_TEN)
            | Item::LockKeys
            | Item::LockAndTurnOff => has_code,
            Item::Alarm(at) => at < self.alarms.count(),
            Item::NewAlarm => (1..Alarms::MOST).contains(&self.alarms.count()),
            Item::NoCard => matches!(card, Some(CardIs::None)),
            Item::ReadingCard => matches!(card, None | Some(CardIs::Starting)),
            Item::NotRead => matches!(card, Some(CardIs::NotRead)),
            Item::UseCard => matches!(card, Some(CardIs::Released)),
            Item::FreeSpace | Item::TakeOut | Item::Speed | Item::Format => matches!(card, Some(CardIs::InUse(_))),
            _ => true,
        }
    }
}

/// Gives the setting with this name.
fn with_setting(settings: &Device, name: &str, give: &mut dyn FnMut(&Setting<'_>)) {
    settings.each(&mut |group, setting| {
        if name.split_once('.') == Some((group, setting.key)) {
            give(setting);
        }
    });
}

/// Goes so many values on, or back. A choice goes round and a number stops at its ends.
pub(crate) fn change(settings: &mut Device, name: &str, steps: i32) {
    let mut next = Text::<LONGEST>::default();
    with_setting(settings, name, &mut |setting| {
        next = match setting.kind {
            Kind::Switch => Text::of(if setting.now == "on" { "off" } else { "on" }),
            Kind::Choice(give) => {
                let count = (0..).map_while(give).count() as i32;
                let now = (0..).map_while(give).position(|(key, _)| key == setting.now).unwrap_or(0) as i32;
                Text::of(give((now + steps).rem_euclid(count.max(1)) as usize).map_or(setting.now, |(key, _)| key))
            }
            Kind::Number { least, most, step } => {
                let now: i32 = setting.now.parse().unwrap_or(least);
                Text::from_format(format_args!("{}", (now + steps * step).clamp(least, most)))
            }
            // These are typed on a screen of their own.
            Kind::Text { .. } | Kind::Color => Text::of(setting.now),
        };
    });
    let changed = settings.set(name, Some(next.as_str()), By::Person);
    debug_assert!(changed.is_ok(), "there is no {name}, or it cannot be {next:?}");
}

pub(crate) fn is_number(settings: &Device, name: &str) -> bool {
    let mut is_number = false;
    with_setting(settings, name, &mut |setting| is_number = matches!(setting.kind, Kind::Number { .. }));
    is_number
}

fn number(name: &str, now: i32, off: &str, language: Language) -> Short {
    match name {
        CONTRAST if now < 0 => short!("−{}", now.unsigned_abs()),
        CONTRAST if now > 0 => short!("+{now}"),
        CONTRAST => short!("0"),
        KEYS_VIBRATE if now > 0 => short!("{now} {} 9", Both("of", "de").of(language)),
        _ if now == 0 => Short::of(off),
        _ => short!("{now}%"),
    }
}

/// The four ways to call a new file, each as the name that it makes.
const NEW_NAMES: [(NamesBy, bool, Both); 4] = [
    (NamesBy::Date, true, Both("Gate 25-12", "Portão 25-12")),
    (NamesBy::Date, false, Both("25-12 Gate", "25-12 Portão")),
    (NamesBy::Words, true, Both("Gate blue fox", "Portão rio sul")),
    (NamesBy::Words, false, Both("blue fox Gate", "rio sul Portão")),
];

fn new_names(settings: &Device) -> usize {
    let now = (settings.names.by, settings.names.word_first);
    NEW_NAMES.iter().position(|(by, word_first, _)| (*by, *word_first) == now).unwrap_or(0)
}

pub(crate) fn change_new_names(settings: &mut Device, steps: i32) {
    let next = (new_names(settings) as i32 + steps).rem_euclid(NEW_NAMES.len() as i32) as usize;
    (settings.names.by, settings.names.word_first, _) = NEW_NAMES[next];
}

/// What tells the pages apart in the list of them. All else here has none, because its value needs the room.
const fn icon(item: Item) -> Option<Icon> {
    Some(match item {
        Item::Open(Page::Display) => Icon::Light,
        Item::Open(Page::Sound) => Icon::Sound,
        Item::Open(Page::Lock) => Icon::Lock,
        Item::Open(Page::Battery) => Icon::Battery,
        Item::Open(Page::Clock) => Icon::Clock,
        Item::Open(Page::Card) => Icon::SdCard,
        Item::Open(Page::Home) => Icon::House,
        Item::Open(Page::Language) => Icon::Globe,
        Item::Open(Page::Signals) => Icon::Radio,
        Item::Open(Page::Advanced) => Icon::Tools,
        Item::About => Icon::Info,
        Item::Area(screen, _) => match screen.as_bytes() {
            b"connection" => Icon::Devices,
            b"look" => Icon::Eye,
            b"update" => Icon::Update,
            b"find" => Icon::Fob,
            _ => return None,
        },
        _ => return None,
    })
}

/// What a row is called while the device is held upright and it is not the selected one, which has room for all of its
/// name. Each of these is whole and has the word that tells it from the rows beside it.
fn short_name(item: Item) -> Option<Both> {
    Some(match item {
        Item::Area("files.options", _) => Both("File list", "Arquivos"),
        Item::Area("find", _) => Both("Find", "Achar"),
        Item::Open(Page::Signals) => Both("Signals", "Sinais"),
        Item::Favorite => common::FAVORITE,
        Item::Set("display.stays_lit") => Both("Lit", "Acesa"),
        Item::Set("display.light") => Both("Light", "Luz"),
        Item::Set("display.status_light") => Both("Status", "Aviso"),
        Item::Set("power.off_after") => Both("Off", "Sozinho"),
        Item::Set("power.charge_up_to") => Both("Up to", "Até"),
        Item::Set("lock.after") => Both("After", "Após"),
        Item::Set("advanced.units") => Both("Units", "Medidas"),
        Item::Set("advanced.long_names") => Both("Names", "Nomes"),
        Item::Set("advanced.case_color") => Both("Case", "Caixa"),
        Item::Set(DATE_ORDER) => Both("Order", "Ordem"),
        Item::Person("mods.send") => Both("Mods", "Mods"),
        Item::Set("lock.asks") => Both("Ask for it", "Pedir"),
        Item::Set("lock.waits_for_link") => Both("Stay open", "Aberto"),
        Item::Person("lock.at_start") => Both("At start", "Ao ligar"),
        Item::Set("lock.turns_off") => Both("Turn off", "Desligar"),
        Item::Open(Page::LockShows) => Both("Shows", "Mostra"),
        Item::Person(LOCK_USB) => Both("USB", "USB"),
        Item::Person(LOCK_BLUETOOTH) => Both("Bluetooth", "Bluetooth"),
        Item::Person(ERASE_AFTER_TEN) => Both("10 wrong", "10 erros"),
        Item::LockKeys => Both("Keys only", "Só as teclas"),
        Item::LockAndTurnOff => Both("And turn off", "E desligar"),
        Item::Set("lock_shows.line") => Both("Top bar", "Barra"),
        Item::Set("lock_shows.hint") => Both("Hint", "Dica"),
        Item::Set("lock_shows.dolphin") => Both("Dolphin", "Golfinho"),
        Item::Set("line.dark_band") => Both("Band", "Faixa"),
        Item::Set(ANGRIER_AFTER) => Both("Angrier", "Bravo"),
        Item::Set(KEYS_VIBRATE) => Both("Keys", "Teclas"),
        Item::Recovery => RECOVERY_SHORT,
        Item::Reset => Both("Reset", "Zerar"),
        Item::Set("dolphin.always_happy") => Both("Happy", "Feliz"),
        _ => return None,
    })
}

/// The same for the value of a setting, by its key.
fn short_value(name: &str, value: &str) -> Option<Both> {
    Some(match (name, value) {
        ("mods.send", "each_time") => Both("Ask", "Pede"),
        ("mods.send", "once") => Both("Once", "1 vez"),
        ("advanced.long_names", "line_by_line") => Both("Lines", "Linhas"),
        ("advanced.long_names", "go_around") => Both("Round", "Volta"),
        ("advanced.long_names", "to_and_fro") => Both("Sway", "Vaivém"),
        ("advanced.units", "metric") => Both("°C", "°C"),
        ("advanced.units", "imperial") => Both("°F", "°F"),
        // Only the order is told.
        (DATE_ORDER, "day_first") => Both("25/12", "25/12"),
        (DATE_ORDER, "month_first") => Both("12/25", "12/25"),
        (DATE_ORDER, "year_first") => Both("2026/12", "2026/12"),
        _ => return None,
    })
}

/// Why something of a page did not work, in the place of what its row says.
pub(crate) type Note = Option<Both>;

/// All that a row can say.
pub(crate) struct Rows<'a> {
    pub sight: &'a Sight<'a, NoOptions>,
    pub known: &'a Known,
    pub alarms: &'a Alarms,
    pub page: Page,
    /// The one that is open.
    pub alarm: usize,
    /// For the row that is selected.
    pub note: Note,
    /// See [`short_name`] and [`short_value`].
    pub is_short: bool,
}

impl Rows<'_> {
    fn is_favorite(&self) -> bool {
        self.sight.favorites.row(&self.page.target()).is_some()
    }

    fn off(&self) -> &'static str {
        self.sight.say(if self.is_short { Both("Off", "Não") } else { OFF })
    }

    /// What the device is called.
    pub fn name(&self) -> &str {
        name(self.sight.settings, self.known)
    }

    pub fn show(&self, item: Item, show: &mut dyn FnMut(Row<'_>)) {
        let (settings, language) = (self.sight.settings, self.sight.language());
        let say = |words| self.sight.say(words);
        let press = |words| Action::press(say(words));
        let open = |words| Row::new(say(words), press(common::OPEN));
        let change = |words| Row::new(say(words), press(common::CHANGE));
        let does = |words| Row::of(press(words));
        // It changes the clock of the device, or the card.
        let sets = |words| Row::new(say(words), press(common::CHANGE).commits());
        let held = |words| Row::of(Action::hold(say(words)));
        let now = self.known.now;
        // One row is made for all, and shown in one place, because a copy of both for each item takes 5 KB.
        let text;
        let row = match item {
            // Held upright, beside its icon, the name of the language has no room.
            Item::Open(Page::Language) if self.is_short => open(LANGUAGE),
            Item::Open(Page::Language) => open(LANGUAGE).detail(Detail::Text(language.name().into())),
            Item::Open(Page::Name) => open(NAME).detail(Detail::Text(Name(self.name()).into())),
            Item::Open(Page::Alarms) => {
                let next = say::next_alarm(self.alarms, now);
                text = next
                    .map(say::rings_at)
                    .map_or(Short::of(say(NONE)), |(hour, minute)| say::time(hour, minute, &settings.clock));
                open(Page::Alarms.title()).detail(Detail::Text(text.as_str().into()))
            }
            Item::Open(page) => open(page.title()).detail(Detail::More),
            Item::About => open(ABOUT).detail(Detail::More),
            Item::Area(_, words) => open(words).detail(Detail::More),
            Item::Set(name) | Item::Person(name) => {
                return self.show_setting(name, &mut |row| self.finish(item, row, show));
            }
            Item::Favorite => change(common::IN_FAVORITES).detail(Detail::Switch(self.is_favorite())),
            Item::Language(one) => Row::new(one.name(), press(common::USE)).detail(Detail::Chosen(one == language)),
            Item::Time => {
                text = now.map_or(Short::of(NOTHING), |now| say::time(now.hour, now.minute, &settings.clock));
                open(TIME).detail(Detail::News(text.as_str().into()))
            }
            Item::Date => {
                let date = if self.is_short { say::day_and_month } else { say::date };
                text = now.map_or(Short::of(NOTHING), |now| date(now, settings.clock.date));
                open(Page::Date.title()).detail(Detail::News(text.as_str().into()))
            }
            Item::Save => does(SAVE),
            Item::Day => {
                text = now.map_or(Short::of(NOTHING), |now| short!("{}", now.day));
                sets(Both("Day", "Dia")).detail(Detail::Choice(text.as_str().into()))
            }
            Item::Month => {
                let month = now.map_or(NOTHING, |now| say(say::month(now.month)));
                sets(Both("Month", "Mês")).detail(Detail::Choice(month.into()))
            }
            Item::Year => {
                text = now.map_or(Short::of(NOTHING), |now| short!("{}", now.year));
                sets(Both("Year", "Ano")).detail(Detail::Choice(text.as_str().into()))
            }
            Item::Weekday => {
                let day = now.map_or(NOTHING, |now| say(say::DAYS[say::weekday(now)]));
                Row::fact(say(Both("It is a", "Cai em")), day)
            }
            Item::Alarm(at) => {
                let Some(alarm) = self.alarms.get(at) else { return };
                text = say::time(alarm.hour(), alarm.minute(), &settings.clock);
                let again;
                let when = match alarm.again() {
                    Some((hour, minute)) => {
                        let time = say::time(hour, minute, &settings.clock);
                        again = short!("{} {}", say(Both("Rings", "Toca")), time.as_str());
                        again.as_str()
                    }
                    None if !alarm.is_on => self.off(),
                    None if self.is_short => say(say::repeats_shortly(alarm.days)),
                    None => say(say::repeats(alarm.days).0),
                };
                let row = Row::new(text.as_str(), press(common::OPEN)).detail(Detail::Text(when.into()));
                return self.finish(item, row, show);
            }
            // At the foot its whole name has no room.
            Item::NewAlarm => Row::new(say(NEW_ALARM), press(Both("Create", "Criar"))),
            Item::AlarmTime | Item::AlarmOn | Item::Repeats => {
                let Some(alarm) = self.alarms.get(self.alarm) else { return };
                text = say::time(alarm.hour(), alarm.minute(), &settings.clock);
                match item {
                    Item::AlarmTime => open(TIME).detail(Detail::Text(text.as_str().into())),
                    Item::AlarmOn => change(Both("On", "Ligado")).detail(Detail::Switch(alarm.is_on)),
                    _ => open(REPEATS).detail(Detail::Choice(say(say::repeats(alarm.days).0).into())),
                }
            }
            Item::DeleteAlarm => does(DELETE),
            Item::On(day) => {
                let is_on = self.alarms.get(self.alarm).is_some_and(|alarm| alarm.days.has(day));
                change(say::DAYS[day]).detail(Detail::Switch(is_on))
            }
            Item::Charge => {
                let power = self.known.power.flatten();
                text = power.map_or(Short::of(NOTHING), |power| short!("{}%", power.percent));
                open(CHARGE).detail(Detail::News(text.as_str().into()))
            }
            Item::Restart => held(RESTART),
            Item::TurnOff => held(TURN_OFF),
            Item::NoCard => Row::fact(say(card::MISSING), say(Both("Put one in", "Coloque um"))),
            Item::ReadingCard => Row::fact(say(Both("Reading", "Lendo")), ""),
            Item::NotRead => {
                let format = say(Both("Format it", "Formate"));
                open(Both("Not read", "Não lido")).detail(Detail::Text(format.into()))
            }
            Item::UseCard => Row::of(press(USE_IT).commits()),
            Item::FreeSpace => {
                text = match &self.known.card {
                    Some(CardIs::InUse(card)) => say::size(card.free_kilobytes, language),
                    _ => Short::of(NOTHING),
                };
                open(Both("Free space", "Espaço livre")).detail(Detail::News(text.as_str().into()))
            }
            Item::TakeOut => Row::of(press(Both("Take it out", "Retirar")).commits()),
            // It writes a file.
            Item::Speed => Row::new(say(SPEED), press(Both("Measure", "Medir")).commits()),
            Item::NewNames => {
                let (.., name) = NEW_NAMES[new_names(settings)];
                let row = change(Both("New names", "Nomes novos"));
                // A whole name has no room beside it.
                if self.is_short { row } else { row.detail(Detail::Choice(say(name).into())) }
            }
            Item::Format => does(FORMAT),
            Item::RealName => {
                let real = self.known.facts.as_ref().map_or(FLIPPER, |facts| facts.name.as_str());
                let is_used = settings.identity.name.get().is_none();
                Row::new(Name(real), press(common::USE)).detail(Detail::Chosen(is_used))
            }
            Item::TypeName => {
                let row = open(Both("Another name", "Outro nome"));
                match settings.identity.name.get() {
                    Some(name) => row.detail(Detail::Text(Name(name).into())),
                    None => row,
                }
            }
            Item::Recovery => open(RECOVERY),
            // At the foot its whole name has no room.
            Item::Reset => Row::new(say(RESET), press(Both("Reset", "Zerar"))),
            Item::Wipe => does(DELETE_ALL),
            Item::Passcode => {
                let none = if self.is_short { Both("No", "Não") } else { NONE };
                let has = if settings.code.is_some() { Detail::More } else { Detail::Text(say(none).into()) };
                open(PASSCODE).detail(has)
            }
            Item::NewPasscode => open(NEW_PASSCODE),
            Item::RemovePasscode => does(Both("Remove", "Tirar")),
            Item::LockKeys => {
                let lock = press(Both("Lock", "Bloquear"));
                Row::new(say(Both("Lock the keys only", "Bloquear só as teclas")), lock)
            }
            Item::LockAndTurnOff => {
                let off = Action::hold(say(TURN_OFF));
                Row::new(say(Both("Lock and turn off", "Bloquear e desligar")), off)
            }
            Item::Steps(count) => {
                text = short!("{count}");
                let row = Row::new(text.as_str(), press(NEXT));
                let weak = Detail::Text(say(Both("Weak", "Fraco")).into());
                if count == oxiflipper_ui::Code::SHORTEST { row.detail(weak) } else { row }
            }
            Item::Level => {
                text = short!("{}", self.sight.home().dolphin.level());
                let row = Row::fact(say(Both("Level", "Nível")), "");
                row.detail(Detail::Choice(text.as_str().into()))
            }
            Item::Points => {
                text = short!("{}", self.sight.home().dolphin.points());
                open(POINTS).detail(Detail::Text(text.as_str().into()))
            }
            Item::Anger => {
                let dolphin = &self.sight.home().dolphin;
                let mood = match dolphin.mood() {
                    Mood::Happy => Both("happy", "feliz"),
                    Mood::Calm => Both("calm", "calmo"),
                    Mood::Angry => Both("angry", "bravo"),
                };
                // The number too, because not every step is another mood.
                text = short!("{}, {}", say(mood), dolphin.anger());
                let is_idle = settings.dolphin.always_happy;
                let row = Row::fact(say(Both("Mood", "Humor")), if is_idle { text.as_str() } else { "" });
                if is_idle { row } else { row.detail(Detail::Choice(text.as_str().into())) }
            }
        };
        self.finish(item, row, show);
    }

    /// Gives it, with the note when there is one, and with the short name where the whole one has no room.
    fn finish(&self, item: Item, mut row: Row<'_>, show: &mut dyn FnMut(Row<'_>)) {
        if let Some(short) = short_name(item).filter(|_| self.is_short) {
            row.name = self.sight.say(short).into();
        }
        // Each row of such a list opens another one, so nothing has to say so.
        if let Some(icon) = icon(item) {
            row = row.icon(icon);
            row.detail = if let Detail::More = row.detail { Detail::None } else { row.detail };
        }
        match self.note {
            Some(note) => show(row.detail(Detail::Text(self.sight.say(note).into()))),
            None => show(row),
        }
    }

    fn show_setting(&self, name: &str, show: &mut dyn FnMut(Row<'_>)) {
        let (settings, language) = (self.sight.settings, self.sight.language());
        let is_idle = is_idle(settings, name);
        with_setting(settings, name, &mut |setting| {
            let words = setting.words.of(language);
            let change = Row::new(words, Action::press(self.sight.say(common::CHANGE)));
            match setting.kind {
                Kind::Switch if name == VIBRATION && is_idle => {
                    show(Row::fact(words, self.sight.say(Both("Pin in use", "Pino em uso"))));
                }
                Kind::Switch if is_idle => show(Row::fact(words, self.off())),
                Kind::Switch => show(change.detail(Detail::Switch(setting.now == "on"))),
                Kind::Choice(give) => {
                    let value = (0..).map_while(give).find(|(key, _)| *key == setting.now);
                    let value = value.map_or(setting.now, |(_, words)| words.of(language));
                    // The order of a date is read best on a real one.
                    let today = self.known.now.filter(|_| name == DATE_ORDER);
                    let today = today.map(|now| say::date(now, settings.clock.date));
                    let value = today.as_ref().map_or(value, Short::as_str);
                    let short = short_value(name, setting.now).filter(|_| self.is_short);
                    let value = short.map_or(value, |words| words.of(language));
                    show(if is_idle { Row::fact(words, value) } else { change.detail(Detail::Choice(value.into())) });
                }
                Kind::Number { .. } => {
                    let value = number(name, setting.now.parse().unwrap_or(0), self.off(), language);
                    // OK does nothing with it, because there is no next one to go to.
                    let row = Row::fact(words, if is_idle { value.as_str() } else { "" });
                    show(if is_idle { row } else { row.detail(Detail::Choice(value.as_str().into())) });
                }
                Kind::Text { .. } | Kind::Color => show(Row::fact(words, Name(setting.now))),
            }
        });
    }
}

/// Another setting takes away what this one does, so it can be read and not be changed.
pub(crate) fn is_idle(settings: &Device, name: &str) -> bool {
    match name {
        LOCK_SECONDS => !settings.lock_shows.time,
        ANGRIER_AFTER => settings.dolphin.always_happy,
        // The color light hangs on the pin of the motor.
        VIBRATION => settings.look.has_color,
        _ => false,
    }
}

const FLIPPER: &str = "Flipper";

/// What the device is called: as the person did, or as it was made.
pub(crate) fn name<'a>(settings: &'a Device, known: &'a Known) -> &'a str {
    let real = known.facts.as_ref().map_or(FLIPPER, |facts| facts.name.as_str());
    settings.identity.name.get().unwrap_or(real)
}

pub(crate) fn change_level(dolphin: &mut Dolphin, steps: i32) {
    let level = i32::from(dolphin.level()) + steps;
    dolphin.set_level(level.clamp(1, Dolphin::LEVELS.into()) as u8);
}

pub(crate) fn change_anger(dolphin: &mut Dolphin, steps: i32) {
    let anger = i32::from(dolphin.anger()) + steps;
    dolphin.set_anger(anger.clamp(0, Dolphin::ANGRIEST.into()) as u8);
}
